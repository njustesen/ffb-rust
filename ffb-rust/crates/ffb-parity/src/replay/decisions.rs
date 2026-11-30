//! `ffb-replay decisions <out_dir> <dir|file>...` -- the behavioural-cloning dataset of human
//! in-game decisions (ml/game_bc). Rust-only tooling: no Java counterpart, not a parity gate.
//!
//! Replays hold no client commands, so every decision is inferred from the reports of a model
//! sync and from what changed between the game before and after it (`states::SyncHook`).
//! One gzip'd JSON-lines file per replay, `<out_dir>/<id>.decisions.jsonl.gz`:
//!
//!   {"t":"roster", ...}   the player sheets, in the index order every later record uses; written
//!                         first and again whenever the set of players changes
//!   {"t":"d","k":KIND, "cmd":sync index, "home":deciding side, "s":state, "legal":.., "y":label}
//!
//! Kinds (milestone 1 of the plan):
//!   turn          y = {"p":player index,"a":action category,"raw":Java action} | {"end":true}
//!                 legal = [[player index, [categories]], ...]
//!   move          y = {"to":[x,y],"risky":bool} | {"end":true};  legal = [[x,y,probability], ...]
//!                 A player's square-by-square trajectory is cut at every step that needs a roll
//!                 (dodge, rush, pick-up, jump) and at its last square: a risk-free stretch is one
//!                 decision, every risky step its own.
//!                 "bt" = opponents a blitzer could block instead (they compete with the squares)
//!   block_target  y = player index;  legal = [player indexes]
//!                 "reach" = squares a blitzer could still move to instead
//!   block_die     y = die index;     "dice" = faces rolled, "own" = the attacker's coach chooses
//!   push          y = [x,y];         legal = [[x,y], ...]
//!   follow_up     y = true | false
//!   handoff_target / foul_target     y = player index; legal = [player indexes]
//!   pass_target   y = [x,y]
//!
//! A label that is not in its legal set is not written; it is counted under "dropped".

use super::decision_record::{adjacent, on_pitch, ordered, reach_json, roster_ids, roster_json, state_json, Hire};
use super::mde::{reach_of, Reach};
use super::replay_report::ReplayReport;
use super::states::{replay_hook, SyncHook};
use super::{ffbr, java_names, mde};
use ffb_model::enums::{PlayerAction, TurnMode, PS_PRONE, PS_STANDING, PS_STUNNED};
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

/// The action categories of the play head's activation planes.
fn category(java_action: &str) -> &'static str {
    match java_action {
        // a prone player's activation is reported as STAND_UP first, then as its real action
        "MOVE" | "STAND_UP" => "MOVE",
        "BLOCK" => "BLOCK",
        "BLITZ" | "BLITZ_MOVE" | "BLITZ_SELECT" => "BLITZ",
        "PASS" | "PASS_MOVE" => "PASS",
        "HAND_OVER" | "HAND_OVER_MOVE" => "HANDOFF",
        "FOUL" | "FOUL_MOVE" => "FOUL",
        "THROW_TEAM_MATE" | "THROW_TEAM_MATE_MOVE" => "TTM",
        "KICK_TEAM_MATE" | "KICK_TEAM_MATE_MOVE" => "KTM",
        "THROW_BOMB" => "BOMB",
        "REMOVE_CONFUSION" => "CONFUSION",
        "FORGO" => "FORGO",
        "MULTIPLE_BLOCK" => "MULTI",
        "PUNT" | "PUNT_MOVE" => "PUNT",
        "CHOMP" => "CHOMP",
        other => super::decision_record::SPECIALS.iter().find(|s| s.2 == other).map_or("OTHER", |s| s.0),
    }
}

fn is_move_action(java_action: &str) -> bool {
    java_action == "MOVE" || java_action.ends_with("_MOVE") || java_action == "BLITZ" || java_action == "BLITZ_SELECT"
}

#[derive(Default)]
pub struct Extractor {
    pub lines: Vec<String>,
    pub counts: BTreeMap<String, u64>,
    pub dropped: BTreeMap<String, u64>,
    pub errors: BTreeMap<String, u64>,
    roster: Vec<String>,
    /// Which turns ended in a turnover (`behaviour.rs`, the test the paper's evaluation uses).
    /// The replay path never sets `game.turnover`, so every turn end looked like the coach's
    /// choice; `finish` drops the "end" labels a turnover wrote.
    tracker: super::behaviour::Behaviour,
    /// The game before the current sync (kept while a turn is being played).
    prev: Option<Game>,
    /// A risk-free stretch of the acting player's move that has not been written yet.
    seg: Option<Segment>,
    /// Java action name of the running activation, and whether it ended by itself (pass, hand-off,
    /// foul thrown): then stopping is not a decision.
    act_action: Option<String>,
    act_auto_end: bool,
    push: Option<PendingPush>,
    follow: Option<PendingFollow>,
    /// A blitz that has been declared and not yet thrown: its target is the opponent it blocks.
    blitz_decl: Option<BlitzDecl>,
    /// The latest game in which the acting player had not yet blocked, passed or fouled. A block,
    /// pass, hand-off or foul is reported one sync after the engine has marked it on the acting
    /// player (has_blocked, the action BLITZ instead of BLITZ_MOVE, ...), so the state at the
    /// report gives the answer away; the decision is written with this state instead.
    clean: Option<Game>,
    /// The dialog the game showed after the last sync (its Java JSON), to notice a new one.
    dialog_seen: Option<String>,
    /// A dialog a coach is answering: its answer is read from the reports of the syncs up to the
    /// one that takes the dialog away.
    dialog: Option<PendingDialog>,
    /// A stab, projectile vomit, breathe fire or chainsaw that has been declared: its target is
    /// the opponent the game names as the defender next. (attacker, sync, side, state, legal)
    special: Option<(String, usize, bool, Value, Vec<usize>)>,
    /// A Multiple Block that has been declared: its two targets are the opponents the game marks
    /// as selected next, in that order.
    multi: Option<MultiDecl>,
    /// A bomb that has been declared and not yet thrown: (thrower, sync, side, state).
    bomb: Option<(String, usize, bool, Value)>,
    /// A touchback the receiving coach is giving to a player: (sync, side, state, legal, syncs left).
    touch: Option<(usize, bool, Value, Vec<usize>, i32)>,
    /// A vampire that failed its Bloodlust roll and is asked whether to change its action to a
    /// move (to feed): answered "yes" when its action becomes MOVE.
    blood: Option<PendingBlood>,
    /// A Hit and Run offered after a block: answered by the square the player steps to, or by
    /// nothing happening.
    hitrun: Option<PendingHitRun>,
    /// FFB_DIALOG_DUMP: syncs left whose reports are printed after an unextracted dialog.
    dump_left: i32,
    /// A "pick a player" dialog a coach is answering (`decision_record::choice_mode`).
    choice: Option<PendingChoice>,
    /// The apothecary has rolled and the coach chooses between the two results.
    apo: Option<PendingApo>,
    /// A coach is buying inducements before the game.
    buy: Option<PendingBuy>,
    trick: Option<PendingTrick>,
    /// Players being moved or (re)placed at a kick-off: Quick Snap, High Kick, Solid Defence, Swarming.
    place: Option<Placement>,
    /// The players a coach took off at a Solid Defence, until the game is in that mode.
    solid_selected: Option<Vec<String>>,
    /// From the reports / dialogs: how many may move at a Quick Snap, be added at a Swarming.
    snap_allowed: i32,
    swarm_allowed: i32,
    /// "Pick one of a list" dialogs waiting for their answer (kind `pick`).
    picks: Vec<PendingPick>,
    /// The square the animation of a sync starts at (a wizard's spell), with that sync.
    anim: Option<(usize, FieldCoordinate)>,
    /// The side that last was asked to use an inducement (the weather mage's weather is its pick).
    induce_home: Option<bool>,
    /// Safe Pair of Hands, the ball being placed: (sync, side, state, player, squares offered).
    place_ball: Option<(usize, bool, Value, usize, Vec<FieldCoordinate>)>,
    /// Every `serverAddPlayer` so far: (command, player). The star players and mercenaries a coach
    /// hires are added between the buy dialog and the report of what was bought.
    added: Vec<(usize, String)>,
}

/// Players moved or placed while the game is in one of the kick-off modes that let a coach do so.
struct Placement {
    mode: TurnMode,
    cmd: usize,
    /// The game when the mode began; the game after the last sync; `base` with the moves so far.
    base: Game,
    last: Game,
    work: Game,
    selected: Vec<String>,
    moved: i32,
}

/// A dialog that asks for one of a list of players or names (or, the MVP, for several of them).
struct PendingPick {
    json: String,
    what: &'static str,
    cmd: usize,
    home: bool,
    state: Value,
    players: Vec<String>,
    names: Vec<String>,
    subject: Option<String>,
    take: usize,
    /// Syncs left to see the answer once the dialog is gone.
    left: i32,
    /// Getting Even: how many hatreds the player had when asked.
    hatreds: usize,
    answer: Option<usize>,
    /// A spell: the square it was aimed at, and the squares each spell could be aimed at.
    square: Option<FieldCoordinate>,
    squares: Vec<Vec<FieldCoordinate>>,
}

struct PendingChoice {
    json: String,
    mode: &'static str,
    skill: Option<&'static str>,
    declinable: bool,
    cands: Vec<String>,
    cmd: usize,
    home: bool,
    state: Value,
    subject: Option<usize>,
    picked: Vec<String>,
    decided: bool,
    /// Syncs left to see the answer once the dialog is gone.
    left: Option<i32>,
    /// How many players may be picked (the dialog's maxSelects).
    max: usize,
}

/// Trickster offered before a block: answered by the square the player steps to, or by its
/// staying where it is.
struct PendingTrick {
    json: String,
    player: String,
    from: FieldCoordinate,
    cmd: usize,
    home: bool,
    state: Value,
    squares: Vec<FieldCoordinate>,
    left: Option<i32>,
}

struct PendingApo {
    json: String,
    player: String,
    cmd: usize,
    home: bool,
    state: Value,
    x: Value,
    /// (base state, serious injury) of the result before the apothecary and of the new one, and
    /// the player's base state while the question is open.
    old: (u32, Option<ffb_model::enums::SeriousInjuryKind>),
    new: (u32, Option<ffb_model::enums::SeriousInjuryKind>),
    shown: u32,
    left: Option<i32>,
}

struct PendingBuy {
    home: bool,
    cmd: usize,
    state: Value,
    gold: i32,
    before: BTreeMap<String, i32>,
    /// From the report of what was bought: (gold spent, star players, mercenaries).
    report: Option<(i32, i32, i32)>,
    left: i32,
    /// The game when the dialog was shown: what the coach chose from.
    game: Game,
}

struct PendingHitRun {
    json: String,
    player: String,
    cmd: usize,
    home: bool,
    state: Value,
    squares: Vec<FieldCoordinate>,
    /// The step was reported: the square is where the player stands after that sync.
    stepped: bool,
    /// Syncs left to see the step once the question is gone.
    left: Option<i32>,
}

struct PendingBlood {
    json: String,
    player: String,
    cmd: usize,
    home: bool,
    state: Value,
    x: Value,
    /// Syncs left to see the action change once the dialog is gone.
    left: Option<i32>,
}

struct MultiDecl {
    attacker: String,
    cmd: usize,
    home: bool,
    state: Value,
    legal: Vec<usize>,
    picked: Vec<usize>,
}

/// A yes/no question the server asked a coach (re-roll, skill, apothecary, argue the call,
/// kick or receive), written as a decision once the reports show the answer.
struct PendingDialog {
    json: String,
    kind: &'static str,
    cmd: usize,
    home: bool,
    state: Value,
    x: Value,
    /// Kick skill: where the ball lands without and with the skill (the answer is where it is).
    kick: Option<(FieldCoordinate, FieldCoordinate)>,
    /// Syncs waited for the push that answers a Grab or Side Step question after it was gone.
    waited: i32,
    /// What the answer is read from: (report id, re-roll source, skill, used / receive flag).
    seen: Vec<(String, Option<String>, Option<String>, bool)>,
}

fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

struct Segment {
    player: String,
    cmd: usize,
    home: bool,
    state: Value,
    legal: Vec<Reach>,
    alts: Vec<(&'static str, Value)>,
    end: FieldCoordinate,
}

struct BlitzDecl {
    attacker: String,
    cmd: usize,
    home: bool,
    state: Value,
    legal: Vec<usize>,
}

struct PendingPush {
    attacker: String,
    att_from: FieldCoordinate,
    defender: String,
    from: FieldCoordinate,
    legal: Vec<FieldCoordinate>,
    /// Every free square next to the defender: what Side Step (the defender's coach chooses) and
    /// Grab (the attacker's coach chooses) offer instead of the three.
    free: Vec<FieldCoordinate>,
    /// The mode of the push as the game reports it: "regular", "sideStep" or "grab".
    mode: Option<String>,
    cmd: usize,
    home: bool,
    state: Value,
    syncs: i32,
}

struct PendingFollow {
    attacker: String,
    from: FieldCoordinate,
    target: FieldCoordinate,
    cmd: usize,
    home: bool,
    state: Value,
    syncs: i32,
}

impl Extractor {
    fn index(&self, id: &str) -> Option<usize> {
        self.roster.iter().position(|r| r == id)
    }

    fn indexes(&self, ids: &[String]) -> Vec<usize> {
        ids.iter().filter_map(|id| self.index(id)).collect()
    }

    fn drop(&mut self, why: &str) {
        *self.dropped.entry(why.to_string()).or_default() += 1;
    }

    /// Writes the roster line when the set of players is new.
    fn sync_roster(&mut self, game: &Game) {
        let ids = roster_ids(game);
        if ids != self.roster {
            self.roster = ids;
            self.lines.push(roster_json(game).to_string());
        }
    }

    fn state(&mut self, game: &Game) -> Value {
        self.sync_roster(game);
        state_json(game, &self.roster)
    }

    fn write(&mut self, kind: &str, cmd: usize, home: bool, state: Value, legal: Value, label: Value, extra: Option<(&str, Value)>) {
        self.write_x(kind, cmd, home, state, legal, label, extra.into_iter().collect());
    }

    fn write_x(&mut self, kind: &str, cmd: usize, home: bool, state: Value, legal: Value, label: Value, extra: Vec<(&str, Value)>) {
        let mut rec = json!({"t": "d", "k": kind, "cmd": cmd, "home": home, "s": state, "legal": legal, "y": label});
        for (k, v) in extra {
            rec[k] = v;
        }
        *self.counts.entry(kind.to_string()).or_default() += 1;
        self.lines.push(rec.to_string());
    }

    /// The players next to `at` that `id` could hand the ball to (standing team-mates) or foul
    /// (prone or stunned opponents).
    fn neighbours(&self, game: &Game, id: &str, at: FieldCoordinate, hand_over: bool) -> Vec<usize> {
        let home = Self::is_home(game, id);
        let mut out = Vec::new();
        for (i, (p, p_home)) in ordered(game).into_iter().enumerate() {
            if (p_home == home) != hand_over || p.id == id {
                continue;
            }
            let (Some(c), Some(s)) = (game.field_model.player_coordinate(&p.id), game.field_model.player_state(&p.id)) else { continue };
            let base = s.base();
            let ok = if hand_over { base == PS_STANDING } else { base == PS_PRONE || base == PS_STUNNED };
            if ok && on_pitch(c) && adjacent(c, at) {
                out.push(i);
            }
        }
        out
    }

    /// The game as it was before the acting player `id` began the act being reported (see `clean`).
    /// When the act was the first thing the activation did there is none: then the game at the
    /// report is used, and `act_state` takes the marks of the act out of it.
    fn before_act(&mut self, id: &str, game: &Game, what: &str) -> Option<Game> {
        let base = self.clean.as_ref().filter(|g| g.acting_player.player_id.as_deref() == Some(id)).cloned();
        if base.is_none() {
            *self.counts.entry(format!("({what}: state at the report, marks removed)")).or_default() += 1;
        }
        Some(base.unwrap_or_else(|| game.clone()))
    }

    /// The state of an "act now" decision: the acting player as it is while it still moves (the
    /// move variant of its action, nothing blocked, passed or fouled yet). `defender` keeps the
    /// blitz target and is cleared for the other acts, whose target is not known beforehand.
    fn act_state(&mut self, base: &Game, keep_defender: bool) -> Value {
        let mut state = self.state(base);
        if let Some(acting) = state.get_mut("acting").filter(|a| a.is_object()) {
            let moving = match acting["action"].as_str() {
                Some("Blitz") => Some("BlitzMove"),
                Some("Foul") => Some("FoulMove"),
                Some("HandOver") => Some("HandOverMove"),
                Some("Pass") => Some("PassMove"),
                Some("Gaze") => Some("GazeMove"),
                Some("ThrowTeamMate") => Some("ThrowTeamMateMove"),
                Some("KickTeamMate") => Some("KickTeamMateMove"),
                Some("Punt") => Some("PuntMove"),
                _ => None,
            };
            if let Some(name) = moving {
                acting["action"] = json!(name);
            }
            for flag in ["has_blocked", "has_passed", "has_fouled"] {
                acting[flag] = json!(false);
            }
        }
        if !keep_defender {
            state["defender"] = Value::Null;
        }
        state
    }

    /// The squares of the standing team-mates of `id`: where a pass is usually thrown.
    fn receivers(game: &Game, id: &str) -> Vec<FieldCoordinate> {
        let home = Self::is_home(game, id);
        let fm = &game.field_model;
        ordered(game)
            .into_iter()
            .filter(|(p, p_home)| *p_home == home && p.id != id)
            .filter_map(|(p, _)| fm.player_coordinate(&p.id).filter(|c| on_pitch(*c) && fm.player_state(&p.id).is_some_and(|s| s.base() == PS_STANDING)))
            .collect()
    }

    /// What the acting player could do from where it stands instead of moving on: the action it
    /// declared. A blitzer may block ("bt"), a carrier on a hand-off action may give the ball
    /// ("ht"), a fouler may foul ("ft"), a carrier on a pass action may throw ("pt", squares).
    /// These compete with the squares of every move decision, so that "move on" and "act now"
    /// are one choice with one label.
    fn alts(&self, game: &Game, id: &str) -> Vec<(&'static str, Value)> {
        let mut out = Vec::new();
        let (Some(action), Some(at)) = (self.act_action.as_deref(), game.field_model.player_coordinate(id)) else { return out };
        let (ap, fm) = (&game.acting_player, &game.field_model);
        let carrier = fm.ball_coordinate == Some(at) && !fm.ball_moving;
        match category(action) {
            "BLITZ" if !ap.has_blocked => out.push(("bt", json!(self.block_targets(game, id, at)))),
            "HANDOFF" if carrier => out.push(("ht", json!(self.neighbours(game, id, at, true)))),
            "FOUL" if !ap.has_fouled => out.push(("ft", json!(self.neighbours(game, id, at, false)))),
            "GAZE" => out.push(("gt", json!(self.block_targets(game, id, at)))),
            "TTM" | "KTM" => out.push(("mt", json!(self.indexes(&super::decision_record::throwable_mates(game, id, category(action) == "KTM"))))),
            "PUNT" if carrier => out.push(("pt", super::decision_record::squares_json(&super::decision_record::punt_squares(at)))),
            "PASS" if carrier && !ap.has_passed => {
                out.push(("pt", Value::Array(Self::receivers(game, id).iter().map(|c| json!([c.x, c.y])).collect())));
            }
            _ => {}
        }
        out
    }

    fn is_home(game: &Game, id: &str) -> bool {
        game.team_home.has_player(id)
    }

    /// Opponents of `id`'s team standing next to `at` that can be blocked.
    fn block_targets(&self, game: &Game, id: &str, at: FieldCoordinate) -> Vec<usize> {
        let home = Self::is_home(game, id);
        let mut out = Vec::new();
        for (i, (p, p_home)) in ordered(game).into_iter().enumerate() {
            if p_home == home {
                continue;
            }
            let (Some(c), Some(s)) = (game.field_model.player_coordinate(&p.id), game.field_model.player_state(&p.id)) else { continue };
            if on_pitch(c) && adjacent(c, at) && matches!(s.base(), 0x01 | 0x02 | 0x0c) {
                out.push(i);
            }
        }
        out
    }

    /// The activations open to the side whose turn it is (`decision_record::turn_options`, the
    /// definition the model agent uses too), by player index.
    fn turn_options(&self, game: &Game) -> Vec<(usize, Vec<&'static str>)> {
        super::decision_record::turn_options(game).into_iter().filter_map(|(id, cats)| self.index(&id).map(|i| (i, cats))).collect()
    }

    fn turn_legal(options: &[(usize, Vec<&'static str>)]) -> Value {
        Value::Array(options.iter().map(|(i, cats)| json!([i, cats])).collect())
    }

    /// A dialog has just appeared (`game` is the game after the sync that set it): the decisions
    /// read from dialogs. kinds: reroll (a failed roll, or the block dice), skill, apothecary,
    /// argue, receive. "x" holds what the question is about; "player" is the player concerned.
    fn dialog_shown(&mut self, cmd: usize, game: &Game, d: &Value, json: String) {
        let id = d["dialogId"].as_str().unwrap_or("?");
        if id == "swarming" {
            // how many reserves may come on; what is placed is read when the mode ends
            self.swarm_allowed = d["swarmingPlayerAmount"].as_i64().unwrap_or(0) as i32;
            return;
        }
        if self.pick_shown(cmd, game, d, id, &json) {
            return;
        }
        if id == "pickUpChoice" {
            // Trickster put the player on the ball: pick it up, or let it bounce?
            let Some(pid) = game.defender_id.clone() else {
                self.drop("skill: Pick Up, no player named");
                return;
            };
            let state = self.state(game);
            let x = json!({"skill": "Pick Up", "min": 0, "player": self.index(&pid)});
            self.dialog = Some(PendingDialog { json, kind: "skill", cmd, home: Self::is_home(game, &pid), state, x, kick: None, waited: 0, seen: Vec::new() });
            return;
        }
        if id == "touchback" {
            // the receiving coach gives the ball to one of its players: read from where the ball
            // is put (post)
            let home = !game.home_playing;
            let legal = self.indexes(&super::decision_record::touchback_players(game, home));
            let state = self.state(game);
            self.touch = Some((cmd, home, state, legal, 8));
            return;
        }
        if id == "bloodlustAction" {
            let Some(pid) = game.acting_player.player_id.clone() else { return };
            if d["changeToMove"].as_bool() != Some(true) || game.acting_player.player_action == Some(PlayerAction::Move) {
                self.drop("bloodlust: not the change-to-move question");
                return;
            }
            let state = self.state(game);
            let x = json!({"player": self.index(&pid)});
            self.blood = Some(PendingBlood { json, home: Self::is_home(game, &pid), player: pid, cmd, state, x, left: None });
            return;
        }
        if id == "skillUse" && plain(d["skill"].as_str().unwrap_or("")) == "hitandrun" {
            // Hit and Run: one decision, the square stepped to or none (the engine asks it so)
            let Some(pid) = d["playerId"].as_str().map(str::to_string).or_else(|| game.acting_player.player_id.clone()) else { return };
            let squares = super::decision_record::hit_run_squares(game, &pid);
            if squares.is_empty() {
                self.drop("hit and run: no square to step to");
                return;
            }
            let state = self.state(game);
            self.hitrun = Some(PendingHitRun { json, home: Self::is_home(game, &pid), player: pid, cmd, state, squares, stepped: false, left: None });
            return;
        }
        if id == "skillUse" && plain(d["skill"].as_str().unwrap_or("")) == "trickster" {
            // Trickster: one decision, the square stepped to before the block, or staying put
            let (Some(pid), Some(att)) = (d["playerId"].as_str().map(str::to_string), game.acting_player.player_id.clone()) else { return };
            let fm = &game.field_model;
            let (Some(from), Some(att_at)) = (fm.player_coordinate(&pid), fm.player_coordinate(&att)) else { return };
            let squares = super::decision_record::trickster_squares(game, att_at);
            if squares.is_empty() {
                self.drop("trickster: no square to step to");
                return;
            }
            let state = self.state(game);
            self.trick = Some(PendingTrick { json, home: Self::is_home(game, &pid), player: pid, from, cmd, state, squares, left: None });
            return;
        }
        if id == "playerChoice" || id == "pileDriver" {
            let name = if id == "pileDriver" { "pileDriver" } else { d["playerChoiceMode"].as_str().unwrap_or("") };
            if let Some((mode, skill, by_default)) = super::decision_record::choice_mode(name) {
                if let Some(old) = self.choice.take() {
                    self.choice_done(old);
                }
                let cands: Vec<String> = d["playerIds"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let fm = &game.field_model;
                let all_on = !cands.is_empty() && cands.iter().all(|p| fm.player_coordinate(p).is_some_and(on_pitch));
                let Some(home) = d["teamId"].as_str().map(|t| t == game.team_home.id) else {
                    self.drop(&format!("choice {mode}: side unknown"));
                    return;
                };
                let state = self.state(game);
                if !all_on || cands.iter().any(|p| self.index(p).is_none()) {
                    self.drop(&format!("choice {mode}: a player offered is not on the pitch"));
                    return;
                }
                let mut cands = cands;
                cands.sort_by_key(|p| self.index(p));
                let declinable = d["minSelects"].as_i64().map_or(by_default, |n| n == 0);
                let subject = game.acting_player.player_id.as_deref().and_then(|p| self.index(p));
                let max = d["maxSelects"].as_i64().unwrap_or(1).max(1) as usize;
                self.choice = Some(PendingChoice { json, mode, skill, declinable, cands, cmd, home, state, subject, picked: Vec::new(), decided: false, left: None, max });
                return;
            }
        }
        if id == "apothecaryChoice" {
            use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
            let Some(DialogParameter::ApothecaryChoice(p)) = &game.dialog_parameter else { return };
            let (Some(pid), Some(old), Some(new)) = (p.player_id.clone(), p.player_state_old, p.player_state_new) else { return };
            let name = |si: Option<ffb_model::enums::SeriousInjuryKind>| si.and_then(|k| serde_json::to_string(&k).ok()).map(|s| s.trim_matches('"').to_string());
            let state = self.state(game);
            let x = json!({"state": old.0, "new": new.0, "si": name(p.serious_injury_old), "si_new": name(p.serious_injury_new), "player": self.index(&pid)});
            let shown = game.field_model.player_state(&pid).map_or(0, |s| s.base() as u32);
            self.apo = Some(PendingApo {
                json, home: Self::is_home(game, &pid), player: pid, cmd, state, x,
                old: (old.base() as u32, p.serious_injury_old), new: (new.base() as u32, p.serious_injury_new), shown, left: None,
            });
            return;
        }
        if id == "buyPrayersAndInducements" {
            let Some(home) = d["teamId"].as_str().map(|t| t == game.team_home.id) else { return };
            let state = self.state(game);
            self.buy = Some(PendingBuy { home, cmd, state, gold: d["availableGold"].as_i64().unwrap_or(0) as i32, before: Self::inducements(game, home), report: None, left: 8, game: game.clone() });
            return;
        }
        // yes/no questions that are not skill uses: read from the report of what followed
        let team_home = |team: Option<&str>| team.map(|t| t == game.team_home.id);
        if id == "useInducement" {
            self.induce_home = team_home(d["teamId"].as_str());
        }
        let simple: Option<(&'static str, Option<bool>, Value, Option<(FieldCoordinate, FieldCoordinate)>)> = match id {
            // try to intercept? asked of the coach of the other side than the thrower
            "interception" => Some(("intercept", d["throwerId"].as_str().map(|t| !Self::is_home(game, t)), json!({"player": Value::Null}), None)),
            // use an inducement now (a rock, the weather mage, the wizard)? one answer per type offered
            "useInducement" => {
                let types: Vec<&str> = d["inducementTypeArray"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                (!types.is_empty()).then(|| ("use_inducement", team_home(d["teamId"].as_str()), json!({"types": types, "player": Value::Null}), None))
            }
            // spend a bribe on the player sent off?
            "bribes" => Some(("bribe", team_home(d["teamId"].as_str()), json!({"player": d["playerIds"][0].as_str().and_then(|p| self.index(p))}), None)),
            // use Kick (halve the scatter)?
            "kickSkill" => {
                let c = |v: &Value| Some(FieldCoordinate::new(v[0].as_i64()? as i32, v[1].as_i64()? as i32));
                match (c(&d["ballCoordinate"]), c(&d["ballCoordinateWithKick"]), d["playerId"].as_str()) {
                    (Some(a), Some(b), Some(p)) if a != b => {
                        Some(("skill", Some(Self::is_home(game, p)), json!({"skill": "Kick", "min": 0, "player": self.index(p)}), Some((a, b))))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some((kind, home, x, kick)) = simple {
            let Some(home) = home else {
                self.drop(&format!("{kind}: side unknown"));
                return;
            };
            let state = self.state(game);
            self.dialog = Some(PendingDialog { json, kind, cmd, home, state, x, kick, waited: 0, seen: Vec::new() });
            return;
        }
        let Some((kind, home, mut x, subject)) = super::decision_record::dialog_question(game, d) else {
            let mode = d["playerChoiceMode"].as_str().map(|m| format!(" {m}")).unwrap_or_default();
            *self.counts.entry(format!("(dialog not extracted: {id}{mode})")).or_default() += 1;
            if std::env::var_os("FFB_DIALOG_DUMP").is_some() {
                eprintln!("DIALOG {}", d.to_string().chars().take(700).collect::<String>());
                self.dump_left = 3;
            }
            return;
        };
        let Some(home) = home else {
            self.drop(&format!("{kind}: side unknown"));
            return;
        };
        let state = self.state(game);
        x["player"] = json!(subject.as_deref().and_then(|p| self.index(p)));
        self.dialog = Some(PendingDialog { json, kind, cmd, home, state, x, kick: None, waited: 0, seen: Vec::new() });
    }

    /// What a team has of each inducement type.
    fn inducements(game: &Game, home: bool) -> BTreeMap<String, i32> {
        let td = if home { &game.turn_data_home } else { &game.turn_data_away };
        td.inducement_set.get_inducements().into_iter().map(|i| (i.type_id.clone(), i.value)).collect()
    }

    /// A "pick a player" dialog was answered: one yes/no skill question per player where the
    /// dialog stands for a skill, else one choice among the players offered (or none of them).
    fn choice_done(&mut self, c: PendingChoice) {
        if c.picked.is_empty() && !c.declinable {
            self.drop(&format!("choice {}: no report of the answer", c.mode));
            return;
        }
        if let (Some(skill), true) = (c.skill, c.declinable && (c.cands.len() == 1 || c.mode == "pickMeUp")) {
            for p in &c.cands {
                let x = json!({"skill": skill, "min": 0, "player": self.index(p)});
                self.write("skill", c.cmd, c.home, c.state.clone(), Value::Null, json!(c.picked.contains(p)), Some(("x", x)));
            }
            *self.counts.entry(format!("(skill: {})", c.mode)).or_default() += c.cands.len() as u64;
            return;
        }
        if matches!(c.mode, "charge" | "solidDefence") {
            // one pick at a time, by player index, then "no more" while there is room left
            let all = self.indexes(&c.cands);
            let mut chosen = self.indexes(&c.picked);
            chosen.sort_unstable();
            let mut done: Vec<usize> = Vec::new();
            for step in chosen.iter().copied().map(Some).chain(std::iter::once(None)) {
                let legal: Vec<usize> = all.iter().copied().filter(|i| !done.contains(i)).collect();
                if legal.is_empty() || done.len() >= c.max {
                    break;
                }
                let x = json!({"mode": c.mode, "player": Value::Null, "none": true, "picked": done, "room": c.max - done.len()});
                self.write("choose_player", c.cmd, c.home, c.state.clone(), json!(legal), json!(step), Some(("x", x)));
                if let Some(i) = step {
                    done.push(i);
                }
            }
            *self.counts.entry(format!("(choose_player: {}, {} picked)", c.mode, chosen.len().min(7))).or_default() += 1;
            return;
        }
        let legal = self.indexes(&c.cands);
        let y = c.picked.first().and_then(|p| self.index(p));
        let x = json!({"mode": c.mode, "player": c.subject, "none": c.declinable});
        *self.counts.entry(format!("(choose_player: {})", c.mode)).or_default() += 1;
        self.write("choose_player", c.cmd, c.home, c.state, json!(legal), json!(y), Some(("x", x)));
    }

    /// The star players and mercenaries a coach hired at the buy prompt `b`, in the order the game
    /// added them (`serverAddPlayer` after the dialog; Java adds the stars, then the mercenaries):
    /// (the hire, the gold it took). A mercenary with an extra skill is labelled as the hire of its
    /// position; the gold is what the coach paid. Err = why they cannot be told.
    fn hires(&self, b: &PendingBuy, game: &Game, stars: i32, mercs: i32) -> Result<Vec<(Hire, i32)>, &'static str> {
        use ffb_model::enums::{PlayerType, SkillId};
        use ffb_model::option::game_option_id::{INDUCEMENT_MERCENARIES_EXTRA_COST, INDUCEMENT_MERCENARIES_SKILL_COST};
        use ffb_model::option::util_game_option::get_int_option;
        let team = if b.home { &game.team_home } else { &game.team_away };
        let roster = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team).ok_or("the team has no roster")?;
        let mut out: Vec<(Hire, i32)> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for (cmd, id) in &self.added {
            if *cmd <= b.cmd || seen.contains(&id.as_str()) {
                continue;
            }
            let Some(p) = team.player(id) else { continue };
            seen.push(id);
            let Some(position) = roster.position(&p.position_id) else {
                if matches!(p.player_type, PlayerType::Star | PlayerType::Mercenary) {
                    return Err("a hired player's position is not on the roster");
                }
                continue;
            };
            match p.player_type {
                PlayerType::Star => out.push((Hire { position_id: p.position_id.clone(), star: true, cost: position.cost, partner: None }, position.cost)),
                PlayerType::Mercenary => {
                    let cost = position.cost + get_int_option(game, INDUCEMENT_MERCENARIES_EXTRA_COST);
                    let skilled = p.starting_skills.iter().chain(&p.extra_skills).any(|s| s.skill_id != SkillId::Loner && !position.skills.iter().any(|q| q.skill_id == s.skill_id));
                    let paid = cost + if skilled { get_int_option(game, INDUCEMENT_MERCENARIES_SKILL_COST) } else { 0 };
                    out.push((Hire { position_id: p.position_id.clone(), star: false, cost, partner: None }, paid));
                }
                _ => {}
            }
        }
        // stars first, as the engine hires them (a stable sort keeps the order within each kind)
        out.sort_by_key(|(h, _)| !h.star);
        let count = |star: bool| out.iter().filter(|(h, _)| h.star == star).count() as i32;
        if count(true) != stars {
            return Err("the star players added are not the number reported");
        }
        if count(false) != mercs {
            return Err("the mercenaries added are not the number reported");
        }
        // two stars that only come together are one hire (`Hire::partner`): the second joins the first
        use super::decision_record::{second_of_pair, star_partner};
        let seconds: Vec<String> = out
            .iter()
            .filter(|(h, _)| h.star && second_of_pair(&roster, &h.position_id))
            .filter(|(h, _)| star_partner(&roster, &h.position_id).is_some_and(|q| out.iter().any(|(o, _)| o.star && o.position_id == q.id)))
            .map(|(h, _)| h.position_id.clone())
            .collect();
        for second in seconds {
            let Some(at) = out.iter().position(|(h, _)| h.star && h.position_id == second) else { continue };
            let (h, paid) = out.remove(at);
            let Some(first) = star_partner(&roster, &second).and_then(|q| out.iter_mut().find(|(o, _)| o.star && o.position_id == q.id)) else { continue };
            first.0.cost += h.cost;
            first.0.partner = Some(h.position_id);
            first.1 += paid;
        }
        Ok(out)
    }

    /// The game a buy prompt was shown in, without the star players that have not been hired yet:
    /// a replay starts from its end-of-game teams, which hold every star hired later
    /// (`start_of_game` takes out the mercenaries and the raised players only), so the state would
    /// show the answer.
    fn before_hires(&self, b: &PendingBuy) -> Game {
        use ffb_model::enums::PlayerType;
        let mut game = b.game.clone();
        for home in [true, false] {
            let team = if home { &game.team_home } else { &game.team_away };
            let early: Vec<String> = team
                .players
                .iter()
                // (and the Riotous Rookies, who join after the purchases: they are no part of the
                // team yet and take none of its sixteen places)
                .filter(|p| matches!(p.player_type, PlayerType::Star | PlayerType::RiotousRookie) && !self.added.iter().any(|(cmd, id)| *cmd <= b.cmd && *id == p.id))
                .map(|p| p.id.clone())
                .collect();
            for id in early {
                game.field_model.remove_player(&id);
                let team = if home { &mut game.team_home } else { &mut game.team_away };
                team.players.retain(|p| p.id != id);
            }
        }
        game
    }

    /// The inducements a coach bought, as one decision per purchase and a last "done": the star
    /// players and mercenaries hired first, in the order the game added them, then the inducement
    /// types by name, since the replay does not tell their order. Every decision offers the types
    /// (`buy_options`) and the players (`hire_options`) the gold left still pays for.
    fn buy_done(&mut self, b: PendingBuy, game: &Game) {
        let Some((spent, stars, mercs)) = b.report else {
            self.drop("buy: no report of what was bought");
            return;
        };
        // FFB_DECISIONS_NO_HIRE: the records as they were before hires were labelled (a comparison run)
        let hires = if std::env::var_os("FFB_DECISIONS_NO_HIRE").is_some() { Err("switched off") } else { self.hires(&b, game, stars, mercs) };
        let team = if b.home { &game.team_home } else { &game.team_away };
        let after = Self::inducements(game, b.home);
        let types = ffb_model::factory::inducement_type_factory::all_types_in(ffb_model::enums::Rules::Bb2025);
        let price = |id: &str| types.iter().find(|t| t.id == id).and_then(|t| t.actual_cost_id(team)).map(|c| ffb_model::option::util_game_option::get_int_option(game, c));
        let mut list: Vec<(String, i32)> = Vec::new();
        let mut plain = 0;
        for (id, n) in &after {
            let more = n - b.before.get(id).copied().unwrap_or(0);
            if more <= 0 {
                continue;
            }
            let Some(cost) = price(id).filter(|c| *c > 0) else {
                *self.counts.entry(format!("(buy: {id} has no price, left out)")).or_default() += more as u64;
                continue;
            };
            plain += cost * more;
            for _ in 0..more {
                list.push((id.clone(), cost));
            }
            *self.counts.entry(format!("(buy: {id})")).or_default() += more as u64;
        }
        // what did not go to the inducement types: star players, mercenaries, prayers
        let other = spent - plain;
        if std::env::var_os("FFB_DIALOG_DUMP").is_some() {
            eprintln!("BUY gold={} spent={spent} stars={stars} mercs={mercs} plain={plain} list={list:?} before={:?} after={after:?} offer={:?} hires={hires:?}",
                b.gold, b.before, super::decision_record::buy_options(game, b.home, &BTreeMap::new(), b.gold));
        }
        let prayer = price("prayers").filter(|c| *c > 0);
        // the hires are labelled when the players added are the ones reported and their gold fits
        // what was spent (anything left over must be prayers)
        let mut hires = hires;
        if let Ok(h) = &hires {
            let left = other - h.iter().map(|(_, paid)| *paid).sum::<i32>();
            if left < 0 {
                hires = Err("the players hired cost more than the gold spent");
            } else if left > 0 && !h.is_empty() && !prayer.is_some_and(|c| left % c == 0) {
                hires = Err("gold spent that neither the players hired nor prayers explain");
            }
        }
        // `told`: the players hired are known. Else the records are written without them, as
        // before hires were labelled: their gold is taken off the budget first, nobody is offered.
        let (told, hired) = match hires {
            Ok(h) => (true, h),
            Err(why) => {
                if stars + mercs > 0 {
                    *self.counts.entry(format!("(buy: star players and mercenaries not labelled: {why})")).or_default() += (stars + mercs) as u64;
                }
                (false, Vec::new())
            }
        };
        let lost = |ex: &mut Self, why: &str| {
            ex.drop(why);
            if !hired.is_empty() {
                *ex.counts.entry(format!("(buy: star players and mercenaries lost with a dropped buy: {})", why.trim_start_matches("buy: "))).or_default() += hired.iter().map(|(h, _)| 1 + u64::from(h.partner.is_some())).sum::<u64>();
            }
        };
        // prayers are rolled at once and leave nothing in the set: with every star player and
        // mercenary accounted for, what else was spent went to them
        let mut other = other - hired.iter().map(|(_, paid)| *paid).sum::<i32>();
        if let (true, Some(cost)) = (other > 0 && (told || stars + mercs == 0), prayer) {
            if other % cost == 0 {
                for _ in 0..other / cost {
                    list.push(("prayers".into(), cost));
                }
                *self.counts.entry("(buy: prayers)".into()).or_default() += (other / cost) as u64;
                other = 0;
                list.sort();
            }
        }
        if other < 0 || (other > 0 && (told || stars + mercs == 0)) {
            lost(self, "buy: the purchases do not add up to the gold spent");
            return;
        }
        enum Step<'a> {
            Hire(&'a Hire, i32),
            Type(&'a String, i32),
            Done,
        }
        let mut gold = b.gold - other;
        let mut bought: BTreeMap<String, i32> = BTreeMap::new();
        // the team as the coach saw it, to which the players hired so far are added
        let mut work = told.then(|| self.before_hires(&b));
        // (roster line, its ids, state) where the record has its own; legal types; candidates; label; x
        type View = Option<(Value, Vec<String>, Value)>;
        let mut records: Vec<(View, Value, Vec<usize>, Value, Value)> = Vec::new();
        let steps = hired.iter().map(|(h, paid)| Step::Hire(h, *paid)).chain(list.iter().map(|(id, cost)| Step::Type(id, *cost))).chain(std::iter::once(Step::Done));
        for step in steps {
            let options = super::decision_record::buy_options(game, b.home, &bought, gold);
            let offers = work.as_ref().map_or_else(Vec::new, |w| super::decision_record::hire_options(w, b.home, gold));
            if options.is_empty() && offers.is_empty() {
                match step {
                    Step::Hire(..) => lost(self, "buy: a player hired was not on offer"),
                    Step::Type(..) => lost(self, "buy: a type bought was not on offer"),
                    Step::Done => {}
                }
                if !matches!(step, Step::Done) {
                    return;
                }
                break;
            }
            let prices: serde_json::Map<String, Value> = options.iter().map(|(id, c)| (id.clone(), json!(c))).collect();
            let mut x = json!({"gold": gold, "bought": bought, "prices": prices, "ctx": super::decision_record::buy_context(game, b.home)});
            let legal = json!(options.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
            let (view, indexes): (View, Vec<usize>) = match work.as_ref() {
                Some(w) => {
                    let (line, ids, state, indexes) = super::decision_record::market(w, b.home, &offers);
                    (Some((line, ids, state)), indexes)
                }
                None => (None, Vec::new()),
            };
            if !offers.is_empty() {
                x["hire_cost"] = json!(offers.iter().map(|h| h.cost).collect::<Vec<_>>());
            }
            match step {
                Step::Hire(h, paid) => {
                    let Some(j) = offers.iter().position(|o| o == h).filter(|j| *j < indexes.len()) else {
                        if std::env::var_os("FFB_DIALOG_DUMP").is_some() {
                            let players = work.as_ref().map(|w| if b.home { &w.team_home } else { &w.team_away }).map(|t| t.players.iter().map(|p| format!("{}:{:?}:{}", p.nr, p.player_type, p.recovering_injury.is_some())).collect::<Vec<_>>());
                            eprintln!("NOT ON OFFER {h:?} gold={gold} offers={offers:?} team={players:?}");
                        }
                        lost(self, "buy: a player hired was not on offer");
                        return;
                    };
                    records.push((view, legal, indexes.clone(), json!({"hire": indexes[j]}), x));
                    gold -= paid;
                    if let Some(w) = work.as_mut() {
                        super::decision_record::hire(w, b.home, h);
                    }
                }
                Step::Type(id, cost) => {
                    if !options.iter().any(|(o, _)| o == id) {
                        lost(self, "buy: a type bought was not on offer");
                        return;
                    }
                    records.push((view, legal, indexes, json!(id), x));
                    *bought.entry(id.clone()).or_insert(0) += 1;
                    gold -= cost;
                }
                Step::Done => records.push((view, legal, indexes, json!("done"), x)),
            }
        }
        if list.is_empty() && hired.is_empty() {
            *self.counts.entry("(buy: nothing bought)".into()).or_default() += 1;
        }
        for (h, paid) in &hired {
            *self.counts.entry(if h.star { "(buy: star player hired)" } else { "(buy: mercenary hired)" }.into()).or_default() += 1 + u64::from(h.partner.is_some());
            if h.partner.is_some() {
                *self.counts.entry("(buy: two stars that come together, one decision)".into()).or_default() += 1;
            }
            if *paid != h.cost {
                *self.counts.entry("(buy: mercenary hired with an extra skill, labelled without it)".into()).or_default() += 1;
            }
        }
        for (view, legal, indexes, y, x) in records {
            // a record with players for hire has its own roster line: the team and the candidates
            let state = match view {
                Some((line, ids, state)) => {
                    if ids != self.roster {
                        self.roster = ids;
                        self.lines.push(line.to_string());
                    }
                    state
                }
                None => b.state.clone(),
            };
            if !indexes.is_empty() {
                *self.counts.entry("(buy: decisions that offer players for hire)".into()).or_default() += 1;
            }
            let mut extra = vec![("x", x)];
            if !indexes.is_empty() {
                extra.push(("hire", json!(indexes)));
            }
            self.write_x("buy", b.cmd, b.home, state, legal, y, extra);
        }
        if told {
            // back to the roster of the game as it is now
            self.sync_roster(game);
        }
    }

    /// The dialog was answered: write the decision. `game` is the game once the dialog is gone.
    fn dialog_answered(&mut self, p: PendingDialog, game: &Game) {
        let has = |id: &str| p.seen.iter().any(|s| s.0 == id);
        if p.kind == "use_inducement" {
            let types: Vec<String> = p.x["types"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()).unwrap_or_default();
            for t in types {
                let used = match t.as_str() {
                    "throwARock" => has("THROW_AT_PLAYER"),
                    // the wizard is used by answering the spell dialog that comes next
                    "wizard" => has("WIZARD_USE") || matches!(game.dialog_parameter, Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::WizardSpell(_))),
                    "weatherMage" => has("WEATHER_MAGE_ROLL"),
                    _ => {
                        self.drop(&format!("use_inducement: {t} has no report to read"));
                        continue;
                    }
                };
                *self.counts.entry(format!("(use_inducement: {t} {})", if used { "used" } else { "kept" })).or_default() += 1;
                self.write("use_inducement", p.cmd, p.home, p.state.clone(), Value::Null, json!(used), Some(("x", json!({"type": t, "player": Value::Null}))));
            }
            return;
        }
        let y = match p.kind {
            "intercept" => json!(has("INTERCEPTION_ROLL")),
            "bribe" => json!(has("BRIBES_ROLL")),
            "skill" if p.kick.is_some() => {
                let (plain_at, kicked_at) = p.kick.expect("checked");
                match game.field_model.ball_coordinate {
                    Some(c) if c == kicked_at => json!(true),
                    Some(c) if c == plain_at => json!(false),
                    _ => {
                        self.drop("skill: Kick, the ball is at neither square");
                        return;
                    }
                }
            }
            "reroll" => match p.seen.iter().find(|s| s.0 == "RE_ROLL" || s.0 == "BLOCK_RE_ROLL") {
                Some((_, source, _, _)) => json!(if source.as_deref().is_none_or(|s| plain(s) == "teamreroll") { "team" } else { "other" }),
                None => json!("no"),
            },
            "skill" => {
                let skill = plain(p.x["skill"].as_str().unwrap_or(""));
                match p.seen.iter().find(|s| s.0 == "SKILL_USE" && s.2.as_deref().is_some_and(|n| plain(n) == skill)) {
                    Some(s) => json!(s.3),
                    // Java reports Stand Firm only when it is used (StandFirmBehaviour)
                    None if skill == "standfirm" => json!(false),
                    // Side Step is not reported as a skill use: the push that follows says
                    // whether the pushed player's coach chose the square
                    None if skill == "sidestep" => match p.seen.iter().find(|s| s.0 == "PUSHBACK") {
                        Some(s) => json!(s.3),
                        None => {
                            self.drop("skill: no push reported after the Side Step question");
                            return;
                        }
                    },
                    // skills that are not reported as used: read from what followed.
                    // a re-roll made with the skill (Pass, ...)
                    None if p.seen.iter().any(|s| s.0 == "RE_ROLL" && s.1.as_deref().is_some_and(|n| plain(n) == skill)) => json!(true),
                    None if skill == "pass" => json!(false),
                    None if skill == "grab" => match p.seen.iter().find(|s| s.0 == "PUSHBACK") {
                        Some(s) => json!(s.1.as_deref() == Some("grab")),
                        None => {
                            self.drop("skill: no push reported after the Grab question");
                            return;
                        }
                    },
                    None if skill == "pickup" => json!(has("PICK_UP_ROLL")),
                    None if skill == "swoop" => json!(has("SWOOP_PLAYER") || has("SWOOP_DIRECTION_ROLL")),
                    None if skill == "saboteur" => json!(has("SABOTEUR_ROLL")),
                    // an accepted Dump-Off opens the pass of the player being blitzed
                    None if skill == "dumpoff" => json!(has("PASS_ROLL") || (!game.turn_mode_null && game.turn_mode == TurnMode::DumpOff)),
                    None => {
                        if std::env::var_os("FFB_DIALOG_DUMP").is_some() {
                            eprintln!("SKILLDROP {} seen={:?} dialog={}", p.x["skill"].as_str().unwrap_or("?"), p.seen.iter().map(|s| (s.0.as_str(), s.2.as_deref(), s.3)).collect::<Vec<_>>(), p.json.chars().take(300).collect::<String>());
                        }
                        self.drop(&format!("skill: no report of the answer ({})", p.x["skill"].as_str().unwrap_or("?")));
                        return;
                    }
                }
            }
            "apothecary" => json!(has("APOTHECARY_ROLL") || has("APOTHECARY_CHOICE")),
            "argue" => json!(has("ARGUE_THE_CALL")),
            "receive" => match p.seen.iter().find(|s| s.0 == "RECEIVE_CHOICE") {
                Some(s) => json!(s.3),
                None => {
                    self.drop("receive: no report of the answer");
                    return;
                }
            },
            _ => return,
        };
        self.write(p.kind, p.cmd, p.home, p.state, Value::Null, y, Some(("x", p.x)));
    }

    fn reach(game: &Game, id: &str) -> Vec<Reach> {
        game.player(id).map_or_else(Vec::new, |p| super::decision_record::reach_in_mode(game, reach_of(game, &game.acting_player, p)))
    }

    fn reach_json(legal: &[Reach]) -> Value {
        reach_json(legal)
    }

    fn flush_segment(&mut self) {
        let Some(seg) = self.seg.take() else { return };
        // a stretch without a roll: the safest route to its end has no roll either and is at most
        // as long as what the coach walked, so "safest route" replays it or better
        if seg.legal.iter().any(|r| r.at == seg.end && r.safe.prob >= 1.0 - 1e-9) {
            let legal = Self::reach_json(&seg.legal);
            let y = json!({"to": [seg.end.x, seg.end.y], "risky": false, "short": false});
            self.write_x("move", seg.cmd, seg.home, seg.state, legal, y, seg.alts);
        } else {
            self.drop("move: target not reachable");
        }
    }

    /// A step that needs a roll: leaving a tackle zone, rushing, picking up the ball, jumping.
    fn risky_step(game: &Game, id: &str, from: FieldCoordinate, to: FieldCoordinate) -> bool {
        let Some(p) = game.player(id) else { return true };
        if (from.x - to.x).abs() > 1 || (from.y - to.y).abs() > 1 {
            return true;
        }
        if game.acting_player.current_move >= p.movement_with_modifiers() {
            return true;
        }
        let fm = &game.field_model;
        // `ball_moving` is the engine's "nobody holds it": a ball lying on the pitch has it set
        if fm.ball_coordinate == Some(to) && fm.ball_in_play && fm.ball_moving {
            return true;
        }
        let home = Self::is_home(game, id);
        let opponents = if home { &game.team_away } else { &game.team_home };
        opponents.players.iter().any(|o| {
            matches!((fm.player_coordinate(&o.id), fm.player_state(&o.id)), (Some(c), Some(s)) if adjacent(c, from) && s.has_tacklezones())
        })
    }

    fn report(&mut self, cmd: usize, game: &Game, report: &ReplayReport) -> R<()> {
        match report.id {
            "PLAYER_ACTION" => {
                self.push = None;
                let pid = report.string("actingPlayerId")?;
                let action = report.enum_constant("playerAction", java_names::PLAYER_ACTION)?;
                let (Some(pid), Some(action)) = (pid, action) else { return Ok(()) };
                if game.acting_player.player_id.as_deref() == Some(pid.as_str()) {
                    // the running activation changes its action (blitz move -> blitz, ...)
                    self.act_action = Some(action.to_string());
                    return Ok(());
                }
                self.act_action = Some(action.to_string());
                self.act_auto_end = false;
                if !game.turn_mode_null && action == "THROW_BOMB" && matches!(game.turn_mode, TurnMode::BombHome | TurnMode::BombAway | TurnMode::BombHomeBlitz | TurnMode::BombAwayBlitz) {
                    // a caught bomb is thrown on: its square is the decision (written at the throw)
                    let mut state = self.state(game);
                    if let Some(i) = self.index(&pid) {
                        state["acting"] = super::decision_record::acting_json(i, "ThrowBomb");
                        state["defender"] = Value::Null;
                        self.bomb = Some((pid.clone(), cmd, Self::is_home(game, &pid), state));
                        *self.counts.entry("(throw_target: a caught bomb thrown on)".into()).or_default() += 1;
                    }
                    return Ok(());
                }
                if game.turn_mode_null || !matches!(game.turn_mode, TurnMode::Regular | TurnMode::Blitz | TurnMode::KickoffReturn | TurnMode::PassBlock) {
                    self.drop(&format!("turn: outside a regular turn ({} {action})", if game.turn_mode_null { "null" } else { game.turn_mode.name() }));
                    return Ok(());
                }
                if Self::is_home(game, &pid) != game.home_playing {
                    self.drop("turn: player of the other side");
                    return Ok(());
                }
                let Some(i) = self.index(&pid).or_else(|| {
                    self.sync_roster(game);
                    self.index(&pid)
                }) else {
                    return Ok(());
                };
                let options = self.turn_options(game);
                let cat = category(action);
                if cat != "OTHER" && cat != "STAND_UP" && !options.iter().any(|(p, cats)| *p == i && cats.contains(&cat)) {
                    if std::env::var_os("FFB_DROP_TRACE").is_some() {
                        let p = game.player(&pid);
                        eprintln!(
                            "DROP {cat} cmd={cmd} rules={:?} state={:#x} mode={:?} at={:?} skills={:?} used={:?} td(blitz={} pass={} ttm={} ktm={} bomb={}) opts={:?}",
                            game.rules,
                            game.field_model.player_state(&pid).map_or(0, |s| s.0),
                            game.turn_mode,
                            game.field_model.player_coordinate(&pid),
                            p.map(|p| p.all_skill_ids().collect::<Vec<_>>()),
                            p.map(|p| p.used_skills.clone()),
                            game.turn_data().blitz_used, game.turn_data().pass_used, game.turn_data().ttm_used, game.turn_data().ktm_used, game.turn_data().bomb_used,
                            options.iter().find(|(o, _)| *o == i).map(|(_, c)| c.clone()),
                        );
                    }
                    self.drop(&format!("turn: {cat} not in the legal set"));
                    return Ok(());
                }
                let state = self.state(game);
                // A blitz names its target when it is declared; the replay does not say which, so
                // the declaration is written when the block is thrown, with the opponent blocked
                // as its label. The state is the one at the declaration, with the blitzer as the
                // acting player (the model agent asks the question in the same shape).
                self.blitz_decl = None;
                if cat == "BLITZ" {
                    let home = game.home_playing;
                    let legal: Vec<usize> = ordered(game)
                        .into_iter()
                        .enumerate()
                        .filter(|(_, (p, p_home))| {
                            *p_home != home
                                && matches!((game.field_model.player_coordinate(&p.id), game.field_model.player_state(&p.id)),
                                    (Some(c), Some(s)) if on_pitch(c) && matches!(s.base(), 0x01 | 0x02 | 0x0c))
                        })
                        .map(|(k, _)| k)
                        .collect();
                    let mut decl_state = state.clone();
                    decl_state["acting"] = json!({"p": i, "action": "Blitz", "move": 0, "gfi": false, "standing_up": false,
                        "jumping": false, "has_moved": false, "has_blocked": false, "has_passed": false, "has_fouled": false});
                    decl_state["defender"] = Value::Null;
                    self.blitz_decl = Some(BlitzDecl { attacker: pid.clone(), cmd, home, state: decl_state, legal });
                }
                self.special = None;
                self.multi = None;
                self.bomb = None;
                if matches!(cat, "STAB" | "VOMIT" | "FIRE" | "CHAINSAW" | "CHOMP" | "MULTI" | "BOMB") {
                    if let Some(at) = game.field_model.player_coordinate(&pid) {
                        use super::decision_record::{acting_json, chomp_targets};
                        let name = match cat {
                            "CHOMP" => "Chomp",
                            "MULTI" => "MultipleBlock",
                            "BOMB" => "ThrowBomb",
                            other => other,
                        };
                        let mut decl_state = state.clone();
                        decl_state["acting"] = acting_json(i, name);
                        decl_state["defender"] = Value::Null;
                        let home = game.home_playing;
                        match cat {
                            "BOMB" => self.bomb = Some((pid.clone(), cmd, home, decl_state)),
                            "MULTI" => {
                                let legal = self.block_targets(game, &pid, at);
                                self.multi = Some(MultiDecl { attacker: pid.clone(), cmd, home, state: decl_state, legal, picked: Vec::new() });
                            }
                            "CHOMP" => {
                                let legal = self.indexes(&chomp_targets(game, &pid, at));
                                self.special = Some((pid.clone(), cmd, home, decl_state, legal));
                            }
                            _ => self.special = Some((pid.clone(), cmd, home, decl_state, self.block_targets(game, &pid, at))),
                        }
                    }
                }
                self.write("turn", cmd, game.home_playing, state, Self::turn_legal(&options), json!({"p": i, "a": cat, "raw": action}), None);
            }
            "KICKOFF_SCATTER" => {
                // the kick: the square aimed at is where the ball came down, less the scatter
                let (end, direction, distance) = report.scatter()?;
                let step = match direction {
                    Some("NORTH") => (0, -1),
                    Some("NORTHEAST") => (1, -1),
                    Some("EAST") => (1, 0),
                    Some("SOUTHEAST") => (1, 1),
                    Some("SOUTH") => (0, 1),
                    Some("SOUTHWEST") => (-1, 1),
                    Some("WEST") => (-1, 0),
                    Some("NORTHWEST") => (-1, -1),
                    _ => return Ok(()),
                };
                let Some(to) = end.map(|e| FieldCoordinate::new(e.x - step.0 * distance, e.y - step.1 * distance)).filter(|c| on_pitch(*c)) else {
                    self.drop("kick: target not on the pitch");
                    return Ok(());
                };
                let home = to.x >= 13; // kicked into the away half: the home team kicks
                let mut state = self.state(game);
                state["ball"] = Value::Null;
                self.write("kick", cmd, home, state, Value::Null, json!([to.x, to.y]), None);
            }
            "TURN_END" => {
                if game.turn_mode_null || game.turn_mode != TurnMode::Regular || game.turnover {
                    return Ok(());
                }
                if report.string("playerIdTouchdown")?.is_some() {
                    return Ok(());
                }
                let options = self.turn_options(game);
                let state = self.state(game);
                self.write("turn", cmd, game.home_playing, state, Self::turn_legal(&options), json!({"end": true}), None);
            }
            "BLOCK" => {
                let Some(def) = report.defender_id()? else { return Ok(()) };
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                if self.special.as_ref().is_some_and(|s| s.0 == att) {
                    return Ok(()); // a special block: its target is written from the defender (post)
                }
                if self.act_action.as_deref() == Some("MULTIPLE_BLOCK") {
                    return Ok(()); // its two targets are written from the players marked (post)
                }
                let Some(at) = game.field_model.player_coordinate(&att) else { return Ok(()) };
                let legal = self.block_targets(game, &att, at);
                match self.index(&def) {
                    Some(d) if legal.contains(&d) => {
                        let state = self.state(game);
                        let blitz = self.act_action.as_deref().is_some_and(|a| a.starts_with("BLITZ"));
                        if blitz {
                            // the declaration, now that its target is known ...
                            if let Some(decl) = self.blitz_decl.take().filter(|b| b.attacker == att && b.legal.contains(&d)) {
                                self.write_x("block_target", decl.cmd, decl.home, decl.state, json!(decl.legal), json!(d), vec![("decl", json!(true))]);
                            }
                            // ... and the block itself: one of the blitzer's move decisions, taken
                            // instead of moving on, in the state before the block began
                            let Some(base) = self.before_act(&att, game, "blitz block") else { return Ok(()) };
                            let targets = base.field_model.player_coordinate(&att).map_or_else(Vec::new, |c| self.block_targets(&base, &att, c));
                            if !targets.contains(&d) {
                                self.drop("blitz block: target not adjacent before the act");
                                return Ok(());
                            }
                            let state = self.act_state(&base, true);
                            let reach = Self::reach_json(&Self::reach(&base, &att));
                            self.write_x("move", cmd, Self::is_home(game, &att), state, reach, json!({"block": d}), vec![("bt", json!(targets))]);
                        } else {
                            self.write("block_target", cmd, Self::is_home(game, &att), state, json!(legal), json!(d), None);
                        }
                    }
                    _ => self.drop("block_target: not adjacent"),
                }
            }
            "BLOCK_CHOICE" => {
                let (Some(roll), chosen, nr) = (report.int_array("blockRoll")?, report.int("diceIndex")?, report.int("nrOfDice")?) else {
                    return Ok(());
                };
                if roll.is_empty() || chosen < 0 || chosen as usize >= roll.len() {
                    return Ok(());
                }
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                let att_home = Self::is_home(game, &att);
                let own = nr >= 0;
                let defender = report.defender_id()?.and_then(|d| self.index(&d));
                let state = self.state(game);
                let extra = json!({"dice": roll, "own": own, "defender": defender});
                self.write("block_die", cmd, if own { att_home } else { !att_home }, state.clone(), json!(roll.len()), json!(chosen), Some(("x", extra)));
                // the push square and the follow-up are read from what moves in the next syncs
                self.push = None;
                self.follow = None;
                let fm = &game.field_model;
                if let Some(def) = report.defender_id()? {
                    if let (Some(ac), Some(dc)) = (fm.player_coordinate(&att), fm.player_coordinate(&def)) {
                        if adjacent(ac, dc) {
                            let (dx, dy) = (dc.x - ac.x, dc.y - ac.y);
                            let dirs: [(i32, i32); 3] = if dx != 0 && dy != 0 {
                                [(dx, dy), (dx, 0), (0, dy)]
                            } else if dx != 0 {
                                [(dx, -1), (dx, 0), (dx, 1)]
                            } else {
                                [(-1, dy), (0, dy), (1, dy)]
                            };
                            let squares: Vec<FieldCoordinate> = dirs.iter().map(|(x, y)| FieldCoordinate::new(dc.x + x, dc.y + y)).collect();
                            let free: Vec<FieldCoordinate> = squares.iter().copied().filter(|c| on_pitch(*c) && fm.player_at(*c).is_none()).collect();
                            let legal = if free.is_empty() { squares.into_iter().filter(|c| on_pitch(*c)).collect() } else { free };
                            let around: Vec<FieldCoordinate> = (-1..=1)
                                .flat_map(|x| (-1..=1).map(move |y| (x, y)))
                                .filter(|d| *d != (0, 0))
                                .map(|(x, y)| FieldCoordinate::new(dc.x + x, dc.y + y))
                                .filter(|c| on_pitch(*c) && fm.player_at(*c).is_none())
                                .collect();
                            self.push = Some(PendingPush { attacker: att, att_from: ac, defender: def, from: dc, legal, free: around, mode: None, cmd, home: att_home, state, syncs: 6 });
                        }
                    }
                }
            }
            "HAND_OVER" | "FOUL" => {
                self.act_auto_end = true;
                let hand_over = report.id == "HAND_OVER";
                let target = if hand_over { report.string("catcherId")? } else { report.defender_id()? };
                let (Some(target), Some(att)) = (target, game.acting_player.player_id.clone()) else { return Ok(()) };
                let (kind, key, what) = if hand_over { ("handoff_target", "ht", "handoff") } else { ("foul_target", "ft", "foul") };
                // one of the player's move decisions: giving the ball / fouling now, instead of
                // moving on, in the state before the act began
                let Some(base) = self.before_act(&att, game, what) else { return Ok(()) };
                let Some(at) = base.field_model.player_coordinate(&att) else { return Ok(()) };
                let home = Self::is_home(game, &att);
                let legal = self.neighbours(&base, &att, at, hand_over);
                match self.index(&target) {
                    Some(t) if legal.contains(&t) => {
                        let state = self.act_state(&base, false);
                        let reach = Self::reach_json(&Self::reach(&base, &att));
                        self.write_x("move", cmd, home, state, reach, json!({ what: t }), vec![(key, json!(legal))]);
                    }
                    _ => self.drop(&format!("{kind}: not adjacent")),
                }
            }
            "HYPNOTIC_GAZE_ROLL" => {
                self.act_auto_end = true;
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                let Some(victim) = game.defender_id.clone() else {
                    self.drop("gaze: no victim named");
                    return Ok(());
                };
                // one of the gazer's move decisions: gazing now, instead of moving on
                let Some(base) = self.before_act(&att, game, "gaze") else { return Ok(()) };
                let Some(at) = base.field_model.player_coordinate(&att) else { return Ok(()) };
                let legal = self.block_targets(&base, &att, at);
                match self.index(&victim) {
                    Some(t) if legal.contains(&t) => {
                        let state = self.act_state(&base, false);
                        let reach = Self::reach_json(&Self::reach(&base, &att));
                        self.write_x("move", cmd, Self::is_home(game, &att), state, reach, json!({"gaze": t}), vec![("gt", json!(legal))]);
                    }
                    _ => self.drop("gaze: victim not adjacent"),
                }
            }
            "COIN_THROW" => {
                // the call of the coin toss, by the side the game has playing at that moment (the
                // one the engine asks)
                let heads = report.boolean("coinChoiceHeads")?;
                let state = self.state(game);
                self.write("coin", cmd, game.home_playing, state, Value::Null, json!(heads), None);
            }
            "PUSHBACK" => {
                let (defender, mode) = (report.defender_id()?, report.string("pushbackMode")?);
                if let (Some(p), Some(d)) = (self.push.as_mut(), defender) {
                    if p.defender == d && p.mode.is_none() {
                        p.mode = mode;
                    }
                }
            }
            "THROW_TEAM_MATE_ROLL" | "KICK_TEAM_MATE_ROLL" => {
                use super::decision_record::{squares_json, throw_squares, throwable_mates};
                let first = !self.act_auto_end;
                self.act_auto_end = true;
                if !first || report.skill_roll.as_ref().is_some_and(|r| r.re_rolled) {
                    return Ok(()); // the re-roll of a throw already written
                }
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                let kicked = report.id == "KICK_TEAM_MATE_ROLL" || report.boolean("kicked").unwrap_or(false);
                let Some(mate) = report.string("thrownPlayerId")? else { return Ok(()) };
                let home = Self::is_home(game, &att);
                // picking the team-mate up: one of the thrower's move decisions, taken instead of
                // moving on, in the state before the act began
                let Some(base) = self.before_act(&att, game, "throw team-mate") else { return Ok(()) };
                let legal = self.indexes(&throwable_mates(&base, &att, kicked));
                let Some(m) = self.index(&mate).filter(|m| legal.contains(m)) else {
                    self.drop("throw team-mate: the team-mate was not next to the thrower");
                    return Ok(());
                };
                let state = self.act_state(&base, false);
                let reach = Self::reach_json(&Self::reach(&base, &att));
                self.write_x("move", cmd, home, state, reach, json!({"mate": m}), vec![("mt", json!(legal))]);
                // ... and the square it is thrown at, with the team-mate in hand
                let (Some(from), Some(to)) = (game.field_model.player_coordinate(&att), game.pass_coordinate) else {
                    self.drop("throw_target: no pass coordinate (team-mate)");
                    return Ok(());
                };
                let squares = throw_squares(game, from, true);
                if !squares.contains(&to) {
                    self.drop("throw_target: square out of range (team-mate)");
                    return Ok(());
                }
                let mut state = self.state(game);
                state["defender"] = json!(m);
                self.write("throw_target", cmd, home, state, squares_json(&squares), json!([to.x, to.y]), Some(("x", json!({"player": m}))));
            }
            "PUNT_DIRECTION_ROLL" => {
                use ffb_mechanics::throw_in_mechanic::ThrowInMechanic as _;
                let first = !self.act_auto_end;
                self.act_auto_end = true;
                if !first {
                    return Ok(()); // the re-roll of a punt already written
                }
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                let (Some(direction), roll) = (report.enum_constant("direction", java_names::DIRECTION)?, report.int("directionRoll")?) else {
                    self.drop("punt: no direction (into the crowd)");
                    return Ok(());
                };
                // the replay holds the direction rolled, not the square aimed at: it is the one
                // orthogonal neighbour whose template gives that direction on that roll
                let Some(base) = self.before_act(&att, game, "punt") else { return Ok(()) };
                let Some(at) = base.field_model.player_coordinate(&att) else { return Ok(()) };
                let squares = super::decision_record::punt_squares(at);
                let mechanic = ffb_mechanics::bb2025::throw_in_mechanic::ThrowInMechanic::new();
                let aimed: Vec<FieldCoordinate> = squares
                    .iter()
                    .copied()
                    .filter(|sq| {
                        at.direction_to(*sq).is_some_and(|b| {
                            format!("{:?}", mechanic.interpret_throw_in_direction_roll_with_template(b, roll)).to_uppercase() == direction
                        })
                    })
                    .collect();
                if aimed.len() != 1 {
                    self.drop("punt: the square aimed at cannot be told from the roll");
                    return Ok(());
                }
                let state = self.act_state(&base, false);
                let reach = Self::reach_json(&Self::reach(&base, &att));
                let pt = super::decision_record::squares_json(&squares);
                self.write_x("move", cmd, Self::is_home(game, &att), state, reach, json!({"pass": [aimed[0].x, aimed[0].y]}), vec![("pt", pt)]);
            }
            "PASS_ROLL" if !game.turn_mode_null && game.turn_mode == TurnMode::DumpOff => {
                // the quick pass of a player being blitzed: where it is thrown
                let (Some(thrower), Some(to)) = (report.string("playerId")?, game.pass_coordinate) else {
                    self.drop("throw_target: no thrower or square (dump-off)");
                    return Ok(());
                };
                let fm = &game.field_model;
                let squares: Vec<FieldCoordinate> = ffb_engine::legal_actions::dump_off_receivers(game, &thrower).iter().filter_map(|p| fm.player_coordinate(p)).collect();
                let mut state = self.state(game);
                match self.index(&thrower) {
                    Some(i) if squares.contains(&to) => {
                        state["acting"] = super::decision_record::acting_json(i, "Pass");
                        *self.counts.entry("(throw_target: dump-off)".into()).or_default() += 1;
                        self.write("throw_target", cmd, Self::is_home(game, &thrower), state, super::decision_record::squares_json(&squares), json!([to.x, to.y]), Some(("x", json!({"player": i}))));
                    }
                    _ => self.drop("throw_target: dump-off not thrown to a team-mate in range"),
                }
            }
            "PASS_ROLL" => {
                self.act_auto_end = true;
                let Some(att) = game.acting_player.player_id.clone() else { return Ok(()) };
                if self.act_action.as_deref() == Some("THROW_BOMB") {
                    // the bomb: its square, asked for when it is declared
                    let Some((_, bcmd, home, state)) = self.bomb.take().filter(|b| b.0 == att) else { return Ok(()) };
                    let (Some(from), Some(to)) = (game.field_model.player_coordinate(&att), game.pass_coordinate) else {
                        self.drop("throw_target: no pass coordinate (bomb)");
                        return Ok(());
                    };
                    let squares = super::decision_record::throw_squares(game, from, false);
                    if !squares.contains(&to) {
                        self.drop("throw_target: square out of range (bomb)");
                        return Ok(());
                    }
                    self.write("throw_target", bcmd, home, state, super::decision_record::squares_json(&squares), json!([to.x, to.y]), None);
                    return Ok(());
                }
                if self.act_action.as_deref().is_some_and(|a| a != "PASS" && a != "PASS_MOVE") {
                    return Ok(()); // hail mary and the star players' throws
                }
                match game.pass_coordinate {
                    Some(t) if on_pitch(t) => {
                        // one of the thrower's move decisions: throwing now, instead of moving on,
                        // in the state before the throw began. The squares offered are the
                        // team-mates' and the one thrown to.
                        let Some(base) = self.before_act(&att, game, "pass") else { return Ok(()) };
                        let state = self.act_state(&base, false);
                        let mut squares = Self::receivers(&base, &att);
                        if !squares.contains(&t) {
                            squares.push(t);
                        }
                        let pt = Value::Array(squares.iter().map(|c| json!([c.x, c.y])).collect());
                        let reach = Self::reach_json(&Self::reach(&base, &att));
                        self.write_x("move", cmd, Self::is_home(game, &att), state, reach, json!({"pass": [t.x, t.y]}), vec![("pt", pt)]);
                    }
                    _ => self.drop("pass_target: no pass coordinate"),
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The acting player's activation ended between `prev` and `game`: was stopping a choice?
    fn end_of_activation(&mut self, cmd: usize, prev: &Game, game: &Game) {
        let Some(id) = prev.acting_player.player_id.clone() else { return };
        let action = self.act_action.clone().unwrap_or_default();
        if !is_move_action(&action) || self.act_auto_end || game.turnover || prev.acting_player.has_passed || prev.acting_player.has_fouled {
            return;
        }
        if prev.turn_mode_null || !matches!(prev.turn_mode, TurnMode::Regular | TurnMode::Blitz | TurnMode::KickoffReturn | TurnMode::PassBlock) {
            return;
        }
        if matches!(prev.acting_player.player_action, Some(PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate | PlayerAction::Punt)) {
            return; // a team-mate in hand or a punt under way: what ends it is not a choice to stop
        }
        let fm = &game.field_model;
        let Some(at) = fm.player_coordinate(&id) else { return };
        if fm.player_state(&id).is_none_or(|s| s.base() != PS_STANDING) || !on_pitch(at) {
            return; // fell over: not a choice
        }
        let home = Self::is_home(prev, &id);
        if fm.ball_coordinate == Some(at) && at.x == if home { 25 } else { 0 } {
            return; // touchdown
        }
        let legal = Self::reach(prev, &id);
        if legal.is_empty() {
            return;
        }
        let state = self.state(prev);
        let alts = self.alts(prev, &id);
        self.write_x("move", cmd, home, state, Self::reach_json(&legal), json!({"end": true}), alts);
    }
}

impl Extractor {
    /// The keywords a player has got even with so far.
    fn hatreds(game: &Game, id: &str) -> Vec<String> {
        let result = if Self::is_home(game, id) { &game.game_result.home } else { &game.game_result.away };
        result.player_result(id).map_or_else(Vec::new, |r| r.gained_hatred.iter().map(|k| k.get_name().to_string()).collect())
    }

    /// A dialog that asks for one of a list (kind `pick`): the MVP nominations, the player of a
    /// prayer, who is awarded a touchdown, a skill, a position to raise, a keyword to get even
    /// with, the weather mage's weather, a wizard's spell. True when the dialog is one of them.
    fn pick_shown(&mut self, cmd: usize, game: &Game, d: &Value, id: &str, json: &str) -> bool {
        let strings = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
        let team_home = |team: Option<&str>| team.map(|t| t == game.team_home.id);
        let of_player = |p: Option<&str>| p.filter(|p| game.player(p).is_some()).map(|p| Self::is_home(game, p));
        let (what, home, players, names, subject, take): (&'static str, Option<bool>, Vec<String>, Vec<String>, Option<String>, usize) = match id {
            "playerChoice" => {
                let Some(what) = super::decision_record::pick_mode(d["playerChoiceMode"].as_str().unwrap_or("")) else { return false };
                let take = d["maxSelects"].as_i64().unwrap_or(1).max(1) as usize;
                (what, team_home(d["teamId"].as_str()), strings(&d["playerIds"]), Vec::new(), None, take)
            }
            "selectSkill" => {
                let p = d["playerId"].as_str();
                ("skill", of_player(p), Vec::new(), strings(&d["skillArray"]), p.map(str::to_string), 1)
            }
            "selectKeyword" => {
                let p = d["playerId"].as_str();
                ("keyword", of_player(p), Vec::new(), strings(&d["keywords"]), p.map(str::to_string), 1)
            }
            "selectPosition" => {
                let home = team_home(d["teamId"].as_str());
                let roster = home.and_then(|h| if h { game.team_home.roster.as_ref() } else { game.team_away.roster.as_ref() });
                let names = strings(&d["positionIds"]).into_iter().map(|id| roster.and_then(|r| r.position(&id)).map_or(id.clone(), |p| p.name.clone())).collect();
                ("position", home, Vec::new(), names, None, 1)
            }
            "selectWeather" => {
                let names = d["weatherOptions"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
                ("weather", Some(self.induce_home.unwrap_or(game.home_playing)), Vec::new(), names, None, 1)
            }
            "wizardSpell" => ("spell", team_home(d["teamId"].as_str()), Vec::new(), super::decision_record::SPELLS.iter().map(|s| s.to_string()).collect(), None, 1),
            _ => return false,
        };
        let Some(home) = home else {
            self.drop(&format!("pick {what}: side unknown"));
            return true;
        };
        let state = self.state(game);
        if (players.is_empty() && names.is_empty()) || players.iter().any(|p| self.index(p).is_none()) {
            self.drop(&format!("pick {what}: no options, or a player offered is not in the roster"));
            return true;
        }
        let hatreds = subject.as_deref().map_or(0, |p| Self::hatreds(game, p).len());
        let squares = if what == "spell" { super::decision_record::SPELLS.iter().map(|s| super::decision_record::spell_squares(game, home, s)).collect() } else { Vec::new() };
        let left = if what == "mvp" { 60 } else { 8 };
        self.picks.push(PendingPick { json: json.to_string(), what, cmd, home, state, players, names, subject, take, left, hatreds, answer: None, square: None, squares });
        true
    }

    /// The answers of the `pick` dialogs that reports tell.
    fn picks_pre(&mut self, cmd: usize, reports: &[ReplayReport]) {
        let anim = self.anim.filter(|a| a.0 == cmd).map(|a| a.1);
        for p in self.picks.iter_mut().filter(|p| p.answer.is_none()) {
            for r in reports {
                let text = |k: &str| r.string(k).ok().flatten();
                let named = |names: &[String], n: &str| names.iter().position(|o| plain(o) == plain(n));
                let found = match (p.what, r.id) {
                    ("mvp", "MOST_VALUABLE_PLAYERS") => r
                        .json
                        .get(if p.home { "playerIdsHome" } else { "playerIdsAway" })
                        .and_then(Value::as_array)
                        .and_then(|a| a.iter().filter_map(Value::as_str).find_map(|id| p.players.iter().position(|o| o == id))),
                    ("ironMan" | "knuckleDusters" | "blessedStatueOfNuffle" | "assignTouchdown", "PLAYER_EVENT") => {
                        text("playerId").and_then(|id| p.players.iter().position(|o| *o == id))
                    }
                    ("skill", "PLAYER_EVENT") if text("playerId") == p.subject => {
                        text("message").and_then(|m| m.trim().strip_prefix("gains ").and_then(|s| named(&p.names, s)))
                    }
                    ("position", "RAISE_DEAD") => text("positionName").and_then(|n| named(&p.names, &n)),
                    ("weather", "WEATHER_MAGE_RESULT") => text("weather").and_then(|w| p.names.iter().position(|o| plain(&w).starts_with(&plain(o)))),
                    ("spell", "WIZARD_USE") => {
                        p.square = anim;
                        text("wizardSpell").and_then(|s| named(&p.names, &s))
                    }
                    _ => None,
                };
                if found.is_some() {
                    p.answer = found;
                    break;
                }
            }
        }
    }

    /// Writes the `pick` dialogs that have their answer, and gives up on those gone too long.
    fn picks_post(&mut self, game: &Game, dialog: Option<&str>) {
        let mut done = Vec::new();
        for (k, p) in self.picks.iter_mut().enumerate() {
            if p.what == "keyword" && p.answer.is_none() {
                // Getting Even: the keyword is the hatred the player has gained
                if let Some(now) = p.subject.as_deref().map(|id| Self::hatreds(game, id)).filter(|now| now.len() > p.hatreds) {
                    p.answer = now.last().and_then(|n| p.names.iter().position(|o| plain(o) == plain(n)));
                    if p.answer.is_none() {
                        p.left = 0;
                    }
                }
            }
            if dialog != Some(p.json.as_str()) {
                p.left -= 1;
            }
            if p.answer.is_some() || p.left <= 0 {
                done.push(k);
            }
        }
        for k in done.into_iter().rev() {
            let p = self.picks.remove(k);
            self.pick_done(p);
        }
    }

    fn pick_done(&mut self, p: PendingPick) {
        let Some(y) = p.answer else {
            self.drop(&format!("pick {}: no report of the answer", p.what));
            return;
        };
        let players = self.indexes(&p.players);
        let n = if p.players.is_empty() { p.names.len() } else { players.len() };
        let x = json!({
            "what": p.what,
            "player": p.subject.as_deref().and_then(|s| self.index(s)),
            "players": if p.players.is_empty() { Value::Null } else { json!(players) },
            "names": if p.names.is_empty() { Value::Null } else { json!(p.names) },
            "take": p.take,
        });
        *self.counts.entry(format!("(pick: {})", p.what)).or_default() += 1;
        self.write("pick", p.cmd, p.home, p.state.clone(), json!(n), json!(y), Some(("x", x)));
        if p.what == "spell" {
            // ... and the square the spell is aimed at (the start of the sync's animation)
            let legal = p.squares.get(y).cloned().unwrap_or_default();
            match p.square {
                Some(c) if legal.contains(&c) => {
                    let x = json!({"spell": p.names[y], "player": Value::Null});
                    *self.counts.entry("(throw_target: spell)".into()).or_default() += 1;
                    self.write("throw_target", p.cmd, p.home, p.state, super::decision_record::squares_json(&legal), json!([c.x, c.y]), Some(("x", x)));
                }
                Some(_) => self.drop("throw_target: spell aimed outside the legal set"),
                None => self.drop("throw_target: no square for the spell"),
            }
        }
    }

    /// The moves and placements a coach makes while the game is in one of the kick-off modes that
    /// allow them. They come without reports: read from where the players are, sync by sync
    /// (Quick Snap) or when the mode ends.
    ///   Quick Snap     `turn` (which player, or no more; "qs") and `move` (its square; "qs")
    ///   High Kick      `choose_player` mode "highKick": the player moved under the ball, or none
    ///   Solid Defence  `move` per player taken off (by index; "sd"): where it is set up again
    ///   Swarming       `move` per reserve that may come on (by index; "sw"): its square, or not
    fn kickoff_placement(&mut self, cmd: usize, game: &Game) {
        let mode = (!game.turn_mode_null)
            .then_some(game.turn_mode)
            .filter(|m| matches!(m, TurnMode::QuickSnap | TurnMode::HighKick | TurnMode::SolidDefence | TurnMode::Swarming));
        if let Some(mut p) = self.place.take() {
            self.snap_moves(&mut p, cmd, game);
            if mode == Some(p.mode) {
                p.last = game.clone();
                self.place = Some(p);
                return;
            }
            self.placement_done(p, game);
        }
        if let Some(m) = mode {
            let selected = if m == TurnMode::SolidDefence { self.solid_selected.take().unwrap_or_default() } else { Vec::new() };
            self.place = Some(Placement { mode: m, cmd, base: game.clone(), last: game.clone(), work: game.clone(), selected, moved: 0 });
        }
    }

    /// Safe Pair of Hands: the square next to the player the ball is put on, read from where the
    /// ball is once the game leaves that mode. `throw_target` with x = {"player", "place": true}.
    fn safe_hands(&mut self, cmd: usize, game: &Game) {
        let on = !game.turn_mode_null && game.turn_mode == TurnMode::SafePairOfHands;
        match (self.place_ball.take(), on) {
            (None, true) => {
                let fm = &game.field_model;
                let Some(at) = fm.ball_coordinate.filter(|c| on_pitch(*c)) else { return };
                let Some(pid) = fm.player_at(at).cloned() else { return };
                let squares = super::decision_record::free_neighbours(game, at);
                let state = self.state(game);
                if let Some(i) = self.index(&pid) {
                    self.place_ball = Some((cmd, Self::is_home(game, &pid), state, i, squares));
                }
            }
            (Some(p), true) => self.place_ball = Some(p),
            (Some((pcmd, home, state, i, squares)), false) => match game.field_model.ball_coordinate {
                Some(c) if squares.contains(&c) => {
                    *self.counts.entry("(throw_target: Safe Pair of Hands)".into()).or_default() += 1;
                    let x = json!({"player": i, "place": true});
                    self.write("throw_target", pcmd, home, state, super::decision_record::squares_json(&squares), json!([c.x, c.y]), Some(("x", x)));
                }
                _ => self.drop("throw_target: Safe Pair of Hands, the ball is on no square offered"),
            },
            (None, false) => {}
        }
    }

    /// Quick Snap: the players that moved in this sync, one `turn` and one `move` each.
    fn snap_moves(&mut self, p: &mut Placement, cmd: usize, game: &Game) {
        use super::decision_record::{acting_json, free_neighbours, kickoff_movers, sure_squares_json};
        if p.mode != TurnMode::QuickSnap {
            return;
        }
        let home = p.base.home_playing;
        let moves: Vec<(String, FieldCoordinate, FieldCoordinate)> = ordered(game)
            .into_iter()
            .filter(|(_, h)| *h == home)
            .filter_map(|(pl, _)| {
                let (a, b) = (p.last.field_model.player_coordinate(&pl.id)?, game.field_model.player_coordinate(&pl.id)?);
                (a != b && on_pitch(a) && on_pitch(b)).then(|| (pl.id.clone(), a, b))
            })
            .collect();
        for (id, from, to) in moves {
            let movers = kickoff_movers(&p.work, home);
            let squares = free_neighbours(&p.work, from);
            let state = self.state(&p.work);
            match self.index(&id) {
                Some(i) if movers.contains(&id) && squares.contains(&to) => {
                    let legal: Vec<Value> = self.indexes(&movers).into_iter().map(|k| json!([k, ["MOVE"]])).collect();
                    self.write("turn", cmd, home, state.clone(), Value::Array(legal), json!({"p": i, "a": "MOVE", "raw": "MOVE"}), Some(("qs", json!(true))));
                    let mut acting = state;
                    acting["acting"] = acting_json(i, "Move");
                    let y = json!({"to": [to.x, to.y], "risky": false, "short": false});
                    self.write_x("move", cmd, home, acting, sure_squares_json(&squares), y, vec![("qs", json!(true)), ("no_end", json!(true))]);
                    *self.counts.entry("(move: quick snap)".into()).or_default() += 1;
                }
                _ => self.drop("quick snap: move outside the legal set"),
            }
            p.work.field_model.set_player_coordinate(&id, to);
            if let Some(s) = p.work.field_model.player_state(&id) {
                p.work.field_model.set_player_state(&id, s.change_active(false));
            }
            p.moved += 1;
        }
    }

    fn placement_done(&mut self, p: Placement, game: &Game) {
        use super::decision_record::{acting_json, kickoff_movers, placement_squares, sure_squares_json, swarm_reserves};
        let fm = &game.field_model;
        let put = |work: &mut Game, id: &str, c: FieldCoordinate| {
            work.field_model.set_player_coordinate(id, c);
            work.field_model.set_player_state(id, ffb_model::enums::PlayerState(PS_STANDING).change_active(true));
        };
        let to = |c: FieldCoordinate| json!({"to": [c.x, c.y], "risky": false, "short": false});
        match p.mode {
            TurnMode::QuickSnap => {
                // "no more", where somebody could still have moved
                let home = p.base.home_playing;
                let movers = kickoff_movers(&p.work, home);
                if p.moved < self.snap_allowed && !movers.is_empty() {
                    let state = self.state(&p.work);
                    let legal: Vec<Value> = self.indexes(&movers).into_iter().map(|k| json!([k, ["MOVE"]])).collect();
                    self.write("turn", p.cmd, home, state, Value::Array(legal), json!({"end": true}), Some(("qs", json!(true))));
                }
                *self.counts.entry(format!("(quick snap: {} moved)", p.moved.min(7))).or_default() += 1;
            }
            TurnMode::HighKick => {
                let home = p.base.home_playing;
                let movers = kickoff_movers(&p.base, home);
                if movers.is_empty() {
                    return;
                }
                let ball = p.base.field_model.ball_coordinate;
                let moved: Vec<String> = movers.iter().filter(|id| fm.player_coordinate(id) != p.base.field_model.player_coordinate(id)).cloned().collect();
                let state = self.state(&p.base);
                let y = match moved.as_slice() {
                    [] => Value::Null,
                    [id] if fm.player_coordinate(id) == ball => json!(self.index(id)),
                    _ => {
                        self.drop("high kick: not one player moved under the ball");
                        return;
                    }
                };
                let x = json!({"mode": "highKick", "player": Value::Null, "none": true});
                *self.counts.entry(format!("(choose_player: highKick, {})", if y.is_null() { "nobody" } else { "a player" })).or_default() += 1;
                self.write("choose_player", p.cmd, home, state, json!(self.indexes(&movers)), y, Some(("x", x)));
            }
            TurnMode::Swarming => {
                let on = |id: &String| fm.player_coordinate(id).is_some_and(on_pitch);
                let mut home = p.base.home_playing;
                let mut cands = swarm_reserves(&p.base, home);
                if !cands.iter().any(on) {
                    let other = swarm_reserves(&p.base, !home);
                    if other.iter().any(on) {
                        home = !home;
                        cands = other;
                    }
                }
                let placed = cands.iter().filter(|c| on(c)).count() as i32;
                let allowed = self.swarm_allowed.max(placed);
                let mut work = p.base.clone();
                let mut n = 0;
                for id in &cands {
                    if n >= allowed {
                        break;
                    }
                    let squares = placement_squares(&work, home, usize::MAX);
                    let mut state = self.state(&work);
                    let Some(i) = self.index(id) else { continue };
                    state["acting"] = acting_json(i, "Move");
                    let legal = sure_squares_json(&squares);
                    match fm.player_coordinate(id).filter(|c| on_pitch(*c)) {
                        Some(c) => {
                            if squares.contains(&c) {
                                self.write_x("move", p.cmd, home, state, legal, to(c), vec![("sw", json!(true))]);
                            } else {
                                self.drop("swarming: square outside the legal set");
                            }
                            put(&mut work, id, c);
                            n += 1;
                        }
                        None => self.write_x("move", p.cmd, home, state, legal, json!({"end": true}), vec![("sw", json!(true))]),
                    }
                }
                *self.counts.entry(format!("(swarming: {} of {} placed)", placed.min(7), allowed.min(7))).or_default() += 1;
            }
            TurnMode::SolidDefence => {
                let _ = self.state(&p.base);
                let mut sel = p.selected.clone();
                sel.sort_by_key(|id| self.index(id));
                let Some(first) = sel.first() else { return };
                let home = Self::is_home(game, first);
                if sel.iter().any(|id| !fm.player_coordinate(id).is_some_and(on_pitch)) {
                    self.drop("solid defence: a player was left off the pitch");
                    return;
                }
                let mut work = p.base.clone();
                for (k, id) in sel.iter().enumerate() {
                    let Some(c) = fm.player_coordinate(id) else { continue };
                    let squares = placement_squares(&work, home, sel.len() - k);
                    let mut state = self.state(&work);
                    match self.index(id) {
                        Some(i) if squares.contains(&c) => {
                            state["acting"] = acting_json(i, "Move");
                            self.write_x("move", p.cmd, home, state, sure_squares_json(&squares), to(c), vec![("sd", json!(true)), ("no_end", json!(true))]);
                        }
                        _ => self.drop("solid defence: square outside the legal set"),
                    }
                    put(&mut work, id, c);
                }
                *self.counts.entry(format!("(solid defence: {} set up again)", sel.len().min(7))).or_default() += 1;
            }
            _ => {}
        }
    }
}

impl SyncHook for Extractor {
    fn animation(&mut self, cmd: usize, animation: &Value) {
        let c = &animation["startCoordinate"];
        if let (Some(x), Some(y)) = (c[0].as_i64(), c[1].as_i64()) {
            self.anim = Some((cmd, FieldCoordinate::new(x as i32, y as i32)));
        }
    }

    fn player_added(&mut self, cmd: usize, _game: &Game, player_id: &str) {
        self.added.push((cmd, player_id.to_string()));
    }

    fn pre(&mut self, cmd: usize, game: &Game, reports: &[ReplayReport]) {
        for r in reports {
            self.tracker.replay_report(r.id, &r.json);
        }
        if !reports.is_empty() {
            self.flush_segment();
        }
        self.picks_pre(cmd, reports);
        if let Some(n) = reports.iter().find(|r| r.id == "QUICK_SNAP_ROLL").and_then(|r| r.int("nrOfPlayers").ok()) {
            self.snap_allowed = n;
        }
        if self.dump_left > 0 {
            self.dump_left -= 1;
            for r in reports {
                eprintln!("  REPORT {} {}", r.id, Value::Object(r.json.clone()).to_string().chars().take(400).collect::<String>());
            }
            eprintln!("  STATE mode={} null={} home_playing={} acting={:?}/{:?}", game.turn_mode.name(), game.turn_mode_null, game.home_playing, game.acting_player.player_id, game.acting_player.player_action);
        }
        // follow-up: the attacker did not move and the block went on (or three syncs passed)
        if let Some(f) = self.follow.as_mut() {
            f.syncs -= 1;
            let moved_on = reports.iter().any(|r| r.id != "PUSHBACK");
            if f.syncs <= 0 || moved_on {
                let f = self.follow.take().expect("checked");
                if game.field_model.player_coordinate(&f.attacker) == Some(f.from) {
                    self.write("follow_up", f.cmd, f.home, f.state, Value::Null, json!(false), None);
                } else {
                    self.drop("follow_up: attacker elsewhere");
                }
            }
        }
        if let Some(d) = self.dialog.as_mut() {
            for r in reports {
                let source = match r.id {
                    "RE_ROLL" => r.string("reRollSource").ok().flatten(),
                    "PUSHBACK" => r.string("pushbackMode").ok().flatten(),
                    _ => None,
                };
                let skill = if r.id == "SKILL_USE" { r.skill_name("skill").ok().flatten().map(str::to_string) } else { None };
                let flag = match r.id {
                    "SKILL_USE" => r.boolean("used").unwrap_or(false),
                    "RECEIVE_CHOICE" => r.boolean("receiveChoice").unwrap_or(false),
                    "PUSHBACK" => r.string("pushbackMode").ok().flatten().as_deref() == Some("sideStep"),
                    _ => false,
                };
                d.seen.push((r.id.to_string(), source, skill, flag));
            }
        }
        if let Some(h) = self.hitrun.as_mut() {
            if reports.iter().any(|r| r.id == "HIT_AND_RUN") {
                h.stepped = true;
            }
        }
        if let Some(c) = self.choice.as_mut() {
            for r in reports {
                let id_of = |k: &str| r.string(k).ok().flatten();
                let picked = match (c.mode, r.id) {
                    ("shadowing" | "tentacles", "TENTACLES_SHADOWING_ROLL") => Some(id_of("defenderId")),
                    ("divingTackle", "SKILL_USE") if r.skill_name("skill").ok().flatten().is_some_and(|n| plain(n) == "divingtackle") => {
                        Some(if r.boolean("used").unwrap_or(false) { id_of("playerId") } else { None })
                    }
                    ("pickMeUp", "PICK_ME_UP") => Some(id_of("playerId")),
                    // a declared Diving Catch is the catch roll of the player offered
                    ("divingCatch", "CATCH_ROLL") => id_of("playerId").filter(|p| c.cands.contains(p)).map(Some),
                    ("feed", "INJURY") if id_of("injuryType").as_deref() == Some("bitten") => Some(id_of("defenderId")),
                    ("feed", "PLAYER_EVENT") => Some(None),
                    ("animalSavagery", "ANIMAL_SAVAGERY") => Some(id_of("defenderId")),
                    ("pileDriver", "FOUL") => Some(id_of("defenderId")),
                    // the armour roll of the failed dodge names the Arm Bar player as its attacker
                    ("armBar", "INJURY") => {
                        let with = r.json.get("armorModifiers").and_then(Value::as_array).is_some_and(|a| a.iter().any(|m| m.as_str() == Some("Arm Bar")));
                        Some(if with { id_of("attackerId") } else { None })
                    }
                    _ => None,
                };
                if let Some(p) = picked {
                    c.decided = true;
                    if let Some(p) = p.filter(|p| c.cands.contains(p) && !c.picked.contains(p)) {
                        c.picked.push(p);
                    }
                }
            }
        }
        if let Some(b) = self.buy.as_mut() {
            let team = if b.home { &game.team_home.id } else { &game.team_away.id };
            for r in reports.iter().filter(|r| r.id == "PRAYERS_AND_INDUCEMENTS_BOUGHT") {
                if r.string("teamId").ok().flatten().as_deref() == Some(team.as_str()) {
                    b.report = Some((r.int("gold").unwrap_or(0), r.int("nrOfStars").unwrap_or(0), r.int("nrOfMercenaries").unwrap_or(0)));
                }
            }
        }
        for report in reports {
            if let Err(e) = self.report(cmd, game, report) {
                *self.errors.entry(format!("{}: {e}", report.id)).or_default() += 1;
            }
        }
        self.prev = if game.acting_player.player_id.is_some() { Some(game.clone()) } else { None };
        let ap = &game.acting_player;
        if ap.player_id.is_none() {
            self.clean = None;
        } else if !ap.has_blocked && !ap.has_passed && !ap.has_fouled && !matches!(ap.player_action, Some(PlayerAction::Blitz | PlayerAction::Foul | PlayerAction::HandOver | PlayerAction::Pass | PlayerAction::Gaze
            | PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate | PlayerAction::Punt)) {
            self.clean = self.prev.clone();
        }
    }

    fn post(&mut self, cmd: usize, game: &Game) {
        self.tracker.observe(game);
        let shown = game.dialog_parameter.as_ref().and_then(|p| p.to_json_value(game.rules).ok());
        let text = shown.as_ref().map(Value::to_string);
        if self.dialog.as_ref().is_some_and(|d| text.as_deref() != Some(d.json.as_str())) {
            // a Grab or Side Step question is answered by the push, which may come a sync or two later
            let d = self.dialog.as_mut().expect("checked");
            // (and a Pick Up question by the pick-up roll)
            let by_push = d.kind == "skill" && matches!(plain(d.x["skill"].as_str().unwrap_or("")).as_str(), "grab" | "sidestep" | "pickup");
            if by_push && d.waited < 3 && text.is_none() && !d.seen.iter().any(|s| s.0 == "PUSHBACK" || s.0 == "SKILL_USE" || s.0 == "PICK_UP_ROLL") {
                d.waited += 1;
            } else {
                let d = self.dialog.take().expect("checked");
                self.dialog_answered(d, game);
            }
        }
        if let Some(h) = self.hitrun.as_mut() {
            let gone = text.as_deref() != Some(h.json.as_str());
            if gone && h.left.is_none() {
                h.left = Some(3);
            }
            let other = game.acting_player.player_id.as_deref() != Some(h.player.as_str());
            let done = h.stepped || other || h.left.is_some_and(|n| n <= 0);
            if let Some(n) = h.left.as_mut() {
                *n -= 1;
            }
            if done {
                let h = self.hitrun.take().expect("checked");
                let legal = Value::Array(h.squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                let to = game.field_model.player_coordinate(&h.player).filter(|c| h.stepped && h.squares.contains(c));
                if h.stepped && to.is_none() {
                    self.drop("hit and run: stepped to a square outside the legal set");
                } else {
                    let y = match to {
                        Some(c) => json!({"to": [c.x, c.y], "risky": false, "short": false}),
                        None => json!({"end": true}),
                    };
                    self.write_x("move", h.cmd, h.home, h.state, legal, y, vec![("hr", json!(true))]);
                    *self.counts.entry("(move: hit and run)".into()).or_default() += 1;
                }
            }
        }
        if let Some(t) = self.trick.as_mut() {
            if t.left.is_none() && text.as_deref() != Some(t.json.as_str()) {
                t.left = Some(2);
            }
            if let Some(left) = t.left {
                let now = game.field_model.player_coordinate(&t.player);
                let moved = now.is_some_and(|c| c != t.from);
                t.left = Some(left - 1);
                if moved || left <= 0 {
                    let t = self.trick.take().expect("checked");
                    let legal = Value::Array(t.squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect());
                    let to = now.filter(|c| moved && t.squares.contains(c));
                    if moved && to.is_none() {
                        self.drop("trickster: moved to a square outside the legal set");
                    } else if let Some(i) = self.index(&t.player) {
                        let y = match to {
                            Some(c) => json!({"to": [c.x, c.y], "risky": false, "short": false}),
                            None => json!({"end": true}),
                        };
                        // the player that may step is the one the decision is about
                        let mut state = t.state;
                        state["acting"] = super::decision_record::acting_json(i, "Move");
                        self.write_x("move", t.cmd, t.home, state, legal, y, vec![("tr", json!(true))]);
                        *self.counts.entry("(move: trickster)".into()).or_default() += 1;
                    }
                }
            }
        }
        if let Some(c) = self.choice.as_mut() {
            if c.left.is_none() && text.as_deref() != Some(c.json.as_str()) {
                c.left = Some(if c.mode == "charge" { 6 } else { 3 });
            }
            // the players picked for a kick-off Blitz are those the game leaves active for it
            if c.mode == "charge" && c.left.is_some() && !game.turn_mode_null && game.turn_mode == TurnMode::Blitz {
                c.picked = c.cands.iter().filter(|p| game.field_model.player_state(p).is_some_and(|s| s.is_active())).cloned().collect();
                c.decided = true;
            }
            // the players picked at a Solid Defence are those the game takes off the pitch as it
            // enters that mode (they are set up again next: `kickoff_placement`)
            if c.mode == "solidDefence" && !game.turn_mode_null && game.turn_mode == TurnMode::SolidDefence {
                c.picked = c.cands.iter().filter(|p| !game.field_model.player_coordinate(p).is_some_and(on_pitch)).cloned().collect();
                c.decided = true;
                self.solid_selected = Some(c.picked.clone());
            }
            let expired = c.left.is_some_and(|n| n <= 0);
            if let Some(n) = c.left.as_mut() {
                *n -= 1;
            }
            if c.decided || expired {
                let c = self.choice.take().expect("checked");
                self.choice_done(c);
            }
        }
        if let Some(a) = self.apo.as_mut() {
            if a.left.is_none() && text.as_deref() != Some(a.json.as_str()) {
                a.left = Some(8);
            }
            if let Some(left) = a.left {
                let now = game.field_model.player_state(&a.player).map_or(0, |s| s.base() as u32);
                let result = if a.home { &game.game_result.home } else { &game.game_result.away };
                let si = result.player_result(&a.player).and_then(|r| r.serious_injury);
                let healed = a.new.0 == ffb_model::enums::PS_BADLY_HURT as u32 && now == ffb_model::enums::PS_RESERVE as u32;
                let took_new = if a.new.0 != a.old.0 {
                    if now == a.new.0 || healed {
                        Some(true)
                    } else if now == a.old.0 && a.shown != a.old.0 {
                        Some(false)
                    } else {
                        None
                    }
                } else if a.new.1 != a.old.1 && now == a.new.0 {
                    if si == a.new.1 { Some(true) } else if si == a.old.1 { Some(false) } else { None }
                } else {
                    None
                };
                // the old result standing when the question opened: no change means it was kept
                let kept = left <= 0 && a.new.0 != a.old.0 && now == a.old.0;
                a.left = Some(left - 1);
                if let Some(y) = took_new.or(kept.then_some(false)) {
                    let a = self.apo.take().expect("checked");
                    self.write("apo_choice", a.cmd, a.home, a.state, Value::Null, json!(y), Some(("x", a.x)));
                } else if left <= 0 {
                    self.apo = None;
                    self.drop("apo_choice: the result taken cannot be read");
                }
            }
        }
        if let Some(b) = self.buy.as_mut() {
            b.left -= 1;
            if b.report.is_some() || b.left <= 0 {
                let b = self.buy.take().expect("checked");
                self.buy_done(b, game);
            }
        }
        self.kickoff_placement(cmd, game);
        self.safe_hands(cmd, game);
        self.picks_post(game, text.as_deref());
        if text != self.dialog_seen {
            if let (Some(d), Some(t)) = (shown.as_ref(), text.clone()) {
                self.dialog_shown(cmd, game, d, t);
            }
            self.dialog_seen = text;
        }
        if let Some((att, ..)) = self.special.as_ref() {
            if game.acting_player.player_id.as_deref() != Some(att.as_str()) {
                self.special = None;
            } else if let Some(d) = game.defender_id.as_deref().and_then(|d| self.index(d)) {
                let (_, scmd, home, state, legal) = self.special.take().expect("checked");
                if legal.contains(&d) {
                    self.write("block_target", scmd, home, state, json!(legal), json!(d), None);
                } else {
                    self.drop("special block: target not adjacent");
                }
            }
        }
        let fm = &game.field_model;
        if self.multi.is_some() {
            // the two targets of a Multiple Block, in the order the game marks them
            let marked: Vec<usize> = ordered(game)
                .into_iter()
                .filter(|(p, _)| fm.player_state(&p.id).is_some_and(|s| s.is_selected_block_target() || s.0 & 0x1000 != 0))
                .filter_map(|(p, _)| self.index(&p.id))
                .collect();
            let m = self.multi.as_mut().expect("checked");
            if game.acting_player.player_id.as_deref() != Some(m.attacker.as_str()) {
                self.multi = None;
            } else {
                for i in marked {
                    if !m.picked.contains(&i) {
                        m.picked.push(i);
                    }
                }
                if m.picked.len() >= 2 {
                    let m = self.multi.take().expect("checked");
                    let (a, b) = (m.picked[0], m.picked[1]);
                    if m.legal.contains(&a) && m.legal.contains(&b) {
                        let rest: Vec<usize> = m.legal.iter().copied().filter(|i| *i != a).collect();
                        let mut second = m.state.clone();
                        second["defender"] = json!(a);
                        self.write("block_target", m.cmd, m.home, m.state, json!(m.legal), json!(a), None);
                        self.write("block_target", m.cmd, m.home, second, json!(rest), json!(b), None);
                        *self.counts.entry("(multiple block: two targets)".into()).or_default() += 1;
                    } else {
                        self.drop("multiple block: target not adjacent");
                    }
                }
            }
        }
        if let Some(b) = self.blood.as_mut() {
            if b.left.is_none() && self.dialog_seen.as_deref() != Some(b.json.as_str()) {
                b.left = Some(2); // answered: the action changes with the answer or right after
            }
            let same = game.acting_player.player_id.as_deref() == Some(b.player.as_str());
            let moved = same && game.acting_player.player_action == Some(PlayerAction::Move);
            if let Some(left) = b.left.as_mut() {
                *left -= 1;
                if moved || *left < 0 || !same {
                    let b = self.blood.take().expect("checked");
                    self.write("bloodlust", b.cmd, b.home, b.state, Value::Null, json!(moved), Some(("x", b.x)));
                }
            }
        }
        if self.touch.is_some() {
            let on = fm.ball_coordinate.filter(|c| on_pitch(*c));
            let holder = on.and_then(|c| fm.player_at(c)).and_then(|id| self.index(id));
            let t = self.touch.as_mut().expect("checked");
            t.4 -= 1;
            if on.is_some() || t.4 <= 0 {
                let (tcmd, home, state, legal, _) = self.touch.take().expect("checked");
                match holder {
                    Some(h) if legal.contains(&h) => self.write("touchback", tcmd, home, state, json!(legal), json!(h), None),
                    _ => self.drop("touchback: ball not given to a player offered"),
                }
            }
        }
        if let Some(f) = self.follow.as_ref() {
            if fm.player_coordinate(&f.attacker) == Some(f.target) {
                let f = self.follow.take().expect("checked");
                self.write("follow_up", f.cmd, f.home, f.state, Value::Null, json!(true), None);
            }
        }
        if let Some(p) = self.push.as_mut() {
            p.syncs -= 1;
            let now = fm.player_coordinate(&p.defender);
            if now != Some(p.from) || p.syncs <= 0 {
                let p = self.push.take().expect("checked");
                if now.is_some_and(|c| c != p.from) {
                    // pushed (or into the crowd): did the attacker follow?
                    let f = PendingFollow { attacker: p.attacker.clone(), from: p.att_from, target: p.from, cmd: p.cmd, home: p.home, state: p.state.clone(), syncs: 3 };
                    if fm.player_coordinate(&f.attacker) == Some(f.target) {
                        self.write("follow_up", f.cmd, f.home, f.state, Value::Null, json!(true), None);
                    } else {
                        self.follow = Some(f);
                    }
                }
                if let Some(c) = now.filter(|c| *c != p.from && on_pitch(*c)) {
                    // Side Step: the pushed player's coach picks any free square next to it;
                    // Grab: the attacker's coach does. Otherwise one of the three, by the attacker's.
                    let (squares, home) = match p.mode.as_deref() {
                        Some("sideStep") => (p.free.clone(), !p.home),
                        Some("grab") => (p.free.clone(), p.home),
                        _ => (p.legal.clone(), p.home),
                    };
                    if !squares.contains(&c) {
                        self.drop("push: square outside the squares offered");
                    } else if squares.len() > 1 {
                        let legal = Value::Array(squares.iter().map(|c| json!([c.x, c.y])).collect());
                        if p.mode.as_deref().is_some_and(|m| m != "regular") {
                            *self.counts.entry(format!("(push: {})", p.mode.as_deref().unwrap_or("?"))).or_default() += 1;
                        }
                        self.write("push", p.cmd, home, p.state, legal, json!([c.x, c.y]), None);
                    }
                }
            }
        }
        let Some(prev) = self.prev.take() else { return };
        let Some(id) = prev.acting_player.player_id.clone() else { return };
        if game.acting_player.player_id.as_deref() != Some(id.as_str()) {
            self.flush_segment();
            self.end_of_activation(cmd, &prev, game);
            return;
        }
        let (Some(a), Some(b)) = (prev.field_model.player_coordinate(&id), fm.player_coordinate(&id)) else { return };
        if a == b || !on_pitch(a) || !on_pitch(b) || game.acting_player.current_move <= prev.acting_player.current_move {
            return;
        }
        let home = Self::is_home(&prev, &id);
        if Self::risky_step(&prev, &id, a, b) {
            self.flush_segment();
            let legal = Self::reach(&prev, &id);
            // one step with a roll: the direct step is the shortest route; it is also the safest
            // one unless a longer way round is safer, and then the coach chose "shortest"
            if let Some(r) = legal.iter().find(|r| r.at == b).filter(|_| adjacent(a, b)) {
                let short = r.safe.steps != 1;
                let state = self.state(&prev);
                let alts = self.alts(&prev, &id);
                let y = json!({"to": [b.x, b.y], "risky": true, "short": short});
                self.write_x("move", cmd, home, state, Self::reach_json(&legal), y, alts);
            } else {
                self.drop("move: risky target not reachable");
            }
        } else {
            match self.seg.as_mut() {
                Some(seg) if seg.player == id => seg.end = b,
                _ => {
                    self.flush_segment();
                    let legal = Self::reach(&prev, &id);
                    let state = self.state(&prev);
                    let alts = self.alts(&prev, &id);
                    self.seg = Some(Segment { player: id, cmd, home, state, legal, alts, end: b });
                }
            }
        }
    }

    fn finish(&mut self, _game: &Game) {
        self.flush_segment();
        self.tracker.finish();
        self.drop_turnover_labels();
    }
}

impl Extractor {
    /// A turn's "end" label (`turn` {"end":true}) is the coach ending the turn only when the turn
    /// did not end in a turnover; a move's "end" label is the coach stopping only when it is not
    /// the last decision of a turnover turn (a player still standing after a failed pick-up or
    /// catch). Turns the test cannot judge (the last of a half) lose their "end" labels too.
    fn drop_turnover_labels(&mut self) {
        let key = |rec: &Value| -> Option<(i32, bool, i32)> {
            let s = &rec["s"];
            let home = rec["home"].as_bool()?;
            let turn = s["turn"].get(usize::from(!home))?.as_i64()? as i32;
            Some((s["half"].as_i64()? as i32, home, turn))
        };
        let recs: Vec<Option<Value>> = self.lines.iter().map(|l| serde_json::from_str::<Value>(l).ok().filter(|r| r["t"] == "d")).collect();
        // the index of the last decision each side made in each turn (its own end-turn record,
        // written at the turn's end, does not count)
        let mut last: HashMap<(i32, bool, i32), usize> = HashMap::new();
        for (i, r) in recs.iter().enumerate() {
            if r.as_ref().is_some_and(|r| r["k"] == "turn" && r["y"]["end"] == true) {
                continue;
            }
            if let Some(k) = r.as_ref().and_then(key) {
                last.insert(k, i);
            }
        }
        let mut keep = vec![true; self.lines.len()];
        for (i, r) in recs.iter().enumerate() {
            let Some(r) = r else { continue };
            if r["y"]["end"] != true || r.get("qs").is_some() || r.get("sd").is_some() || r.get("sw").is_some() {
                continue;
            }
            let Some(k) = key(r) else { continue };
            let verdict = self.tracker.judged.get(&k).copied();
            let why = match (r["k"].as_str(), verdict) {
                (Some("turn"), Some(true)) => "turn: end label after a turnover",
                (Some("turn"), None) => "turn: end label of a turn not judged",
                (Some("move"), Some(true) | None) if last.get(&k) == Some(&i) => "move: end label of a turnover",
                _ => continue,
            };
            keep[i] = false;
            *self.dropped.entry(why.to_string()).or_default() += 1;
            if let Some(kind) = r["k"].as_str() {
                if let Some(c) = self.counts.get_mut(kind) {
                    *c = c.saturating_sub(1);
                }
            }
        }
        let mut k = keep.into_iter();
        self.lines.retain(|_| k.next().unwrap_or(true));
    }
}

/// The decision lines of one replay.
pub fn replay_decisions(path: &Path) -> (Extractor, Option<String>) {
    let mut ex = Extractor::default();
    let result = replay_hook(path, &mut ex);
    (ex, result.error)
}

pub fn decisions(out_dir: &Path, inputs: &[PathBuf]) -> i32 {
    let replays = ffbr::collect_inputs(inputs);
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        eprintln!("cannot create {}: {e}", out_dir.display());
        return 2;
    }
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut dropped: BTreeMap<String, u64> = BTreeMap::new();
    let mut report_errors: BTreeMap<String, u64> = BTreeMap::new();
    let (mut errors, mut skipped) = (0u64, 0u64);
    // FFB_DECISIONS_SHARD=i/n: only every n-th replay, starting at the i-th (several processes
    // side by side on one output folder; each prints the counts of its own share)
    let shard: Option<(usize, usize)> = std::env::var("FFB_DECISIONS_SHARD").ok().and_then(|s| {
        let (i, n) = s.split_once('/')?;
        Some((i.parse().ok()?, n.parse::<usize>().ok().filter(|n| *n > 0)?))
    });
    for (n, (id, path)) in replays.iter().enumerate() {
        if shard.is_some_and(|(i, of)| n % of != i) {
            continue;
        }
        let target = out_dir.join(format!("{id}.decisions.jsonl.gz"));
        if target.exists() {
            skipped += 1; // resumable: one finished file per replay
            continue;
        }
        let (ex, error) = replay_decisions(path);
        if let Some(e) = error {
            errors += 1;
            println!("ERROR {id}: {e}");
        }
        for (k, c) in &ex.counts {
            *counts.entry(k.clone()).or_default() += c;
        }
        for (k, c) in &ex.dropped {
            *dropped.entry(k.clone()).or_default() += c;
        }
        for (k, c) in &ex.errors {
            *report_errors.entry(k.clone()).or_default() += c;
        }
        let tmp = out_dir.join(format!("{id}.decisions.jsonl.gz.tmp"));
        let written = std::fs::File::create(&tmp).map_err(|e| e.to_string()).and_then(|f| {
            let mut gz = flate2::write::GzEncoder::new(std::io::BufWriter::new(f), flate2::Compression::new(4));
            for line in &ex.lines {
                writeln!(gz, "{line}").map_err(|e| e.to_string())?;
            }
            gz.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())
        });
        if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &target).map_err(|e| e.to_string())) {
            eprintln!("write failed for {id}: {e}");
            return 2;
        }
        if (n + 1) % 50 == 0 {
            eprintln!("  [{}] {} decisions, {errors} replay errors", n + 1, counts.values().sum::<u64>());
        }
    }
    println!("decisions: {} replays ({skipped} already done), {errors} replay errors", replays.len());
    println!("written:");
    for (k, c) in &counts {
        println!("  {c:8} {k}");
    }
    println!("dropped:");
    for (k, c) in &dropped {
        println!("  {c:8} {k}");
    }
    for (k, c) in &report_errors {
        println!("  report error x{c}: {k}");
    }
    0
}

/// The star players and mercenaries a coach hired become buy decisions (`buy_done`).
///
/// The games are built the way a replay shows them (`start_of_game`, `add_player`): a star hired
/// later is on its team from the first command on, a mercenary joins with its `serverAddPlayer`.
#[cfg(test)]
mod hire_tests {
    use super::*;
    use ffb_model::enums::{PlayerState, PlayerType, Rules, SkillId, PS_RESERVE};
    use ffb_model::inducement::inducement::Inducement;
    use ffb_model::model::player::Player;
    use ffb_model::model::roster::Roster;
    use ffb_model::model::roster_position::RosterPosition;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::model::team::Team;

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

    /// Griff (star, 280k), Blitzer (2 allowed, 90k, Block), Lineman (16 allowed, 50k).
    fn roster() -> Roster {
        Roster {
            id: "human".into(),
            name: "Human".into(),
            positions: vec![
                position("griff", "Griff Oberwald", PlayerType::Star, 1, 280_000, &[SkillId::Block, SkillId::Dodge]),
                position("blitzer", "Human Blitzer", PlayerType::Regular, 2, 90_000, &[SkillId::Block]),
                position("lineman", "Human Lineman", PlayerType::Regular, 16, 50_000, &[]),
            ],
            ..Default::default()
        }
    }

    fn join(game: &mut Game, home: bool, id: &str, position_id: &str, mercenary: bool, extra: Option<SkillId>) {
        let r = roster();
        let team = if home { &mut game.team_home } else { &mut game.team_away };
        let nr = team.players.iter().map(|p| p.nr).fold(0, i32::max) + 1;
        let mut p = Player::from_position(id, id, nr, r.position(position_id).expect("position"));
        if mercenary {
            p.player_type = PlayerType::Mercenary;
            p.add_skill(SkillId::Loner);
        }
        if let Some(s) = extra {
            p.add_skill(s);
        }
        team.players.push(p);
        game.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
        ffb_model::util::util_box::UtilBox::put_player_into_box(game, id);
    }

    /// Two teams of eleven linemen, both on the test roster.
    fn game() -> Game {
        let mut game = Game::new(Team::new(), Team::new(), Rules::Bb2025);
        game.team_home.id = "home".into();
        game.team_away.id = "away".into();
        game.team_home.roster = Some(Box::new(roster()));
        game.team_away.roster = Some(Box::new(roster()));
        for home in [true, false] {
            for i in 0..11 {
                join(&mut game, home, &format!("{}{i}", if home { "h" } else { "a" }), "lineman", false, None);
            }
        }
        game
    }

    fn price(game: &Game, id: &str) -> i32 {
        super::super::decision_record::buy_options(game, true, &BTreeMap::new(), 10_000_000).into_iter().find(|(t, _)| t == id).expect("type on offer").1
    }

    /// Runs `buy_done` for the home coach: `shown` is the game at the dialog (command 5), `now` the
    /// game at the report, `added` the players added in between. -> (the lines, the extractor)
    fn run(shown: &Game, now: &Game, gold: i32, report: (i32, i32, i32), added: &[&str]) -> (Vec<Value>, Extractor) {
        let mut ex = Extractor::default();
        let state = ex.state(shown);
        for (n, id) in added.iter().enumerate() {
            ex.added.push((6 + n, id.to_string()));
        }
        let b = PendingBuy { home: true, cmd: 5, state, gold, before: Extractor::inducements(shown, true), report: Some(report), left: 8, game: shown.clone() };
        ex.buy_done(b, now);
        let lines = ex.lines.iter().map(|l| serde_json::from_str(l).expect("json")).collect();
        (lines, ex)
    }

    /// Every buy decision with the roster line it belongs to.
    fn buys(lines: &[Value]) -> Vec<(Value, Value)> {
        let mut roster = Value::Null;
        let mut out = Vec::new();
        for l in lines {
            if l["t"] == "roster" {
                roster = l.clone();
            } else if l["k"] == "buy" {
                out.push((roster.clone(), l.clone()));
            }
        }
        out
    }

    /// (position id, "star" | "mercenary") of the candidates a record offers, and of its label.
    fn offered(roster: &Value, rec: &Value) -> (Vec<(String, String)>, Option<(String, String)>) {
        let sheet = |i: &Value| {
            let p = &roster["players"][i.as_u64().expect("index") as usize];
            (p["position_id"].as_str().expect("position").to_string(), p["hire"].as_str().expect("a candidate").to_string())
        };
        let all = rec["hire"].as_array().map(|a| a.iter().map(sheet).collect()).unwrap_or_default();
        (all, rec["y"].get("hire").map(sheet))
    }

    fn ids(roster: &Value) -> Vec<String> {
        roster["players"].as_array().expect("players").iter().map(|p| p["id"].as_str().expect("id").to_string()).collect()
    }

    #[test]
    fn one_star_hired_is_one_hire_decision_then_done() {
        // as in a replay: Griff is on the team before the coach has hired him
        let mut shown = game();
        join(&mut shown, true, "hS", "griff", false, None);
        // ... and so is a Riotous Rookie, who joins after the purchases
        join(&mut shown, false, "aR", "lineman", false, None);
        shown.team_away.player_mut("aR").expect("rookie").player_type = PlayerType::RiotousRookie;
        let now = shown.clone();
        let (lines, ex) = run(&shown, &now, 300_000, (280_000, 1, 0), &["hS"]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 2, "{:?}", ex.dropped);
        let (roster, rec) = &buys[0];
        // the state the coach chose from does not hold the star yet; he is a candidate
        assert!(!ids(roster).contains(&"hS".to_string()) && !ids(roster).contains(&"aR".to_string()));
        let (all, y) = offered(roster, rec);
        assert_eq!(y, Some(("griff".into(), "star".into())));
        assert!(all.contains(&("griff".into(), "star".into())) && all.contains(&("blitzer".into(), "mercenary".into())) && all.contains(&("lineman".into(), "mercenary".into())));
        assert_eq!(rec["x"]["gold"], 300_000);
        // a candidate is a player: a sheet, in reserve, on a square of its own
        let i = rec["y"]["hire"].as_u64().unwrap() as usize;
        let sheet = &roster["players"][i];
        assert_eq!((sheet["side"].as_str(), sheet["cost"].as_i64(), sheet["price"].as_i64()), (Some("home"), Some(280_000), Some(280_000)));
        assert_eq!(sheet["skills"], json!(["Block", "Dodge"]));
        let row = &rec["s"]["p"][i];
        assert!(row[0].as_i64().unwrap() >= 0 && row[2].as_u64() == Some(PS_RESERVE as u64));
        assert_eq!(rec["s"]["p"].as_array().unwrap().len(), roster["players"].as_array().unwrap().len());
        // then "done", with 20k left: the star is on the team, nobody can be afforded
        let (roster, rec) = &buys[1];
        assert_eq!(rec["y"], "done");
        assert_eq!(rec["x"]["gold"], 20_000);
        assert!(rec.get("hire").is_none());
        assert!(roster["players"].as_array().unwrap().iter().any(|p| p["position_id"] == "griff" && p.get("hire").is_none()));
        assert_eq!(ex.counts.get("(buy: star player hired)"), Some(&1));
        // the last line is the roster of the game itself again
        assert_eq!(ids(lines.last().unwrap()), roster_ids(&now));
    }

    #[test]
    fn one_mercenary_hired_is_labelled_by_its_position() {
        let shown = game();
        let mut now = shown.clone();
        join(&mut now, true, "hM", "blitzer", true, None);
        let (lines, ex) = run(&shown, &now, 200_000, (120_000, 0, 1), &["hM"]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 2, "{:?}", ex.dropped);
        let (roster, rec) = &buys[0];
        let (all, y) = offered(roster, rec);
        assert_eq!(y, Some(("blitzer".into(), "mercenary".into())));
        // Griff (280k) is beyond 200k; a position is offered once however many slots are free
        assert_eq!(all, vec![("lineman".to_string(), "mercenary".to_string()), ("blitzer".to_string(), "mercenary".to_string())]);
        let sheet = &roster["players"][rec["y"]["hire"].as_u64().unwrap() as usize];
        assert_eq!(sheet["skills"], json!(["Block", "Loner"]));
        assert_eq!((sheet["cost"].as_i64(), sheet["price"].as_i64()), (Some(90_000), Some(120_000)));
        assert_eq!(rec["x"]["hire_cost"], json!([80_000, 120_000]));
        // next: 80k left, the mercenary is on the team; a lineman could still be hired
        let (roster, rec) = &buys[1];
        assert_eq!((rec["y"].as_str(), rec["x"]["gold"].as_i64()), (Some("done"), Some(80_000)));
        assert_eq!(offered(roster, rec).0, vec![("lineman".to_string(), "mercenary".to_string())]);
        assert!(roster["players"].as_array().unwrap().iter().any(|p| p["position_id"] == "blitzer" && p.get("hire").is_none() && p["skills"] == json!(["Block", "Loner"])));
        assert_eq!(ex.counts.get("(buy: mercenary hired)"), Some(&1));
    }

    #[test]
    fn star_then_mercenary_then_the_inducement_types() {
        let mut shown = game();
        join(&mut shown, true, "hS", "griff", false, None);
        let bribe = price(&shown, "bribes");
        let mut now = shown.clone();
        // the mercenary was added before the star: the labels still come stars first, as hired
        join(&mut now, true, "hM", "blitzer", true, None);
        now.turn_data_home.inducement_set.add_inducement(Inducement::new("bribes", 1, vec![]));
        let spent = 280_000 + 120_000 + bribe;
        let (lines, ex) = run(&shown, &now, 600_000, (spent, 1, 1), &["hM", "hS"]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 4, "{:?}", ex.dropped);
        assert_eq!(offered(&buys[0].0, &buys[0].1).1, Some(("griff".into(), "star".into())));
        assert_eq!(offered(&buys[1].0, &buys[1].1).1, Some(("blitzer".into(), "mercenary".into())));
        assert_eq!(buys[2].1["y"], "bribes");
        assert_eq!(buys[3].1["y"], "done");
        let gold: Vec<i64> = buys.iter().map(|(_, r)| r["x"]["gold"].as_i64().unwrap()).collect();
        assert_eq!(gold, vec![600_000, 320_000, 200_000, 200_000 - bribe as i64]);
        // every label is one of the choices its record offers
        assert!(buys[2].1["legal"].as_array().unwrap().contains(&json!("bribes")));
        // Griff is no candidate once hired
        assert!(!offered(&buys[1].0, &buys[1].1).0.contains(&("griff".into(), "star".into())));
        assert_eq!((ex.counts.get("(buy: star player hired)"), ex.counts.get("(buy: mercenary hired)")), (Some(&1), Some(&1)));
        assert_eq!(ex.counts.get("buy"), Some(&4));
    }

    #[test]
    fn nobody_hired_is_done_among_the_players_on_offer() {
        let shown = game();
        let (lines, ex) = run(&shown, &shown, 300_000, (0, 0, 0), &[]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 1, "{:?}", ex.dropped);
        let (roster, rec) = &buys[0];
        assert_eq!(rec["y"], "done");
        assert_eq!(offered(roster, rec).0.len(), 3);
        assert_eq!(ex.counts.get("(buy: nothing bought)"), Some(&1));
        assert!(ex.counts.get("(buy: star player hired)").is_none());
        // with nobody on offer the record is the one written before hires were labelled:
        // no candidates, no roster line of its own, the state of the dialog
        let (lines, ex) = run(&shown, &shown, 70_000, (0, 0, 0), &[]);
        let records: Vec<&Value> = lines.iter().filter(|l| l["t"] == "d").collect();
        assert_eq!(lines.iter().filter(|l| l["t"] == "roster").count(), 1);
        for rec in &records {
            assert!(rec.get("hire").is_none());
            assert_eq!(rec["s"], state_json(&shown, &roster_ids(&shown)));
        }
        assert!(ex.dropped.is_empty());
    }

    #[test]
    fn a_mercenary_with_an_extra_skill_is_labelled_without_it_and_paid_in_full() {
        let shown = game();
        let mut now = shown.clone();
        join(&mut now, true, "hM", "blitzer", true, Some(SkillId::Dodge));
        let (lines, ex) = run(&shown, &now, 200_000, (170_000, 0, 1), &["hM"]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 2, "{:?}", ex.dropped);
        assert_eq!(offered(&buys[0].0, &buys[0].1).1, Some(("blitzer".into(), "mercenary".into())));
        assert_eq!(buys[1].1["x"]["gold"], 30_000);
        assert_eq!(ex.counts.get("(buy: mercenary hired with an extra skill, labelled without it)"), Some(&1));
    }

    /// Grak (250k) and Crumbleberry (0) only come together: the report counts two stars, the
    /// coach made one choice.
    #[test]
    fn two_stars_that_come_together_are_one_decision() {
        let mut shown = game();
        for team in [&mut shown.team_home, &mut shown.team_away] {
            let r = team.roster.as_mut().expect("roster");
            let mut grak = position("grak", "Grak", PlayerType::Star, 1, 250_000, &[SkillId::Block]);
            grak.team_with_position_id = Some("crumbleberry".into());
            let mut crumbleberry = position("crumbleberry", "Crumbleberry", PlayerType::Star, 1, 0, &[SkillId::Dodge]);
            crumbleberry.team_with_position_id = Some("grak".into());
            r.positions.push(grak);
            r.positions.push(crumbleberry);
        }
        for (id, position_id) in [("hS1", "crumbleberry"), ("hS2", "grak")] {
            let r = shown.team_home.roster.as_deref().expect("roster").clone();
            let nr = shown.team_home.players.len() as i32 + 1;
            shown.team_home.players.push(Player::from_position(id, id, nr, r.position(position_id).expect("position")));
            shown.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
        }
        let (lines, ex) = run(&shown, &shown, 300_000, (250_000, 2, 0), &["hS1", "hS2"]);
        let buys = buys(&lines);
        assert_eq!(buys.len(), 2, "{:?} {:?}", ex.dropped, ex.counts);
        let (roster, rec) = &buys[0];
        assert_eq!(offered(roster, rec).1, Some(("grak".into(), "star".into())));
        assert!(!offered(roster, rec).0.iter().any(|(p, _)| p == "crumbleberry"));
        assert_eq!(roster["players"][rec["y"]["hire"].as_u64().unwrap() as usize]["partner"], "crumbleberry");
        // then both are on the team, 50k are left
        let (roster, rec) = &buys[1];
        assert_eq!((rec["y"].as_str(), rec["x"]["gold"].as_i64()), (Some("done"), Some(50_000)));
        let stars: Vec<&str> = roster["players"].as_array().unwrap().iter().filter(|p| p.get("hire").is_none()).filter_map(|p| p["position_id"].as_str()).filter(|p| *p != "lineman").collect();
        assert_eq!(stars, vec!["grak", "crumbleberry"]);
        assert_eq!(ex.counts.get("(buy: star player hired)"), Some(&2));
        assert_eq!(ex.counts.get("(buy: two stars that come together, one decision)"), Some(&1));
    }

    #[test]
    fn hires_that_cannot_be_told_leave_the_records_as_they_were() {
        // the report names a star, no player was added: budget less the unexplained gold, nobody offered
        let shown = game();
        let (lines, ex) = run(&shown, &shown, 300_000, (280_000, 1, 0), &[]);
        assert_eq!(ex.counts.get("(buy: star players and mercenaries not labelled: the star players added are not the number reported)"), Some(&1));
        for rec in lines.iter().filter(|l| l["t"] == "d") {
            assert!(rec.get("hire").is_none());
            assert_eq!(rec["x"]["gold"], 20_000);
        }
        assert_eq!(lines.iter().filter(|l| l["t"] == "roster").count(), 1);
    }
}
