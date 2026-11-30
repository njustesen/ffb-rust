//! Behaviour features of a game, read off its states (ml/game_bc). Shared by both binaries so the
//! human games (`ffb-replay behaviour`, replays) and the model's games (`ffb-parity --arena`) are
//! measured by the same code. Rust-only tooling: no Java counterpart.
//!
//! Feed every state of a game to `observe`, in order; `finish` gives the counts per side:
//!   turns               regular turns
//!   ball_turns          turns that ended with the side holding the ball and without a touchdown
//!   corners[k]          of those, turns with k of the carrier's four diagonal squares held by a
//!                       team-mate with a tackle zone (4 = a full cage)
//!   corners_edge[k]     the same with a diagonal square off the pitch counted as held
//!   adjacent            team-mates with a tackle zone next to the carrier, summed over ball_turns
//!   free_td_turns       turns that began with the carrier able to score without a roll (within
//!                       its movement, no dodge, no rush, no roll to activate)
//!   free_td_scored      of those, turns in which the side scored
//!   stall_turns_ok / _failed    of the others (a stall), by whether the side scored later in the drive
//!   stall_drives_ok / _failed   drives with at least one stall turn, the same way
//!   drives_received     drives in which the side had the first turn
//!   td_turn[]           per touchdown, the scorer's turn number within the drive (1 = its first)
//!   one_turn_tds        touchdowns in the first turn of a drive the side received
//!   checked_turns       turns followed by the opponent's turn in the same half without a
//!                       touchdown: the turns the turnover test can judge
//!   turnovers           of those, turns that ended in a turnover (below)
//!   turnover_unused[]   per turnover, the side's players that could still have acted
//!   cage_turns_faced    turns that began with the opponent's carrier in a full cage
//!                       (`corners_edge` = 4)
//!   cage_dives          activations that began at least two squares from a caged opposing
//!                       carrier and ended next to the square it stood on (inside the cage)
//!   cage_dives_ball_lost  of those, dives after which the carrier's side no longer held the ball
//!
//! Turnovers. Neither source records them: a replay holds the server's state changes, not the
//! coach's End Turn, and the engine's turnover is a step parameter. The test follows the rulebook's
//! list (BB2025 p.35 with the FAQ change; the other editions list the same causes) with two inputs
//! both sources have alike: the turn's first state against the first state of the opponent's turn
//! after it (the model's games are observed once per decision, the replays once per model sync, so
//! the states in between differ), and the reports of the turn (the engine's report list in the
//! arena, each sync's reports in a replay; the same Java reports, parity-checked). A turn ends in a
//! turnover when:
//!   (a) a player of the side is knocked down or falls over: down after the turn with an injury
//!       report (the armour roll) against it this turn. Placed Prone (Wrestle), Steady Footing,
//!       a Bloodlust bite, a team-mate's bad landing or being eaten, Projectile Vomit on oneself
//!       and an Animal Savagery lash-out at a team-mate (a block injury to a player not acting) are
//!       not turnovers; a team-mate a bomb knocks over is. A player prone at the start counts when
//!       it was the one acting, moved, or is worse than prone after;
//!   (b) the side held the ball at the start and does not after (carrier down or pushed out,
//!       fumble, failed catch, interception);
//!   (c) a loose ball is loose on another square after the turn, or with the opponent (a failed
//!       pick-up, a pass nobody caught);
//!   (d) the referee spotted a foul of the side (a referee report; the fouler is sent off, or
//!       stays after a won argument, still a turnover), unless a bribe worked;
//!   (e) a failed pick-up roll not followed by a successful re-roll (the ball may bounce into a
//!       team-mate's hands: still a turnover);
//! a touchdown is not counted, nor the last turn of a half (no opponent turn follows). Checked
//! 2026-11-29 against the model agent's own count (a turn it did not end itself, no touchdown) on
//! 8 games of two replays' teams: 143 of 144 judgeable turnovers found, none false; the miss (a
//! failed pick-up caught by a team-mate) led to (e). `turnover_unused` follows Java's client: a
//! player counts while its active flag is set, so one knocked prone after the turn-start refresh
//! (at the kick-off) has no activation left; the arena's eligible list (ParityRunner's) still
//! offers such a player.

use crate::decision_record::{on_pitch, skill_names};
use ffb_model::enums::{TurnMode, PS_BANNED, PS_BLOCKED, PS_MOVING, PS_PRONE, PS_STANDING};
use ffb_model::model::game::Game;
use ffb_model::report::report_id::ReportId;
use ffb_model::types::FieldCoordinate;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
struct Side {
    turns: u32,
    ball_turns: u32,
    corners: [u32; 5],
    corners_edge: [u32; 5],
    adjacent: u32,
    free_td_turns: u32,
    free_td_scored: u32,
    stall_turns_ok: u32,
    stall_turns_failed: u32,
    stall_drives_ok: u32,
    stall_drives_failed: u32,
    drives_received: u32,
    td_turn: Vec<i32>,
    one_turn_tds: u32,
    checked_turns: u32,
    turnovers: u32,
    turnover_unused: Vec<u32>,
    cage_turns_faced: u32,
    cage_dives: u32,
    cage_dives_ball_lost: u32,
    // the running drive
    drive_turns: i32,
    drive_stalls: u32,
}

/// What the side to move holds at the end of its turn: (corners held, corners held or off the
/// pitch, adjacent team-mates).
type Hold = Option<(usize, usize, u32)>;

/// Where the ball is: held by a player of the home side (true) or the away side, or loose on a square.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ball {
    Held(bool),
    Loose(FieldCoordinate),
    Elsewhere,
}
// (a player standing on a loose ball's square does not hold it)

fn ball(game: &Game) -> Ball {
    let fm = &game.field_model;
    // `ball_moving` is the engine's "nobody holds it": a ball lying on the pitch has it set
    match fm.ball_coordinate.filter(|c| on_pitch(*c)) {
        Some(c) if fm.ball_moving => Ball::Loose(c),
        Some(c) => match fm.player_at(c) {
            Some(id) => Ball::Held(game.team_home.has_player(id)),
            None => Ball::Loose(c),
        },
        None => Ball::Elsewhere,
    }
}

fn is_up(game: &Game, id: &str) -> bool {
    let fm = &game.field_model;
    fm.player_coordinate(id).is_some_and(on_pitch)
        && fm.player_state(id).is_some_and(|s| matches!(s.base(), PS_STANDING | PS_MOVING | PS_BLOCKED))
}

fn ids(game: &Game, home: bool) -> impl Iterator<Item = &str> {
    let team = if home { &game.team_home } else { &game.team_away };
    team.players.iter().map(|p| p.id.as_str())
}

fn chebyshev(a: FieldCoordinate, b: FieldCoordinate) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// An activation that began outside a full cage around the opposing carrier.
struct Dive {
    player: String,
    centre: FieldCoordinate,
    entered: bool,
}

struct Turn {
    key: (i32, bool, i32),
    free_td: bool,
    hold: Hold,
    /// players of the side up at the turn's first state, and the ball then
    up: Vec<String>,
    /// players of the side prone at the turn's first state, and where
    prone: Vec<(String, FieldCoordinate)>,
    ball: Ball,
    /// per player: seen able to act, seen acting (or done)
    able: HashSet<String>,
    acted: HashSet<String>,
    activation: Option<String>,
    dive: Option<Dive>,
    /// the referee banned a fouler of the side and no bribe saved it: the turn ends
    foul_spotted: bool,
    /// injury reports of the turn (either side's players; the test keeps the side's)
    hurt: Vec<Hurt>,
    /// the last pick-up roll of the turn failed (a re-roll that worked clears it)
    pickup_failed: bool,
}

#[derive(Default)]
pub struct Behaviour {
    sides: [Side; 2],
    seen: HashSet<(i32, bool, i32)>,
    turn: Option<Turn>,
    /// per judged turn (half, home side, its turn number): did it end in a turnover? Turns that
    /// ended in a touchdown or at the end of a half are not judged (`decisions.rs` labels)
    pub judged: HashMap<(i32, bool, i32), bool>,
    /// reports of `game.report_list` already read (the engine keeps the list for the whole game)
    reports_seen: usize,
    score: (i32, i32),
    half: i32,
    receiver: Option<bool>,
}

/// The player of `home`'s side holding the ball, and where.
fn carrier(game: &Game, home: bool) -> Option<(String, FieldCoordinate)> {
    let fm = &game.field_model;
    let c = fm.ball_coordinate.filter(|c| on_pitch(*c))?;
    if fm.ball_moving {
        return None;
    }
    let id = fm.player_at(c)?;
    (game.team_home.has_player(id) == home).then(|| (id.clone(), c))
}

fn zone_at(game: &Game, at: FieldCoordinate, of_home: bool, except: &str) -> u32 {
    let fm = &game.field_model;
    let mut n = 0;
    for dx in -1..=1 {
        for dy in -1..=1 {
            let c = FieldCoordinate::new(at.x + dx, at.y + dy);
            if (dx, dy) == (0, 0) || !on_pitch(c) {
                continue;
            }
            if let Some(id) = fm.player_at(c) {
                if id != except && game.team_home.has_player(id) == of_home && fm.player_state(id).is_some_and(|s| s.has_tacklezones()) {
                    n += 1;
                }
            }
        }
    }
    n
}

fn hold(game: &Game, home: bool) -> Hold {
    let (id, c) = carrier(game, home)?;
    let fm = &game.field_model;
    let (mut held, mut edge) = (0, 0);
    for (dx, dy) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let d = FieldCoordinate::new(c.x + dx, c.y + dy);
        if !on_pitch(d) {
            edge += 1;
        } else if fm.player_at(d).is_some_and(|p| game.team_home.has_player(p) == home && fm.player_state(p).is_some_and(|s| s.has_tacklezones())) {
            held += 1;
        }
    }
    Some((held, held + edge, zone_at(game, c, home, &id)))
}

/// Can the carrier of `home`'s side walk into the end zone without a roll?
fn free_touchdown(game: &Game, home: bool) -> bool {
    let Some((id, start)) = carrier(game, home) else { return false };
    let Some(p) = game.player(&id) else { return false };
    let fm = &game.field_model;
    let Some(state) = fm.player_state(&id) else { return false };
    if state.base() != ffb_model::enums::PS_STANDING || state.is_rooted() || state.is_hypnotized() || state.is_confused() {
        return false;
    }
    // a roll before the player may act at all
    const ROLLS: [&str; 7] = ["bonehead", "reallystupid", "unchannelledfury", "animalsavagery", "takeroot", "bloodlust", "wildanimal"];
    let skills = skill_names(game, p.starting_skills.iter().chain(&p.extra_skills).map(|s| s.skill_id));
    if skills.iter().any(|s| {
        let n: String = s.to_lowercase().chars().filter(|c| c.is_ascii_alphabetic()).collect();
        ROLLS.iter().any(|r| n.starts_with(r))
    }) {
        return false;
    }
    let goal = if home { 25 } else { 0 };
    let ma = p.movement_with_modifiers();
    let mut seen: HashSet<(i32, i32)> = HashSet::from([(start.x, start.y)]);
    let mut frontier = vec![start];
    for _ in 0..ma {
        let mut next = Vec::new();
        for a in frontier {
            if zone_at(game, a, !home, "") > 0 {
                continue; // leaving this square is a dodge
            }
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let b = FieldCoordinate::new(a.x + dx, a.y + dy);
                    if !on_pitch(b) || fm.player_at(b).is_some() || !seen.insert((b.x, b.y)) {
                        continue;
                    }
                    if b.x == goal {
                        return true;
                    }
                    next.push(b);
                }
            }
        }
        frontier = next;
    }
    false
}

/// An activation is over: count the dive it made, if any. `game` = the state after it.
fn close_dive(s: &mut Side, t: &mut Turn, game: &Game) {
    if let Some(d) = t.dive.take() {
        if d.entered {
            s.cage_dives += 1;
            if ball(game) != Ball::Held(!t.key.1) {
                s.cage_dives_ball_lost += 1;
            }
        }
    }
}

/// Injury types against a player of the active team that do not end its turn by themselves (the
/// ball rule still applies): a Bloodlust bite, a thrown team-mate's landing, a team-mate eaten,
/// Projectile Vomit on oneself.
const NOT_A_TURNOVER: [&str; 4] = ["bitten", "ttmLanding", "eatPlayer", "projectileVomit"];

/// An injury report (armour roll) against a player during a turn.
struct Hurt {
    player: String,
    injury: String,
    /// the player was the one acting when it happened
    acting: bool,
}

/// Did the turn `t` end in a turnover? `next` = the first state of the opponent's turn after it.
fn turnover(t: &Turn, next: &Game) -> bool {
    let home = t.key.1;
    let after = ball(next);
    let fm = &next.field_model;
    // (a) knocked down or fell over
    let knocked = t.hurt.iter().any(|h| {
        if NOT_A_TURNOVER.contains(&h.injury.as_str()) || is_up(next, &h.player) || !ids(next, home).any(|id| id == h.player) {
            return false;
        }
        if t.up.contains(&h.player) {
            // a team-mate knocked over by an Animal Savagery lash-out is not a turnover
            return h.acting || !h.injury.starts_with("block");
        }
        t.prone.iter().any(|(id, at)| {
            id == &h.player
                && (h.acting
                    || fm.player_coordinate(id) != Some(*at)
                    || fm.player_state(id).is_none_or(|s| s.base() != PS_PRONE))
        })
    });
    // (d) a fouler sent off
    let banned = t.up.iter().chain(t.prone.iter().map(|(id, _)| id)).any(|id| fm.player_state(id).is_some_and(|s| s.base() == PS_BANNED));
    knocked
        || banned
        || t.pickup_failed
        || t.foul_spotted
        || (t.ball == Ball::Held(home) && after != Ball::Held(home))
        || matches!((t.ball, after), (Ball::Loose(a), Ball::Loose(b)) if a != b)
        || matches!((t.ball, after), (Ball::Loose(_), Ball::Held(h)) if h != home)
}

impl Behaviour {
    /// The running turn is over. `now` = the state that ends it; `judge` = `now` is the first
    /// state of the opponent's turn in the same half, so the turnover test applies.
    fn end_turn(&mut self, scored: bool, now: Option<&Game>, judge: bool) {
        let Some(mut t) = self.turn.take() else { return };
        if let (true, false, Some(game)) = (judge, scored, now) {
            self.judged.insert(t.key, turnover(&t, game));
        }
        let s = &mut self.sides[usize::from(!t.key.1)];
        if let Some(game) = now {
            close_dive(s, &mut t, game);
            if judge && !scored {
                s.checked_turns += 1;
                if turnover(&t, game) {
                    s.turnovers += 1;
                    s.turnover_unused.push(t.able.difference(&t.acted).count() as u32);
                }
            }
        }
        if t.free_td {
            s.free_td_turns += 1;
            if scored {
                s.free_td_scored += 1;
            } else {
                s.drive_stalls += 1;
            }
        }
        if let (false, Some((held, edge, adjacent))) = (scored, t.hold) {
            s.ball_turns += 1;
            s.corners[held.min(4)] += 1;
            s.corners_edge[edge.min(4)] += 1;
            s.adjacent += adjacent;
        }
    }

    /// The drive is over; `scorer` = the side that scored, if any.
    fn end_drive(&mut self, scorer: Option<bool>) {
        for home in [true, false] {
            let s = &mut self.sides[usize::from(!home)];
            if s.drive_stalls > 0 {
                if scorer == Some(home) {
                    s.stall_turns_ok += s.drive_stalls;
                    s.stall_drives_ok += 1;
                } else {
                    s.stall_turns_failed += s.drive_stalls;
                    s.stall_drives_failed += 1;
                }
            }
            s.drive_stalls = 0;
            s.drive_turns = 0;
        }
        self.receiver = None;
    }

    /// A referee report (`ReportReferee`): `banned` = the referee spotted the foul. Read before the
    /// state that comes with it, so it lands on the turn of the foul.
    pub fn referee(&mut self, banned: bool) {
        if let (true, Some(t)) = (banned, &mut self.turn) {
            t.foul_spotted = true;
        }
    }

    /// An injury report (`ReportInjury`: an armour roll, maybe an injury) against `player`.
    pub fn injury(&mut self, player: &str, injury_type: &str) {
        if let Some(t) = &mut self.turn {
            let acting = t.activation.as_deref() == Some(player);
            t.hurt.push(Hurt { player: player.to_string(), injury: injury_type.to_string(), acting });
        }
    }

    /// A pick-up roll (`ReportSkillRoll` PICK_UP_ROLL): a failed pick-up is a turnover wherever the
    /// ball ends, even in a team-mate's hands; a re-roll that works undoes it.
    pub fn pickup(&mut self, successful: bool) {
        if let Some(t) = &mut self.turn {
            t.pickup_failed = !successful;
        }
    }

    /// One report of a replay's model sync (Java `ReportId` constant name and its JSON), read
    /// before the sync's state is observed. The arena reads the same reports off the engine.
    pub fn replay_report(&mut self, id: &str, json: &serde_json::Map<String, Value>) {
        let flag = |key: &str| json.get(key).and_then(Value::as_bool).unwrap_or(false);
        let text = |key: &str| json.get(key).and_then(Value::as_str);
        match id {
            "INJURY" => {
                if let (Some(p), Some(kind)) = (text("defenderId"), text("injuryType")) {
                    self.injury(p, kind);
                }
            }
            "REFEREE" => self.referee(flag("foulingPlayerBanned")),
            // only a spotted foul is argued
            "ARGUE_THE_CALL" => self.referee(true),
            "PICK_UP_ROLL" => self.pickup(flag("successful")),
            "BRIBES_ROLL" => self.bribe(flag("successful")),
            _ => {}
        }
    }

    /// A bribe roll (`ReportBribesRoll`): a successful bribe keeps the fouler and the turn.
    pub fn bribe(&mut self, successful: bool) {
        if let (true, Some(t)) = (successful, &mut self.turn) {
            t.foul_spotted = false;
        }
    }

    pub fn observe(&mut self, game: &Game) {
        // the engine's report list (the arena); a replay's game has none, its reports come
        // through `injury`, `referee`, `pickup` and `bribe` (replay/behaviour_cmd.rs)
        let reports = game.report_list.get_reports();
        if reports.len() < self.reports_seen {
            self.reports_seen = 0;
        }
        let new: Vec<(ReportId, Value)> =
            reports[self.reports_seen..].iter().filter_map(|r| Some((r.get_id(), r.to_json()?))).collect();
        self.reports_seen = reports.len();
        for (id, json) in new {
            match id {
                ReportId::INJURY => {
                    if let (Some(p), Some(kind)) = (json["defenderId"].as_str(), json["injuryType"].as_str()) {
                        self.injury(p, kind);
                    }
                }
                ReportId::REFEREE => self.referee(json["foulingPlayerBanned"].as_bool().unwrap_or(false)),
                ReportId::PICK_UP_ROLL => self.pickup(json["successful"].as_bool().unwrap_or(false)),
                // only a spotted foul is argued
                ReportId::ARGUE_THE_CALL => self.referee(true),
                ReportId::BRIBES_ROLL => self.bribe(json["successful"].as_bool().unwrap_or(false)),
                _ => {}
            }
        }
        let score = (game.game_result.home.score, game.game_result.away.score);
        if score != self.score {
            let scorer = score.0 > self.score.0;
            self.score = score;
            let by_mover = self.turn.as_ref().is_some_and(|t| t.key.1 == scorer);
            self.end_turn(by_mover, Some(game), false);
            let receiver = self.receiver;
            let s = &mut self.sides[usize::from(!scorer)];
            s.td_turn.push(if by_mover { s.drive_turns } else { -1 });
            if by_mover && s.drive_turns == 1 && receiver == Some(scorer) {
                s.one_turn_tds += 1;
            }
            self.end_drive(Some(scorer));
        }
        if game.half != self.half {
            self.half = game.half;
            self.end_turn(false, Some(game), false);
            self.end_drive(None);
        }
        if game.turn_mode_null || game.turn_mode != TurnMode::Regular {
            return;
        }
        let home = game.home_playing;
        let nr = if home { game.turn_data_home.turn_nr } else { game.turn_data_away.turn_nr };
        let key = (game.half, home, nr);
        if nr < 1 {
            return;
        }
        if self.turn.as_ref().is_none_or(|t| t.key != key) {
            if !self.seen.insert(key) {
                return; // a turn that is over (the counters change one after the other)
            }
            let judge = self.turn.as_ref().is_some_and(|t| t.key.1 != home && t.key.0 == game.half);
            self.end_turn(false, Some(game), judge);
            let s = &mut self.sides[usize::from(!home)];
            s.turns += 1;
            s.drive_turns += 1;
            if self.receiver.is_none() {
                self.receiver = Some(home);
                s.drives_received += 1;
            }
            if hold(game, !home).is_some_and(|(_, edge, _)| edge == 4) {
                s.cage_turns_faced += 1;
            }
            self.turn = Some(Turn {
                key,
                free_td: free_touchdown(game, home),
                hold: None,
                up: ids(game, home).filter(|id| is_up(game, id)).map(String::from).collect(),
                prone: ids(game, home)
                    .filter_map(|id| {
                        let fm = &game.field_model;
                        let at = fm.player_coordinate(id).filter(|c| on_pitch(*c))?;
                        fm.player_state(id).is_some_and(|s| s.base() == PS_PRONE).then(|| (id.to_string(), at))
                    })
                    .collect(),
                ball: ball(game),
                able: HashSet::new(),
                acted: HashSet::new(),
                activation: None,
                dive: None,
                foul_spotted: false,
                hurt: Vec::new(),
                pickup_failed: false,
            });
        }
        let Some(mut t) = self.turn.take() else { return };
        t.hold = hold(game, home);
        let fm = &game.field_model;
        // unused = able to act at some point (standing or prone, on the pitch, the active flag
        // Java's client selects by) and never seen acting
        for id in ids(game, home) {
            if fm.player_coordinate(id).is_some_and(on_pitch) && fm.player_state(id).is_some_and(|s| s.is_able_to_move()) {
                t.able.insert(id.to_string());
            } else if t.able.contains(id) {
                t.acted.insert(id.to_string());
            }
        }
        // the diver's square is checked before the activation changes: a diver that fell stays
        // on the square it fell on
        if let Some(d) = &mut t.dive {
            if fm.player_coordinate(&d.player).is_some_and(|c| chebyshev(c, d.centre) == 1) {
                d.entered = true;
            }
        }
        let acting = game.acting_player.player_id.clone().filter(|id| game.team_home.has_player(id) == home);
        if acting.is_some() && acting != t.activation {
            close_dive(&mut self.sides[usize::from(!home)], &mut t, game);
            let id = acting.clone().unwrap_or_default();
            t.acted.insert(id.clone());
            if let (Some((_, 4, _)), Some((_, centre)), Some(at)) = (hold(game, !home), carrier(game, !home), fm.player_coordinate(&id)) {
                if chebyshev(at, centre) >= 2 {
                    t.dive = Some(Dive { player: id, centre, entered: false });
                }
            }
            t.activation = acting;
        }
        self.turn = Some(t);
    }

    pub fn finish(&mut self) -> Value {
        self.end_turn(false, None, false);
        self.end_drive(None);
        let side = |s: &Side, score: i32| {
            json!({
                "score": score, "turns": s.turns, "ball_turns": s.ball_turns, "corners": s.corners, "corners_edge": s.corners_edge,
                "adjacent": s.adjacent, "free_td_turns": s.free_td_turns, "free_td_scored": s.free_td_scored,
                "stall_turns_ok": s.stall_turns_ok, "stall_turns_failed": s.stall_turns_failed,
                "stall_drives_ok": s.stall_drives_ok, "stall_drives_failed": s.stall_drives_failed,
                "drives_received": s.drives_received, "td_turn": s.td_turn, "one_turn_tds": s.one_turn_tds,
                "checked_turns": s.checked_turns, "turnovers": s.turnovers, "turnover_unused": s.turnover_unused,
                "cage_turns_faced": s.cage_turns_faced, "cage_dives": s.cage_dives, "cage_dives_ball_lost": s.cage_dives_ball_lost,
            })
        };
        json!({
            "home": side(&self.sides[0], self.score.0),
            "away": side(&self.sides[1], self.score.1),
        })
    }
}
