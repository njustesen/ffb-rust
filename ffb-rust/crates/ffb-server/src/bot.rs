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

/// R9.1: the seed of the `index`-th seat of a game with seed `game_seed` (splitmix64 of the pair,
/// so the two seats and neighbouring games draw unrelated streams).
pub fn seat_seed(game_seed: u64, index: usize) -> u64 {
    let mut z = game_seed.wrapping_add(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(index as u64 + 1));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) & 0x7FFF_FFFF // the model server takes a 31-bit seed (torch.Generator)
}

/// The model server command with `{seed}` replaced by the seat's seed.
pub fn model_command(cmd: &str, seed: u64) -> String {
    cmd.replace("{seed}", &seed.to_string())
}

/// R9.1 (`FFB_BOT_EXIT_ON_END`): the server process ends once a bot game's tape has ended, so
/// that a batch runner needs no other signal.
fn exit_when_tape_ended(gs: &crate::game_state::GameState) {
    if std::env::var_os("FFB_BOT_EXIT_ON_END").is_some() && gs.tape.as_ref().is_some_and(|t| t.is_ended()) {
        log::info!("game {}: the tape has ended, the server exits (FFB_BOT_EXIT_ON_END)", gs.get_id());
        std::process::exit(0);
    }
}

/// The bots seated, by game id, and the games whose bots are being played by a [`play`] task.
#[derive(Default)]
pub struct BotTable {
    pub seats: std::collections::HashMap<i64, Vec<BotSeat>>,
    pub running: std::collections::HashSet<i64>,
    /// R9.1: games whose last bot decision was a declaration alone (see [`record_on_tape`]).
    pub declared: std::collections::HashSet<i64>,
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
            crate::util::server_game_sync::queue_fumbbl_update(&update, &game_cache, &session_manager);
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
    let check = !table.declared.remove(&game_id);
    let mut action = action;
    match record_on_tape(gs, side, &action, check) {
        Taped::Declared(declared) => {
            table.declared.insert(game_id);
            // The declaration goes to the engine as the server takes the client's command: one the
            // Java client parks (`gui_declaration`) parks here too, so the live game and its tape's
            // replays take the same path (bc3 s1192625: a GAZE_MOVE dispatched by the fold left the
            // move squares that Java's parked declaration clears at CLIENT_GAZE).
            if let Some(parked) = declared {
                action = parked;
            }
        }
        // The decision after a parked declaration goes to the engine as the server takes its
        // command (`server_view`).
        Taped::Command(Some(server)) => action = server,
        Taped::Command(None) | Taped::Not => {}
    }
    exit_when_tape_ended(gs);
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
        // R9.1: the tape's end line, as the command handler writes it for a coach's last command.
        if gs.tape.is_some() {
            let hash = gs.get_game().map(ffb_model::util::state_hash::state_hash).unwrap_or_default();
            let dice = gs.driver.as_ref().map_or(0, |d| d.rng.call_count);
            if let Some(tape) = gs.tape.as_mut() {
                tape.record_end(&hash, dice);
            }
        }
        exit_when_tape_ended(gs);
        table.seats.remove(&game_id);
        return false;
    }
    true
}

/// R9.1: a recorded game's tape gets the bot's decision as the client commands a Java client
/// sends for it (`bot_wire`), with the state the decision met; a decision no command stands for
/// ends the tape with a line naming it.
fn record_on_tape(gs: &mut crate::game_state::GameState, side: TeamSide, action: &Action, check: bool) -> Taped {
    if gs.tape.is_none() {
        return Taped::Not;
    }
    let Some(driver) = gs.driver.as_ref() else { return Taped::Not };
    let hash = ffb_model::util::state_hash::state_hash(&driver.game);
    let dice = driver.rng.call_count;
    let encoded = crate::bot_wire::encode(&driver.game, driver.current_prompt(), side, action);
    let home = side == TeamSide::Home;
    let game_id = gs.get_id();
    // FFB_TAPE_DUMP_AT=<n>: the live state string before tape line n (to diff with the replays').
    let dump_at: Option<u64> = std::env::var("FFB_TAPE_DUMP_AT").ok().and_then(|v| v.trim().parse().ok());
    if let (Some(n), Some(tape)) = (dump_at, gs.tape.as_ref()) {
        if (tape.next_n()..tape.next_n() + 4).contains(&n) {
            let text = format!("{}\nadditional assists home {} away {}\n", ffb_model::util::state_hash::state_string(&driver.game),
                driver.game.home_additional_assists, driver.game.away_additional_assists);
            let _ = std::fs::write(tape.dir().join(format!("live_state_{}.txt", tape.next_n())), text);
        }
    }
    if let Some(tape) = gs.tape.as_mut() {
        match encoded {
            Ok(cmds) => {
                let declared = declaration_alone(action, &cmds);
                let parked = if declared { gui_parked(gs.driver.as_ref(), &cmds[0]) } else { None };
                let server = if declared { None } else { server_view(gs.driver.as_ref(), side, action, &cmds) };
                tape.record_group(home, &hash, dice, cmds, check);
                return if declared { Taped::Declared(parked) } else { Taped::Command(server) };
            }
            Err(what) => {
                log::warn!("game {game_id}: the bot's decision has no client command: {what}");
                tape.record_unencoded(home, &hash, dice, &what);
            }
        }
    }
    Taped::Not
}

/// What `record_on_tape` did with a bot decision.
enum Taped {
    /// No tape (or no command for the decision).
    Not,
    /// A folded activation recorded as the declaration alone; `Some`: the parked declaration the
    /// engine gets instead (`gui_parked`).
    Declared(Option<Action>),
    /// Any other decision; `Some`: the action the server makes of its command (`server_view`).
    Command(Option<Action>),
}

/// The bot's decision at a parked declaration (StepInitSelecting waiting with the declared
/// player), as the server takes the one client command it is recorded as. The agents answer a
/// parked *_MOVE declaration as they answer the folded one's move prompt, with actions the
/// engine's StepInitSelecting does not take in that form: a Punt (recorded as
/// CLIENT_ACTING_PLAYER(PUNT), which Java bb2025 StepInitSelecting :132-138 dispatches at once,
/// PUNT being forceDispatch, PlayerAction :123-125) and the Throw / Kick Team-Mate's thrown player
/// (CLIENT_THROW_TEAM_MATE, StepInitSelecting :290-311). Left to the engine as they were, the punt
/// did nothing live while the tape's replays punted (cert25 s1218703 command 264).
pub fn server_view(driver: Option<&DriverGameState>, side: TeamSide, action: &Action, cmds: &[serde_json::Value]) -> Option<Action> {
    use ffb_protocol::commands::any_client_command::AnyClientCommand;
    use ffb_protocol::net_command_factory::{AnyNetCommand, NetCommandFactory};
    use crate::handler::server_command_handler_factory::{decode_command, gui_declaration};
    let driver = driver?;
    if driver.current_step_id() != Some(ffb_engine::step::StepId::InitSelecting) || cmds.len() != 1 {
        return None;
    }
    // A plain MOVE declaration too: the fold's ActivatePlayer clears `game.defenderId`, where the
    // server's CLIENT_ACTING_PLAYER(MOVE) parks and leaves it (bb2025 StepInitSelecting :107-142,
    // `Action::DeclarePlayer`). cert35 s1323165 command 794: a Shadowing player (the defender
    // StepShadowing :90 set) declared a pass-block move; the live game lost the defender, the
    // tape's replays kept it.
    let plain_move = matches!(action, Action::ActivatePlayer {
        player_action: ffb_engine::action::PlayerActionChoice::Move, block_defender_id: None, .. });
    if !plain_move && !matches!(action, Action::Punt { .. } | Action::ThrowTeamMate { .. } | Action::KickTeamMate { .. }) {
        return None;
    }
    let Some(AnyNetCommand::Client(cmd)) = NetCommandFactory::new().for_json_value(&cmds[0]) else { return None };
    if let AnyClientCommand::ClientActingPlayer(a) = &cmd {
        if let Some(parked) = gui_declaration(a.player_id.clone().zip(a.player_action).map(|(id, pa)| (id, pa, a.jumping)),
            driver.current_step_id(), driver.game.field_model.target_selection_state.is_none(), driver.game.rules) {
            return Some(parked);
        }
    }
    decode_command(cmd, side).ok()
}

/// A folded activation sent as the declaration alone. Except for a plain MOVE, which parks in
/// StepInitSelecting as Java's does (StepInitSelecting :131-138, :466-485), the engine runs the
/// declared action's dispatch at once, while the Java client's declaration only parks the player
/// until the next command: the state between the two is not comparable, so the decision after
/// it is recorded unchecked (its own state is compared at the decision after that).
pub fn declaration_alone(action: &Action, cmds: &[serde_json::Value]) -> bool {
    matches!(action, Action::ActivatePlayer { player_action, .. }
        if *player_action != ffb_engine::action::PlayerActionChoice::Move)
        && cmds.len() == 1
}

/// The engine action the server makes of a bare CLIENT_ACTING_PLAYER while StepInitSelecting
/// waits, when the Java client's declaration parks there (`gui_declaration`).
fn gui_parked(driver: Option<&DriverGameState>, cmd: &serde_json::Value) -> Option<Action> {
    use ffb_protocol::commands::any_client_command::AnyClientCommand;
    use ffb_protocol::net_command_factory::{AnyNetCommand, NetCommandFactory};
    let driver = driver?;
    let Some(AnyNetCommand::Client(AnyClientCommand::ClientActingPlayer(a))) = NetCommandFactory::new().for_json_value(cmd) else {
        return None;
    };
    // Throw / Kick Team-Mate park too (they kept the fold after bc5, whose agents' thrown-player
    // answer reached the parked step as the folded action and raised no ThrowTeamMateTarget
    // prompt; `server_view` now hands the step the CLIENT_THROW_TEAM_MATE). The fold rolled the
    // activation's negatraits at the declaration: a failed Bone Head ended it before any command
    // the Java client sends, so the tape's replays never rolled it (cert25 s1215408 command 367).
    crate::handler::server_command_handler_factory::gui_declaration(
        Some((a.player_id?, a.player_action?, a.jumping)), driver.current_step_id(),
        driver.game.field_model.target_selection_state.is_none(), driver.game.rules)
}

/// `FFB_BOT`, parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotConfig {
    pub team_id: String,
    pub agent: String,
}

impl BotConfig {
    pub fn parse(spec: &str) -> Option<Self> {
        // R9.1: a team JSON file's path may hold a drive colon (`D:/teams/t.json:model`).
        if let Some(end) = spec.find(".json").map(|i| i + ".json".len()) {
            let agent = spec[end..].trim_start_matches(':').trim();
            let agent = if agent.is_empty() { "heuristic" } else { agent };
            return Some(Self { team_id: spec[..end].trim().to_string(), agent: agent.to_string() });
        }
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
                // R9.1: `{seed}` in the command is the seat's seed (the policy's sampling stream).
                let cmd = model_command(&cmd, seed);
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
            if let Some(action) = self.unprompted_throw_team_mate(driver) {
                return Some(action);
            }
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

    /// StepInitThrowTeamMate waiting with nothing to ask: the engine raises no prompt until a
    /// thrown player is picked up (`ThrowTeamMateTarget`), and none after a target out of range.
    /// Java's step waits there too, for the coach's click (CLIENT_THROW_TEAM_MATE) or deselect
    /// (CLIENT_ACTING_PLAYER with no player, bb2025 StepInitThrowTeamMate :114-122 -> endPlayerAction);
    /// the GUI shows no dialog. cert30 BC s1293187: a Treeman's THROW_TEAM_MATE_MOVE failed its
    /// Take Root on the first square, the re-roll was declined, `cancelPlayerAction` made it
    /// THROW_TEAM_MATE and StepEndMoving pushed the throw with no thrown player: the live game
    /// waited an hour. The acting coach's bot deselects (the model has no decision for it, and
    /// ParityRunner deselects in the same spot, `sendThrowTeamMateTarget`); the tape carries it as
    /// the client's CLIENT_ACTING_PLAYER(null), which both replays take.
    fn unprompted_throw_team_mate(&mut self, driver: &DriverGameState) -> Option<Action> {
        if driver.current_step_id() != Some(ffb_engine::step::StepId::InitThrowTeamMate) {
            return None;
        }
        let acting = if driver.game.home_playing { TeamSide::Home } else { TeamSide::Away };
        if acting != self.side {
            return None;
        }
        let text = "unprompted InitThrowTeamMate".to_string();
        if text == self.last.0 {
            self.last.1 += 1;
            if self.last.1 > 3 {
                log::error!("bot: stuck on {text}");
                return None;
            }
        } else {
            self.last = (text, 0);
        }
        Some(Action::EndPlayerAction)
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

    /// R9.1: the seats of one game draw different seeds, the same ones every time, within the
    /// model server's 31 bits; `{seed}` in the model command is that seed.
    #[test]
    fn seat_seeds_follow_from_the_game_seed() {
        let (a, b) = (seat_seed(1_000_123, 0), seat_seed(1_000_123, 1));
        assert_ne!(a, b);
        assert_eq!(a, seat_seed(1_000_123, 0));
        assert_ne!(a, seat_seed(1_000_124, 0));
        assert!(a <= 0x7FFF_FFFF && b <= 0x7FFF_FFFF);
        assert_eq!(model_command("python serve.py --seed {seed} --temperature 1", 42),
            "python serve.py --seed 42 --temperature 1");
        assert_eq!(BotConfig::parse("D:/bc/home.json:model"),
            Some(BotConfig { team_id: "D:/bc/home.json".into(), agent: "model".into() }));
        assert_eq!(BotConfig::parse("D:/bc/away.json"),
            Some(BotConfig { team_id: "D:/bc/away.json".into(), agent: "heuristic".into() }));
    }

    /// R9.1: only a folded activation sent as the bare declaration leaves the next decision
    /// unchecked; a declaration with its target command (a block) is a whole decision.
    #[test]
    fn a_bare_declaration_is_recognised() {
        let decl = serde_json::json!({"netCommandId": "clientActingPlayer"});
        let act = Action::ActivatePlayer { player_id: "p".into(),
            player_action: ffb_engine::action::PlayerActionChoice::PassMove, block_defender_id: None };
        assert!(declaration_alone(&act, std::slice::from_ref(&decl)));
        assert!(!declaration_alone(&act, &[decl.clone(), decl.clone()]));
        // a plain MOVE parks like Java's, so the decision after it is compared
        let mv = Action::ActivatePlayer { player_id: "p".into(),
            player_action: ffb_engine::action::PlayerActionChoice::Move, block_defender_id: None };
        assert!(!declaration_alone(&mv, std::slice::from_ref(&decl)));
        assert!(!declaration_alone(&Action::EndTurn, std::slice::from_ref(&decl)));
    }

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

    /// A home Kick Team-Mate ogre "k" with Bone Head at (10,7), a Right Stuff team-mate "s" next to
    /// it holding the ball, an away player far off; the Select sequence waits in StepInitSelecting.
    fn selecting() -> DriverGameState {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        use ffb_model::types::FieldCoordinate;
        let player = |id: &str, nr: i32| Player { id: id.into(), name: id.into(), nr, position_id: "pos".into(),
            movement: 5, strength: 5, agility: 4, passing: 5, armour: 10, ..Default::default() };
        let mut home = Team::default();
        home.id = "home".into();
        let mut k = player("k", 1);
        k.add_skill(SkillId::BoneHead);
        k.add_skill(SkillId::KickTeamMate);
        let mut s = player("s", 2);
        s.add_skill(SkillId::RightStuff);
        s.add_skill(SkillId::Punt);
        home.players.extend([k, s]);
        let mut away = Team::default();
        away.id = "away".into();
        away.players.push(player("a", 1));
        let mut g = Game::new(home, away, ffb_model::enums::Rules::Bb2025);
        for (id, x) in [("k", 10), ("s", 11), ("a", 20)] {
            g.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7));
            g.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        g.field_model.ball_coordinate = Some(FieldCoordinate::new(11, 7));
        g.field_model.ball_in_play = true;
        g.home_playing = true;
        let mut d = DriverGameState::from_game(g, 7);
        d.push_sequence(ffb_engine::step::generator::bb2025::select::Select::build_sequence(&Default::default()));
        d.run_until_prompt();
        assert_eq!(d.current_step_id(), Some(ffb_engine::step::StepId::InitSelecting));
        d
    }

    /// cert25 s1215408 command 367: the folded KICK_TEAM_MATE_MOVE declaration ran the activation
    /// at once and rolled the ogre's Bone Head (a 1 ended it), while the tape's replays park the
    /// CLIENT_ACTING_PLAYER(KICK_TEAM_MATE_MOVE) (Java bb2025 StepInitSelecting :132-138: no
    /// forceDispatch action, executeStep sets no dispatch) and never rolled it. The live server
    /// now parks it too: no die until the thrown player's CLIENT_THROW_TEAM_MATE, which
    /// `server_view` hands the step as the server decodes it (:290-311).
    #[test]
    fn a_kick_team_mate_declaration_parks_and_the_kick_follows_as_its_command() {
        use ffb_engine::action::PlayerActionChoice;
        use ffb_model::types::FieldCoordinate;
        let fold = Action::ActivatePlayer { player_id: "k".into(), player_action: PlayerActionChoice::KickTeamMateMove, block_defender_id: None };
        let mut d = selecting();
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &fold).unwrap();
        assert!(declaration_alone(&fold, &cmds));
        let parked = gui_parked(Some(&d), &cmds[0]).expect("KICK_TEAM_MATE_MOVE parks as the Java client's declaration");
        assert!(matches!(&parked, Action::DeclarePlayer { player_id, player_action: ffb_model::enums::PlayerAction::KickTeamMateMove, .. } if player_id == "k"), "{parked:?}");
        let dice = d.rng.call_count;
        d.apply(TeamSide::Home, parked).unwrap();
        assert_eq!(d.rng.call_count, dice, "the parked declaration rolls nothing (no Bone Head yet)");
        assert_eq!(d.current_step_id(), Some(ffb_engine::step::StepId::InitSelecting));

        let kick = Action::KickTeamMate { player_id: "s".into(), coord: FieldCoordinate::new(10, 7) };
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &kick).unwrap();
        let server = server_view(Some(&d), TeamSide::Home, &kick, &cmds);
        assert!(matches!(&server, Some(Action::ThrowTeamMateCommand { thrown_player_id: Some(t), target_coordinate: None, kicked: true }) if t == "s"),
            "{server:?}");
        d.apply(TeamSide::Home, server.unwrap()).unwrap();
        // dispatched: the kick waits for its square, the prompt the agents answer next
        assert_eq!(d.current_step_id(), Some(ffb_engine::step::StepId::InitThrowTeamMate));
        assert!(matches!(d.current_prompt(), Some(AgentPrompt::ThrowTeamMateTarget { thrower_id, thrown_player_id })
            if thrower_id == "k" && thrown_player_id == "s"), "{:?}", d.current_prompt());

        // the fold, for the record: it left StepInitSelecting at the declaration itself
        let mut f = selecting();
        f.apply(TeamSide::Home, fold).unwrap();
        assert_ne!(f.current_step_id(), Some(ffb_engine::step::StepId::InitSelecting));
    }

    /// cert25 s1218703 command 264: the model punts from a parked PUNT_MOVE; the tape has
    /// CLIENT_ACTING_PLAYER(PUNT), which Java bb2025 StepInitSelecting dispatches at once (PUNT is
    /// forceDispatch, PlayerAction :123-125; :132-138), while the folded `Action::Punt` reached
    /// StepInitSelecting as nothing it takes and the live game stood still. The server's reading
    /// of the command goes to the engine instead.
    #[test]
    fn a_punt_from_a_parked_declaration_goes_as_the_server_reads_its_command() {
        use ffb_engine::action::PlayerActionChoice;
        use ffb_model::types::FieldCoordinate;
        let mut d = selecting();
        let declare = Action::ActivatePlayer { player_id: "s".into(), player_action: PlayerActionChoice::PuntMove, block_defender_id: None };
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &declare).unwrap();
        d.apply(TeamSide::Home, gui_parked(Some(&d), &cmds[0]).expect("PUNT_MOVE parks")).unwrap();
        let punt = Action::Punt { coord: FieldCoordinate::new(15, 7) };
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &punt).unwrap();
        let server = server_view(Some(&d), TeamSide::Home, &punt, &cmds);
        assert!(matches!(&server, Some(Action::ActivatePlayer { player_id, player_action: PlayerActionChoice::Punt, .. }) if player_id == "s"),
            "{server:?}");
        let before = ffb_model::util::state_hash::state_hash(&d.game);
        d.apply(TeamSide::Home, server.unwrap()).unwrap();
        assert_ne!(ffb_model::util::state_hash::state_hash(&d.game), before, "the punt is dispatched");
        assert_ne!(d.current_step_id(), Some(ffb_engine::step::StepId::InitSelecting));
        // anything else, and any other waiting step, keeps the bot's own action
        assert_eq!(server_view(Some(&d), TeamSide::Home, &punt, &cmds), None);
        assert_eq!(server_view(Some(&selecting()), TeamSide::Home, &Action::EndPlayerAction, &cmds), None);
    }

    /// cert35 s1323165 command 794: after a pass whose passer a Shadowing player followed (bb2025
    /// StepShadowing :90 `game.setDefenderId(shadower)`), the pass block lets that player declare
    /// a MOVE. Java bb2025 StepInitSelecting CLIENT_ACTING_PLAYER (:107-142: changePlayerAction,
    /// checkForStaller, EXECUTE_STEP) leaves `defenderId` alone, so the tape's replays kept it;
    /// the live bot's folded ActivatePlayer cleared it. The plain MOVE now goes to the engine as
    /// the server reads its command.
    #[test]
    fn a_plain_move_declaration_goes_as_the_server_reads_it_and_keeps_the_defender() {
        use ffb_engine::action::PlayerActionChoice;
        let mut d = selecting();
        d.game.defender_id = Some("a".into());
        let declare = Action::ActivatePlayer { player_id: "s".into(), player_action: PlayerActionChoice::Move, block_defender_id: None };
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &declare).unwrap();
        assert!(!declaration_alone(&declare, &cmds));
        let server = server_view(Some(&d), TeamSide::Home, &declare, &cmds);
        assert!(matches!(&server, Some(Action::DeclarePlayer { player_id, player_action: ffb_model::enums::PlayerAction::Move, .. }) if player_id == "s"),
            "{server:?}");
        d.apply(TeamSide::Home, server.unwrap()).unwrap();
        assert_eq!(d.game.defender_id.as_deref(), Some("a"), "Java's declaration leaves the defender");
        assert_eq!(d.game.acting_player.player_id.as_deref(), Some("s"));
        assert!(matches!(d.current_prompt(), Some(AgentPrompt::Move { player_id, .. }) if player_id == "s"),
            "{:?}", d.current_prompt());
    }

    /// cert30 BC s1293187: a Take Root failure turned a THROW_TEAM_MATE_MOVE into THROW_TEAM_MATE
    /// (bb2025 StepTakeRoot.cancelPlayerAction) and StepEndMoving pushed the throw with no thrown
    /// player (ThrowTeamMate(null, false)). bb2025 StepInitThrowTeamMate then waits for the coach's
    /// CLIENT_THROW_TEAM_MATE or CLIENT_ACTING_PLAYER (:96-127) and asks nothing, so the engine
    /// raised no prompt and the bots stood still for the game's hour. The acting coach's bot now
    /// deselects there (CLIENT_ACTING_PLAYER with no player -> endPlayerAction, :114-122), the
    /// other coach's waits.
    #[test]
    fn a_throw_team_mate_waiting_without_a_thrown_player_is_deselected_by_the_acting_bot() {
        use ffb_engine::step::generator::bb2025::throw_team_mate::{ThrowTeamMate, ThrowTeamMateParams};
        use ffb_model::enums::PlayerAction;
        // the same pitch with an empty stack: the throw sequence alone
        let mut d = DriverGameState::from_game(selecting().game.clone(), 7);
        d.game.acting_player.player_id = Some("k".into());
        d.game.acting_player.player_action = Some(PlayerAction::ThrowTeamMate);
        d.push_sequence(ThrowTeamMate::build_sequence(&ThrowTeamMateParams { rules: d.game.rules, ..Default::default() }));
        d.run_until_prompt();
        assert_eq!(d.current_step_id(), Some(ffb_engine::step::StepId::InitThrowTeamMate));
        assert!(d.current_prompt().is_none() && !d.is_finished(), "the step waits and asks nothing");

        let mut away = BotSeat::new(TeamSide::Away, "random", 1).unwrap();
        away.start_sent = true;
        assert_eq!(away.next_action(&d), None, "not the away coach's turn");
        let mut home = BotSeat::new(TeamSide::Home, "random", 1).unwrap();
        home.start_sent = true;
        let action = home.next_action(&d).expect("the acting bot answers the waiting throw");
        assert!(matches!(action, Action::EndPlayerAction), "{action:?}");
        let cmds = crate::bot_wire::encode(&d.game, d.current_prompt(), TeamSide::Home, &action).unwrap();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0]["netCommandId"], "clientActingPlayer");
        assert!(cmds[0]["playerId"].is_null());
        d.apply(TeamSide::Home, action).unwrap();
        assert_ne!(d.current_step_id(), Some(ffb_engine::step::StepId::InitThrowTeamMate), "the action ended");
    }

    #[test]
    fn unknown_agent_is_refused() {
        assert!(BotSeat::new(TeamSide::Away, "nope", 1).is_err());
        assert!(BotSeat::new(TeamSide::Away, "heuristic", 1).is_ok());
    }
}
