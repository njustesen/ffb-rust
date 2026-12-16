//! The learned full-game policy as an `Agent` (ml/game_bc), and the arena that plays it against
//! the scripted agents. Rust-only tooling: never part of a parity gate.
//!
//! `ModelAgent` answers the prompts the policy was trained on by asking `ml/game_bc/serve.py`
//! (a child process, JSON lines over stdin/stdout) with the same record shapes the training data
//! has (`decision_record`, `setup_record`); every other prompt goes to a `HeuristicAgent`.
//!
//!   ffb-parity --arena --home human --away orc --edition bb2025 --seed 7 \
//!              --home-agent model --away-agent heuristic --model-cmd "python serve.py --ckpt X"
//!
//! prints one line `ARENA {json}`: the score and the behaviour probes of both sides.

use crate::decision_record::{adjacent, on_pitch, ordered, reach_json, roster_ids, roster_json, state_json};
use crate::runner::{edition_to_rules, make_team, BASELINE_SETUP_OPTIONS};
use ffb_engine::action::{Action, PlayerActionChoice};
use ffb_engine::agent::{Agent, HeuristicAgent, UniformAgent};
use ffb_engine::legal_actions::{legal_block_targets, legal_foul_targets, legal_handoff_receivers, legal_pass_receivers, TeamSide};
use ffb_engine::step::GameState;
use ffb_model::enums::{PlayerAction, TurnMode, PS_PRONE, PS_STANDING, PS_STUNNED};
use ffb_model::model::game::Game;
use ffb_model::option::game_option_id::INDUCEMENTS;
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::FieldCoordinate;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

#[derive(PartialEq)]
enum Setup {
    Idle,
    Placing,
    Confirmed,
    Scripted,
}

pub struct ModelAgent {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    scripted: HeuristicAgent,
    roster: Vec<String>,
    setup: Setup,
    queue: VecDeque<(String, FieldCoordinate)>,
    /// (acting player, its square, moves used) at the last Move prompt, and how often in a row.
    stuck: (Option<(String, FieldCoordinate, i32)>, u32),
    /// Players already activated in the running turn (half, home playing, turn number): one that
    /// is offered again was deselected without acting, and is not offered to the policy twice.
    tried: (Option<(i32, bool, i32)>, Vec<String>),
    pub asked: u64,
    pub fallbacks: u64,
    /// Prompt kind -> how often the scripted agent answered it for the policy.
    pub delegated: std::collections::BTreeMap<String, u64>,
    /// Checkpoints trained on the joint labels (FFB_MODEL_JOINT set): a blitz, pass, hand-off or
    /// foul is declared first and resolved during the move, where "act now" competes with every
    /// square. Without it the agent plays as the earlier checkpoints were evaluated: the target
    /// of such an action is chosen at the declaration, among the players already in reach.
    joint: bool,
    /// What the policy chose when it declared an action whose answer the engine asks for later:
    /// the square of a bomb, the two targets of a Multiple Block, the square of a punt.
    pending_bomb: Option<(String, FieldCoordinate)>,
    pending_multi: Option<(String, Vec<String>)>,
    /// Hit and Run: the square chosen when the skill question was answered (player, square).
    pending_hit: Option<(String, FieldCoordinate)>,
    pending_punt: Option<(String, FieldCoordinate)>,
    /// The player whose Side Step was just accepted: the push that follows is its coach's choice.
    side_step: Option<String>,
    /// Overrides the state's defender in the next request (the first target of a Multiple Block
    /// while the second is asked for).
    defender_override: Option<usize>,
    /// Solid Defence: the players the policy took off, with the squares they stood on; they are
    /// set up again one at a time.
    pending_solid: Vec<(String, FieldCoordinate)>,
    /// High Kick: a player has been moved under the ball, the event is ended next.
    kick_asked: bool,
    /// Swarming: the reserves the policy chose to leave in the box.
    swarm_skipped: Vec<String>,
    /// The wizard was chosen but no spell could be cast: it is not offered to the policy again.
    wizard_off: bool,
    /// The block dice's re-roll question as answered at its first half: (attacker, "another way").
    block_reroll: Option<(String, bool)>,
    /// FFB_MODEL_R3: answer only what a checkpoint trained on the round-3 records was trained on
    /// (the prompts added since go to the scripted agent, as that round's agent had it).
    legacy: bool,
    /// Checkpoints trained on buy decisions that offer star players and mercenaries
    /// (FFB_MODEL_HIRE set): the buy prompt offers them too. Without it nobody is ever hired and
    /// the requests are the ones the earlier checkpoints were trained and evaluated with.
    hire: bool,
    pub errors: Vec<String>,
    /// Gold already spent before the buy prompt, per side (home, away): the star players and
    /// mercenaries a replay's coach hired, which the arena fields with the team (`--replay-game`).
    pub buy_spent: [i32; 2],
    /// What the buy prompt offered and what was bought, per answered prompt.
    pub buy_log: Vec<Value>,
}

impl ModelAgent {
    pub fn new(model_cmd: &str, seed: u64, scripted_scale: f32) -> Result<Self, String> {
        let mut parts = split_command(model_cmd).into_iter();
        let program = parts.next().ok_or("empty --model-cmd")?;
        let mut child = Command::new(program)
            .args(parts)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("cannot start the model server: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut line = String::new();
        stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        if !line.contains("ready") {
            return Err(format!("model server did not start: {line}"));
        }
        Ok(ModelAgent {
            child,
            stdin,
            stdout,
            scripted: HeuristicAgent::new(seed, scripted_scale),
            roster: Vec::new(),
            setup: Setup::Idle,
            queue: VecDeque::new(),
            stuck: (None, 0),
            tried: (None, Vec::new()),
            asked: 0,
            fallbacks: 0,
            delegated: Default::default(),
            joint: std::env::var_os("FFB_MODEL_JOINT").is_some(),
            pending_bomb: None,
            pending_multi: None,
            pending_hit: None,
            pending_punt: None,
            side_step: None,
            defender_override: None,
            pending_solid: Vec::new(),
            kick_asked: false,
            swarm_skipped: Vec::new(),
            wizard_off: false,
            block_reroll: None,
            legacy: std::env::var_os("FFB_MODEL_R3").is_some(),
            hire: std::env::var_os("FFB_MODEL_HIRE").is_some(),
            errors: Vec::new(),
            buy_spent: [0, 0],
            buy_log: Vec::new(),
        })
    }

    /// Ready for a new game on the same model server (starting one per game costs seconds).
    pub fn reset(&mut self, seed: u64, scripted_scale: f32) {
        self.scripted = HeuristicAgent::new(seed, scripted_scale);
        self.roster.clear();
        self.setup = Setup::Idle;
        self.queue.clear();
        self.stuck = (None, 0);
        self.tried = (None, Vec::new());
        self.asked = 0;
        self.fallbacks = 0;
        self.delegated.clear();
        self.buy_spent = [0, 0];
        self.buy_log.clear();
        self.pending_bomb = None;
        self.pending_multi = None;
        self.pending_hit = None;
        self.pending_punt = None;
        self.side_step = None;
        self.defender_override = None;
        self.pending_solid.clear();
        self.kick_asked = false;
        self.swarm_skipped.clear();
        self.wizard_off = false;
        self.block_reroll = None;
        self.errors.clear();
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{v}").and_then(|()| self.stdin.flush()).map_err(|e| e.to_string())
    }

    fn ask(&mut self, v: &Value) -> Option<Value> {
        self.asked += 1;
        let reply = self.send(v).and_then(|()| {
            let mut line = String::new();
            self.stdout.read_line(&mut line).map_err(|e| e.to_string())?;
            serde_json::from_str::<Value>(&line).map_err(|e| format!("{e}: {line}"))
        });
        match reply {
            Ok(r) if r.get("error").is_none() => Some(r),
            Ok(r) => {
                self.note(r["error"].as_str().unwrap_or("?").to_string());
                None
            }
            Err(e) => {
                self.note(e);
                None
            }
        }
    }

    fn note(&mut self, e: String) {
        if self.errors.len() < 20 && !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.roster.iter().position(|r| r == id)
    }

    fn sync_roster(&mut self, game: &Game) {
        let ids = roster_ids(game);
        if ids != self.roster {
            self.roster = ids;
            let _ = self.send(&roster_json(game));
        }
    }

    /// One decision request; `acting` overrides the state's acting player (a target asked for
    /// before the activation is sent).
    fn decide(&mut self, game: &Game, kind: &str, home: bool, legal: Value, extra: &[(&str, Value)], acting: Option<(usize, &str)>) -> Option<Value> {
        self.sync_roster(game);
        let mut state = state_json(game, &self.roster);
        if let Some((p, action)) = acting {
            state["acting"] = json!({"p": p, "action": action, "move": 0, "gfi": false, "standing_up": false,
                "jumping": false, "has_moved": false, "has_blocked": false, "has_passed": false, "has_fouled": false});
        }
        if let Some(d) = self.defender_override.take() {
            state["defender"] = json!(d);
        }
        if self.joint && kind == "move" {
            // as in the training records: a player that has not yet blocked, thrown, given or
            // fouled is on the move variant of its action
            if let Some(a) = state.get_mut("acting").filter(|a| a.is_object()) {
                let pending = !a["has_blocked"].as_bool().unwrap_or(false) && !a["has_passed"].as_bool().unwrap_or(false) && !a["has_fouled"].as_bool().unwrap_or(false);
                let moving = match a["action"].as_str() {
                    Some("Blitz") => Some("BlitzMove"),
                    Some("Foul") => Some("FoulMove"),
                    Some("HandOver") => Some("HandOverMove"),
                    Some("Pass") => Some("PassMove"),
                    _ => None,
                };
                if let (true, Some(name)) = (pending, moving) {
                    a["action"] = json!(name);
                }
            }
        }
        let pos = crate::replay_record::REPLAY_POS.load(std::sync::atomic::Ordering::Relaxed);
        let mut req = json!({"t": "d", "k": kind, "home": home, "s": state, "legal": legal, "pos": pos});
        for (k, v) in extra {
            req[*k] = v.clone();
        }
        self.ask(&req)
    }

    fn player_at(game: &Game, reply: &Value) -> Option<String> {
        let c = FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32);
        game.field_model.player_at(c).cloned()
    }

    fn indexes(&self, ids: &[String]) -> Vec<usize> {
        ids.iter().filter_map(|id| self.index(id)).collect()
    }

    /// The standing opponents `attacker` could blitz: next to it now, next to a square it can
    /// still reach (once it is the acting player), or within its run before that. `fallback` is
    /// used when the search finds none.
    fn blitz_candidates(game: &Game, attacker: &str, fallback: &[String]) -> Vec<String> {
        let fm = &game.field_model;
        let (Some(player), Some(at)) = (game.player(attacker), fm.player_coordinate(attacker)) else { return fallback.to_vec() };
        let foes = if game.team_home.has_player(attacker) { &game.team_away } else { &game.team_home };
        let standing = |id: &str| fm.player_state(id).is_some_and(|s| s.base() == PS_STANDING);
        let acting = game.acting_player.player_id.as_deref() == Some(attacker);
        let mut squares = vec![at];
        if acting {
            // only squares that leave the movement for the block itself
            let ap = &game.acting_player;
            let limit = player.movement_with_modifiers() + 2;
            squares.extend(crate::mde::reach_of(game, ap, player).iter().filter(|r| ap.current_move + r.safe.steps + 1 <= limit).map(|r| r.at));
        }
        // before the activation there is no route search: a run of the movement allowance, less
        // the three squares standing up costs, with the block's own square on top
        let run = player.movement_with_modifiers() - if standing(attacker) { 0 } else { 3 };
        let out: Vec<String> = foes
            .players
            .iter()
            .filter(|o| standing(&o.id))
            .filter(|o| {
                fm.player_coordinate(&o.id).is_some_and(|c| {
                    on_pitch(c) && if acting { squares.iter().any(|q| adjacent(*q, c)) } else { (c.x - at.x).abs().max((c.y - at.y).abs()) <= run + 1 }
                })
            })
            .map(|o| o.id.clone())
            .collect();
        if out.is_empty() { fallback.to_vec() } else { out }
    }

    fn activate(&mut self, gs: &GameState, eligible: &[(String, Vec<PlayerAction>)]) -> Option<Action> {
        let game = &gs.game;
        let side = gs.active_side();
        let home = matches!(side, TeamSide::Home);
        self.sync_roster(game);
        let fm = &game.field_model;
        let key = (game.half, game.home_playing, game.turn_data().turn_nr);
        if self.tried.0 != Some(key) {
            self.tried = (Some(key), Vec::new());
        }
        let mut targets: HashMap<(String, &'static str), Vec<String>> = HashMap::new();
        let mut legal = Vec::new();
        let mut offered: HashMap<String, Vec<&'static str>> = HashMap::new();
        if self.joint {
            // the legal set of the training records (`decision_record::turn_options`), for the
            // players the engine lets act now: the network sees in play what it was trained with
            for (id, cats) in crate::decision_record::turn_options(game) {
                if self.tried.1.contains(&id) || !eligible.iter().any(|(e, _)| *e == id) {
                    continue;
                }
                let Some(i) = self.index(&id) else { continue };
                let at = fm.player_coordinate(&id);
                targets.insert((id.clone(), "BLOCK"), at.map_or_else(Vec::new, |c| crate::decision_record::adjacent_blockable(game, &id, c)));
                legal.push(json!([i, cats]));
                offered.insert(id, cats);
            }
        }
        for (id, actions) in eligible {
            if self.joint {
                break;
            }
            if self.tried.1.contains(id) {
                continue;
            }
            let Some(i) = self.index(id) else { continue };
            let has = |a: PlayerAction| actions.contains(&a);
            let carrier = fm.player_coordinate(id).is_some_and(|c| fm.ball_coordinate == Some(c));
            let mut cats: Vec<&'static str> = Vec::new();
            if has(PlayerAction::Move) {
                cats.push("MOVE");
            }
            let block = legal_block_targets(game, id, side);
            let standing = fm.player_state(id).is_some_and(|s| s.base() == PS_STANDING);
            if has(PlayerAction::Block) && standing && !block.is_empty() {
                cats.push("BLOCK");
            }
            let receivers = legal_handoff_receivers(game, id, side);
            let fouls = legal_foul_targets(game, id, side);
            let catchers = legal_pass_receivers(game, id, side);
            // the earlier agent: only what can be done from where the player stands
            if has(PlayerAction::Blitz) && standing && !block.is_empty() {
                cats.push("BLITZ");
            }
            if has(PlayerAction::HandOver) && carrier && !receivers.is_empty() {
                cats.push("HANDOFF");
            }
            if has(PlayerAction::Foul) && standing && !fouls.is_empty() {
                cats.push("FOUL");
            }
            if has(PlayerAction::Pass) && carrier && !catchers.is_empty() {
                cats.push("PASS");
            }
            targets.insert((id.clone(), "BLOCK"), block);
            targets.insert((id.clone(), "HANDOFF"), receivers);
            targets.insert((id.clone(), "FOUL"), fouls);
            targets.insert((id.clone(), "PASS"), catchers);
            if !cats.is_empty() {
                legal.push(json!([i, cats]));
            }
        }
        let reply = self.decide(game, "turn", home, Value::Array(legal), &[], None)?;
        let mut kind = reply["type"].as_str()?.to_string();
        let mut picked = Self::player_at(game, &reply);
        // FFB_MODEL_SMOKE (testing only): declare a Multiple Block whenever one is offered
        if std::env::var_os("FFB_MODEL_SMOKE").is_some() {
            if let Some((mid, _)) = offered.iter().find(|(_, cats)| cats.contains(&"MULTI")) {
                kind = "ACT_MULTI".to_string();
                picked = Some(mid.clone());
            }
        }
        if kind == "END_TURN" {
            return Some(Action::EndTurn);
        }
        let id = picked?;
        let i = self.index(&id)?;
        self.tried.1.push(id.clone());
        let activate = |choice, target| Action::ActivatePlayer { player_id: id.clone(), player_action: choice, block_defender_id: target };
        match kind.as_str() {
            "ACT_MOVE" => Some(activate(PlayerActionChoice::Move, None)),
            "ACT_BLITZ" => Some(activate(PlayerActionChoice::Blitz, None)),
            "ACT_BLOCK" => {
                let ids = targets.get(&(id.clone(), "BLOCK"))?.clone();
                let r = self.decide(game, "block_target", home, json!(self.indexes(&ids)), &[], Some((i, "Block")))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(PlayerActionChoice::Block, Some(t)))
            }
            "ACT_SECURE" => Some(activate(PlayerActionChoice::SecureTheBall, None)),
            "ACT_ATTACK" => {
                // the layer of the special attacks: which one it is follows from the player
                let cats = offered.get(&id)?;
                let (cat, choice, _) = crate::decision_record::SPECIALS.iter().find(|sp| crate::decision_record::ATTACKS.contains(&sp.0) && cats.contains(&sp.0))?;
                if *cat == "GAZE" {
                    return Some(activate(PlayerActionChoice::GazeMove, None)); // gazes after its move
                }
                // a block of another kind: the opponent is chosen like a block's
                let ids = targets.get(&(id.clone(), "BLOCK"))?.clone();
                let r = self.decide(game, "block_target", home, json!(self.indexes(&ids)), &[], Some((i, cat)))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(*choice, Some(t)))
            }
            // declared alone; the team-mate, then the square, are chosen during the move
            "ACT_TTM" => Some(activate(PlayerActionChoice::ThrowTeamMateMove, None)),
            "ACT_KTM" => Some(activate(PlayerActionChoice::KickTeamMateMove, None)),
            // declared alone; the square is chosen during the move
            "ACT_PUNT" => Some(activate(PlayerActionChoice::PuntMove, None)),
            "ACT_CONFUSION" => Some(activate(PlayerActionChoice::RemoveConfusion, None)),
            "ACT_FORGO" => Some(activate(PlayerActionChoice::Forgo, None)),
            "ACT_BOMB" => {
                // the square is asked for at the declaration (as the training records have it) and
                // handed over when the engine waits for the throw
                let at = fm.player_coordinate(&id)?;
                let squares = crate::decision_record::throw_squares(game, at, false);
                let r = self.decide(game, "throw_target", home, crate::decision_record::squares_json(&squares), &[], Some((i, "ThrowBomb")))?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                if !squares.contains(&c) {
                    return None;
                }
                self.pending_bomb = Some((id.clone(), c));
                Some(activate(PlayerActionChoice::ThrowBombDeclare, None))
            }
            "ACT_MULTI" => {
                let ids = targets.get(&(id.clone(), "BLOCK"))?.clone();
                let r = self.decide(game, "block_target", home, json!(self.indexes(&ids)), &[], Some((i, "MultipleBlock")))?;
                let first = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                let rest: Vec<String> = ids.iter().filter(|t| **t != first).cloned().collect();
                self.defender_override = self.index(&first);
                let r = self.decide(game, "block_target", home, json!(self.indexes(&rest)), &[], Some((i, "MultipleBlock")))?;
                let second = Self::player_at(game, &r).filter(|t| rest.contains(t))?;
                self.pending_multi = Some((id.clone(), vec![first, second]));
                Some(activate(PlayerActionChoice::MultipleBlock, None))
            }
            "ACT_CHOMP" => {
                let at = fm.player_coordinate(&id)?;
                let ids = crate::decision_record::chomp_targets(game, &id, at);
                let r = self.decide(game, "block_target", home, json!(self.indexes(&ids)), &[], Some((i, "Chomp")))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(PlayerActionChoice::Chomp, Some(t)))
            }
            "ACT_HANDOFF" if self.joint => Some(activate(PlayerActionChoice::HandOffMove, None)),
            "ACT_FOUL" if self.joint => Some(activate(PlayerActionChoice::FoulMove, None)),
            "ACT_PASS" if self.joint => Some(activate(PlayerActionChoice::PassMove, None)),
            "ACT_HANDOFF" => {
                let ids = targets.get(&(id.clone(), "HANDOFF"))?.clone();
                let r = self.decide(game, "handoff_target", home, json!(self.indexes(&ids)), &[], Some((i, "HandOver")))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(PlayerActionChoice::HandOff, Some(t)))
            }
            "ACT_FOUL" => {
                let ids = targets.get(&(id.clone(), "FOUL"))?.clone();
                let r = self.decide(game, "foul_target", home, json!(self.indexes(&ids)), &[], Some((i, "Foul")))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(PlayerActionChoice::Foul, Some(t)))
            }
            "ACT_PASS" => {
                let ids = targets.get(&(id.clone(), "PASS"))?.clone();
                let squares: Vec<Value> = ids.iter().filter_map(|t| fm.player_coordinate(t)).map(|c| json!([c.x, c.y])).collect();
                let r = self.decide(game, "pass_target", home, Value::Array(squares), &[], Some((i, "Pass")))?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(activate(PlayerActionChoice::Pass, Some(t)))
            }
            _ => None,
        }
    }

    fn moving(&mut self, gs: &GameState, id: &str) -> Option<Action> {
        let game = &gs.game;
        // a regular turn, the extra turn of a kick-off Blitz and the extra move at a kick-off (joint
        // checkpoints: the training records hold all three); the earlier agent played regular turns only
        let modes_ok = game.turn_mode == TurnMode::Regular || (self.joint && (matches!(game.turn_mode, TurnMode::Blitz | TurnMode::KickoffReturn) || (game.turn_mode == TurnMode::PassBlock && !self.legacy)));
        if !modes_ok {
            return None;
        }
        let ap = &game.acting_player;
        let at = game.field_model.player_coordinate(id)?;
        let blitzing = matches!(ap.player_action, Some(PlayerAction::BlitzMove) | Some(PlayerAction::Blitz)) && !ap.has_blocked;
        let named = game.field_model.target_selection_state.as_ref().and_then(|s| s.selected_player_id.clone());
        if !self.joint {
            // the earlier agent: a blitz is only declared next to its target and blocks at once
            if let (true, Some(t)) = (blitzing, named) {
                return Some(Action::Block { defender_id: t });
            }
            return self.plain_move(gs, id, at);
        }
        // What the declared action lets the player do from where it stands, instead of moving on
        // (the "bt", "ht", "ft" and "pt" of the training records): a blitzer next to the target
        // it named may block, a carrier on a hand-off action may give the ball to a neighbour, a
        // fouler may foul a neighbour who is down, a carrier on a pass action may throw.
        let fm = &game.field_model;
        let home = game.team_home.has_player(id);
        let side = if home { TeamSide::Home } else { TeamSide::Away };
        let carrier = fm.ball_coordinate == Some(at) && !fm.ball_moving;
        let next_to = |p: &String| fm.player_coordinate(p).is_some_and(|c| adjacent(at, c));
        let mut extra: Vec<(&str, Value)> = Vec::new();
        let mut block: Option<String> = None;
        if let (true, Some(t)) = (blitzing, named) {
            if next_to(&t) && fm.player_state(&t).is_some_and(|s| s.base() == PS_STANDING) {
                extra.push(("bt", json!(self.indexes(std::slice::from_ref(&t)))));
                block = Some(t);
            }
        }
        let (mut give, mut foul, mut throw): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
        let mut gaze: Vec<String> = Vec::new();
        if ap.player_action == Some(PlayerAction::GazeMove) {
            gaze = crate::decision_record::adjacent_blockable(game, id, at);
            extra.push(("gt", json!(self.indexes(&gaze))));
        }
        // a thrower / kicker next to a team-mate it can pick up, a punter holding the ball
        let (mut mates, mut punt): (Vec<String>, Vec<FieldCoordinate>) = (Vec::new(), Vec::new());
        let kicking = ap.player_action == Some(PlayerAction::KickTeamMateMove);
        if kicking || ap.player_action == Some(PlayerAction::ThrowTeamMateMove) {
            mates = crate::decision_record::throwable_mates(game, id, kicking);
            extra.push(("mt", json!(self.indexes(&mates))));
        }
        if ap.player_action == Some(PlayerAction::PuntMove) && carrier {
            punt = crate::decision_record::punt_squares(at);
            extra.push(("pt", crate::decision_record::squares_json(&punt)));
        }
        match ap.player_action {
            Some(PlayerAction::HandOverMove) | Some(PlayerAction::HandOver) if carrier => {
                give = legal_handoff_receivers(game, id, side).into_iter().filter(next_to).collect();
                extra.push(("ht", json!(self.indexes(&give))));
            }
            Some(PlayerAction::FoulMove) | Some(PlayerAction::Foul) if !ap.has_fouled => {
                foul = legal_foul_targets(game, id, side).into_iter().filter(next_to).collect();
                extra.push(("ft", json!(self.indexes(&foul))));
            }
            Some(PlayerAction::PassMove) | Some(PlayerAction::Pass) if carrier && !ap.has_passed => {
                throw = legal_pass_receivers(game, id, side);
                let squares: Vec<Value> = throw.iter().filter_map(|t| fm.player_coordinate(t)).map(|c| json!([c.x, c.y])).collect();
                extra.push(("pt", Value::Array(squares)));
            }
            _ => {}
        }
        let acts = block.is_some() || !give.is_empty() || !foul.is_empty() || !throw.is_empty() || !gaze.is_empty() || !mates.is_empty() || !punt.is_empty();
        let now = (id.to_string(), at, ap.current_move);
        if self.stuck.0.as_ref() == Some(&now) {
            self.stuck.1 += 1;
            if self.stuck.1 >= 2 {
                return Some(Action::EndPlayerAction); // the last answer changed nothing
            }
        } else {
            self.stuck = (Some(now), 0);
        }
        let player = game.player(id)?;
        let routes = crate::mde::find_routes(game, ap, player);
        let reach = crate::decision_record::reach_in_mode(game, crate::mde::reach_of(game, ap, player));
        if reach.is_empty() && !acts {
            return Some(Action::EndPlayerAction);
        }
        // FFB_MODEL_SMOKE (testing only): take a throw / kick / punt as soon as it is offered, so
        // that a few games with an untrained policy reach the engine paths behind them
        if std::env::var_os("FFB_MODEL_SMOKE").is_some() {
            if let Some(t) = mates.first().cloned() {
                return Some(if kicking { Action::KickTeamMate { player_id: t, coord: at } } else { Action::ThrowTeamMate { player_id: t, coord: at } });
            }
            if let Some(c) = punt.first().copied() {
                self.pending_punt = Some((id.to_string(), c));
                return Some(Action::Punt { coord: c });
            }
        }
        let fresh = ap.current_move == 0 && !ap.has_moved && !ap.has_blocked;
        extra.push(("no_end", json!(fresh && !acts)));
        let reply = self.decide(game, "move", home, reach_json(&reach), &extra, None)?;
        let kind = reply["type"].as_str()?;
        let target = || Self::player_at(game, &reply);
        match kind {
            "END_ACTION" => Some(Action::EndPlayerAction),
            "BLOCK_TARGET" => block.map(|t| Action::Block { defender_id: t }),
            "HANDOFF_TO" => target().filter(|t| give.contains(t)).map(|t| Action::HandOff { receiver_id: t }),
            "FOUL_TARGET" => target().filter(|t| foul.contains(t)).map(|t| Action::Foul { target_id: t }),
            "SPECIAL_TARGET" if !mates.is_empty() => target().filter(|t| mates.contains(t)).map(|t| {
                // picks the team-mate up; the square is asked for next (ThrowTeamMateTarget)
                if kicking { Action::KickTeamMate { player_id: t, coord: at } } else { Action::ThrowTeamMate { player_id: t, coord: at } }
            }),
            "SPECIAL_TARGET" => target().filter(|t| gaze.contains(t)).map(|t| Action::HypnoticGaze { target_id: t }),
            "PASS_TO" if !punt.is_empty() => {
                // the punt: the engine asks for the square once the action has changed (PuntTarget)
                let c = FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32);
                if !punt.contains(&c) {
                    return None;
                }
                self.pending_punt = Some((id.to_string(), c));
                Some(Action::Punt { coord: c })
            }
            "PASS_TO" => Some(pass_in_range(game, at, FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32))),
            "MOVE_TO" | "MOVE_SHORT" => {
                let to = FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32);
                let route = if kind == "MOVE_SHORT" { routes.shortest(to) } else { routes.safest(to) };
                Some(match route.and_then(|r| routes.path(to, r.steps)) {
                    Some(path) => Action::Move { path },
                    None => Action::EndPlayerAction,
                })
            }
            _ => None,
        }
    }

    /// A move decision of the earlier agent: squares and "end the action" only.
    fn plain_move(&mut self, gs: &GameState, id: &str, at: FieldCoordinate) -> Option<Action> {
        let game = &gs.game;
        let ap = &game.acting_player;
        let now = (id.to_string(), at, ap.current_move);
        if self.stuck.0.as_ref() == Some(&now) {
            self.stuck.1 += 1;
            if self.stuck.1 >= 2 {
                return Some(Action::EndPlayerAction); // the last answer changed nothing
            }
        } else {
            self.stuck = (Some(now), 0);
        }
        let player = game.player(id)?;
        // the same search as the training labels: it offers the squares and supplies the route
        let routes = crate::mde::find_routes(game, ap, player);
        let reach = crate::mde::reach_of(game, ap, player);
        if reach.is_empty() {
            return Some(Action::EndPlayerAction);
        }
        let home = game.team_home.has_player(id);
        let fresh = ap.current_move == 0 && !ap.has_moved && !ap.has_blocked;
        let reply = self.decide(game, "move", home, reach_json(&reach), &[("no_end", json!(fresh))], None)?;
        let kind = reply["type"].as_str()?;
        match kind {
            "END_ACTION" => Some(Action::EndPlayerAction),
            "MOVE_TO" | "MOVE_SHORT" => {
                let target = FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32);
                let route = if kind == "MOVE_SHORT" { routes.shortest(target) } else { routes.safest(target) };
                Some(match route.and_then(|r| routes.path(target, r.steps)) {
                    Some(path) => Action::Move { path },
                    None => Action::EndPlayerAction,
                })
            }
            _ => None,
        }
    }

    fn setup(&mut self, gs: &GameState, team_id: &str) -> Option<Action> {
        let game = &gs.game;
        let home = game.team_home.id == team_id;
        match self.setup {
            Setup::Scripted => return None,
            Setup::Confirmed => {
                // asked again after confirming: the formation was not accepted
                self.setup = Setup::Scripted;
                self.note("setup: formation not accepted, scripted setup takes over".into());
                return None;
            }
            Setup::Idle => {
                let kind = if game.setup_offense { "offense" } else { "defense" };
                let record = crate::setup_record::snapshot(game, "arena", 0, 0, kind, home);
                let pos = crate::replay_record::REPLAY_POS.load(std::sync::atomic::Ordering::Relaxed);
                let reply = self.ask(&json!({"t": "setup", "record": record, "side": if home { "home" } else { "away" },
                    "pos": pos, "kind": kind}));
                let Some(places) = reply.as_ref().and_then(|r| r["place"].as_array()) else {
                    self.setup = Setup::Scripted;
                    return None;
                };
                self.queue = places
                    .iter()
                    .filter_map(|p| {
                        let x = p[1].as_i64()? as i32;
                        // the engine takes home-frame squares for both teams
                        Some((p[0].as_str()?.to_string(), FieldCoordinate::new(if home { x } else { 25 - x }, p[2].as_i64()? as i32)))
                    })
                    .collect();
                if field_must_set_up(game, home, &mut self.queue) {
                    self.note("setup: the formation left a Team Captain in reserve, swapped in".into());
                }
                self.setup = Setup::Placing;
            }
            Setup::Placing => {}
        }
        Some(match self.queue.pop_front() {
            Some((player_id, coord)) => Action::PlacePlayer { player_id, coord },
            None => {
                self.setup = Setup::Confirmed;
                Action::ConfirmSetup
            }
        })
    }

    /// One of a list (kind `pick`, `decision_record::pick_mode` and the select dialogs): the
    /// option chosen and, where the server gives them, the probabilities of all options.
    #[allow(clippy::too_many_arguments)]
    fn pick(&mut self, game: &Game, home: bool, what: &str, subject: Option<&str>, players: &[String], names: &[String], take: usize) -> Option<(usize, Vec<f64>)> {
        self.sync_roster(game);
        let indexes = self.indexes(players);
        let n = if players.is_empty() { names.len() } else { players.len() };
        if n == 0 || indexes.len() != players.len() {
            return None;
        }
        let x = json!({
            "what": what,
            "player": subject.and_then(|p| self.index(p)),
            "players": if players.is_empty() { Value::Null } else { json!(indexes) },
            "names": if names.is_empty() { Value::Null } else { json!(names) },
            "take": take,
        });
        let Some(r) = self.decide(game, "pick", home, json!(n), &[("x", x)], None) else {
            // FFB_MODEL_SMOKE (testing only): the first option, for a server that does not know the kind
            return std::env::var_os("FFB_MODEL_SMOKE").map(|_| (0, Vec::new()));
        };
        let i = r["i"].as_u64()? as usize;
        let probs: Vec<f64> = r["probs"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        (i < n).then_some((i, probs))
    }

    /// The kick-off events that let a coach move players (the records of
    /// `decisions::kickoff_placement`): one answer per prompt until the event is over.
    fn kickoff_event(&mut self, gs: &GameState, team_id: &str, mode: &str) -> Option<Action> {
        use crate::decision_record::{free_neighbours, kickoff_movers, placement_squares, sure_squares_json};
        let game = &gs.game;
        let home = game.team_home.id == team_id;
        // the engine takes the square in the coach's own view (`UtilServerSetup::setup_player`)
        let coach = |c: FieldCoordinate| if home { c } else { c.transform() };
        let square = |r: &Value| Some(FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32));
        match mode {
            // which player steps (or no more), then its square
            "QuickSnap" => {
                let movers = kickoff_movers(game, home);
                if movers.is_empty() {
                    return Some(Action::EndTurn);
                }
                self.sync_roster(game);
                let legal: Vec<Value> = self.indexes(&movers).into_iter().map(|k| json!([k, ["MOVE"]])).collect();
                let r = self.decide(game, "turn", home, Value::Array(legal), &[("qs", json!(true))], None)?;
                if r["type"].as_str()? == "END_TURN" {
                    return Some(Action::EndTurn);
                }
                let id = Self::player_at(game, &r).filter(|p| movers.contains(p))?;
                let i = self.index(&id)?;
                let squares = free_neighbours(game, game.field_model.player_coordinate(&id)?);
                if squares.is_empty() {
                    return Some(Action::EndTurn);
                }
                let r = self.decide(game, "move", home, sure_squares_json(&squares), &[("qs", json!(true)), ("no_end", json!(true))], Some((i, "Move")))?;
                let c = square(&r).filter(|c| squares.contains(c))?;
                Some(Action::PlacePlayer { player_id: id, coord: coach(c) })
            }
            // the player moved under the ball, or none
            "HighKick" => {
                if std::mem::take(&mut self.kick_asked) {
                    return Some(Action::EndTurn);
                }
                let movers = kickoff_movers(game, home);
                let ball = game.field_model.ball_coordinate.filter(|c| on_pitch(*c) && game.field_model.player_at(*c).is_none());
                let (false, Some(ball)) = (movers.is_empty(), ball) else { return Some(Action::EndTurn) };
                self.sync_roster(game);
                let x = json!({"mode": "highKick", "player": Value::Null, "none": true});
                let r = self.decide(game, "choose_player", home, json!(self.indexes(&movers)), &[("x", x)], None)?;
                if r["type"].as_str()? != "SPECIAL_TARGET" {
                    return Some(Action::EndTurn);
                }
                let id = Self::player_at(game, &r).filter(|p| movers.contains(p))?;
                self.kick_asked = true;
                Some(Action::PlacePlayer { player_id: id, coord: coach(ball) })
            }
            // the players taken off are set up again, by index; a player the policy gives no
            // square for goes back where it stood (it must be on the pitch for the kick-off to go on)
            "SolidDefence" => {
                let fm = &game.field_model;
                let off: Vec<(String, FieldCoordinate)> = self.pending_solid.iter().filter(|(p, _)| !fm.player_coordinate(p).is_some_and(on_pitch)).cloned().collect();
                let Some((id, was)) = off.first().cloned() else {
                    self.pending_solid.clear();
                    return Some(Action::EndTurn);
                };
                let squares = placement_squares(game, home, off.len());
                let Some(fallback) = squares.iter().copied().find(|c| *c == was).or(squares.first().copied()) else { return Some(Action::EndTurn) };
                self.sync_roster(game);
                let asked = self.index(&id).and_then(|i| self.decide(game, "move", home, sure_squares_json(&squares), &[("sd", json!(true)), ("no_end", json!(true))], Some((i, "Move"))));
                let c = asked.as_ref().and_then(square).filter(|c| squares.contains(c)).unwrap_or(fallback);
                Some(Action::PlacePlayer { player_id: id, coord: coach(c) })
            }
            _ => None,
        }
    }

    /// Swarming: the reserves that may come on, by index -- a square for each, or not this one.
    fn swarming(&mut self, gs: &GameState, team_id: &str, amount: i32) -> Option<Action> {
        use crate::decision_record::{placement_squares, sure_squares_json, swarm_reserves};
        let game = &gs.game;
        let home = game.team_home.id == team_id;
        let fm = &game.field_model;
        let team = if home { &game.team_home } else { &game.team_away };
        // the eleven on the pitch were deactivated: the active ones are the swarmers placed so far
        let placed = team.players.iter().filter(|p| fm.player_coordinate(&p.id).is_some_and(on_pitch) && fm.player_state(&p.id).is_some_and(|s| s.is_active())).count() as i32;
        if placed < amount {
            self.sync_roster(game);
            let cands: Vec<String> = swarm_reserves(game, home).into_iter().filter(|p| !self.swarm_skipped.contains(p)).collect();
            for id in cands {
                let Some(i) = self.index(&id) else { continue };
                let squares = placement_squares(game, home, usize::MAX);
                if squares.is_empty() {
                    break;
                }
                let r = self.decide(game, "move", home, sure_squares_json(&squares), &[("sw", json!(true))], Some((i, "Move")))?;
                let mut c = match r["type"].as_str()? {
                    "MOVE_TO" | "MOVE_SHORT" => Some(FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32)).filter(|c| squares.contains(c)),
                    _ => None,
                };
                // FFB_MODEL_SMOKE (testing only): every reserve comes on, wherever the policy said or not
                if c.is_none() && std::env::var_os("FFB_MODEL_SMOKE").is_some() {
                    c = squares.get(squares.len() / 2).copied();
                }
                match c {
                    Some(c) => return Some(Action::PlacePlayer { player_id: id, coord: if home { c } else { c.transform() } }),
                    None => self.swarm_skipped.push(id),
                }
            }
        }
        self.swarm_skipped.clear();
        Some(Action::ConfirmSetup)
    }

    fn answer(&mut self, gs: &GameState) -> Option<Action> {
        let game = &gs.game;
        let prompt = gs.current_prompt()?.clone();
        if !matches!(prompt, AgentPrompt::TeamSetup { .. }) {
            self.setup = Setup::Idle;
        }
        match &prompt {
            AgentPrompt::TeamSetup { team_id, .. } => self.setup(gs, team_id),
            // a declaration parked as the Java client's (the server's `gui_declaration`): the
            // declared player goes on with its move, as after the folded declaration
            AgentPrompt::ActivatePlayer { .. } if parked_declaration(game).is_some() =>
                self.moving(gs, &parked_declaration(game)?),
            AgentPrompt::ActivatePlayer { eligible_players } => self.activate(gs, eligible_players),
            AgentPrompt::BlitzTarget { attacker_id, eligible_players, gain_skill } => {
                if gain_skill.is_some() {
                    return None;
                }
                // the engine lists only the opponents already adjacent; any opponent the blitzer
                // can get next to may be named
                let mut candidates = if self.joint { Self::blitz_candidates(game, attacker_id, eligible_players) } else { eligible_players.clone() };
                if candidates.is_empty() && !self.joint {
                    return None;
                }
                if candidates.is_empty() {
                    // nobody within reach after all: name the nearest standing opponent, so the
                    // activation goes on as a move (declining would end the whole turn)
                    let fm = &game.field_model;
                    let at = fm.player_coordinate(attacker_id)?;
                    let foes = if game.team_home.has_player(attacker_id) { &game.team_away } else { &game.team_home };
                    let nearest = foes
                        .players
                        .iter()
                        .filter(|o| fm.player_state(&o.id).is_some_and(|s| s.base() == PS_STANDING))
                        .filter_map(|o| fm.player_coordinate(&o.id).filter(|c| on_pitch(*c)).map(|c| ((c.x - at.x).abs().max((c.y - at.y).abs()), o.id.clone())))
                        .min();
                    return nearest.map(|(_, id)| Action::SelectPlayer { player_id: id });
                }
                candidates.sort();
                let home = game.team_home.has_player(attacker_id);
                let i = self.index(attacker_id)?;
                let legal = json!(self.indexes(&candidates));
                let r = self.decide(game, "block_target", home, legal, &[], Some((i, "Blitz")))?;
                let t = Self::player_at(game, &r).filter(|t| candidates.contains(t))?;
                Some(Action::SelectPlayer { player_id: t })
            }
            AgentPrompt::Move { player_id, .. } => ffb_engine::agent::bb2020_gaze_second_pass(&gs.game)
                .or_else(|| self.moving(gs, player_id)),
            AgentPrompt::BlockChoice { attacker_id, defender_id, dice, own_choice, .. } => {
                let att_home = game.team_home.has_player(attacker_id);
                let home = if *own_choice { att_home } else { !att_home };
                self.sync_roster(game);
                let x = json!({"dice": dice, "own": own_choice, "defender": self.index(defender_id)});
                let r = self.decide(game, "block_die", home, json!(dice.len()), &[("x", x)], None)?;
                let face = match r["type"].as_str()? {
                    "DIE_SKULL" => [1, 1],
                    "DIE_BOTH_DOWN" => [2, 2],
                    "DIE_PUSH" => [3, 4],
                    "DIE_STUMBLE" => [5, 5],
                    "DIE_POW" => [6, 6],
                    _ => return None,
                };
                let die_index = dice.iter().position(|d| face.contains(&d.abs()))?;
                Some(Action::BlockChoice { die_index, target_id: None })
            }
            AgentPrompt::Pushback { attacker_id, defender_id, squares } => {
                let open: Vec<FieldCoordinate> = squares.iter().copied().filter(|c| on_pitch(*c)).collect();
                // a Side Step just accepted: the pushed player's coach picks the square
                let stepping = self.side_step.take().is_some_and(|d| d == *defender_id);
                if open.len() < 2 || open.len() != squares.len() {
                    // one square, or off the pitch (the crowd): nothing to choose
                    return squares.first().map(|c| Action::PushTo { coord: *c });
                }
                let home = game.team_home.has_player(if stepping { defender_id } else { attacker_id });
                let legal = Value::Array(open.iter().map(|c| json!([c.x, c.y])).collect());
                let r = self.decide(game, "push", home, legal, &[], None)?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                open.contains(&c).then_some(Action::PushTo { coord: c })
            }
            AgentPrompt::FollowUp { attacker_id, .. } => {
                let home = game.team_home.has_player(attacker_id);
                let r = self.decide(game, "follow_up", home, Value::Null, &[], None)?;
                Some(Action::FollowUp { follow_up: r["type"].as_str()? == "FOLLOW" })
            }
            // The questions the server asks a coach (joint checkpoints only: the earlier ones were
            // not trained on them and leave them to the scripted agent).
            AgentPrompt::ReRollOffer { source, action, team_id, re_roll_skill, team_re_roll_option } if self.joint => {
                let home = game.team_home.id == *team_id;
                let team = *team_re_roll_option && format!("{source:?}").to_lowercase().contains("team");
                let alt = !team || re_roll_skill.is_some();
                let mut x = json!({"action": action, "min": 0, "fumble": false});
                let subject = game.acting_player.player_id.clone();
                // (a dialog that is no re-roll question -- the block dice with the defender's coach
                // choosing, a skill's own dialog -- is treated as no dialog: the question is rebuilt)
                let shown = game.dialog_parameter.as_ref().and_then(|p| p.to_json_value(game.rules).ok())
                    .and_then(|d| crate::decision_record::dialog_question(game, &d)).is_some_and(|q| q.0 == "reroll");
                let answer = if shown {
                    self.question(game, "reroll", home, &mut x, subject.as_deref(), &[("team", json!(team)), ("alt", json!(alt))])?
                } else {
                    // Most steps raise the offer as a prompt without Java's re-roll dialog (only
                    // util_server_re_roll's helper shows it), so until 2026-11-29 every such offer
                    // fell back to the scripted agent. The question as the training records state
                    // it is rebuilt from the report of the roll the engine has just written.
                    let name = ffb_engine::step::util_server_re_roll::java_re_rolled_action_name(game.rules, action).unwrap_or(action.as_str());
                    x = json!({"action": name, "min": 0, "fumble": false, "team": team, "alt": alt, "sources": []});
                    for r in game.report_list.get_reports().iter().rev().take(12) {
                        let Some(j) = r.to_json() else { continue };
                        if name == "Block" {
                            if let Some(d) = j.get("blockRoll").filter(|d| d.as_array().is_some_and(|a| !a.is_empty())) {
                                x["dice"] = d.clone();
                                x["own"] = json!(j["choosingTeamId"].as_str().map_or(true, |t| t == team_id.as_str()));
                                break;
                            }
                        } else if let Some(m) = j.get("minimumRoll").and_then(Value::as_i64) {
                            x["min"] = json!(m);
                            if let Some(f) = j.get("fumble").and_then(Value::as_bool) {
                                x["fumble"] = json!(f);
                            }
                            break;
                        }
                    }
                    self.sync_roster(game);
                    x["player"] = json!(subject.as_deref().and_then(|p| self.index(p)));
                    let reply = self.decide(game, "reroll", home, Value::Null, &[("x", x.clone())], None)?;
                    reply["type"].as_str()?.to_string()
                };
                // The block dice: the dialog is one question (the team's re-roll, another way, or
                // none) that the engine asks in two halves. The answer given here also settles
                // the skill half that may follow (`BlockSkillReRoll`).
                let block_alt = !self.legacy && team && re_roll_skill.is_none() && x["action"].as_str() == Some("Block") && x["alt"].as_bool() == Some(true);
                self.block_reroll = match (block_alt, subject) {
                    (true, Some(attacker)) => Some((attacker, answer == "YES_ALT")),
                    _ => None,
                };
                Some(match (answer.as_str(), re_roll_skill) {
                    ("YES_ALT", Some(skill_id)) => Action::UseSkillReRoll { skill_id: *skill_id },
                    ("YES_ALT", None) if block_alt => Action::UseReRoll { use_reroll: false }, // the other way: asked next
                    ("YES", _) | ("YES_ALT", None) => Action::UseReRoll { use_reroll: true },
                    _ => Action::UseReRoll { use_reroll: false },
                })
            }
            // the skill half of the block dice's re-roll (Brawler, Pro, a single-die or all-dice skill)
            AgentPrompt::BlockSkillReRoll { attacker_id, dice, brawler, pro, single_block_die, multi_block_dice, .. } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(attacker_id);
                let use_it = match self.block_reroll.take() {
                    Some((a, alt)) if a == *attacker_id => alt,
                    _ => {
                        let mut x = json!({"action": "Block", "min": 0, "fumble": false});
                        self.question(game, "reroll", home, &mut x, Some(attacker_id), &[("team", json!(false)), ("alt", json!(true))])? != "NO"
                    }
                };
                if !use_it {
                    return Some(Action::UseReRoll { use_reroll: false });
                }
                // the die re-rolled is the worst one showing (not a choice the records hold)
                let rank = |d: i32| match d.abs() {
                    1 => 0,
                    2 => 1,
                    3 | 4 => 2,
                    5 => 3,
                    _ => 4,
                };
                let worst = (0..dice.len()).min_by_key(|i| rank(dice[*i])).unwrap_or(0);
                Some(if *brawler && dice.iter().any(|d| d.abs() == 2) {
                    Action::UseBrawler { target_id: None }
                } else if *pro {
                    Action::UseProReRollForBlock { die_index: worst }
                } else if let Some(source) = single_block_die {
                    Action::UseSingleBlockDieReRoll { re_roll_source: source.clone(), die_index: worst }
                } else if *multi_block_dice {
                    Action::UseMultiBlockDiceReRoll { dice_indexes: (0..dice.len()).collect() }
                } else {
                    Action::UseReRoll { use_reroll: false }
                })
            }
            AgentPrompt::SkillUse { player_id, skill_name, .. } if self.joint => {
                // the skills whose use is one yes/no answer; the rest need a follow-up the scripted
                // agent knows how to give
                const ASKED: [&str; 17] = ["standfirm", "wrestle", "fend", "dodge", "juggernaut", "steadyfooting", "taunt", "bullseye", "grab", "divingtackle", "pro", "sidestep", "kick",
                    "pass", "swoop", "saboteur", "dumpoff"];
                let name: String = skill_name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
                if name == "hitandrun" {
                    // one decision, as in the training records: the square to step to, or none
                    let squares = crate::decision_record::hit_run_squares(game, player_id);
                    if squares.is_empty() {
                        return None;
                    }
                    let home = game.team_home.has_player(player_id);
                    let legal = Value::Array(squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                    let r = self.decide(game, "move", home, legal, &[("hr", json!(true))], None)?;
                    let skill_id = ffb_model::enums::SkillId::from_class_name(skill_name)?;
                    return match r["type"].as_str()? {
                        "MOVE_TO" | "MOVE_SHORT" => {
                            let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                            self.pending_hit = squares.contains(&c).then(|| (player_id.clone(), c));
                            self.pending_hit.is_some().then_some(Action::UseSkill { skill_id, use_skill: true })
                        }
                        "END_ACTION" => Some(Action::UseSkill { skill_id, use_skill: false }),
                        _ => None,
                    };
                }
                if name == "trickster" {
                    // one decision, as in the training records: the square to step to before the
                    // block ("tr"), or staying put; asked as a move of the player with the skill
                    let att_at = game.field_model.player_coordinate(game.acting_player.player_id.as_deref()?)?;
                    let squares = crate::decision_record::trickster_squares(game, att_at);
                    let skill_id = ffb_model::enums::SkillId::from_class_name(skill_name)?;
                    if squares.is_empty() {
                        return Some(Action::UseSkill { skill_id, use_skill: false });
                    }
                    let home = game.team_home.has_player(player_id);
                    let i = self.index(player_id)?;
                    let legal = Value::Array(squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                    let r = self.decide(game, "move", home, legal, &[("tr", json!(true))], Some((i, "Move")))?;
                    return match r["type"].as_str()? {
                        "MOVE_TO" | "MOVE_SHORT" => {
                            let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                            self.pending_hit = squares.contains(&c).then(|| (player_id.clone(), c));
                            self.pending_hit.is_some().then_some(Action::UseSkill { skill_id, use_skill: true })
                        }
                        "END_ACTION" => Some(Action::UseSkill { skill_id, use_skill: false }),
                        _ => None,
                    };
                }
                // (round-3 checkpoints: the skills that round's agent asked about; since then every
                // skill question goes to the policy, as the records hold them all)
                if self.legacy && !ASKED.contains(&name.as_str()) {
                    return None;
                }
                let skill_id = ffb_model::enums::SkillId::from_class_name(skill_name)?;
                let home = game.team_home.has_player(player_id);
                let mut x = json!({"skill": skill_name, "min": 0});
                let answer = self.question(game, "skill", home, &mut x, Some(player_id), &[])?;
                Some(Action::UseSkill { skill_id, use_skill: answer == "YES" })
            }
            AgentPrompt::UseApothecary { player_id, .. } if self.joint => {
                let home = game.team_home.has_player(player_id);
                let mut x = json!({"state": game.field_model.player_state(player_id).map_or(0, |s| s.0)});
                let answer = self.question(game, "apothecary", home, &mut x, Some(player_id), &[])?;
                Some(Action::UseApothecary { player_id: player_id.clone(), use_apothecary: answer == "YES", apothecary_type: None })
            }
            AgentPrompt::ArgueTheCall { team_id, player_ids } if self.joint => {
                let home = game.team_home.id == *team_id;
                let mut x = json!({});
                let answer = self.question(game, "argue", home, &mut x, None, &[])?;
                Some(Action::ArgueTheCall { player_ids: if answer == "YES" { player_ids.clone() } else { Vec::new() } })
            }
            AgentPrompt::ReceiveChoice { team_id } if self.joint => {
                let home = game.team_home.id == *team_id;
                let mut x = json!({});
                let answer = self.question(game, "receive", home, &mut x, None, &[])?;
                Some(Action::ReceiveChoice { receive: answer == "YES" })
            }
            AgentPrompt::KickBall if self.joint => {
                let home = game.home_playing;
                self.sync_roster(game);
                let r = self.decide(game, "kick", home, Value::Null, &[], None)?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                // the other half only. The engine takes the square in the kicking coach's own
                // view (`StepKickoff` mirrors an away kick, as Java does with the client's
                // coordinate), so an away kick is sent mirrored.
                (on_pitch(c) && (c.x >= 13) == home).then_some(Action::KickBall { coord: if home { c } else { c.transform() } })
            }
            // the square a picked-up team-mate is thrown or kicked at
            AgentPrompt::ThrowTeamMateTarget { thrower_id, thrown_player_id } if self.joint => {
                let home = game.team_home.has_player(thrower_id);
                let from = game.field_model.player_coordinate(thrower_id)?;
                let squares = crate::decision_record::throw_squares(game, from, true);
                if squares.is_empty() {
                    return Some(Action::Acknowledge); // nowhere to throw: put the team-mate down
                }
                self.sync_roster(game);
                let x = json!({"player": self.index(thrown_player_id)});
                let r = self.decide(game, "throw_target", home, crate::decision_record::squares_json(&squares), &[("x", x)], None)?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                if !squares.contains(&c) {
                    return None;
                }
                // the engine takes the square in the coach's own view (`StepInitThrowTeamMate`)
                let coord = if home { c } else { c.transform() };
                let player_id = thrown_player_id.clone();
                Some(if game.acting_player.player_action == Some(PlayerAction::KickTeamMate) {
                    Action::KickTeamMate { player_id, coord }
                } else {
                    Action::ThrowTeamMate { player_id, coord }
                })
            }
            // the engine waits for the throw of the bomb the policy declared: its square was chosen then
            AgentPrompt::BombRethrow { player_id } if self.pending_bomb.as_ref().is_some_and(|b| b.0 == *player_id) => {
                let (_, coord) = self.pending_bomb.take()?;
                (game.acting_player.player_action == Some(PlayerAction::ThrowBomb)).then_some(Action::Pass { coord })
            }
            AgentPrompt::MultiBlockTargets { player_id, eligible_players } if self.pending_multi.as_ref().is_some_and(|m| m.0 == *player_id) => {
                let (_, picked) = self.pending_multi.take()?;
                if picked.len() != 2 || !picked.iter().all(|t| eligible_players.contains(t)) {
                    return Some(Action::EndPlayerAction);
                }
                let target = |id: &String| {
                    ffb_model::model::block_target::BlockTarget::new(id.clone(), ffb_model::model::block_kind::BlockKind::BLOCK, game.field_model.player_state(id))
                };
                Some(Action::MultiBlock { targets: picked.iter().map(target).collect() })
            }
            AgentPrompt::PuntTarget { player_id, squares } if self.pending_punt.as_ref().is_some_and(|p| p.0 == *player_id) => {
                let (_, c) = self.pending_punt.take()?;
                // the engine takes the square in the coach's own view (`StepInitPunt`)
                squares.contains(&c).then_some(Action::Punt { coord: if game.team_home.has_player(player_id) { c } else { c.transform() } })
            }
            // the player the receiving coach gives the ball to after a touchback
            AgentPrompt::Touchback { eligible_players } if self.joint && eligible_players.len() > 1 => {
                let ids: Vec<String> = eligible_players.iter().map(|(id, _)| id.clone()).collect();
                let home = game.team_home.has_player(&ids[0]);
                self.sync_roster(game);
                let r = self.decide(game, "touchback", home, json!(self.indexes(&ids)), &[], None)?;
                let t = Self::player_at(game, &r).filter(|t| ids.contains(t))?;
                Some(Action::Touchback { player_id: t })
            }
            // a vampire that failed its Bloodlust roll: change the action to a move (to feed)?
            AgentPrompt::BloodlustAction { player_id } if self.joint => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"player": self.index(player_id)});
                let r = self.decide(game, "bloodlust", home, Value::Null, &[("x", x)], None)?;
                Some(Action::BloodlustAction { change: r["type"].as_str()? == "YES" })
            }
            // Hit and Run: step to one of the squares or stay -- asked as a move decision of the
            // player that has just blocked ("hr"), as the training records have it
            AgentPrompt::HitAndRun { player_id, squares } if self.joint => {
                if squares.is_empty() {
                    return None;
                }
                // the square was chosen with the skill question
                if let Some((p, c)) = self.pending_hit.take() {
                    if p == *player_id && squares.contains(&c) {
                        return Some(Action::HitAndRun { coord: Some(c) });
                    }
                }
                let home = game.team_home.has_player(player_id);
                let legal = Value::Array(squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                let r = self.decide(game, "move", home, legal, &[("hr", json!(true))], None)?;
                match r["type"].as_str()? {
                    // the step takes the square as it is on the pitch, for both coaches (`StepHitAndRun`)
                    "MOVE_TO" | "MOVE_SHORT" => {
                        let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                        squares.contains(&c).then_some(Action::HitAndRun { coord: Some(c) })
                    }
                    "END_ACTION" => Some(Action::EndTurn), // the step's "no": the turn goes on
                    _ => None,
                }
            }
            AgentPrompt::Interception { player_id, interception_skill: None, .. } if self.joint => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let r = self.decide(game, "intercept", home, Value::Null, &[("x", json!({"player": Value::Null}))], None)?;
                Some(Action::Intercept { attempt: r["type"].as_str()? == "YES" })
            }
            AgentPrompt::Bribes { team_id, inducement_type, player_ids, max_nr_of_bribes } if self.joint && !player_ids.is_empty() => {
                let home = game.team_home.id == *team_id;
                self.sync_roster(game);
                let x = json!({"player": self.index(&player_ids[0])});
                let r = self.decide(game, "bribe", home, Value::Null, &[("x", x)], None)?;
                let take = if r["type"].as_str()? == "YES" { (*max_nr_of_bribes).max(1) as usize } else { 0 };
                Some(Action::UseInducement { inducement_type: Some(inducement_type.clone()), card_id: None, player_ids: player_ids.iter().take(take).cloned().collect() })
            }
            AgentPrompt::KickSkill { player_id } if self.joint => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"skill": "Kick", "min": 0, "player": self.index(player_id)});
                let r = self.decide(game, "skill", home, Value::Null, &[("x", x)], None)?;
                Some(Action::UseSkill { skill_id: ffb_model::enums::SkillId::Kick, use_skill: r["type"].as_str()? == "YES" })
            }
            // the dice of a Multiple Block, one target at a time: the dice are in the dialog
            AgentPrompt::BlockRollsForTargets { team_id, attacker, targets } if self.joint => {
                use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
                let target = targets.iter().find(|(_, open)| *open).map(|(t, _)| t.clone())?;
                let rolls = match &game.dialog_parameter {
                    Some(DialogParameter::ReRollBlockForTargetsProperties(p)) => &p.block_rolls,
                    Some(DialogParameter::OpponentBlockSelectionProperties(p)) => &p.block_rolls,
                    _ => return None,
                };
                let dice: Vec<i32> = rolls.iter().find(|r| r.target_id.as_deref() == Some(target.as_str())).and_then(|r| r.block_roll.clone())?.into_iter().collect();
                if dice.is_empty() {
                    return None;
                }
                let home = game.team_home.id == *team_id;
                self.sync_roster(game);
                let x = json!({"dice": dice, "own": attacker, "defender": self.index(&target)});
                let r = self.decide(game, "block_die", home, json!(dice.len()), &[("x", x)], None)?;
                let face = match r["type"].as_str()? {
                    "DIE_SKULL" => [1, 1],
                    "DIE_BOTH_DOWN" => [2, 2],
                    "DIE_PUSH" => [3, 4],
                    "DIE_STUMBLE" => [5, 5],
                    "DIE_POW" => [6, 6],
                    _ => return None,
                };
                let die_index = dice.iter().position(|d| face.contains(&d.abs()))?;
                Some(Action::BlockChoice { die_index, target_id: Some(target) })
            }
            // the square of a Trickster step: chosen with the skill question
            AgentPrompt::TricksterMove { player_id, squares } if self.joint => {
                if let Some((p, c)) = self.pending_hit.take() {
                    if p == *player_id && squares.contains(&c) {
                        return Some(Action::TricksterMove { coord: c });
                    }
                }
                // asked without the skill question before it: the same decision ("tr"), a square
                // being due now
                let home = game.team_home.has_player(player_id);
                let i = self.index(player_id)?;
                let legal = Value::Array(squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                let r = self.decide(game, "move", home, legal, &[("tr", json!(true))], Some((i, "Move")))?;
                let c = match (r["x"].as_i64(), r["y"].as_i64()) {
                    (Some(x), Some(y)) => FieldCoordinate::new(x as i32, y as i32),
                    _ => *squares.first()?,
                };
                Some(Action::TricksterMove { coord: if squares.contains(&c) { c } else { *squares.first()? } })
            }
            // the quick pass of a player being blitzed (Dump-Off): to which team-mate
            AgentPrompt::DumpOffTarget { thrower_id } if self.joint => {
                let fm = &game.field_model;
                let squares: Vec<FieldCoordinate> = ffb_engine::legal_actions::dump_off_receivers(game, thrower_id).iter().filter_map(|p| fm.player_coordinate(p)).collect();
                if squares.is_empty() {
                    return None;
                }
                let home = game.team_home.has_player(thrower_id);
                let i = self.index(thrower_id)?;
                let r = self.decide(game, "throw_target", home, crate::decision_record::squares_json(&squares), &[("x", json!({"player": i}))], Some((i, "Pass")))?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                squares.contains(&c).then_some(Action::Pass { coord: c })
            }
            // use an inducement now? asked per type; the wizard stays with the scripted agent (its
            // spell and square are not in the training records)
            AgentPrompt::UseInducement { team_id, inducement_types, .. } if self.joint => {
                let home = game.team_home.id == *team_id;
                self.sync_roster(game);
                let wizard_off = self.wizard_off || self.legacy;
                for t in inducement_types.iter().filter(|t| matches!(t.as_str(), "throwARock" | "weatherMage") || (t.as_str() == "wizard" && !wizard_off)) {
                    let x = json!({"type": t, "player": Value::Null});
                    let r = self.decide(game, "use_inducement", home, Value::Null, &[("x", x)], None)?;
                    if r["type"].as_str()? == "YES" {
                        return Some(Action::UseInducement { inducement_type: Some(t.clone()), card_id: None, player_ids: vec![] });
                    }
                }
                Some(Action::Acknowledge)
            }
            // the wizard: which spell (kind `pick`), then the square it is aimed at
            AgentPrompt::WizardSpell { team_id, .. } if self.joint && !self.legacy => {
                use crate::decision_record::{spell_squares, squares_json, SPELLS};
                let home = game.team_home.id == *team_id;
                let names: Vec<String> = SPELLS.iter().map(|s| s.to_string()).collect();
                let cast = (|| {
                    let (i, _) = self.pick(game, home, "spell", None, &[], &names, 1)?;
                    let squares = spell_squares(game, home, SPELLS[i]);
                    if squares.is_empty() {
                        return None;
                    }
                    let x = json!({"spell": SPELLS[i], "player": Value::Null});
                    let r = self.decide(game, "throw_target", home, squares_json(&squares), &[("x", x)], None)?;
                    let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                    let spell = match SPELLS[i] {
                        "fireball" => ffb_engine::action::WizardSpellChoice::Fireball,
                        "lightning" => ffb_engine::action::WizardSpellChoice::Lightning,
                        _ => ffb_engine::action::WizardSpellChoice::Zap,
                    };
                    // the engine takes the square in the coach's own view (`StepWizard`)
                    squares.contains(&c).then_some(Action::WizardSpell { spell, coord: if home { c } else { c.transform() } })
                })();
                if cast.is_none() {
                    self.wizard_off = true; // cancelled (by the scripted agent): not chosen again
                }
                cast
            }
            // the weather the weather mage calls for
            AgentPrompt::SelectWeather { options } if self.joint && !self.legacy && !options.is_empty() => {
                // by the names of Java's constants, in their order: the dialog's keys
                let mut named: Vec<(String, ffb_model::enums::Weather)> =
                    options.iter().map(|w| (w.name().to_uppercase().replace(" WEATHER", "").replace(' ', "_"), *w)).collect();
                named.sort_by(|a, b| a.0.cmp(&b.0));
                let names: Vec<String> = named.iter().map(|n| n.0.clone()).collect();
                let (i, _) = self.pick(game, game.home_playing, "weather", None, &[], &names, 1)?;
                Some(Action::SelectWeather { weather: named[i].1 })
            }
            // the skill a prayer (Intensive Training) or a star player gives
            AgentPrompt::SelectSkill { player_id, skill_ids, .. } if self.joint && !self.legacy => {
                use ffb_model::factory::skill_factory::SkillFactory;
                let all: Vec<ffb_model::enums::SkillId> = SkillFactory::new().get_skills().collect();
                let ids: Vec<ffb_model::enums::SkillId> = skill_ids.iter().filter_map(|id| all.iter().copied().find(|s| *s as u16 == *id)).collect();
                let names: Vec<String> = ids.iter().map(|s| SkillFactory::name_in(game.rules, *s).map_or_else(|| format!("{s:?}"), str::to_string)).collect();
                let home = game.team_home.has_player(player_id);
                let (i, _) = self.pick(game, home, "skill", Some(player_id), &[], &names, 1)?;
                Some(Action::SelectSkill { skill_id: ids[i] })
            }
            // the position of a player raised from the dead
            AgentPrompt::SelectPosition { team_id, available_positions } if self.joint && !self.legacy => {
                let home = game.team_home.id == *team_id;
                let roster = if home { game.team_home.roster.as_ref() } else { game.team_away.roster.as_ref() };
                let names: Vec<String> = available_positions.iter().map(|id| roster.and_then(|r| r.position(id)).map_or(id.clone(), |p| p.name.clone())).collect();
                let (i, _) = self.pick(game, home, "position", None, &[], &names, 1)?;
                Some(Action::PositionSelection { team_id: team_id.clone(), positions: vec![available_positions[i].clone()] })
            }
            // Getting Even: the keyword of the attacker the injured player will hate
            AgentPrompt::SelectKeyword { player_id, keywords } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(player_id);
                let (i, _) = self.pick(game, home, "keyword", Some(player_id), &[], keywords, 1)?;
                Some(Action::KeywordSelection { player_id: player_id.clone(), keywords: vec![keywords[i].clone()] })
            }
            AgentPrompt::KickoffEventPlacement { team_id, mode } if self.joint && !self.legacy => self.kickoff_event(gs, team_id, mode),
            AgentPrompt::SwarmingPlacement { team_id, amount } if self.joint && !self.legacy => self.swarming(gs, team_id, *amount),
            // (the engine's name for it) declare a Diving Catch with one of these players?
            AgentPrompt::SwarmingPlayers { team_id, eligible_players } if self.joint && !self.legacy && game.rules == ffb_model::enums::Rules::Bb2025 => {
                let home = game.team_home.id == *team_id;
                self.sync_roster(game);
                for p in eligible_players {
                    let x = json!({"skill": "Diving Catch", "min": 0, "player": self.index(p)});
                    let r = self.decide(game, "skill", home, Value::Null, &[("x", x)], None)?;
                    if r["type"].as_str()? == "YES" {
                        return Some(Action::SelectPlayer { player_id: p.clone() });
                    }
                }
                Some(Action::SelectPlayer { player_id: String::new() })
            }
            // Trickster put the player on the ball: pick it up, or let it bounce
            AgentPrompt::PickUpChoice { player_id } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"skill": "Pick Up", "min": 0, "player": self.index(player_id)});
                let r = self.decide(game, "skill", home, Value::Null, &[("x", x)], None)?;
                Some(Action::PickUpChoice { pick_up: r["type"].as_str()? == "YES" })
            }
            AgentPrompt::PuntToCrowd { player_id } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"skill": "Punt to Crowd", "min": 0, "player": self.index(player_id)});
                let r = self.decide(game, "skill", home, Value::Null, &[("x", x)], None)?;
                Some(Action::PuntToCrowd { punt_to_crowd: r["type"].as_str()? == "YES" })
            }
            // the casualties of a Multiple Block: the apothecary question, one player at a time
            AgentPrompt::UseApothecaries { team_id, player_ids } if self.joint && !self.legacy => {
                let home = game.team_home.id == *team_id;
                for p in player_ids {
                    let mut x = json!({"state": game.field_model.player_state(p).map_or(0, |s| s.0)});
                    if self.question(game, "apothecary", home, &mut x, Some(p), &[])? == "YES" {
                        return Some(Action::UseApothecary { player_id: p.clone(), use_apothecary: true, apothecary_type: None });
                    }
                }
                Some(Action::Acknowledge)
            }
            // a caught bomb must be thrown on: where
            AgentPrompt::BombRethrow { player_id } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(player_id);
                let i = self.index(player_id)?;
                let squares = crate::decision_record::throw_squares(game, game.field_model.player_coordinate(player_id)?, false);
                let r = self.decide(game, "throw_target", home, crate::decision_record::squares_json(&squares), &[], Some((i, "ThrowBomb")))?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                squares.contains(&c).then_some(Action::Pass { coord: c })
            }
            // an interception with a skill on offer (Yoink!): the same question; a yes uses the skill
            AgentPrompt::Interception { player_id, interception_skill: Some(skill_id), candidates, .. } if self.joint && !self.legacy => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let r = self.decide(game, "intercept", home, Value::Null, &[("x", json!({"player": Value::Null}))], None)?;
                if r["type"].as_str()? != "YES" {
                    return Some(Action::Intercept { attempt: false });
                }
                let holder = candidates.iter().find(|pid| game.player(pid).is_some_and(|p| p.has_skill(*skill_id) && !p.used_skills.contains(skill_id)));
                Some(match holder {
                    Some(pid) => Action::InterceptWithSkill { player_id: pid.clone(), skill_id: *skill_id },
                    None => Action::Intercept { attempt: true },
                })
            }
            // Safe Pair of Hands: the free square next to the player the ball is put on
            AgentPrompt::PlaceBallSquare { player_id, squares } if self.joint && !self.legacy && !squares.is_empty() => {
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"player": self.index(player_id), "place": true});
                let r = self.decide(game, "throw_target", home, crate::decision_record::squares_json(squares), &[("x", x)], None)?;
                let c = FieldCoordinate::new(r["x"].as_i64()? as i32, r["y"].as_i64()? as i32);
                squares.contains(&c).then_some(Action::PlaceBallSquare { coord: c })
            }
            // the player's own "end the action" asked back (a blitz without its block): it stands
            AgentPrompt::ConfirmEndAction { .. } => Some(Action::Acknowledge),
            // the notice that the extra move at a kick-off begins: the moves themselves are asked next
            AgentPrompt::KickoffReturn { .. } if self.joint && !self.legacy => Some(Action::Acknowledge),
            // one player to give the ball to: nothing to choose
            AgentPrompt::Touchback { eligible_players } if eligible_players.len() == 1 => Some(Action::Touchback { player_id: eligible_players[0].0.clone() }),
            // "pick a player" dialogs (`decision_record::choice_mode`): one player offered that may be
            // declined is a yes/no skill question; several are a choice among them
            AgentPrompt::PlayerChoice { eligible_players, reason, .. } if self.joint && !eligible_players.is_empty() => {
                use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
                if let Some(what) = crate::decision_record::pick_mode(reason).filter(|_| !self.legacy) {
                    // players that need not be on the pitch: the MVP nominations (as many as the
                    // dialog asks for, the likeliest first), the player a prayer falls on
                    let (team, max) = match &game.dialog_parameter {
                        Some(DialogParameter::PlayerChoice(p)) => (p.team_id.clone(), p.max_selects.max(1) as usize),
                        _ => (None, 1),
                    };
                    let home = team.map_or_else(|| game.team_home.has_player(&eligible_players[0]), |t| t == game.team_home.id);
                    let n = eligible_players.len();
                    let (i, probs) = self.pick(game, home, what, None, eligible_players, &[], max)?;
                    if what != "mvp" {
                        return Some(Action::PlayerChoice { player_id: Some(eligible_players[i].clone()), player_ids: eligible_players.clone(), mode: reason.clone() });
                    }
                    let mut order: Vec<usize> = (0..n).filter(|k| *k != i).collect();
                    if probs.len() == n {
                        order.sort_by(|a, b| probs[*b].partial_cmp(&probs[*a]).unwrap_or(std::cmp::Ordering::Equal));
                    }
                    order.insert(0, i);
                    let chosen: Vec<String> = order.into_iter().take(max.min(n)).map(|k| eligible_players[k].clone()).collect();
                    return Some(Action::PlayerChoice { player_id: chosen.first().cloned(), player_ids: chosen, mode: reason.clone() });
                }
                let (mode, skill, by_default) = crate::decision_record::choice_mode(reason).filter(|m| !self.legacy || !matches!(m.0, "solidDefence" | "divingCatch"))?;
                let declinable = match &game.dialog_parameter {
                    Some(DialogParameter::PlayerChoice(p)) => p.min_selects == 0,
                    _ => by_default,
                };
                let fm = &game.field_model;
                let mut cands: Vec<String> = eligible_players.iter().filter(|p| fm.player_coordinate(p).is_some_and(on_pitch)).cloned().collect();
                cands.sort_by_key(|p| self.index(p));
                if cands.len() != eligible_players.len() {
                    return None;
                }
                self.sync_roster(game);
                let acting = game.acting_player.player_id.clone();
                // who decides: the coach of the players offered, but a vampire's or a savage's own coach
                // who decides: the team the dialog names (as in the training records)
                let asked = match &game.dialog_parameter {
                    Some(DialogParameter::PlayerChoice(p)) => p.team_id.clone(),
                    Some(DialogParameter::PileDriver(p)) => p.team_id.clone(),
                    _ => None,
                };
                let home = match (asked, mode) {
                    (Some(t), _) => t == game.team_home.id,
                    (None, "feed" | "animalSavagery") => game.team_home.has_player(acting.as_deref()?),
                    (None, "pileDriver" | "armBar") => !game.team_home.has_player(&cands[0]),
                    (None, _) => game.team_home.has_player(&cands[0]),
                };
                let mut picked: Vec<String> = Vec::new();
                if matches!(mode, "charge" | "solidDefence") {
                    // the players of a kick-off Blitz (or those taken off at a Solid Defence), one
                    // pick at a time until "no more"
                    let max = match &game.dialog_parameter {
                        Some(DialogParameter::PlayerChoice(p)) => p.max_selects.max(1) as usize,
                        _ => 1,
                    };
                    let all = self.indexes(&cands);
                    let mut done: Vec<usize> = Vec::new();
                    // FFB_MODEL_SMOKE (testing only): take two players off at a Solid Defence
                    let forced = mode == "solidDefence" && std::env::var_os("FFB_MODEL_SMOKE").is_some();
                    if forced {
                        for t in cands.iter().take(max.min(2)) {
                            done.push(self.index(t)?);
                            picked.push(t.clone());
                        }
                    }
                    while done.len() < max && !forced {
                        let legal: Vec<usize> = all.iter().copied().filter(|i| !done.contains(i)).collect();
                        if legal.is_empty() {
                            break;
                        }
                        let x = json!({"mode": mode, "player": Value::Null, "none": true, "picked": done, "room": max - done.len()});
                        let r = self.decide(game, "choose_player", home, json!(legal), &[("x", x)], None)?;
                        if r["type"].as_str()? != "SPECIAL_TARGET" {
                            break;
                        }
                        let t = Self::player_at(game, &r).filter(|t| cands.contains(t) && !picked.contains(t))?;
                        done.push(self.index(&t)?);
                        picked.push(t);
                    }
                    if mode == "solidDefence" {
                        // set up again next, by index (`kickoff_event`)
                        let mut off: Vec<(String, FieldCoordinate)> = picked.iter().filter_map(|p| fm.player_coordinate(p).map(|c| (p.clone(), c))).collect();
                        off.sort_by_key(|(p, _)| self.index(p));
                        self.pending_solid = off;
                    }
                    return Some(match picked.first().cloned() {
                        Some(first) => Action::PlayerChoice { player_id: Some(first), player_ids: picked, mode: reason.clone() },
                        None => Action::SelectPlayer { player_id: String::new() },
                    });
                }
                match skill {
                    Some(name) if declinable && (cands.len() == 1 || mode == "pickMeUp") => {
                        for p in &cands {
                            let x = json!({"skill": name, "min": 0, "player": self.index(p)});
                            let r = self.decide(game, "skill", home, Value::Null, &[("x", x)], None)?;
                            if r["type"].as_str()? == "YES" {
                                picked.push(p.clone());
                            }
                        }
                    }
                    _ => {
                        let x = json!({"mode": mode, "player": acting.as_deref().and_then(|p| self.index(p)), "none": declinable});
                        let r = self.decide(game, "choose_player", home, json!(self.indexes(&cands)), &[("x", x)], None)?;
                        if r["type"].as_str()? == "SPECIAL_TARGET" {
                            picked.push(Self::player_at(game, &r).filter(|t| cands.contains(t))?);
                        } else if !declinable {
                            return None;
                        }
                    }
                }
                let Some(first) = picked.first().cloned() else {
                    return Some(Action::SelectPlayer { player_id: String::new() }); // declined
                };
                Some(match mode {
                    "feed" | "pileDriver" => Action::SelectPlayer { player_id: first },
                    "animalSavagery" => Action::PlayerChoice { player_id: Some(first), player_ids: eligible_players.clone(), mode: reason.clone() },
                    _ => Action::PlayerChoice { player_id: Some(first), player_ids: picked, mode: reason.clone() },
                })
            }
            // the apothecary has rolled: keep the injury or take the new result
            AgentPrompt::ApothecaryChoice { player_id, .. } if self.joint => {
                use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
                let Some(DialogParameter::ApothecaryChoice(p)) = &game.dialog_parameter else { return None };
                let (old, new) = (p.player_state_old?, p.player_state_new?);
                let name = |si: Option<ffb_model::enums::SeriousInjuryKind>| si.and_then(|k| serde_json::to_string(&k).ok()).map(|s| s.trim_matches('"').to_string());
                let (si_old, si_new) = (name(p.serious_injury_old), name(p.serious_injury_new));
                let home = game.team_home.has_player(player_id);
                self.sync_roster(game);
                let x = json!({"state": old.0, "new": new.0, "si": si_old, "si_new": si_new, "player": self.index(player_id)});
                let r = self.decide(game, "apo_choice", home, Value::Null, &[("x", x)], None)?;
                let (state, si) = if r["type"].as_str()? == "YES" { (new, si_new) } else { (old, si_old) };
                Some(Action::ApothecaryChoice { player_state: state.0 as u32, serious_injury: si, player_id: None })
            }
            // inducements before the game: one at a time until "done" (`decision_record::buy_options`)
            // With `hire` (FFB_MODEL_HIRE) every decision also offers the star players and
            // mercenaries the gold left pays for (`decision_record::hire_options`), as players.
            // (the engine asks without prayers where the game has none: the same decision)
            p @ (AgentPrompt::BuyPrayersAndInducements { .. } | AgentPrompt::BuyInducements { .. }) if self.joint => {
                use crate::decision_record::{buy_action, hire, hire_of_reply, hire_options, market, Hire};
                let no_prayers: Vec<(String, i32)> = Vec::new();
                let (team_id, available, prayers, budget, star_players, mercenaries) = match p {
                    AgentPrompt::BuyPrayersAndInducements { team_id, available, prayers, budget, star_players, mercenaries, .. } =>
                        (team_id, available, prayers, budget, star_players, mercenaries),
                    AgentPrompt::BuyInducements { team_id, available, budget, star_players, mercenaries, .. } =>
                        (team_id, available, &no_prayers, budget, star_players, mercenaries),
                    _ => return None,
                };
                let home = game.team_home.id == *team_id;
                let offered: Vec<&String> = available.iter().chain(prayers.iter()).map(|(id, _)| id).collect();
                let mut bought: std::collections::BTreeMap<String, i32> = Default::default();
                let mut hired: Vec<Hire> = Vec::new();
                let mut gold = (*budget - self.buy_spent[usize::from(!home)]).max(0);
                let start_gold = gold;
                self.sync_roster(game);
                // the team with the players hired so far (the engine adds them when the answer is sent)
                let mut work: Option<Game> = self.hire.then(|| game.clone());
                for _ in 0..40 {
                    let options: Vec<(String, i32)> = crate::decision_record::buy_options(game, home, &bought, gold).into_iter().filter(|(id, _)| offered.contains(&id)).collect();
                    let offers: Vec<Hire> = work.as_ref().map_or_else(Vec::new, |w| {
                        // (a star hired that did not join -- the other team fields it too -- is not offered twice)
                        hire_options(w, home, gold)
                            .into_iter()
                            .filter(|h| if h.star { star_players.iter() } else { mercenaries.iter() }.any(|(id, _)| *id == h.position_id) && !(h.star && hired.contains(h)))
                            .collect()
                    });
                    if options.is_empty() && offers.is_empty() {
                        break;
                    }
                    let prices: serde_json::Map<String, Value> = options.iter().map(|(id, c)| (id.clone(), json!(c))).collect();
                    let mut x = json!({"gold": gold, "bought": bought, "prices": prices, "ctx": crate::decision_record::buy_context(game, home)});
                    let legal = json!(options.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
                    let reply = match work.as_ref() {
                        // the record shape of the training data (`decisions.rs`, buy_done): the
                        // decision has its own roster line, the team and the candidates
                        Some(w) => {
                            let (line, ids, state, indexes) = market(w, home, &offers);
                            if ids != self.roster {
                                self.roster = ids;
                                let _ = self.send(&line);
                            }
                            let pos = crate::replay_record::REPLAY_POS.load(std::sync::atomic::Ordering::Relaxed);
                            let mut req = json!({"t": "d", "k": "buy", "home": home, "s": state, "legal": legal, "pos": pos});
                            if !offers.is_empty() {
                                x["hire_cost"] = json!(offers.iter().map(|h| h.cost).collect::<Vec<_>>());
                                req["hire"] = json!(indexes);
                            }
                            req["x"] = x;
                            self.ask(&req)
                        }
                        None => self.decide(game, "buy", home, legal, &[("x", x)], None),
                    };
                    let Some(r) = reply else {
                        if bought.is_empty() && hired.is_empty() {
                            self.roster.clear();
                            return None; // a checkpoint that was not trained to buy
                        }
                        break;
                    };
                    if let Some(h) = hire_of_reply(&offers, home, &r) {
                        gold -= h.cost;
                        if let Some(w) = work.as_mut() {
                            hire(w, home, h);
                        }
                        hired.push(h.clone());
                        continue;
                    }
                    let answer = r["type"].as_str()?.trim_start_matches("BUY_").to_lowercase().replace('_', "");
                    let Some((id, cost)) = options.iter().find(|(id, _)| id.to_lowercase() == answer) else { break };
                    *bought.entry(id.clone()).or_insert(0) += 1;
                    gold -= cost;
                }
                let mut entry = json!({"home": home, "budget": budget, "gold": start_gold, "left": gold, "bought": bought});
                if work.is_some() {
                    // the roster line of the game itself is sent again with the next decision
                    self.roster.clear();
                    entry["hired"] = json!(hired.iter().map(|h| json!({"position": h.position_id, "star": h.star, "cost": h.cost})).collect::<Vec<_>>());
                }
                self.buy_log.push(entry);
                Some(buy_action(game.rules, home, &bought, &hired))
            }
            AgentPrompt::CoinChoice { is_home } if self.joint => {
                self.sync_roster(game);
                let r = self.decide(game, "coin", *is_home, Value::Null, &[], None)?;
                Some(Action::CoinChoice { heads: r["type"].as_str()? == "YES" })
            }
            _ => None,
        }
    }

    /// One yes/no question to the policy. What it is about comes from the dialog the game shows
    /// (the same fields as the training records, `decision_record::dialog_question`) when there
    /// is one of that kind, else from `x` as the prompt describes it; `fixed` fills what is missing.
    /// Returns the answer: "YES", "NO" or "YES_ALT".
    fn question(&mut self, game: &Game, kind: &str, home: bool, x: &mut Value, subject: Option<&str>, fixed: &[(&str, Value)]) -> Option<String> {
        self.sync_roster(game);
        let shown = game.dialog_parameter.as_ref().and_then(|p| p.to_json_value(game.rules).ok());
        match shown.as_ref().and_then(|d| crate::decision_record::dialog_question(game, d)) {
            // (round-3 checkpoints: no re-roll question where the defender's coach picks the die)
            Some((k, _, from_dialog, _)) if k == kind && self.legacy && from_dialog["own"].as_bool() == Some(false) => return None,
            Some((k, _, from_dialog, _)) if k == kind => *x = from_dialog,
            // a re-roll offer the data has no counterpart for (the defender's coach picks the
            // die, a single-die skill): left to the scripted agent
            _ if kind == "reroll" => return None,
            _ => {}
        }
        for (key, value) in fixed {
            if x.get(*key).is_none() {
                x[*key] = value.clone(); // the dialog's own word comes first
            }
        }
        x["player"] = json!(subject.and_then(|p| self.index(p)));
        let reply = self.decide(game, kind, home, Value::Null, &[("x", x.clone())], None)?;
        reply["type"].as_str().map(str::to_string)
    }

    /// True for the prompts the policy is meant to answer (the denominator of the fallback share).
    fn modelled(prompt: &AgentPrompt) -> bool {
        matches!(
            prompt,
            AgentPrompt::TeamSetup { .. }
                | AgentPrompt::ActivatePlayer { .. }
                | AgentPrompt::BlitzTarget { .. }
                | AgentPrompt::Move { .. }
                | AgentPrompt::BlockChoice { .. }
                | AgentPrompt::Pushback { .. }
                | AgentPrompt::FollowUp { .. }
                | AgentPrompt::ReRollOffer { .. }
                | AgentPrompt::UseApothecary { .. }
                | AgentPrompt::ArgueTheCall { .. }
                | AgentPrompt::ReceiveChoice { .. }
                | AgentPrompt::KickBall
                | AgentPrompt::ThrowTeamMateTarget { .. }
                | AgentPrompt::Touchback { .. }
                | AgentPrompt::CoinChoice { .. }
        )
    }
}

/// The formation policy (ml/setup_bc) knows nothing of the bb2025 Team Captain: it may leave a
/// `needsToBeSetUp` player in reserve with the field already full, a setup Java refuses ("Your
/// Team Captain is in reserves.", bb2025 SetupMechanic :73-75 / :116-118). The scripted setup that
/// takes over after a refusal places nobody on a full field and confirms again, for ever (cert34
/// BC s1320331: 190 refused `clientEndTurn`s, then the 1,200 s timeout). So before placing, each
/// such reserve the formation skips takes over the last placement of a player that need not be
/// set up -- same square, so the line, wide-zone and field counts stay what the policy chose.
/// Only on a full field: short of it the refusal hands over to the scripted setup, whose
/// must-field gate puts the captain in (`setup_heuristic::enumerate`). True if it swapped.
fn field_must_set_up(game: &Game, home: bool, queue: &mut VecDeque<(String, FieldCoordinate)>) -> bool {
    use ffb_model::model::property::named_properties::NamedProperties;
    let team = if home { &game.team_home } else { &game.team_away };
    let max = ffb_model::option::util_game_option::get_int_option(game, ffb_model::option::game_option_id::MAX_PLAYERS_ON_FIELD);
    let must = |id: &str| game.player(id).is_some_and(|p| p.has_skill_property(NamedProperties::NEEDS_TO_BE_SET_UP));
    let mut swapped = false;
    for p in &team.players {
        let in_reserve = game.field_model.player_state(&p.id).is_some_and(|s| s.base() == ffb_model::enums::PS_RESERVE);
        if !must(&p.id) || !in_reserve || queue.iter().any(|(id, _)| *id == p.id) || (queue.len() as i32) < max {
            continue;
        }
        if let Some(slot) = queue.iter_mut().rev().find(|(id, _)| !must(id)) {
            slot.0 = p.id.clone();
            swapped = true;
        }
    }
    swapped
}

impl Agent for ModelAgent {
    fn act(&mut self, gs: &GameState) -> Action {
        let modelled = gs.current_prompt().is_some_and(Self::modelled);
        let action = match self.answer(gs) {
            Some(a) => a,
            None => {
                if modelled {
                    self.fallbacks += 1;
                }
                let name = gs.current_prompt().map(|p| format!("{p:?}")).unwrap_or_else(|| "none".into());
                if std::env::var_os("FFB_DELEGATE_TRACE").is_some() {
                    let dialog = gs.game.dialog_parameter.as_ref().and_then(|p| p.to_json_value(gs.game.rules).ok()).map(|d| d.to_string());
                    eprintln!("DELEGATED mode={} {} | dialog {}", gs.game.turn_mode.name(), name.chars().take(260).collect::<String>(), dialog.unwrap_or_default().chars().take(260).collect::<String>());
                }
                let name: String = name.chars().take_while(|c| c.is_alphanumeric()).collect();
                *self.delegated.entry(name).or_insert(0) += 1;
                self.scripted.act(gs)
            }
        };
        // whoever answered: an accepted Side Step makes the push that follows the stepper's choice
        if let (Some(AgentPrompt::SkillUse { player_id, skill_name, .. }), Action::UseSkill { use_skill, .. }) = (gs.current_prompt(), &action) {
            if skill_name.to_lowercase().replace([' ', '_'], "") == "sidestep" {
                self.side_step = use_skill.then(|| player_id.clone());
            }
        }
        avoid_kickoff_blitz_dead_end(&gs.game, gs.current_prompt(), action)
    }
}

/// JD-012: an End Turn at the blitz-target window of a kickoff Blitz (Charge!) turn ends the game
/// in both engines. Java StepSelectBlitzTarget :206-211 clears the WHOLE step stack, which holds
/// the rest of the kickoff (Kickoff generator :50-56), and bb2025 StepEndFeeding :96-115 pushes no
/// end for a BLITZ turn mode, so no step is left. The Java client offers the button there
/// (TurnDiceStatusComponent :183-187, MoveLogicModule :207), so the policy may choose it; the
/// agent answers with the window's END_MOVE instead (the acting player selected,
/// SelectBlitzTargetLogicModule :118-120), which gives up the blitz and leaves the turn to go on.
pub fn avoid_kickoff_blitz_dead_end(game: &Game, prompt: Option<&AgentPrompt>, action: Action) -> Action {
    if let (Action::EndTurn, Some(AgentPrompt::BlitzTarget { attacker_id, .. })) = (&action, prompt) {
        if game.last_turn_mode == Some(ffb_model::enums::TurnMode::Blitz) {
            return Action::SelectPlayer { player_id: attacker_id.clone() };
        }
    }
    action
}

/// The player of a *_MOVE declaration parked in StepInitSelecting (Java bb2025
/// StepInitSelecting :479-486: no forceDispatch action, so the declaration waits for the next
/// command), when nothing has been done with it yet.
pub fn parked_declaration(game: &Game) -> Option<String> {
    let ap = &game.acting_player;
    let parked = matches!(ap.player_action, Some(PlayerAction::GazeMove | PlayerAction::HandOverMove
        | PlayerAction::FoulMove | PlayerAction::PassMove | PlayerAction::PuntMove
        | PlayerAction::ThrowTeamMateMove | PlayerAction::KickTeamMateMove | PlayerAction::SecureTheBall));
    (parked && !ap.has_moved && !ap.has_blocked && !ap.has_passed && !ap.has_fouled)
        .then(|| ap.player_id.clone()).flatten()
}

/// A pass the model aims beyond the Long Bomb: Java's StepInitPassing (mixed :225-253) matches
/// no branch and waits for the coach's next command, where the Rust step ends the turn at once
/// (the reference agents' contract, `step_init_passing.rs`). The BC agent does not throw there
/// (bc3 s1191810, s1192616, s1192667): it ends the player's action instead.
pub fn pass_in_range(game: &Game, from: FieldCoordinate, to: FieldCoordinate) -> Action {
    use ffb_mechanics::pass_mechanic::PassMechanic as _;
    let mechanic = ffb_mechanics::bb2025::pass_mechanic::PassMechanic::new();
    if game.acting_player.player_action == Some(PlayerAction::HailMaryPass)
        || mechanic.find_passing_distance(game, Some(from), Some(to), false).is_some() {
        Action::Pass { coord: to }
    } else {
        Action::EndPlayerAction
    }
}

impl Drop for ModelAgent {
    fn drop(&mut self) {
        let _ = self.send(&json!({"t": "quit"}));
        let _ = self.child.wait();
    }
}

/// Splits a command line on spaces, keeping "quoted parts" together.
fn split_command(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    for ch in s.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────── the arena

enum Player {
    Model(Box<ModelAgent>),
    Scripted(Box<HeuristicAgent>),
    Uniform(Box<UniformAgent>),
}

impl Player {
    fn act(&mut self, gs: &GameState) -> Action {
        match self {
            Player::Model(a) => a.act(gs),
            Player::Scripted(a) => a.act(gs),
            Player::Uniform(a) => a.act(gs),
        }
    }

    /// The same agent, as if freshly made with `seed`, for the next game.
    fn reset(&mut self, seed: u64, scale: f32) {
        match self {
            Player::Model(a) => a.reset(seed, scale),
            Player::Scripted(a) => **a = HeuristicAgent::new(seed, scale),
            Player::Uniform(a) => **a = UniformAgent::new(seed),
        }
    }
}

/// What one side did in a game: the raw counts behind the behaviour probes.
#[derive(Default)]
struct Probe {
    turns: u32,
    activations: u32,
    turnovers: u32,
    ended: u32,
    idle_ends: u32,
    pickup_chances: u32,
    pickups: u32,
    carrier_turns: u32,
    carrier_advance: i32,
    cage_turns: u32,
    cage: u32,
    blocks: u32,
    blocks_good: u32,
    blocks_bad: u32,
    kd_rolled: u32,
    kd_taken: u32,
    skull_avoidable: u32,
    skull_taken: u32,
    // the running turn
    start_loose: bool,
    start_carrier_x: Option<i32>,
    start_score: i32,
    chose_end: bool,
}

fn carrier(game: &Game, home: bool) -> Option<(String, FieldCoordinate)> {
    let fm = &game.field_model;
    let c = fm.ball_coordinate.filter(|c| on_pitch(*c))?;
    if fm.ball_moving {
        return None;
    }
    let id = fm.player_at(c)?;
    (game.team_home.has_player(id) == home).then(|| (id.clone(), c))
}

impl Probe {
    fn start_turn(&mut self, game: &Game, home: bool) {
        let fm = &game.field_model;
        self.turns += 1;
        self.chose_end = false;
        self.start_score = if home { game.game_result.home.score } else { game.game_result.away.score };
        // `ball_moving` is the engine's "nobody holds it": a ball lying on the pitch has it set
        self.start_loose = fm.ball_in_play && fm.ball_moving && fm.ball_coordinate.is_some_and(on_pitch);
        self.start_carrier_x = carrier(game, home).map(|(_, c)| c.x);
    }

    fn end_turn(&mut self, game: &Game, home: bool) {
        // a turn the side neither ended itself nor finished by scoring was ended for it: a turnover
        let score = if home { game.game_result.home.score } else { game.game_result.away.score };
        if !self.chose_end && score == self.start_score {
            self.turnovers += 1;
        }
        let now = carrier(game, home);
        if self.start_loose {
            self.pickup_chances += 1;
            if now.is_some() {
                self.pickups += 1;
            }
        }
        if let (Some(x0), Some((_, c))) = (self.start_carrier_x, now.as_ref()) {
            self.carrier_turns += 1;
            self.carrier_advance += if home { c.x - x0 } else { x0 - c.x };
        }
        if let Some((id, c)) = now {
            self.cage_turns += 1;
            for (p, p_home) in ordered(game) {
                if p_home != home || p.id == id {
                    continue;
                }
                let fm = &game.field_model;
                if matches!((fm.player_coordinate(&p.id), fm.player_state(&p.id)), (Some(pc), Some(s)) if adjacent(pc, c) && s.base() == PS_STANDING) {
                    self.cage += 1;
                }
            }
        }
    }

    fn json(&self) -> Value {
        let ratio = |a: u32, b: u32| if b == 0 { Value::Null } else { json!(f64::from(a) / f64::from(b)) };
        json!({
            "pickup_rate": ratio(self.pickups, self.pickup_chances),
            "carrier_advance": if self.carrier_turns == 0 { Value::Null } else { json!(f64::from(self.carrier_advance) / f64::from(self.carrier_turns)) },
            "blocks_good_share": ratio(self.blocks_good, self.blocks),
            "blocks_bad_share": ratio(self.blocks_bad, self.blocks),
            "die_knockdown_taken": ratio(self.kd_taken, self.kd_rolled),
            "die_self_harm": ratio(self.skull_taken, self.skull_avoidable),
            "activations_per_turn": ratio(self.activations, self.turns),
            "idle_end_share": ratio(self.idle_ends, self.ended),
            "turnover_share": ratio(self.turnovers, self.turns),
            "cage": ratio(self.cage, self.cage_turns),
            "turns": self.turns,
            "blocks": self.blocks,
        })
    }
}

fn idle_players(game: &Game, home: bool) -> usize {
    let fm = &game.field_model;
    ordered(game)
        .into_iter()
        .filter(|(p, p_home)| {
            *p_home == home
                && matches!((fm.player_coordinate(&p.id), fm.player_state(&p.id)), (Some(c), Some(s)) if on_pitch(c) && s.is_active() && s.base() == PS_STANDING)
        })
        .count()
}

fn flag(args: &[String], name: &str, default: &str) -> String {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| default.to_string())
}

pub fn arena() {
    let args: Vec<String> = std::env::args().collect();
    let (home_race, away_race) = (flag(&args, "--home", "human"), flag(&args, "--away", "orc"));
    let edition = flag(&args, "--edition", "bb2025");
    let seed: u64 = flag(&args, "--seed", "1").parse().unwrap_or(1);
    let names = [flag(&args, "--home-agent", "heuristic"), flag(&args, "--away-agent", "heuristic")];
    let model_cmd = flag(&args, "--model-cmd", "");
    // the scripted agent's sampling temperature: 0 = always its best-scored option, 0.01 = sharp
    // (the setting its own tuning used), 1.0 = loose
    let scale: f32 = flag(&args, "--heur-scale", "0.01").parse().unwrap_or(0.01);

    let make = |name: &str, seed: u64| -> Result<Player, String> {
        Ok(match name {
            "model" => Player::Model(Box::new(ModelAgent::new(&model_cmd, seed, scale)?)),
            "uniform" => Player::Uniform(Box::new(UniformAgent::new(seed))),
            "heuristic" => Player::Scripted(Box::new(HeuristicAgent::new(seed, scale))),
            other => return Err(format!("unknown agent {other:?} (model, heuristic, uniform)")),
        })
    };
    let mut players = match (make(&names[0], seed), make(&names[1], seed ^ 0xFFFF_FFFF)) {
        (Ok(h), Ok(a)) => [h, a],
        (Err(e), _) | (_, Err(e)) => {
            println!("ARENA {}", json!({"error": e}));
            return;
        }
    };

    // --games N [--first-game G] [--alternate]: N games in this one process, game g on seed + g,
    // one "ARENA" line each. The agents (and a model's server) are kept and reset between games;
    // with --alternate the two agents change sides every odd game.
    let games: u64 = flag(&args, "--games", "1").parse().unwrap_or(1);
    let first_game: u64 = flag(&args, "--first-game", "0").parse().unwrap_or(0);
    let alternate = args.iter().any(|a| a == "--alternate");
    let (base_seed, base_names) = (seed, names);
    // --replay-game <file>: the two teams and the game options of a replay at its first kick-off
    // (`ffb-replay behaviour`), instead of the teams of data/teams. The star players and
    // mercenaries the coaches hired come with the teams; their cost is taken off what a model
    // may spend at the buy prompt.
    let replay_game_file = flag(&args, "--replay-game", "");
    let replay_game: Option<Game> = if replay_game_file.is_empty() {
        None
    } else {
        let loaded = std::fs::read_to_string(&replay_game_file)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
            .and_then(|v| Game::from_java_json(&v));
        match loaded {
            Ok(g) => Some(g),
            Err(e) => {
                println!("ARENA {}", json!({"error": format!("--replay-game: {e}")}));
                return;
            }
        }
    };
    let hired_cost = |team: &ffb_model::model::team::Team| -> i32 {
        use ffb_model::enums::PlayerType;
        team.players
            .iter()
            .map(|p| match p.player_type {
                PlayerType::Star => p.position_cost,
                PlayerType::Mercenary => p.position_cost + 30_000,
                _ => 0,
            })
            .sum()
    };
    for game_nr in first_game..first_game + games {
    let flip = alternate && game_nr % 2 == 1;
    let seed = base_seed + game_nr;
    let names = if flip { [base_names[1].clone(), base_names[0].clone()] } else { base_names.clone() };
    if flip {
        players.swap(0, 1);                              // players[side]
    }
    for (s, p) in players.iter_mut().enumerate() {
        p.reset(if s == 0 { seed } else { seed ^ 0xFFFF_FFFF }, scale);
    }

    let mut engine = if let Some(g) = &replay_game {
        // the replay's own options; the setup limits and the inducement switch where it has none
        let mut owned: Vec<(String, String)> = g.options.to_json_value()["gameOptionArray"]
            .as_array()
            .map(|a| a.iter().filter_map(|o| Some((o["gameOptionId"].as_str()?.to_string(), o["gameOptionValue"].as_str()?.to_string()))).collect())
            .unwrap_or_default();
        for (k, v) in [(INDUCEMENTS, "true")].iter().chain(BASELINE_SETUP_OPTIONS.iter().take(3)) {
            if !owned.iter().any(|(id, _)| id == k) {
                owned.push((k.to_string(), v.to_string()));
            }
        }
        let options: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        // FFB_MODEL_HIRE: the model hires for itself, so the coaches' star players and mercenaries
        // leave the teams and nothing is taken off the gold
        let own_hires = std::env::var_os("FFB_MODEL_HIRE").is_some();
        let (mut team_home, mut team_away) = (g.team_home.clone(), g.team_away.clone());
        if own_hires {
            for team in [&mut team_home, &mut team_away] {
                team.players.retain(|p| !matches!(p.player_type, ffb_model::enums::PlayerType::Star | ffb_model::enums::PlayerType::Mercenary));
            }
        }
        let spent = if own_hires { [0, 0] } else { [hired_cost(&g.team_home), hired_cost(&g.team_away)] };
        for p in players.iter_mut() {
            if let Player::Model(m) = p {
                m.buy_spent = spent;
            }
        }
        GameState::new_full_pregame(team_home, team_away, g.rules, seed, &options)
    } else {
        let rules = edition_to_rules(&edition);
        let home = make_team(&home_race, "home", &edition);
        let away = make_team(&away_race, "away", &edition);
        let mut options: Vec<(&str, &str)> = vec![(INDUCEMENTS, "true")];
        options.extend_from_slice(BASELINE_SETUP_OPTIONS);
        GameState::new_full_pregame(home, away, rules, seed, &options)
    };
    let mut behaviour = crate::behaviour::Behaviour::default();
    behaviour.observe(&engine.game);

    // --replay-out <file>: also write the game as a replay for the Java client (replay_record.rs)
    let replay_out = flag(&args, "--replay-out", "");
    let mut recorder = (!replay_out.is_empty()).then(|| crate::replay_record::ReplayRecorder::new(&engine.game));

    let trace = std::env::var_os("FFB_ARENA_TRACE").is_some();
    let mut probes = [Probe::default(), Probe::default()];
    let mut turn: Option<(i32, bool, i32)> = None;
    let mut error: Option<String> = None;
    let (mut steps, mut same, mut last_prompt) = (0u64, 0u32, String::new());
    for _ in 0..200_000 {
        if engine.is_finished() || engine.current_prompt().is_none() {
            break;
        }
        let side = engine.active_side();
        let home_side = matches!(side, TeamSide::Home);
        let s = usize::from(!home_side);
        let regular = !engine.game.turn_mode_null && engine.game.turn_mode == TurnMode::Regular;
        if regular {
            let key = (engine.game.half, engine.game.home_playing, engine.game.turn_data().turn_nr);
            if turn != Some(key) {
                if let Some((_, was_home, _)) = turn {
                    probes[usize::from(!was_home)].end_turn(&engine.game, was_home);
                }
                turn = Some(key);
                probes[usize::from(!key.1)].start_turn(&engine.game, key.1);
            }
        }
        let prompt = engine.current_prompt().cloned();
        let text = format!("{prompt:?}");
        same = if text == last_prompt { same + 1 } else { 0 };
        last_prompt = text;
        if same > 400 {
            error = Some(format!("stalled on {}", last_prompt.chars().take(160).collect::<String>()));
            break;
        }
        let action = players[s].act(&engine);
        if trace {
            eprintln!("{steps} {} {} -> {}", names[s], last_prompt.chars().take(90).collect::<String>(), format!("{action:?}").chars().take(110).collect::<String>());
        }
        if regular && matches!(action, Action::EndTurn) {
            probes[s].chose_end = true;
        }
        match (&prompt, &action) {
            (Some(AgentPrompt::ActivatePlayer { .. }), Action::ActivatePlayer { .. }) => probes[s].activations += 1,
            (Some(AgentPrompt::ActivatePlayer { .. }), Action::EndTurn) if regular => {
                probes[s].ended += 1;
                if idle_players(&engine.game, home_side) > 0 {
                    probes[s].idle_ends += 1;
                }
            }
            (Some(AgentPrompt::BlockChoice { dice, own_choice, nr_of_dice, .. }), Action::BlockChoice { die_index, .. }) => {
                let p = &mut probes[s];
                p.blocks += 1;
                if *nr_of_dice >= 2 {
                    p.blocks_good += 1;
                }
                if *nr_of_dice < 0 {
                    p.blocks_bad += 1;
                }
                if *own_choice {
                    let chosen = dice.get(*die_index).map_or(0, |d| d.abs());
                    if dice.iter().any(|d| d.abs() == 6) {
                        p.kd_rolled += 1;
                        if chosen == 6 {
                            p.kd_taken += 1;
                        }
                    }
                    if dice.iter().any(|d| d.abs() == 1) && dice.iter().any(|d| d.abs() != 1) {
                        p.skull_avoidable += 1;
                        if chosen == 1 {
                            p.skull_taken += 1;
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(r) = &recorder {
            r.before(&mut engine);
        }
        let applied = engine.apply(side, action);
        if let Some(r) = &mut recorder {
            r.after(&mut engine);
        }
        if let Err(e) = applied {
            error = Some(format!("engine: {e}"));
            break;
        }
        behaviour.observe(&engine.game);
        steps += 1;
    }
    let mut replay = Value::Null;
    if let Some(r) = &recorder {
        replay = match r.write(&replay_out, [&home_race, &away_race], &edition) {
            Ok(()) => json!({"file": replay_out, "commands": r.len(), "skipped_syncs": r.skipped, "skip_reasons": r.errors}),
            Err(e) => json!({"error": e.to_string()}),
        };
    }
    if let Some((_, was_home, _)) = turn {
        probes[usize::from(!was_home)].end_turn(&engine.game, was_home);
    }
    let finished = engine.is_finished() && error.is_none();
    let side = |i: usize, score: i32| {
        let mut v = json!({"agent": names[i], "score": score, "probes": probes[i].json()});
        if let Player::Model(m) = &players[i] {
            v["probes"]["fallback_share"] = if m.asked + m.fallbacks == 0 { Value::Null } else { json!(m.fallbacks as f64 / (m.asked + m.fallbacks) as f64) };
            v["probes"]["illegal"] = json!(0);
            v["asked"] = json!(m.asked);
            v["fallbacks"] = json!(m.fallbacks);
            v["delegated"] = json!(m.delegated);
            v["notes"] = json!(m.errors);
            v["buy"] = json!(m.buy_log);
        }
        v
    };
    let result = json!({
        "home": side(0, engine.game.game_result.home.score),
        "away": side(1, engine.game.game_result.away.score),
        "steps": steps,
        "finished": finished,
        "error": error,
        "replay": replay,
        "behaviour": behaviour.finish(),
        "game": game_nr,
        "seed": seed,
    });
    println!("ARENA {result}");
    if flip {
        players.swap(0, 1);
    }
    }
}

/// The play side of hiring: what the buy prompt offers (`hire_options`), how a candidate is shown
/// (`market`), how the policy's answer is read (`hire_of_reply`) and what is sent (`buy_action`).
#[cfg(test)]
mod hire_tests {
    use super::*;
    use crate::decision_record::{buy_action, hire, hire_of_reply, hire_options, hire_square, market, Hire};
    use ffb_model::enums::{PlayerState, PlayerType, Rules, SkillId, PS_RESERVE};
    use ffb_model::model::player::Player;
    use ffb_model::model::roster::Roster;
    use ffb_model::model::roster_position::RosterPosition;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::model::team::Team;
    use ffb_model::option::game_option_id::{ALLOW_STAR_ON_BOTH_TEAMS, INDUCEMENT_MERCENARIES_MAX, INDUCEMENT_STARS_MAX};

    fn position(id: &str, name: &str, player_type: PlayerType, quantity: i32, cost: i32, skills: &[SkillId]) -> RosterPosition {
        RosterPosition {
            id: id.into(),
            name: name.into(),
            player_type,
            quantity,
            cost,
            movement: 6,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 9,
            skills: skills.iter().map(|s| SkillWithValue { skill_id: *s, value: None }).collect(),
            ..Default::default()
        }
    }

    /// Two stars (Griff 280k, Helmut 140k), Blitzer (1 allowed, 90k, Block), Lineman (16, 50k).
    fn roster() -> Roster {
        Roster {
            id: "human".into(),
            name: "Human".into(),
            positions: vec![
                position("griff", "Griff Oberwald", PlayerType::Star, 1, 280_000, &[SkillId::Block, SkillId::Dodge]),
                position("helmut", "Helmut Wulf", PlayerType::Star, 1, 140_000, &[SkillId::Chainsaw]),
                position("blitzer", "Human Blitzer", PlayerType::Regular, 1, 90_000, &[SkillId::Block]),
                position("lineman", "Human Lineman", PlayerType::Regular, 16, 50_000, &[]),
            ],
            ..Default::default()
        }
    }

    fn team(side: &str, team_value: i32) -> Team {
        let mut team = Team::new();
        team.id = side.into();
        team.name = side.into();
        team.race = "human".into();
        team.roster_id = "human".into();
        team.team_value = team_value;
        team.rerolls = 2;
        let r = roster();
        for i in 0..11 {
            team.players.push(Player::from_position(format!("{side}{i}"), format!("{side}{i}"), i + 1, r.position("lineman").expect("lineman")));
        }
        team.roster = Some(Box::new(r));
        team
    }

    fn game() -> Game {
        let mut game = Game::new(team("home", 1_000_000), team("away", 1_000_000), Rules::Bb2025);
        for id in roster_ids(&game) {
            game.field_model.set_player_state(&id, PlayerState::new(PS_RESERVE));
            ffb_model::util::util_box::UtilBox::put_player_into_box(&mut game, &id);
        }
        game
    }

    /// bb2025 SetupMechanic :73-75 / :116-118: a `needsToBeSetUp` player (Team Captain) left in
    /// reserve fails the setup. A full formation without the captain gets the captain on the last
    /// placed square; a formation with the captain, or short of eleven, is left alone.
    #[test]
    fn a_full_formation_without_the_team_captain_takes_the_captain_in() {
        let mut g = game();
        let r = roster();
        let mut extra = Player::from_position("home11", "home11", 12, r.position("lineman").expect("lineman"));
        extra.extra_skills.push(SkillWithValue { skill_id: SkillId::TeamCaptain, value: None });
        g.team_home.players.push(extra);
        g.field_model.set_player_state("home11", PlayerState::new(PS_RESERVE));
        ffb_model::util::util_box::UtilBox::put_player_into_box(&mut g, "home11");
        let formation = |n: usize| -> VecDeque<(String, FieldCoordinate)> {
            (0..n).map(|i| (format!("home{i}"), FieldCoordinate::new(if i < 3 { 12 } else { 9 }, 3 + i as i32))).collect()
        };
        // eleven placed, the captain skipped: it takes the last square (home10 at 9,13)
        let mut q = formation(11);
        assert!(field_must_set_up(&g, true, &mut q));
        assert_eq!(q.len(), 11);
        assert_eq!(q[10], ("home11".to_string(), FieldCoordinate::new(9, 13)));
        assert!(q.iter().take(10).enumerate().all(|(i, (id, _))| *id == format!("home{i}")));
        // ten placed: the refusal hands over to the scripted setup, which fields the captain
        let mut q = formation(10);
        assert!(!field_must_set_up(&g, true, &mut q));
        assert_eq!(q, formation(10));
        // the captain on the field already, or not in reserve: nothing changes
        let mut q = formation(10);
        q.push_back(("home11".into(), FieldCoordinate::new(9, 14)));
        let before = q.clone();
        assert!(!field_must_set_up(&g, true, &mut q));
        assert_eq!(q, before);
        g.field_model.set_player_state("home11", PlayerState::new(ffb_model::enums::PS_KNOCKED_OUT));
        let mut q = formation(11);
        assert!(!field_must_set_up(&g, true, &mut q));
    }

    fn names(options: &[Hire]) -> Vec<(&str, bool, i32)> {
        options.iter().map(|h| (h.position_id.as_str(), h.star, h.cost)).collect()
    }

    #[test]
    fn the_offer_follows_the_gold_the_team_and_the_maximum() {
        let mut g = game();
        // stars by cost, then one row per position with a free slot by cost (+30k for a mercenary)
        assert_eq!(names(&hire_options(&g, true, 1_000_000)), vec![("helmut", true, 140_000), ("griff", true, 280_000), ("lineman", false, 80_000), ("blitzer", false, 120_000)]);
        assert_eq!(names(&hire_options(&g, true, 130_000)), vec![("lineman", false, 80_000), ("blitzer", false, 120_000)]);
        assert!(hire_options(&g, true, 79_999).is_empty());
        // a hired star is on the team and not offered again; the one blitzer slot is taken
        let griff = Hire { position_id: "griff".into(), star: true, cost: 280_000, partner: None };
        let blitzer = Hire { position_id: "blitzer".into(), star: false, cost: 120_000, partner: None };
        assert_eq!(hire(&mut g, true, &griff).as_deref(), Some("homeS1"));
        assert_eq!(hire(&mut g, true, &blitzer).as_deref(), Some("homeM1"));
        assert_eq!(names(&hire_options(&g, true, 1_000_000)), vec![("helmut", true, 140_000), ("lineman", false, 80_000)]);
        // the other team's offer is its own
        assert_eq!(hire_options(&g, false, 1_000_000).len(), 4);
        // the hired players are what the engine's buy step builds
        let merc = g.team_home.player("homeM1").expect("mercenary");
        assert_eq!((merc.player_type, merc.name.as_str(), merc.nr), (PlayerType::Mercenary, "Merc Human Blitzer 1", 13));
        assert!(merc.has_skill(SkillId::Loner) && merc.has_skill(SkillId::Block));
        assert_eq!(g.team_home.player("homeS1").map(|p| (p.player_type, p.name.as_str(), p.nr)), Some((PlayerType::Star, "Griff Oberwald", 12)));
        assert_eq!(g.field_model.player_state("homeS1").map(|s| s.base()), Some(PS_RESERVE));
        // the game's maxima
        g.options.set(INDUCEMENT_STARS_MAX, "1");
        assert_eq!(names(&hire_options(&g, true, 1_000_000)), vec![("lineman", false, 80_000)]);
        g.options.set(INDUCEMENT_MERCENARIES_MAX, "1");
        assert!(hire_options(&g, true, 1_000_000).is_empty());
        g.options.set(INDUCEMENT_MERCENARIES_MAX, "0");
        g.options.set(INDUCEMENT_STARS_MAX, "0");
        assert!(hire_options(&g, false, 1_000_000).is_empty());
    }

    #[test]
    fn a_star_the_other_team_fields_joins_neither() {
        let mut g = game();
        let griff = Hire { position_id: "griff".into(), star: true, cost: 280_000, partner: None };
        assert!(hire(&mut g, false, &griff).is_some());
        assert_eq!(hire(&mut g, true, &griff), None);
        assert!(!g.team_home.players.iter().chain(&g.team_away.players).any(|p| p.player_type == PlayerType::Star));
        g.options.set(ALLOW_STAR_ON_BOTH_TEAMS, "true");
        assert!(hire(&mut g, false, &griff).is_some() && hire(&mut g, true, &griff).is_some());
    }

    /// Grak (250k) and Crumbleberry (0) only come together: one offer, two players, two ids sent.
    #[test]
    fn two_stars_that_come_together_are_one_hire() {
        let mut g = game();
        for team in [&mut g.team_home, &mut g.team_away] {
            let r = team.roster.as_mut().expect("roster");
            let mut grak = position("grak", "Grak", PlayerType::Star, 1, 250_000, &[SkillId::MightyBlow]);
            grak.team_with_position_id = Some("crumbleberry".into());
            let mut crumbleberry = position("crumbleberry", "Crumbleberry", PlayerType::Star, 1, 0, &[SkillId::Dodge]);
            crumbleberry.team_with_position_id = Some("grak".into());
            r.positions.push(crumbleberry);
            r.positions.push(grak);
        }
        let offers = hire_options(&g, true, 260_000);
        let pair = offers.iter().find(|h| h.position_id == "grak").expect("the pair is on offer").clone();
        assert_eq!(pair, Hire { position_id: "grak".into(), star: true, cost: 250_000, partner: Some("crumbleberry".into()) });
        assert!(!offers.iter().any(|h| h.position_id == "crumbleberry"));
        // its sheet is the first star's; the candidate names the one that comes along
        let (line, _, _, indexes) = market(&g, true, std::slice::from_ref(&pair));
        assert_eq!(line["players"][indexes[0]]["partner"], "crumbleberry");
        // both join, and the pair counts as one star towards the maximum of two
        assert_eq!(hire(&mut g, true, &pair).as_deref(), Some("homeS1"));
        assert_eq!(g.team_home.player("homeS2").map(|p| p.position_id.as_str()), Some("crumbleberry"));
        assert!(hire_options(&g, true, 1_000_000).iter().any(|h| h.position_id == "griff"));
        assert!(!hire_options(&g, true, 1_000_000).iter().any(|h| h.position_id == "grak"));
        let Action::BuyInducements { purchases, star_player_position_ids, .. } = buy_action(Rules::Bb2025, true, &Default::default(), &[pair]) else { panic!("not a buy action") };
        assert_eq!(star_player_position_ids, vec!["grak".to_string(), "crumbleberry".to_string()]);
        assert_eq!(purchases.iter().map(|p| p.count).collect::<Vec<_>>(), vec![2]);
        // a pair needs two free places among the sixteen: fifteen players leave one
        let mut full = game();
        full.team_home.roster = g.team_home.roster.clone();
        for i in 0..4 {
            hire(&mut full, true, &Hire { position_id: "lineman".into(), star: false, cost: 80_000, partner: None }).unwrap_or_else(|| panic!("lineman {i}"));
        }
        let offers = hire_options(&full, true, 1_000_000);
        assert!(offers.iter().any(|h| h.position_id == "griff") && !offers.iter().any(|h| h.position_id == "grak"));
        hire(&mut full, true, &Hire { position_id: "lineman".into(), star: false, cost: 80_000, partner: None });
        assert!(hire_options(&full, true, 1_000_000).is_empty());
    }

    #[test]
    fn a_candidate_is_a_sheet_and_a_row_on_a_square_of_its_own() {
        let g = game();
        for home in [true, false] {
            let options = hire_options(&g, home, 300_000);
            let (line, ids, state, indexes) = market(&g, home, &options);
            assert_eq!(indexes, vec![22, 23, 24, 25]);
            assert_eq!(ids.len(), 26);
            assert_eq!(&ids[..22], &roster_ids(&g)[..]);
            let (players, rows) = (line["players"].as_array().unwrap(), state["p"].as_array().unwrap());
            assert_eq!((players.len(), rows.len()), (26, 26));
            // the game's own lines are untouched
            assert_eq!(json!(players[..22]), roster_json(&g)["players"]);
            assert_eq!(json!(rows[..22]), state_json(&g, &roster_ids(&g))["p"]);
            let griff = &players[23];
            assert_eq!(griff["id"], "hire:star:griff");
            assert_eq!(griff["side"], if home { "home" } else { "away" });
            assert_eq!((griff["hire"].as_str(), griff["price"].as_i64(), griff["cost"].as_i64()), (Some("star"), Some(280_000), Some(280_000)));
            assert_eq!(griff["skills"], json!(["Block", "Dodge"]));
            assert_eq!((griff["ma"].as_i64(), griff["st"].as_i64(), griff["av"].as_i64()), (Some(6), Some(3), Some(9)));
            let blitzer = &players[25];
            assert_eq!((blitzer["hire"].as_str(), blitzer["price"].as_i64(), blitzer["cost"].as_i64()), (Some("mercenary"), Some(120_000), Some(90_000)));
            assert_eq!(blitzer["skills"], json!(["Block", "Loner"]));
            // the same keys as any player's sheet, plus the two that mark a candidate
            let mut keys: Vec<&String> = griff.as_object().unwrap().keys().collect();
            keys.retain(|k| *k != "hire" && *k != "price");
            assert_eq!(keys, players[0].as_object().unwrap().keys().collect::<Vec<_>>());
            // in reserve, on the squares of the buyer's own end zone column, one each
            for (j, i) in indexes.iter().enumerate() {
                assert_eq!(rows[*i], json!([if home { 0 } else { 25 }, j, PS_RESERVE, 6, 3, 3, 4, 9]));
                assert_eq!(hire_square(home, j), FieldCoordinate::new(if home { 0 } else { 25 }, j as i32));
            }
        }
        assert_eq!(hire_square(true, 16), FieldCoordinate::new(1, 1));
        assert_eq!(hire_square(false, 16), FieldCoordinate::new(24, 1));
    }

    #[test]
    fn the_answer_names_a_candidate_by_its_square() {
        let g = game();
        let options = hire_options(&g, false, 300_000);
        let pick = |reply: Value| hire_of_reply(&options, false, &reply).map(|h| h.position_id.clone());
        assert_eq!(pick(json!({"type": "SPECIAL_TARGET", "x": 25, "y": 1, "p": 0.6})).as_deref(), Some("griff"));
        assert_eq!(pick(json!({"type": "SPECIAL_TARGET", "x": 25, "y": 3})).as_deref(), Some("blitzer"));
        assert_eq!(pick(json!({"type": "SPECIAL_TARGET", "x": 25, "y": 4})), None);          // nobody there
        assert_eq!(pick(json!({"type": "SPECIAL_TARGET", "x": 0, "y": 1})), None);           // the other end
        assert_eq!(pick(json!({"type": "BUY_BRIBES"})), None);
        assert_eq!(pick(json!({"type": "BUY_DONE"})), None);
    }

    #[test]
    fn the_action_carries_the_hires_as_the_java_client_sends_them() {
        let bought: std::collections::BTreeMap<String, i32> = [("bribes".to_string(), 2)].into_iter().collect();
        let hired = vec![
            Hire { position_id: "griff".into(), star: true, cost: 280_000, partner: None },
            Hire { position_id: "blitzer".into(), star: false, cost: 120_000, partner: None },
            Hire { position_id: "lineman".into(), star: false, cost: 80_000, partner: None },
        ];
        let Action::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids, mercenary_skills, .. } = buy_action(Rules::Bb2025, false, &bought, &hired) else {
            panic!("not a buy action")
        };
        assert!(!home);
        assert_eq!(star_player_position_ids, vec!["griff".to_string()]);
        assert_eq!(mercenary_position_ids, vec!["blitzer".to_string(), "lineman".to_string()]);
        assert_eq!(mercenary_skills, vec![None, None]);
        // the purchases, then the star and mercenary counts of the client's inducement set
        let counts = ffb_engine::step::game::start::util_inducement_catalog::selected_player_inducements(Rules::Bb2025, 1, 2);
        assert_eq!(counts.len(), 2);
        let got: Vec<(String, u32)> = purchases.iter().map(|p| (p.id.clone(), p.count)).collect();
        let mut want = vec![("bribes".to_string(), 2)];
        want.extend(counts.iter().map(|p| (p.id.clone(), p.count)));
        assert_eq!(got, want);
        // nobody hired: the action an agent without the choice sent before
        let Action::BuyInducements { purchases, star_player_position_ids, mercenary_position_ids, mercenary_skills, .. } = buy_action(Rules::Bb2025, true, &bought, &[]) else {
            panic!("not a buy action")
        };
        assert_eq!(purchases.iter().map(|p| (p.id.as_str(), p.count)).collect::<Vec<_>>(), vec![("bribes", 2)]);
        assert!(star_player_position_ids.is_empty() && mercenary_position_ids.is_empty() && mercenary_skills.is_empty());
    }

    /// The whole way: the engine's own buy prompt, the offer read off it, the action applied.
    /// The players the engine then fields are the ones `hire` put on the working copy.
    #[test]
    fn the_engine_hires_what_the_action_names() {
        let mut options: Vec<(&str, &str)> = vec![(INDUCEMENTS, "true")];
        options.extend_from_slice(BASELINE_SETUP_OPTIONS);
        // the home team is 500k behind: that is its petty cash
        let mut engine = GameState::new_full_pregame(team("home", 1_000_000), team("away", 1_500_000), Rules::Bb2025, 7, &options);
        let mut scripted = HeuristicAgent::new(7, 1.0);
        let mut hired: Option<(Game, Vec<Hire>, i32)> = None;
        for _ in 0..200 {
            let Some(prompt) = engine.current_prompt().cloned() else { break };
            let side = engine.active_side();
            if let AgentPrompt::BuyPrayersAndInducements { team_id, budget, star_players, mercenaries, .. } = &prompt {
                if team_id == "home" {
                    let mut work = engine.game.clone();
                    let mut gold = *budget;
                    let mut chosen = Vec::new();
                    for want in ["griff", "blitzer"] {
                        let offers = hire_options(&work, true, gold);
                        let h = offers.iter().find(|h| h.position_id == want).expect("on offer").clone();
                        // what the agent offers is what the prompt lists
                        assert!(if h.star { star_players } else { mercenaries }.iter().any(|(id, cost)| *id == h.position_id && *cost == h.cost));
                        gold -= h.cost;
                        hire(&mut work, true, &h);
                        chosen.push(h);
                    }
                    let action = buy_action(Rules::Bb2025, true, &Default::default(), &chosen);
                    engine.apply(side, action).expect("the engine takes the hires");
                    hired = Some((work, chosen, *budget));
                    break;
                }
            }
            let action = scripted.act(&engine);
            engine.apply(side, action).expect("pregame");
        }
        let (work, chosen, budget) = hired.expect("the home coach was asked to buy");
        assert!(budget >= 400_000, "budget {budget}");
        assert_eq!(chosen.len(), 2);
        let sheet = |g: &Game, id: &str| g.team_home.player(id).map(|p| crate::decision_record::sheet_json(g, p, true));
        for id in ["homeS1", "homeM1"] {
            assert!(sheet(&engine.game, id).is_some(), "{id} is not on the team");
            assert_eq!(sheet(&engine.game, id), sheet(&work, id));
        }
        assert_eq!(engine.game.team_home.players.len(), 13);
        assert_eq!(roster_ids(&engine.game), roster_ids(&work));
    }
}

#[cfg(test)]
mod jd012_tests {
    use super::*;

    /// JD-012 (Java StepSelectBlitzTarget :206-211, bb2025 StepEndFeeding :96-115): an End Turn
    /// at the blitz-target window of a kickoff Blitz turn leaves no step in either engine, so the
    /// agent sends the window's END_MOVE (the acting player selected) instead. A regular turn's
    /// End Turn there is kept.
    #[test]
    fn a_kickoff_blitz_end_turn_at_the_target_window_becomes_end_move() {
        let mut game = Game::new(ffb_model::model::team::Team::default(),
            ffb_model::model::team::Team::default(), ffb_model::enums::Rules::Bb2025);
        let prompt = AgentPrompt::BlitzTarget { attacker_id: "h1".into(), eligible_players: vec![], gain_skill: None };
        game.last_turn_mode = Some(TurnMode::Blitz);
        assert!(matches!(avoid_kickoff_blitz_dead_end(&game, Some(&prompt), Action::EndTurn),
            Action::SelectPlayer { player_id } if player_id == "h1"));
        game.last_turn_mode = Some(TurnMode::Regular);
        assert!(matches!(avoid_kickoff_blitz_dead_end(&game, Some(&prompt), Action::EndTurn), Action::EndTurn));
        game.last_turn_mode = Some(TurnMode::Blitz);
        let pick = Action::SelectPlayer { player_id: "a1".into() };
        assert!(matches!(avoid_kickoff_blitz_dead_end(&game, Some(&prompt), pick),
            Action::SelectPlayer { player_id } if player_id == "a1"));
    }

    /// Java mixed StepInitPassing :225-253: a pass beyond the Long Bomb matches no branch and
    /// waits; the agent ends the action instead of throwing there (bc3 s1191810).
    #[test]
    fn a_pass_beyond_the_long_bomb_ends_the_action() {
        let game = Game::new(ffb_model::model::team::Team::default(),
            ffb_model::model::team::Team::default(), ffb_model::enums::Rules::Bb2025);
        let from = FieldCoordinate::new(9, 0);
        assert!(matches!(pass_in_range(&game, from, FieldCoordinate::new(12, 2)), Action::Pass { .. }));
        assert!(matches!(pass_in_range(&game, from, FieldCoordinate::new(23, 9)), Action::EndPlayerAction));
    }
}
