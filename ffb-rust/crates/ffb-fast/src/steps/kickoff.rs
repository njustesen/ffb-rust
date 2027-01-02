//! The kick-off of bb2025: the steps between the second `StepSetup` and the receiving team's
//! first `StepInitSelecting`, one sub-module a step.
//!
//! The live sequence is built by `ffb-engine/src/step/sequences.rs` (`h2_kickoff_sequence_for`,
//! `apply_dwarfen_wisdom`, `apply_ask_for_kick_after_roll`), not by
//! `generator/bb2025/kickoff.rs`; [`crate::seqs::kickoff`] is that sequence.
//!
//! One whole kick-off, in the order the engine runs it (K = the kicking team, which is
//! `home_playing` from the end of the second setup on; R = the receiving team):
//!
//! | # | step | dice (game stream) | state changes |
//! |---|------|------|------|
//! | 0 | (CoinChoice, ReceiveChoice: opening kick-off and overtime only) | coin: one draw | `home_first_offense`, `home_playing` |
//! | 1 | InitKickoff | - | in START_GAME mode: `start_half(1)`, SETUP mode, `start_turn`, `prepare_for_setup`; always pushes the two BEFORE_SETUP inducement sequences |
//! | 2 | Setup (R... the team playing), Setup | - | players placed; each valid setup hands the play over; the first pushes two BEFORE_SETUP inducement sequences |
//! | 3 | DwarfenWisdom (K), DwarfenWisdom (R) | (d3 when used) | nothing without a RESETUP_D3_PLAYERS inducement with a use left |
//! | 4 | Swarming (K) | (d3 when the team swarms) | `kicking_swarmers = 0`; nothing more without the SWARMING special rule or a LINEMAN in the reserves |
//! | 5 | Swarming (R) | (d3) | as above, without the reset |
//! | 6 | MasterChef | first drive of half 1 and 2: per chef 3 d6, home then away | re-rolls stolen; the leader registry filled, each Leader marked used |
//! | 7 | Kickoff | - | KICKOFF mode; waits for the kick square (`act::KICK_BALL`); then the leader re-rolls, the single-use re-rolls; publishes KICKOFF_START_COORDINATE; pushes two BEFORE_KICKOFF_SCATTER inducement sequences (K, R) |
//! | 8 | the two inducement sequences | - | nothing (the window offers nothing) |
//! | 9 | KickoffScatterRoll | d8 (direction), d6 (distance; d3 with Kick used) | ball on the last pitch square of the flight, moving, not in play; `out_of_bounds` on a touchback; publishes KICKING_PLAYER_COORDINATE, TOUCHBACK, KICKOFF_BOUNDS (when the ball is in R's half) |
//! | 10 | KickoffReturn | - | nothing without a Kick-Off Return player (else a window of R) |
//! | 11 | KickoffResultRoll | d6, d6 | publishes KICKOFF_RESULT |
//! | 12 | ApplyKickoffResult | by result, see [`apply_kickoff_result`] | by result |
//! | 13 | GotoLabel KICKOFF_ANIMATION | - | skips BlitzTurn (which Charge reaches by GOTO_LABEL_ON_BLITZ) |
//! | 14 | KickoffAnimation | - | ball in play; without a touchback publishes CATCH_SCATTER_THROW_IN_MODE (CATCH_KICKOFF) |
//! | 15 | CatchScatterThrowIn | catch roll or bounce d8s | the ball lands; may publish TOUCHBACK |
//! | 16 | Touchback | - | on a touchback: TOUCHBACK mode, waits for the player (`act::TOUCHBACK`); the ball to its square, KICKOFF mode; a player without tackle zones (or who cannot hold the ball) publishes CATCH_SCATTER_THROW_IN_MODE (CATCH_KICKOFF) |
//! | 17 | CatchScatterThrowIn | as 15 | as 15 |
//! | 18 | EndKickoff | - | pushes the end-turn sequence, then the AFTER_KICKOFF_TO_OPPONENT inducement sequence (K) on top |
//! | 19 | that inducement sequence, then EndTurn (KICKOFF mode) | - | the play goes to R, REGULAR mode, the turn starts; pushes the START_OF_OWN_TURN inducement sequence, then Select: InitSelecting waits |

use crate::board::{Slot, SLOTS, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::{LeaderState, SkillId};
use crate::props::{prop, skill_props, Prop};
use crate::pstate::BANNED;
use crate::state::Position;

/// The slots of a team.
#[inline]
pub fn team_slots(home: bool) -> core::ops::Range<usize> {
    if home {
        0..TEAM_SLOTS
    } else {
        TEAM_SLOTS..SLOTS
    }
}

/// `Game::has_leader`: a player of the team on the pitch (a coordinate, not a box one) who is a
/// registered leader.
pub fn has_leader(pos: &Position, home: bool) -> bool {
    let bits = pos.g.leaders[!home as usize];
    team_slots(home).any(|s| {
        let c = pos.board.coord(s as Slot);
        bits >> (s % TEAM_SLOTS) & 1 == 1 && c.is_some() && !c.is_box()
    })
}

/// bb2025 `StateMechanic::update_leader_re_rolls_for_team`.
/// A change reports `ReportLeader(team, the new state)`.
fn update_leader_re_rolls<D: Dice>(pos: &mut Position, dice: &mut D, home: bool) {
    let has = has_leader(pos, home);
    let t = &mut pos.turn[!home as usize];
    if t.leader_state == LeaderState::Used {
        return;
    }
    if has {
        if t.leader_state == LeaderState::None {
            t.leader_state = LeaderState::Available;
            t.rerolls += 1;
            if D::RECORDS {
                dice.report(crate::report::Rep::Leader { team: !home as u8, available: true });
            }
        }
    } else if t.leader_state == LeaderState::Available {
        t.leader_state = LeaderState::None;
        t.rerolls = if t.rerolls > 1 { t.rerolls - 1 } else { 0 };
        if D::RECORDS {
            dice.report(crate::report::Rep::Leader { team: !home as u8, available: false });
        }
    }
}

/// Whether any player of the game has the property (used or not).
fn anyone_has(pos: &Position, p: Prop) -> bool {
    (0..SLOTS).any(|s| pos.players[s].has_prop(p))
}

/// `UtilServerGame::update_player_state_dependent_properties`: the leader re-rolls of both
/// teams, the missing partners, the single-use re-rolls.
///
/// `false` (nothing changed) when a player has `reducesLonerRollIfPartnerIsHurt`: the partner
/// enhancement of `check_for_missing_partners` is not held. (No bb2025 skill registers the
/// property.)
#[must_use]
pub fn update_player_state_dependent_properties<D: Dice>(pos: &mut Position, dice: &mut D) -> bool {
    if anyone_has(pos, prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
        return false;
    }
    update_leader_re_rolls(pos, dice, true);
    update_leader_re_rolls(pos, dice, false);
    for home in [true, false] {
        let mut count = 0;
        for s in team_slots(home) {
            let live = pos.board.state(s as Slot).is_some_and(|st| !st.is_casualty() && st.base() != BANNED);
            if live && pos.has_unused_prop(s as Slot, prop::GRANTS_SINGLE_USE_TEAM_REROLL_WHEN_ON_PITCH) {
                count += 1;
            }
        }
        pos.turn[!home as usize].single_use_rerolls = count;
    }
    true
}

/// The one skill of the player with the property; `None` when it has none or several, or holds
/// the property without a skill.
fn skill_with(pos: &Position, s: usize, p: Prop) -> Option<SkillId> {
    let d = &pos.players[s];
    if d.temp_props().has(p) {
        return None;
    }
    let mut found = None;
    let mut i = 0;
    while i < SkillId::COUNT {
        let k = SkillId::ALL[i];
        i += 1;
        if d.has_skill(k) && skill_props(k).has(p) {
            if found.is_some() {
                return None;
            }
            found = Some(k);
        }
    }
    found
}

/// The team (home?) a step of the kick-off handles: the kicking team, or the receiving one.
#[inline]
fn handled_team(pos: &Position, handle_receiving_team: bool) -> bool {
    pos.g.home_playing != handle_receiving_team
}

/// bb2025 `StepDwarfenWisdom`: `ffb-engine/src/step/bb2025/kickoff/step_dwarfen_wisdom.rs`.
///
/// Ported whole (12-26), with `playersAtCoordinates` not held: without an inducement of usage
/// RESETUP_D3_PLAYERS with a use left the step goes on. With one: the use-inducement dialog
/// (the receiving team's step hands the play to that team first); `act::USE_INDUCEMENT` of no
/// type or `act::ACKNOWLEDGE` declines (the play back, on); Dwarfen Wisdom used: the team's
/// players on the pitch are the eligible ones, its other reserves go PRONE; nobody eligible:
/// `leave`; else a d3, the allowed number (the roll, at most the eligible players), the
/// DWARFEN_WISDOM player choice (`act::DWARFEN_WISDOM_CHOICE`): the chosen players join the
/// selection, DWARFEN_WISDOM mode, the inducement used, the chosen players on the pitch to the
/// reserves box, the team's others there inactive; the placements (`act::PLACE_PLAYER`, the
/// step does not run); END_TURN / CONFIRM_SETUP in that mode: a legal setup leaves (the PRONE
/// players back to RESERVE, the eligible players not chosen reactivated, KICKOFF mode, the play
/// back), else it waits. Any other command waits.
///
/// Unported, as `playersAtCoordinates` is not held: a placement of an eligible player who was
/// not chosen once the eligible players are known, and a selection of more players than allowed
/// (with neither, `validDwarfenWisdom` holds: the players moved are chosen ones, no more than
/// allowed). Also a choice that is empty or names a player who is not eligible (the engine
/// throws), an inducement type other than Dwarfen Wisdom, and a use-inducement answer once
/// the dialog was answered.
///
/// Payload: the flags, the roll, the allowed number and the team in one word; the eligible
/// players (a bit a team slot) in two; the chosen players likewise in two.
pub mod dwarfen_wisdom {
    use super::{handled_team, team_slots};
    use crate::board::{Slot, TEAM_SLOTS};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey, TurnMode};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::pstate::{PRONE, RESERVE};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{ind, Position};
    use crate::steps::end_turn::{put_player_into_box, set_turn_mode};
    use crate::steps::init_inducement::ty;
    use crate::steps::setup::{check_setup, setup_player};
    use crate::steps::{Field, FieldKind};

    /// `handleReceivingTeam` (bit 0), `confirmed` (bit 1), `endTurn` (bit 2), `roll` (three bits
    /// from [`ROLL_SHIFT`]), `nrOfPlayersAllowed` (three bits from [`ALLOWED_SHIFT`]), `teamId`
    /// (two bits from [`TEAM_SHIFT`]: 0 none, 1 away, 2 home), `inducementType` (bit
    /// [`TYPE_SHIFT`]: Dwarfen Wisdom chosen).
    pub const STATE: usize = 0;
    pub const HANDLE_RECEIVING_TEAM: usize = STATE;
    pub const S_RECEIVING: i16 = 1;
    pub const S_CONFIRMED: i16 = 2;
    pub const S_END_TURN: i16 = 4;
    pub const ROLL_SHIFT: u8 = 3;
    pub const ALLOWED_SHIFT: u8 = 6;
    pub const TEAM_SHIFT: u8 = 9;
    pub const TYPE_SHIFT: u8 = 11;
    pub const S_TYPE: i16 = 1 << TYPE_SHIFT;
    /// `eligiblePlayerIds`: a bit a team slot, the low 16 here and the high 16 in the next word.
    pub const ELIGIBLE: usize = 1;
    /// `playerIdsSelected`, as [`ELIGIBLE`].
    pub const SELECTED: usize = 3;

    /// The one inducement type of usage RESETUP_D3_PLAYERS (bb2025).
    pub const TYPE_NAMES: &[&str] = &["dwarfenWisdom"];

    pub const FIELDS: &[Field] = &[
        Field::bit("handleReceivingTeam", STATE, 0),
        Field::bit("confirmed", STATE, 1),
        Field::bit("endTurn", STATE, 2),
        Field::new("roll", STATE, FieldKind::Int, 0).packed(ROLL_SHIFT, 3),
        Field::new("nrOfPlayersAllowed", STATE, FieldKind::Int, 0).packed(ALLOWED_SHIFT, 3),
        Field::new("teamId", STATE, FieldKind::HomeTeam, 0).plus_one().packed(TEAM_SHIFT, 2),
        Field::new("inducementType", STATE, FieldKind::Names(TYPE_NAMES), 0).plus_one().packed(TYPE_SHIFT, 1),
        Field::new("eligiblePlayerIds", ELIGIBLE, FieldKind::PlayerSet, 0),
        Field::new("playerIdsSelected", SELECTED, FieldKind::PlayerSet, 0),
    ];
    /// `playersAtCoordinates` is not held: while a ported path waits it is the eligible players
    /// on their squares, a chosen player anywhere in DWARFEN_WISDOM mode (the bridge checks it,
    /// `view::kickoff_coordinates`).
    pub const UNSET: &[&str] = &["playersAtCoordinates"];

    fn bits(e: &Entry, at: usize) -> u32 {
        e.p[at] as u16 as u32 | (e.p[at + 1] as u16 as u32) << 16
    }

    fn set_bits(e: &mut Entry, at: usize, b: u32) {
        e.p[at] = b as u16 as i16;
        e.p[at + 1] = (b >> 16) as u16 as i16;
    }

    pub fn eligible(e: &Entry) -> u32 {
        bits(e, ELIGIBLE)
    }

    pub fn selected(e: &Entry) -> u32 {
        bits(e, SELECTED)
    }

    pub fn allowed(e: &Entry) -> i32 {
        (e.p[STATE] >> ALLOWED_SHIFT & 7) as i32
    }

    pub fn roll(e: &Entry) -> i32 {
        (e.p[STATE] >> ROLL_SHIFT & 7) as i32
    }

    /// The team the step handles (home?), once set.
    fn team(e: &Entry) -> Option<bool> {
        match e.p[STATE] >> TEAM_SHIFT & 3 {
            0 => None,
            t => Some(t == 2),
        }
    }

    fn receiving(e: &Entry) -> bool {
        e.p[STATE] & S_RECEIVING != 0
    }

    /// The team bit of `slot` (slot % TEAM_SLOTS) when it is a player of `home`, else 0.
    fn team_bit(slot: i16, home: bool) -> u32 {
        if slot < 0 || slot as usize >= crate::board::SLOTS || crate::board::is_home_slot(slot as Slot) != home {
            return 0;
        }
        1 << (slot as usize % TEAM_SLOTS)
    }

    /// `execute_step`.
    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry) -> Flow {
        if ctx.pos.g.turn_mode == TurnMode::DwarfenWisdom {
            // (a) The step stores its team before its dialog, and only its own command sets
            // DWARFEN_WISDOM (`leave` sets KICKOFF again).
            let Some(home) = team(e) else {
                debug_assert!(false, "the DWARFEN_WISDOM turn mode without the step's team");
                return Flow::Unported;
            };
            let pos = &mut ctx.pos;
            if e.p[STATE] & S_END_TURN != 0 {
                e.p[STATE] &= !S_END_TURN;
                // `validDwarfenWisdom` holds (see the module text): the setup decides.
                if check_setup(pos, pos.g.home_playing, 0) {
                    // `leave` ends with the hide (no record reads the board it changes).
                    if D::RECORDS {
                        crate::report::hide_dialog(&mut ctx.dice);
                    }
                    return leave(&mut ctx.pos, e, home);
                }
            } else {
                // `use_inducement`: the one use of Dwarfen Wisdom.
                if e.p[STATE] & S_TYPE != 0 {
                    pos.turn[!home as usize].inducements &= !ind::RESETUP;
                    if D::RECORDS {
                        // (F17.2 W2) The use in the team's set.
                        crate::report::inducement(&mut ctx.dice, home, crate::state::ity::DWARFEN_WISDOM, crate::report::ind_op::USE, 1, 0);
                    }
                }
                let pos = &mut ctx.pos;
                let chosen = selected(e);
                for s in team_slots(home) {
                    if !pos.board.coord(s as Slot).is_on_pitch() {
                        continue;
                    }
                    let Some(st) = pos.board.state(s as Slot) else { continue };
                    if chosen >> (s % TEAM_SLOTS) & 1 == 1 {
                        pos.board.set_state(s as Slot, st.change_base(RESERVE));
                        put_player_into_box(pos, s as Slot);
                    } else {
                        pos.board.set_state(s as Slot, st.change_active(false));
                    }
                }
            }
            return Flow::Continue;
        }
        let home = match team(e) {
            Some(h) => h,
            None => {
                let h = handled_team(&ctx.pos, receiving(e));
                e.p[STATE] |= (h as i16 + 1) << TEAM_SHIFT;
                h
            }
        };
        if ctx.pos.turn[!home as usize].inducements & ind::RESETUP == 0 {
            return Flow::Next;
        }
        if e.p[STATE] & S_CONFIRMED == 0 {
            if receiving(e) {
                ctx.pos.g.home_playing = !ctx.pos.g.home_playing;
            }
            // The use-inducement dialog: the engine writes the id, the parameter and the count
            // directly (a show without the timer stop).
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_INDUCEMENT, false);
            }
            return Flow::Continue;
        }
        if e.p[STATE] & S_TYPE == 0 {
            if receiving(e) {
                ctx.pos.g.home_playing = !ctx.pos.g.home_playing;
            }
            return Flow::Next;
        }
        set_bits(e, SELECTED, 0);
        let pos = &mut ctx.pos;
        let mut found = 0u32;
        for s in team_slots(home) {
            if pos.board.coord(s as Slot).is_on_pitch() {
                found |= 1 << (s % TEAM_SLOTS);
            } else if let Some(st) = pos.board.state(s as Slot) {
                if st.base() == RESERVE {
                    pos.board.set_state(s as Slot, st.change_base(PRONE));
                }
            }
        }
        set_bits(e, ELIGIBLE, found);
        if found == 0 {
            if D::RECORDS {
                crate::report::hide_dialog(&mut ctx.dice);
            }
            return leave(&mut ctx.pos, e, home);
        }
        let roll = ctx.dice.d3(RollKind::Kickoff);
        let allowed = roll.min(found.count_ones() as i32);
        e.p[STATE] = (e.p[STATE] & !(7 << ROLL_SHIFT | 7 << ALLOWED_SHIFT))
            | (roll as i16 & 7) << ROLL_SHIFT
            | (allowed as i16 & 7) << ALLOWED_SHIFT;
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::DwarfenWisdomRoll { team: !home as u8, roll: roll as i8, amount: allowed as i8 });
            // (F17.2 W2) The DWARFEN_WISDOM player choice, the timer running.
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
        }
        Flow::Continue
    }

    /// `leave` (DWARFEN_WISDOM_REACTIVATE on).
    fn leave(pos: &mut Position, e: &Entry, home: bool) -> Flow {
        let (eligible, chosen) = (eligible(e), selected(e));
        for s in team_slots(home) {
            let Some(st) = pos.board.state(s as Slot) else { continue };
            let bit = 1u32 << (s % TEAM_SLOTS);
            if st.base() == PRONE {
                pos.board.set_state(s as Slot, st.change_base(RESERVE));
            } else if eligible & bit != 0 && chosen & bit == 0 && !st.is_active() {
                pos.board.set_state(s as Slot, st.change_active(true));
            }
        }
        set_turn_mode(pos, TurnMode::Kickoff);
        if receiving(e) {
            pos.g.home_playing = !pos.g.home_playing;
        }
        Flow::Next
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        execute(ctx, e)
    }

    /// `handle_command`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
        let dw_mode = ctx.pos.g.turn_mode == TurnMode::DwarfenWisdom;
        match a.kind {
            act::USE_INDUCEMENT | act::ACKNOWLEDGE => {
                if a.kind == act::ACKNOWLEDGE && e.p[STATE] & S_CONFIRMED != 0 {
                    return Flow::Continue;
                }
                if e.p[STATE] & S_CONFIRMED != 0 {
                    return Flow::Unported;
                }
                let t = if a.kind == act::USE_INDUCEMENT { a.a } else { ty::NONE };
                match t {
                    ty::NONE => e.p[STATE] &= !S_TYPE,
                    ty::DWARFEN_WISDOM => e.p[STATE] |= S_TYPE,
                    _ => return Flow::Unported,
                }
                e.p[STATE] |= S_CONFIRMED;
            }
            // CLIENT_END_TURN, valid only in DWARFEN_WISDOM mode (END_TURN_COMMAND_VALIDATOR).
            act::END_TURN | act::CONFIRM_SETUP if dw_mode => e.p[STATE] |= S_END_TURN,
            act::PLACE_PLAYER => {
                if a.a < 0 || a.a as usize >= crate::board::SLOTS {
                    return Flow::Unported;
                }
                if let Some(home) = team(e) {
                    if team_bit(a.a, home) & eligible(e) & !selected(e) != 0 {
                        return Flow::Unported;
                    }
                }
                setup_player(&mut ctx.pos, a.a as Slot, crate::geom::Coord::unpack(a.b));
                return Flow::Continue;
            }
            act::DWARFEN_WISDOM_CHOICE => {
                let Some(home) = team(e) else { return Flow::Unported };
                let mut chosen = 0u32;
                for c in a.path.as_slice() {
                    let b = team_bit(c.x as i16, home);
                    if b == 0 || b & eligible(e) == 0 {
                        return Flow::Unported;
                    }
                    chosen |= b;
                }
                if chosen == 0 {
                    return Flow::Unported;
                }
                let all = selected(e) | chosen;
                if all.count_ones() as i32 > allowed(e) {
                    return Flow::Unported;
                }
                set_bits(e, SELECTED, all);
                set_turn_mode(&mut ctx.pos, TurnMode::DwarfenWisdom);
            }
            _ => return Flow::Continue,
        }
        execute(ctx, e)
    }

    /// `set_parameter`: HANDLE_RECEIVING_TEAM, not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::HandleReceivingTeam {
            e.p[STATE] = (e.p[STATE] & !S_RECEIVING) | (p.v != 0) as i16;
        }
        Recv::Pass
    }
}

/// bb2025 `StepSwarming`: `ffb-engine/src/step/bb2025/kickoff/step_swarming.rs`.
///
/// Ported whole, but for a leave that meets a player `refresh_players_for_turn_start` cannot
/// refresh (unported there). The kicking team's step resets `kicking_swarmers`; a team without
/// the SWARMING special rule, or without a LINEMAN in the reserves, goes on. A team that
/// swarms: its players on the pitch go inactive, its other reserves PRONE, the receiving team
/// takes the play, SWARMING mode, a d3; the step waits, also as the stack top (`push_self`).
/// `act::PLACE_PLAYER` places a player and waits; `act::CONFIRM_SETUP` ends: no more active
/// players on the pitch than the roll and a legal setup with that many swarmers leave (the
/// PRONE players back to RESERVE, the players refreshed, the play back or the kicking team's
/// swarmers counted, KICKOFF mode); else it waits again.
///
/// Payload: the flag, the roll, `end_turn`, and the team (0 = none, 1 = away, 2 = home).
pub mod swarming {
    use super::{handled_team, team_slots};
    use crate::board::Slot;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey, TurnMode};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::pstate::{PRONE, RESERVE};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::end_turn::{refresh_players_for_turn_start, set_turn_mode};
    use crate::steps::setup::{check_setup, setup_player};
    use crate::steps::{Field, FieldKind};

    pub const HANDLE_RECEIVING_TEAM: usize = 0;
    pub const ROLL: usize = 1;
    pub const END_TURN: usize = 2;
    pub const TEAM: usize = 3;

    pub const FIELDS: &[Field] = &[
        Field::flag("handleReceivingTeam", HANDLE_RECEIVING_TEAM),
        Field::new("swarmingPlayerRoll", ROLL, FieldKind::Int, 0),
        Field::flag("endTurn", END_TURN),
        Field::new("teamId", TEAM, FieldKind::HomeTeam, 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let receiving = e.p[HANDLE_RECEIVING_TEAM] != 0;
        if pos.g.turn_mode == TurnMode::Swarming {
            if e.p[END_TURN] != 0 {
                e.p[END_TURN] = 0;
                let placed = match e.p[TEAM] {
                    0 => 0,
                    t => team_slots(t == 2)
                        .filter(|&s| {
                            pos.board.coord(s as Slot).is_on_pitch() && pos.board.state(s as Slot).is_some_and(|st| st.is_active())
                        })
                        .count() as i32,
                };
                let roll = e.p[ROLL] as i32;
                if placed > roll {
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SWARMING_ERROR, false);
                    }
                    return Flow::Continue;
                }
                if check_setup(pos, pos.g.home_playing, roll) {
                    // `leave`
                    if e.p[TEAM] != 0 {
                        for s in team_slots(e.p[TEAM] == 2) {
                            if let Some(st) = pos.board.state(s as Slot) {
                                if st.base() == PRONE {
                                    pos.board.set_state(s as Slot, st.change_base(RESERVE));
                                }
                            }
                        }
                    }
                    if refresh_players_for_turn_start(pos).is_err() {
                        // (a) It refuses only a players table that holds `hasToMissTurn`, which
                        // no bb2025 skill has (only the Baleful Hex overlay grants it).
                        debug_assert!(false, "a players table with hasToMissTurn");
                        return Flow::Unported;
                    }
                    if receiving {
                        pos.g.home_playing = !pos.g.home_playing;
                    } else {
                        pos.g.kicking_swarmers = placed as _;
                    }
                    set_turn_mode(pos, TurnMode::Kickoff);
                    if D::RECORDS {
                        crate::report::hide_dialog(&mut ctx.dice);
                    }
                    return Flow::Next;
                }
            }
            return Flow::Continue;
        }
        if !receiving {
            pos.g.kicking_swarmers = 0;
        }
        let home = handled_team(pos, receiving);
        e.p[TEAM] = home as i16 + 1;
        if !pos.g.swarming_team[!home as usize] {
            return Flow::Next;
        }
        let reserve = |s: usize| {
            !pos.board.coord(s as Slot).is_on_pitch() && pos.board.state(s as Slot).is_some_and(|st| st.base() == RESERVE)
        };
        if !team_slots(home).any(|s| reserve(s) && pos.players[s].lineman) {
            return Flow::Next;
        }
        for s in team_slots(home) {
            let Some(st) = pos.board.state(s as Slot) else { continue };
            if pos.board.coord(s as Slot).is_on_pitch() {
                pos.board.set_state(s as Slot, st.change_active(false));
            } else if st.base() == RESERVE && !pos.players[s].lineman {
                pos.board.set_state(s as Slot, st.change_base(PRONE));
            }
        }
        if receiving {
            pos.g.home_playing = !pos.g.home_playing;
        }
        set_turn_mode(pos, TurnMode::Swarming);
        e.p[ROLL] = ctx.dice.d3(RollKind::Kickoff) as i16;
        // `ReportSwarmingRoll(team, rolledAmount)`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::SwarmingRoll { team: !home as u8, roll: e.p[ROLL] as i8 });
        }
        e.p[END_TURN] = 0;
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SWARMING, false);
        }
        fx.push_self();
        Flow::Continue
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    /// `handle_command`: CONFIRM_SETUP ends; PLACE_PLAYER places and waits (the step is not
    /// run); any other command only runs the step.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match a.kind {
            act::CONFIRM_SETUP => e.p[END_TURN] = 1,
            act::PLACE_PLAYER => {
                let slot = if a.a == crate::steps::NO_PLAYER { crate::board::NO_SLOT } else { a.a as Slot };
                setup_player(&mut ctx.pos, slot, Coord::unpack(a.b));
                return Flow::Continue;
            }
            _ => {}
        }
        execute(ctx, e, fx)
    }

    /// `set_parameter`: HANDLE_RECEIVING_TEAM, not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::HandleReceivingTeam {
            e.p[HANDLE_RECEIVING_TEAM] = p.v as i16;
        }
        Recv::Pass
    }
}

/// bb2025 `StepMasterChef`: `ffb-engine/src/step/bb2025/start/step_master_chef.rs`.
///
/// Ported whole, but for a Leader whose property comes without exactly one skill (unported).
/// On the first drive of half 1 and 2: per Master Chef three d6 (home's chefs first), each
/// above 3 steals a re-roll; then every player with the unused `grantsTeamReRollWhenOnPitch`
/// is marked used and, on the pitch, registered as a leader.
pub mod master_chef {
    use super::{skill_with, team_slots};
    use crate::board::Slot;
    use crate::dice::{Dice, RollKind};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::Field;
    use crate::board::TEAM_SLOTS;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// `roll_master_chef_for_team`: the re-rolls the team's chefs steal.
    fn roll<D: Dice>(ctx: &mut Ctx<D>, home: bool) -> i8 {
        let mut stolen = 0;
        let mut chef = 0;
        while chef < ctx.pos.turn[!home as usize].chefs {
            chef += 1;
            let mut dice = [0u8; 3];
            let mut n = 0;
            for d in dice.iter_mut() {
                *d = ctx.dice.d6(RollKind::Kickoff) as u8;
                if *d > 3 {
                    n += 1;
                }
            }
            stolen += n;
            if D::RECORDS {
                // `ReportMasterChefRoll(teamId, [d1, d2, d3], reRollsStolen)`, one per chef.
                ctx.dice.report(crate::report::Rep::MasterChefRoll { team: !home as u8, dice, stolen: n });
            }
        }
        stolen
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        if !(ctx.pos.g.half < 3 && ctx.pos.turn[0].turn_nr == 0 && ctx.pos.turn[1].turn_nr == 0) {
            return Flow::Next;
        }
        let stolen_home = roll(ctx, true);
        let stolen_away = roll(ctx, false);
        let pos = &mut ctx.pos;
        pos.turn[0].rerolls = (pos.turn[0].rerolls - stolen_away).max(0) + stolen_home;
        pos.turn[1].rerolls = (pos.turn[1].rerolls - stolen_home).max(0) + stolen_away;
        // `set_leaders` (home, away), newest revision.
        let p = prop::GRANTS_TEAM_RE_ROLL_WHEN_ON_PITCH;
        for home in [true, false] {
            for s in team_slots(home) {
                if !pos.has_unused_prop(s as Slot, p) {
                    continue;
                }
                // (a) Leader is the one skill with the property, and no temporary grant has it.
                let Some(skill) = skill_with(pos, s, p) else {
                    debug_assert!(false, "a leader property without the one skill");
                    return Flow::Unported;
                };
                pos.used[s].insert(skill);
                let c = pos.board.coord(s as Slot);
                if c.is_some() && !c.is_box() {
                    pos.g.leaders[!home as usize] |= 1 << (s % TEAM_SLOTS);
                }
            }
        }
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepKickoff`: `ffb-engine/src/step/bb2025/kickoff/step_kickoff.rs`.
///
/// Ported whole, but for a game with a `reducesLonerRollIfPartnerIsHurt` player (see
/// [`update_player_state_dependent_properties`]). Without a square: KICKOFF mode, wait.
/// `act::KICK_BALL` gives the square (mirrored when the away team kicks); then the
/// state-dependent properties, KICKOFF_START_COORDINATE, and the two BEFORE_KICKOFF_SCATTER
/// inducement sequences. Any other command only runs the step.
///
/// Payload: the square, with a phase bit that says it is there.
pub mod kick {
    use super::update_player_state_dependent_properties;
    use crate::dice::Dice;
    use crate::enums::{ParamKey, TurnMode};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::init_inducement::{inducement, phase};
    use crate::steps::{Field, FieldKind};

    pub const START: usize = 0;
    pub const PH_START: u8 = 1;

    pub const FIELDS: &[Field] = &[Field::new("kickoffStartCoordinate", START, FieldKind::Coord, 0).written(PH_START)];
    pub const UNSET: &[&str] = &[];

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if e.phase & PH_START == 0 {
            set_turn_mode(pos, TurnMode::Kickoff);
            return Flow::Continue;
        }
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        if !update_player_state_dependent_properties(pos, &mut ctx.dice) {
            debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        fx.publish(ParamKey::KickoffStartCoordinate, e.p[START] as i32);
        inducement(fx, phase::BEFORE_KICKOFF_SCATTER, pos.g.home_playing, false);
        inducement(fx, phase::BEFORE_KICKOFF_SCATTER, !pos.g.home_playing, false);
        Flow::Next
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if a.kind == act::KICK_BALL {
            let c = Coord::unpack(a.a);
            let c = if ctx.pos.g.home_playing { c } else { c.transform() };
            e.p[START] = c.pack();
            e.phase |= PH_START;
        }
        execute(ctx, e, fx)
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepInitKickoff`: `ffb-engine/src/step/bb2025/kickoff/step_init_kickoff.rs`.
///
/// Ported: the two BEFORE_SETUP inducement sequences (the other team's, then the playing
/// team's); START_GAME mode (the first half starts: `end_turn::start_game`). Unported: a
/// first half that starts on state that is not held (see `end_turn::start_game`).
pub mod init_kickoff {
    use crate::dice::Dice;
    use crate::enums::TurnMode;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::init_inducement::{inducement, phase};
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
        // (`game.turn_mode` reads START_GAME also while the mode is still unset.)
        if ctx.pos.g.turn_mode == TurnMode::StartGame {
            if D::RECORDS {
                crate::report::hide_dialog(&mut ctx.dice);
            }
            if !crate::steps::end_turn::start_game(&mut ctx.pos) {
                // `start_game` refuses only Two for One and a used Ghostly Flames / Then I Started
                // Blastin' / I'll Carry You.
                debug_assert!(false, "Two for One and the bb2020 once-a-half skills are refused at entry (entry::class_c)");
                return Flow::Unported;
            }
            // `ReportStartHalf(1)` of `start_half` in the START_GAME branch (the reports after it
            // in `start_game` are not carried).
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::StartHalf { half: 1 });
                // `add_apothecaries` (home, away), then `add_re_rolls` (home, away): a
                // `ReportInducement(team, type, value)` for a wandering apothecary / an extra
                // team training bought.
                crate::steps::end_turn::report_half_inducements(&ctx.pos, &mut ctx.dice, true);
            }
        }
        let home = ctx.pos.g.home_playing;
        inducement(fx, phase::BEFORE_SETUP, !home, false);
        inducement(fx, phase::BEFORE_SETUP, home, false);
        Flow::Next
    }

    /// `set_parameter`: the engine step takes none.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `FieldCoordinateBounds::is_in_bounds` for the bounds (x0, y0)..=(x1, y1).
#[inline]
const fn within(c: crate::geom::Coord, x0: i8, y0: i8, x1: i8, y1: i8) -> bool {
    c.x >= x0 && c.y >= y0 && c.x <= x1 && c.y <= y1
}

/// The value of a KICKOFF_BOUNDS parameter: the receiving half (the only bounds the scatter
/// roll publishes).
pub const BOUNDS_HALF_HOME: i32 = 1;
pub const BOUNDS_HALF_AWAY: i32 = 2;

/// bb2025 `StepKickoffScatterRoll`:
/// `ffb-engine/src/step/bb2025/kickoff/step_kickoff_scatter_roll.rs`.
///
/// Ported: the kicker is found (the kicking team's players in its centre field, else on its
/// line of scrimmage; one with `canReduceKickDistance` first, else the first of the team; none:
/// the default square); a d8 and a d6 move the ball from the kick square; it is put on the last
/// pitch square of the flight, moving, not in play; a flight that ends outside the receiving
/// half is a touchback (`out_of_bounds`). Publishes KICKING_PLAYER_COORDINATE, TOUCHBACK and,
/// inside the half, KICKOFF_BOUNDS.
/// A kicker with `canReduceKickDistance` (Kick): the skill-use question (`act::USE_SKILL`) first;
/// used (a command naming a skill with the property), the distance is a d3. Any other command
/// asks again.
///
/// Payload: the kick square with its phase bit, and the kicker's square while the question
/// waits ([`crate::steps::sq_word`]; the kicker is the player on it, nobody moves while the
/// question waits). The rest of what the step writes when it rolls is not held: it leaves in
/// the same run.
pub mod scatter_roll {
    use super::{team_slots, within, BOUNDS_HALF_AWAY, BOUNDS_HALF_HOME};
    use crate::board::{Slot, NO_SLOT};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey, SkillId};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::DIRECTIONS;
    use crate::steps::{sq_word, word_sq, Field, FieldKind};

    pub const START: usize = 0;
    /// The kicker's square while the Kick question waits ([`sq_word`]; 0 = not found yet).
    pub const KICKER: usize = 1;
    pub const PH_START: u8 = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("kickoffStartCoordinate", START, FieldKind::Coord, 0).written(PH_START),
        Field::square("kickingPlayerCoordinate", KICKER),
    ];
    pub const UNSET: &[&str] = &["useKickChoice", "scatterDirection", "scatterDistance", "kickoffBounds", "touchback"];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        roll(ctx, e, fx, None)
    }

    /// `handle_command`: a `UseSkill` naming a skill with `canReduceKickDistance` is the
    /// answer; then `execute_step`, which asks again without one.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let kick = a.kind == act::USE_SKILL
            && a.b >= 0
            && (a.b as usize) < SkillId::COUNT
            && crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::CAN_REDUCE_KICK_DISTANCE);
        // Used: `ReportSkillUse(kicker, the command's skill, true, HALVE_KICKOFF_SCATTER)`, the
        // kicker of the question (none before it).
        if D::RECORDS && kick && a.a != 0 {
            let kicker = if e.p[KICKER] != 0 { ctx.pos.board.player_at(word_sq(e.p[KICKER])) } else { NO_SLOT };
            ctx.dice.report(crate::report::Rep::SkillUse {
                slot: kicker,
                skill: SkillId::from_u8(a.b as u8),
                used: true,
                use_: crate::report::su::HALVE_KICKOFF_SCATTER,
                null_skill: false,
            });
        }
        roll(ctx, e, fx, if kick { Some(a.a != 0) } else { None })
    }

    /// `execute_step` with `useKickChoice` (`None` while unset).
    fn roll<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, use_kick: Option<bool>) -> Flow {
        if e.phase & PH_START == 0 {
            return Flow::Continue;
        }
        let start = Coord::unpack(e.p[START]);
        let home = ctx.pos.g.home_playing;
        // Asked before: the kicker stands on his square.
        if e.p[KICKER] != 0 {
            let at = word_sq(e.p[KICKER]);
            let kicker = ctx.pos.board.player_at(at);
            if kicker == NO_SLOT {
                // (a) Nobody moves while the Kick question waits.
                debug_assert!(false, "the kicker left his square during the Kick question");
                return Flow::Unported;
            }
            return match use_kick {
                None => {
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                    }
                    Flow::Continue
                }
                Some(used) => scatter(ctx, fx, start, home, at, used),
            };
        }
        let (kicker, kicking_coordinate) = find_kicker(&ctx.pos, home);
        if kicker != NO_SLOT && ctx.pos.players[kicker as usize].has_prop(prop::CAN_REDUCE_KICK_DISTANCE) {
            // The skill-use question (the kicker's square is now set).
            e.p[KICKER] = sq_word(kicking_coordinate);
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
            }
            return Flow::Continue;
        }
        scatter(ctx, fx, start, home, kicking_coordinate, false)
    }

    /// `findKickingPlayer`: the kicking team's players in its centre field, else on its line of
    /// scrimmage; one with `canReduceKickDistance` first, else the first of the team. The kicker
    /// (`NO_SLOT` for none) and his square (none: the default square).
    pub(super) fn find_kicker(pos: &crate::state::Position, home: bool) -> (Slot, Coord) {
        let (centre, los) = if home { ((0, 4, 11, 10), (12, 4, 12, 10)) } else { ((14, 4, 25, 10), (13, 4, 13, 10)) };
        let mut kicker = NO_SLOT;
        for bounds in [centre, los] {
            let mut first = NO_SLOT;
            let mut with_kick = NO_SLOT;
            for s in team_slots(home) {
                let c = pos.board.coord(s as Slot);
                if c.is_none() || !within(c, bounds.0, bounds.1, bounds.2, bounds.3) {
                    continue;
                }
                if first == NO_SLOT {
                    first = s as Slot;
                }
                if with_kick == NO_SLOT && pos.players[s].has_prop(prop::CAN_REDUCE_KICK_DISTANCE) {
                    with_kick = s as Slot;
                }
            }
            if first != NO_SLOT {
                kicker = if with_kick != NO_SLOT { with_kick } else { first };
                break;
            }
        }
        let coord = if kicker != NO_SLOT {
            pos.board.coord(kicker)
        } else if home {
            Coord::new(0, 7)
        } else {
            Coord::new(25, 7)
        };
        (kicker, coord)
    }

    /// The d8 and the d6 (a d3 with Kick used), the ball, the touchback.
    fn scatter<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, start: Coord, home: bool, kicking_coordinate: Coord, use_kick: bool) -> Flow {
        let dir_roll = ctx.dice.scatter_direction();
        let raw_distance = if use_kick { ctx.dice.d3(RollKind::Kickoff) } else { ctx.dice.d6(RollKind::Kickoff) };
        // `ReportKickoffScatter` comes after the ball is placed, before the touchback event:
        // the ball's placement makes no record, so it is made first here.
        report_scatter(ctx, start, dir_roll, raw_distance);
        land(ctx, fx, start, home, kicking_coordinate, dir_roll, raw_distance)
    }

    /// `ReportKickoffScatter(start + raw_distance squares, direction, dir_roll, raw_distance)`.
    pub(super) fn report_scatter<D: Dice>(ctx: &mut Ctx<D>, start: Coord, dir_roll: i32, raw_distance: i32) {
        if D::RECORDS {
            let end = start.step(DIRECTIONS[(dir_roll - 1) as usize], raw_distance as i8);
            ctx.dice.report(crate::report::Rep::KickoffScatter { end_x: end.x, end_y: end.y, roll: dir_roll as i8, distance: raw_distance as i8 });
        }
    }

    /// The flight of `raw_distance` squares in the direction of `dir_roll` from `start`: the
    /// ball on its last pitch square, moving, not in play; the touchback; the parameters.
    pub(super) fn land<D: Dice>(
        ctx: &mut Ctx<D>,
        fx: &mut Fx,
        start: Coord,
        home: bool,
        kicking_coordinate: Coord,
        dir_roll: i32,
        raw_distance: i32,
    ) -> Flow {
        let direction = DIRECTIONS[(dir_roll - 1) as usize];
        let ball_end = start.step(direction, raw_distance as i8);
        let mut distance = raw_distance;
        let mut last_valid = ball_end;
        while !last_valid.is_on_pitch() {
            distance -= 1;
            last_valid = start.step(direction, distance as i8);
            if distance < 0 {
                last_valid = start;
                break;
            }
        }
        let pos = &mut ctx.pos;
        pos.g.ball_in_play = false;
        pos.g.ball = last_valid;
        pos.g.ball_moving = true;
        // The receiving half: HALF_AWAY while home kicks, else HALF_HOME.
        let in_half = if home { within(ball_end, 13, 0, 25, 14) } else { within(ball_end, 0, 0, 12, 14) };
        let touchback = !in_half;
        if touchback {
            pos.g.out_of_bounds = true;
            // `ReportEvent("The ball lands out of bounds -> TOUCHBACK!!")`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::Event { code: crate::report::event::KICKOFF_TOUCHBACK });
            }
        }
        fx.publish(ParamKey::KickingPlayerCoordinate, kicking_coordinate.pack() as i32);
        fx.publish(ParamKey::Touchback, touchback as i32);
        if in_half {
            fx.publish(ParamKey::KickoffBounds, if home { BOUNDS_HALF_AWAY } else { BOUNDS_HALF_HOME });
        }
        Flow::Next
    }

    /// `set_parameter`: KICKOFF_START_COORDINATE, not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::KickoffStartCoordinate {
            e.p[START] = p.v as i16;
            e.phase |= PH_START;
        }
        Recv::Pass
    }
}

/// bb2025 `StepKickoffScatterRollAskAfter` (the option `askForKickAfterRoll`):
/// `ffb-engine/src/step/bb2025/kickoff/step_kickoff_scatter_roll_ask_after.rs`.
///
/// Ported whole: the d8 and the d6 are rolled first and the kicker found (as
/// [`scatter_roll::find_kicker`]); a kicker with `canReduceKickDistance` is asked then (the
/// step waits); any `UseSkill` is the answer (the engine takes it whatever the skill), any
/// other command goes on without it. Used, the distance is half the d6, rounded up. Then the
/// ball lands as in `StepKickoffScatterRoll` (`scatter_roll::land`).
///
/// Payload: the kick square with its phase bit; the kicker's square, the direction roll and the
/// d6 once rolled (all of them are set while the question waits). The choice and what the step
/// writes when it lands are not held: it leaves in the same run.
pub mod scatter_roll_ask_after {
    use super::scatter_roll::{find_kicker, land, report_scatter};
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::ParamKey;
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::pushback::DIR_NAMES;
    use crate::steps::{sq_word, word_sq, Field, FieldKind};

    pub const START: usize = 0;
    pub const KICKER: usize = 1;
    /// The direction roll (1 to 8; 0 = not rolled).
    pub const DIRECTION: usize = 2;
    pub const DISTANCE: usize = 3;
    pub const PH_START: u8 = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("kickoffStartCoordinate", START, FieldKind::Coord, 0).written(PH_START),
        Field::square("kickingPlayerCoordinate", KICKER),
        Field::new("scatterDirection", DIRECTION, FieldKind::Names(&DIR_NAMES), 0).plus_one(),
        Field::new("scatterDistance", DISTANCE, FieldKind::Int, 0),
    ];
    pub const UNSET: &[&str] = &["useKickChoice", "kickoffBounds", "touchback"];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx, None)
    }

    /// `handle_command`: a `UseSkill` is the choice; then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx, (a.kind == act::USE_SKILL).then_some(a.a != 0))
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, choice: Option<bool>) -> Flow {
        if e.phase & PH_START == 0 {
            return Flow::Continue;
        }
        let start = Coord::unpack(e.p[START]);
        let home = ctx.pos.g.home_playing;
        if e.p[DIRECTION] == 0 {
            // Phase 1: the rolls, the kicker, the question.
            let dir_roll = ctx.dice.scatter_direction();
            let distance = ctx.dice.d6(RollKind::Kickoff);
            let (kicker, kicking_coordinate) = find_kicker(&ctx.pos, home);
            // `ReportKickoffScatter` of the d6, before the question.
            report_scatter(ctx, start, dir_roll, distance);
            if kicker != NO_SLOT && ctx.pos.players[kicker as usize].has_prop(prop::CAN_REDUCE_KICK_DISTANCE) {
                e.p[DIRECTION] = dir_roll as i16;
                e.p[DISTANCE] = distance as i16;
                e.p[KICKER] = sq_word(kicking_coordinate);
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::KICK_SKILL, false);
                }
                return Flow::Continue;
            }
            return land(ctx, fx, start, home, kicking_coordinate, dir_roll, distance);
        }
        // Phase 2, after the question.
        let distance = e.p[DISTANCE] as i32;
        let distance = if choice == Some(true) { (distance + 1) / 2 } else { distance };
        // Used, a kicker with the skill: `ReportSkillUse(kicker, Kick, true, HALVE_KICKOFF_SCATTER)`.
        if D::RECORDS && choice == Some(true) {
            let kicker = ctx.pos.board.player_at(word_sq(e.p[KICKER]));
            if kicker != NO_SLOT && ctx.pos.players[kicker as usize].has_prop(prop::CAN_REDUCE_KICK_DISTANCE) {
                ctx.dice.report(crate::report::Rep::SkillUse {
                    slot: kicker,
                    skill: crate::enums::SkillId::Kick,
                    used: true,
                    use_: crate::report::su::HALVE_KICKOFF_SCATTER,
                    null_skill: false,
                });
            }
        }
        land(ctx, fx, start, home, word_sq(e.p[KICKER]), e.p[DIRECTION] as i32, distance)
    }

    /// `set_parameter`: KICKOFF_START_COORDINATE, not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::KickoffStartCoordinate {
            e.p[START] = p.v as i16;
            e.phase |= PH_START;
        }
        Recv::Pass
    }
}

/// `StepKickoffReturn`: `ffb-engine/src/step/phase/kickoff/step_kickoff_return.rs`.
///
/// Ported whole, but for a player `change_player_action_to_none` or
/// `refresh_players_for_turn_start` cannot handle (unported there). Nobody of the receiving team
/// on the pitch may move during the kick-off (`canMoveDuringKickOffScatter` with no opposing
/// tackle zone next to him; the newest revision, which does not exclude the line of scrimmage),
/// or a touchback: the next step. Else the window opens: every other player of the team on the
/// pitch goes inactive, the receiving team takes the play, KICKOFF_RETURN mode, and a Select
/// sequence is pushed over this step. Met again in that mode: a player let go before he acted
/// (END_PLAYER_ACTION, not acted, no END_TURN) is deselected and a new Select sequence pushed;
/// with END_PLAYER_ACTION or END_TURN the acting player is cleared, the play goes back, KICKOFF
/// mode, the players are refreshed; then the next step. (The dialog and the track numbers are
/// not held.) The engine step consumes END_TURN and END_PLAYER_ACTION only while its window is
/// open, which is KICKOFF_RETURN mode: `Bb25::set_param` stores and consumes them in that mode.
pub mod kickoff_return {
    use super::team_slots;
    use crate::acting::acted;
    use crate::board::Slot;
    use crate::dice::Dice;
    use crate::enums::{ParamKey, TurnMode};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::moves::adjacent_with_tacklezones;
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::seqs;
    use crate::stack::Entry;
    use crate::state::Position;
    use crate::steps::end_feeding::change_player_action_to_none;
    use crate::steps::end_turn::{refresh_players_for_turn_start, set_turn_mode};
    use crate::steps::Field;

    pub const TOUCHBACK: usize = 0;
    pub const END_PLAYER_ACTION: usize = 1;
    pub const END_TURN: usize = 2;

    pub const FIELDS: &[Field] = &[
        Field::flag("touchback", TOUCHBACK),
        Field::flag("endPlayerAction", END_PLAYER_ACTION),
        Field::flag("endTurn", END_TURN),
    ];
    pub const UNSET: &[&str] = &[];

    /// The window's Select sequence (`window_select_sequence`) over this step (`push_self`).
    fn push_select(fx: &mut Fx) -> Flow {
        fx.push_self();
        seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false });
        Flow::Continue
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if pos.g.turn_mode == TurnMode::KickoffReturn {
            let (end_action, end_turn) = (e.p[END_PLAYER_ACTION] != 0, e.p[END_TURN] != 0);
            if end_action && !acted(pos) && !end_turn {
                // A player let go before he acted: the window stays open.
                if change_player_action_to_none(pos).is_err() {
                    debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                return push_select(fx);
            }
            if end_action || end_turn {
                if change_player_action_to_none(pos).is_err() {
                    debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                pos.g.home_playing = !pos.g.home_playing;
                set_turn_mode(pos, TurnMode::Kickoff);
                if refresh_players_for_turn_start(pos).is_err() {
                    return Flow::Unported;
                }
            }
            return Flow::Next;
        }
        let kicking_home = pos.g.home_playing;
        // `canMoveDuringKickOffScatter` with no opposing tackle zone next to him.
        let free = |pos: &Position, s: usize| {
            pos.players[s].has_prop(prop::CAN_MOVE_DURING_KICK_OFF_SCATTER)
                && adjacent_with_tacklezones(pos, kicking_home, pos.board.coord(s as Slot)) == 0
        };
        let on_pitch = |pos: &Position, s: usize| {
            let c = pos.board.coord(s as Slot);
            c.is_some() && !c.is_box()
        };
        let candidate = team_slots(!kicking_home).any(|s| on_pitch(pos, s) && free(pos, s));
        if !candidate || e.p[TOUCHBACK] != 0 {
            return Flow::Next;
        }
        // The passive players (every other player of the team on the pitch) go inactive. The
        // tackle zones read are the kicking team's, which this loop does not change.
        for s in team_slots(!kicking_home) {
            if on_pitch(pos, s) && !free(pos, s) {
                if let Some(st) = pos.board.state(s as Slot) {
                    pos.board.set_state(s as Slot, st.change_active(false));
                }
            }
        }
        pos.g.home_playing = !pos.g.home_playing;
        set_turn_mode(pos, TurnMode::KickoffReturn);
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::KICKOFF_RETURN, false);
        }
        push_select(fx)
    }

    /// `set_parameter`: TOUCHBACK, END_PLAYER_ACTION, END_TURN stored. (Consumption: see the
    /// module comment.)
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::Touchback => e.p[TOUCHBACK] = p.v as i16,
            ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = p.v as i16,
            ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
            _ => {}
        }
        Recv::Pass
    }
}

/// The kick-off results as the fast core names them: the total of the two dice.
pub mod result {
    pub const GET_THE_REF: i32 = 2;
    pub const TIME_OUT: i32 = 3;
    pub const SOLID_DEFENCE: i32 = 4;
    pub const HIGH_KICK: i32 = 5;
    pub const CHEERING_FANS: i32 = 6;
    pub const BRILLIANT_COACHING: i32 = 7;
    pub const WEATHER_CHANGE: i32 = 8;
    pub const QUICK_SNAP: i32 = 9;
    pub const CHARGE: i32 = 10;
    pub const DODGY_SNACK: i32 = 11;
    pub const PITCH_INVASION: i32 = 12;
}

/// bb2025 `StepKickoffResultRoll`:
/// `ffb-engine/src/step/bb2025/kickoff/step_kickoff_result_roll.rs`.
///
/// Ported whole: before overtime, or with `overtimeKickOffResults` "all", two d6 and KICKOFF_RESULT
/// (a [`result`] value) published; in overtime "randomBlitzOrSolidDefence" one d6 (1-3 Solid
/// Defence, 4-6 Charge: the valid-roll pairs sum to 4 or 10), "blitz" Charge, "solidDefence" Solid
/// Defence, any other value the kicking coach's dialog (the step waits; the answer
/// `KICKOFF_RESULT_CHOICE` publishes the chosen result, any other command waits again).
pub mod result_roll {
    use crate::dice::{Dice, RollKind};
    use crate::enums::ParamKey;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::opt;
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    /// Set only once the step rolled (it leaves in the same run); null while the dialog waits.
    pub const UNSET: &[&str] = &["kickoffResult"];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        let o = ctx.pos.g.options;
        // The dice the report shows (0, 0: none).
        let (result, d1, d2) = if ctx.pos.g.half < 3 || o & opt::OVERTIME_KICKOFF_ALL != 0 {
            let d1 = ctx.dice.d6(RollKind::Kickoff);
            let d2 = ctx.dice.d6(RollKind::Kickoff);
            (d1 + d2, d1, d2)
        } else if o & opt::OVERTIME_KICKOFF_RANDOM != 0 {
            // The engine's valid-roll pair of the d6 (they sum to 4 or 10).
            const PAIRS: [[i32; 2]; 6] = [[1, 3], [2, 2], [3, 1], [6, 4], [5, 5], [4, 6]];
            let [d1, d2] = PAIRS[(ctx.dice.d6(RollKind::Kickoff) - 1).clamp(0, 5) as usize];
            (d1 + d2, d1, d2)
        } else if o & opt::OVERTIME_KICKOFF_BLITZ != 0 {
            (super::result::CHARGE, 0, 0)
        } else if o & opt::OVERTIME_KICKOFF_SOLID_DEFENCE != 0 {
            (super::result::SOLID_DEFENCE, 0, 0)
        } else {
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::KICK_OFF_RESULT, false);
            }
            return Flow::Continue;
        };
        // `ReportKickoffResult(result, roll)`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::KickoffResult { result: result as i8, d1: d1 as i8, d2: d2 as i8 });
        }
        fx.publish(ParamKey::KickoffResult, result);
        Flow::Next
    }

    /// `handle_command`: CLIENT_KICK_OFF_RESULT_CHOICE publishes the chosen result (`a`); any
    /// other command leaves the dialog open.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if a.kind != act::KICKOFF_RESULT_CHOICE {
            return Flow::Continue;
        }
        // `ReportKickoffResult(the choice, [])`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::KickoffResult { result: a.a as i8, d1: 0, d2: 0 });
        }
        fx.publish(ParamKey::KickoffResult, a.a as i32);
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepApplyKickoffResult`:
/// `ffb-engine/src/step/bb2025/kickoff/step_apply_kickoff_result.rs`.
///
/// | result | dice | ported | unported |
/// |---|---|---|---|
/// | Get the Ref | - | a bribe each | - |
/// | Time-out | - | both turn counters +1, or -1 from the kicking team's turn 6 on | - |
/// | Solid Defence | d3 | the kicking team's reserves go PRONE; nobody eligible: on; else the player choice, and nobody chosen: SOLID_DEFENCE mode, the reserves back, KICKOFF mode, on; chosen players (no more than allowed): SOLID_DEFENCE mode, the chosen to the reserves box, the others inactive; the placements; END_TURN / CONFIRM_SETUP: a legal setup leaves (the reserves back, KICKOFF mode), else the step waits again | a placement of an eligible player who was not chosen, more players chosen than allowed |
/// | High Kick | - | a touchback or a player under the ball: on; else the receiving team plays in HIGH_KICK mode, its marked players pinned, until END_TURN (nobody free: on at once) | a placement |
/// | Cheering Fans | d6 home (a 1 again with a mascot), d6 away (likewise) | the higher total (roll + cheerleaders), both on a tie, gets an additional assist, mirrored into the turn data | - |
/// | Brilliant Coaching | d6, d6 | the higher total (roll + coaches), both on a tie, gets a re-roll for the drive | - |
/// | Weather Change | d6, d6; nice weather without a touchback: up to three d8 | the weather; exhausted players to RESERVE in sweltering heat; the gust moves the ball, leaving the bounds is a touchback; TOUCHBACK published | - |
/// | Quick Snap | d3 | the receiving team plays in QUICK_SNAP mode, its marked players inactive, until END_TURN (nobody active: on at once) | a placement |
/// | Charge | d3 | no kicking player free of tackle zones: KICKOFF mode, on; else the player choice, and nobody chosen: KICKOFF mode, on; chosen players: the team's other players on the pitch inactive, GOTO_LABEL_ON_BLITZ (the blitz turn, [`blitz_turn`]) | - |
/// | Dodgy Snack | d6, d6; a random player of the lower team (both on a tie); a d6 each | a 1: the player to the reserves; else the snack (`ov::SNACK`: MA - 1 and AV - 1 to the end of the drive); the state-dependent properties | a full overlay, the partner enhancement |
/// | Pitch Invasion | d6, d6, d3; a pick (`range`) a stunned player | the lower total (roll + fan factor), both on a tie, has up to d3 random standing players STUNNED, each with an APOTHECARY (the team's mode) and a CONSUME_PARAMETER pushed | a Ball & Chain player picked (his injury roll) |
///
/// A step that has no result waits (the engine's `cont`).
///
/// Payload: the two labels in one word; the touchback, `end_kickoff` and the two counters in
/// one; the result (low byte) and the bounds (`BOUNDS_*`, from bit 8) in one; the eligible
/// players as a bit set in two; the chosen players (`selected_players`) in one, a bit per
/// eligible player in slot order.
pub mod apply_kickoff_result {
    use super::{result, team_slots, within, BOUNDS_HALF_AWAY, BOUNDS_HALF_HOME};
    use crate::board::{Slot, TEAM_SLOTS};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, TurnMode, Weather};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::moves::adjacent_with_tacklezones;
    use crate::pstate::{EXHAUSTED, PRONE, RESERVE, STANDING};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{ind, ov, Position};
    use crate::steps::catch_scatter_throw_in::DIRECTIONS;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::{Field, FieldKind};

    /// GOTO_LABEL_ON_END (low byte) and GOTO_LABEL_ON_BLITZ (high byte).
    pub const LABELS: usize = 0;
    /// `S_TOUCHBACK`, `S_END_KICKOFF`, `nr_of_players_allowed` (four bits from `ALLOWED_SHIFT`),
    /// `nr_of_moved_players` (four bits from `MOVED_SHIFT`).
    pub const STATE: usize = 1;
    pub const S_TOUCHBACK: i16 = 1;
    pub const S_END_KICKOFF: i16 = 2;
    pub const ALLOWED_SHIFT: u8 = 2;
    pub const MOVED_SHIFT: u8 = 6;
    /// Result (low byte) and bounds (from bit 8).
    pub const RESULT: usize = 2;
    /// `eligible_players`: a bit a slot of the kicking team (slot % TEAM_SLOTS), the low 16
    /// here and the high 16 in the next word.
    pub const ELIGIBLE: usize = 3;
    /// `selected_players` (JSON `playerIdsSelected`, loaded by the bridge, which knows the
    /// eligible players): bit i = the i-th eligible player in slot order ([`selected_word`]).
    pub const SELECTED: usize = 5;

    /// `KickoffResult::name` by [`result`] value.
    pub const RESULT_NAMES: &[&str] = &[
        "-",
        "--",
        "Get the Ref",
        "Time-out",
        "Solid Defence",
        "High Kick",
        "Cheering Fans",
        "Brilliant Coaching",
        "Weather Change",
        "Quick Snap",
        "Charge",
        "Dodgy Snack",
        "Pitch Invasion",
    ];

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", LABELS).packed(0, 8),
        Field::label("gotoLabelOnBlitz", LABELS).packed(8, 8),
        Field::bit("touchback", STATE, 0),
        Field::bit("endKickoff", STATE, 1),
        Field::new("nrOfPlayersAllowed", STATE, FieldKind::Int, 0).packed(ALLOWED_SHIFT, 4),
        Field::new("nrOfPlayers", STATE, FieldKind::Int, 0).packed(MOVED_SHIFT, 4),
        Field::new("kickoffResult", RESULT, FieldKind::Names(RESULT_NAMES), 0).packed(0, 8),
        Field::new("kickoffBounds", RESULT, FieldKind::Bounds, 0).packed(8, 2),
        Field::new("eligiblePlayerIds", ELIGIBLE, FieldKind::PlayerSet, 0),
    ];
    /// `playersAtCoordinates` is not held: while a ported path waits it is the eligible players
    /// on their squares, a chosen player of a Solid Defence anywhere (the bridge checks that;
    /// see `kickoff_coordinates` there). `playerIdsSelected` is [`SELECTED`], which the bridge
    /// loads apart (its word depends on `eligiblePlayerIds`).
    pub const UNSET: &[&str] = &["playersAtCoordinates", "playerId", "coordinateTo"];

    /// The chosen players as eligible bits (slot % TEAM_SLOTS).
    pub fn selected(e: &Entry) -> u32 {
        expand(eligible(e), e.p[SELECTED] as u16)
    }

    /// The players of `eligible` (a bit a slot % TEAM_SLOTS) whose rank in slot order is set
    /// in `ranks`.
    pub fn expand(eligible: u32, ranks: u16) -> u32 {
        let mut out = 0u32;
        let mut rest = eligible;
        let mut i = 0;
        while rest != 0 && i < 16 {
            let low = rest & rest.wrapping_neg();
            if ranks >> i & 1 == 1 {
                out |= low;
            }
            rest &= rest - 1;
            i += 1;
        }
        out
    }

    /// The [`SELECTED`] word of `chosen` (eligible bits). `None`: a chosen player is not
    /// eligible or ranks 16th or later among the eligible players.
    pub fn selected_word(eligible: u32, chosen: u32) -> Option<i16> {
        if chosen & !eligible != 0 {
            return None;
        }
        let mut w = 0u16;
        let mut rest = eligible;
        let mut i = 0;
        while rest != 0 {
            let low = rest & rest.wrapping_neg();
            if chosen & low != 0 {
                if i >= 16 {
                    return None;
                }
                w |= 1 << i;
            }
            rest &= rest - 1;
            i += 1;
        }
        Some(w as i16)
    }

    /// The eligible bit of `s` for the playing team, 0 for another slot.
    fn team_bit(pos: &Position, s: i16) -> u32 {
        if s < 0 || s as usize >= crate::board::SLOTS || crate::board::is_home_slot(s as Slot) != pos.g.home_playing {
            return 0;
        }
        1 << (s as usize % TEAM_SLOTS)
    }

    /// The eligible bits of the players a KICKOFF_CHOICE names (`selected_players.extend` keeps
    /// the eligible ones only).
    pub fn chosen_bits(pos: &Position, a: &Action, eligible: u32) -> u32 {
        let mut bits = 0u32;
        for c in a.path.as_slice() {
            bits |= team_bit(pos, c.x as i16);
        }
        bits & eligible
    }

    pub fn goto_on_end(e: &Entry) -> Label {
        Label::from_u8(e.p[LABELS] as u8)
    }

    pub fn goto_on_blitz(e: &Entry) -> Label {
        Label::from_u8((e.p[LABELS] as u16 >> 8) as u8)
    }

    pub fn allowed(e: &Entry) -> i32 {
        (e.p[STATE] >> ALLOWED_SHIFT & 15) as i32
    }

    fn set_allowed(e: &mut Entry, n: i32) {
        e.p[STATE] = (e.p[STATE] & !(15 << ALLOWED_SHIFT)) | ((n as i16 & 15) << ALLOWED_SHIFT);
    }

    /// The eligible players: a bit a slot of the team (slot % TEAM_SLOTS).
    pub fn eligible(e: &Entry) -> u32 {
        e.p[ELIGIBLE] as u16 as u32 | (e.p[ELIGIBLE + 1] as u16 as u32) << 16
    }

    fn set_eligible(e: &mut Entry, bits: u32) {
        e.p[ELIGIBLE] = bits as u16 as i16;
        e.p[ELIGIBLE + 1] = (bits >> 16) as u16 as i16;
    }

    /// The team's players on the pitch with no opposing tackle zone next to them, a bit each.
    fn free_on_pitch(pos: &Position, home: bool) -> u32 {
        let mut bits = 0u32;
        for s in team_slots(home) {
            let c = pos.board.coord(s as Slot);
            if c.is_on_pitch() && adjacent_with_tacklezones(pos, !home, c) == 0 {
                bits |= 1 << (s % TEAM_SLOTS);
            }
        }
        bits
    }

    /// bb2025 `leaveSolidDefence`.
    fn leave_solid_defence(pos: &mut Position) -> Flow {
        pos.g.kicking_swarmers = 0;
        set_turn_mode(pos, TurnMode::Kickoff);
        for s in team_slots(pos.g.home_playing) {
            if let Some(st) = pos.board.state(s as Slot) {
                if st.base() == PRONE {
                    pos.board.set_state(s as Slot, st.change_base(RESERVE));
                }
            }
        }
        Flow::Next
    }

    /// `stun_players` on the newest revision (BALL_AND_CHAIN_PITCH_INVASION on): up to `count`
    /// random standing players of the team, each drawn from those left (`range`); for each the
    /// APOTHECARY step of the team's mode with a CONSUME_PARAMETER (INJURY_RESULT) below it is
    /// pushed, then the player is stunned (`injury::stun_player`; the parameters the engine
    /// returns are discarded but a Ball & Chain player's injury, which reaches that step).
    fn stun_players<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, home: bool, count: i32) -> Result<(), crate::acting::Unported> {
        use crate::enums::{ApothecaryMode, StepId};
        use crate::steps::{apothecary, consume_parameter};
        let apothecary_mode = if home { ApothecaryMode::Home } else { ApothecaryMode::Away };
        let mode = apothecary_mode as i16;
        let mut standing = [0 as Slot; TEAM_SLOTS];
        let mut n = 0;
        for s in team_slots(home) {
            if ctx.pos.board.state(s as Slot).is_some_and(|st| st.base() == STANDING) {
                standing[n] = s as Slot;
                n += 1;
            }
        }
        for _ in 0..count {
            if n == 0 {
                break;
            }
            let i = ctx.dice.range(n as u32, RollKind::Kickoff) as usize;
            let slot = standing[i];
            standing.copy_within(i + 1..n, i);
            n -= 1;
            let apo = Entry::new(StepId::Apothecary).with(apothecary::APOTHECARY_MODE, mode + 1);
            // The engine's ordered effects (`out.ordered`).
            fx.then_push(&[apo, consume_parameter::injury_result_consumer()]);
            // The player joins the `affectedPlayers` of `ReportKickoffPitchInvasion`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::PitchInvasionPlayer { slot });
            }
            crate::injury::stun_player(ctx, fx, slot, apothecary_mode)?;
        }
        Ok(())
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx, false, None)
    }

    /// `handle_command`. The engine step's `choice_made` has no JSON key; it is false whenever
    /// a step waits outside SOLID_DEFENCE mode: a Charge leaves in the execution that sets it,
    /// and a Solid Defence sets it together with the mode. A step met in SOLID_DEFENCE mode is
    /// not played.
    ///
    /// Ported: END_TURN and CONFIRM_SETUP (the placements are declined or done), the empty
    /// player choice (`act::SELECT_NONE`) and a SELECT_PLAYER of a player who is not eligible
    /// (both: nobody chosen); a placement (PLACE_PLAYER) outside QUICK_SNAP mode (the player is
    /// set up, the step is not executed: the High Kick move) and in a Quick Snap (`moved_player`
    /// and `to_coordinate`, which live for the one execution of this command); the chosen
    /// players (SELECT_PLAYER of an eligible player, `act::KICKOFF_CHOICE` of the result's
    /// mode). In SOLID_DEFENCE mode `choice_made` is true (the mode is set with it): every
    /// command but a placement executes the step.
    ///
    /// Unported, as `playersAtCoordinates` is not held: a placement of a Solid Defence's
    /// eligible player who is not chosen (with only chosen players moved and no more chosen
    /// than allowed, `validSolidDefence` holds), a Solid Defence choice of more players than
    /// allowed. Also a KICKOFF_CHOICE of the other mode, of another result or before the step
    /// ran, and a choice of a player ranked 16th or later among the eligible players.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let result = (e.p[RESULT] & 0xff) as i32;
        if pos.g.turn_mode == TurnMode::SolidDefence {
            if result != result::SOLID_DEFENCE {
                return Flow::Unported;
            }
            match a.kind {
                act::PLACE_PLAYER => {
                    if a.a < 0 || a.a as usize >= crate::board::SLOTS {
                        return Flow::Unported;
                    }
                    if team_bit(pos, a.a) & eligible(e) & !selected(e) != 0 {
                        return Flow::Unported;
                    }
                    crate::steps::setup::setup_player(pos, a.a as Slot, crate::geom::Coord::unpack(a.b));
                    return Flow::Continue;
                }
                act::END_TURN | act::CONFIRM_SETUP => e.p[STATE] |= S_END_KICKOFF,
                act::KICKOFF_CHOICE => {
                    let chosen = selected(e) | chosen_bits(pos, a, eligible(e));
                    if chosen.count_ones() as i32 > allowed(e) {
                        return Flow::Unported;
                    }
                    let Some(w) = selected_word(eligible(e), chosen) else { return Flow::Unported };
                    e.p[SELECTED] = w;
                }
                _ => {}
            }
            return execute(ctx, e, fx, true, None);
        }
        let mut choice_made = false;
        let mut placed = None;
        match a.kind {
            act::PLACE_PLAYER => {
                if a.a < 0 || a.a as usize >= crate::board::SLOTS {
                    return Flow::Unported;
                }
                let to = crate::geom::Coord::unpack(a.b);
                if pos.g.turn_mode != TurnMode::QuickSnap {
                    // A Solid Defence's eligible player moves before the choice.
                    if result == result::SOLID_DEFENCE && team_bit(pos, a.a) & eligible(e) != 0 {
                        return Flow::Unported;
                    }
                    // CLIENT_SETUP_PLAYER outside a Quick Snap: SKIP_STEP after the placement.
                    crate::steps::setup::setup_player(pos, a.a as Slot, to);
                    return Flow::Continue;
                }
                // Only a Quick Snap reads the moved player; another result would keep it.
                if result != result::QUICK_SNAP {
                    return Flow::Unported;
                }
                placed = Some((a.a as Slot, to));
            }
            act::END_TURN => {
                e.p[STATE] |= S_END_KICKOFF;
                if result == result::CHARGE {
                    choice_made = true;
                }
                if pos.g.turn_mode == TurnMode::QuickSnap {
                    pos.g.home_playing = !pos.g.home_playing;
                    set_turn_mode(pos, TurnMode::Kickoff);
                }
            }
            act::CONFIRM_SETUP => e.p[STATE] |= S_END_KICKOFF,
            act::SELECT_PLAYER | act::SELECT_NONE
                if eligible(e) != 0 && (result == result::CHARGE || result == result::SOLID_DEFENCE) =>
            {
                let chosen = if a.kind == act::SELECT_PLAYER { team_bit(pos, a.a) & eligible(e) } else { 0 };
                let Some(w) = selected_word(eligible(e), chosen) else { return Flow::Unported };
                e.p[SELECTED] = w;
                choice_made = true;
                if result == result::SOLID_DEFENCE {
                    set_turn_mode(pos, TurnMode::SolidDefence);
                }
            }
            act::KICKOFF_CHOICE => {
                let mode_result = if a.b == 0 { result::SOLID_DEFENCE } else { result::CHARGE };
                if eligible(e) == 0 || result != mode_result {
                    return Flow::Unported;
                }
                let chosen = chosen_bits(pos, a, eligible(e));
                if result == result::SOLID_DEFENCE && chosen.count_ones() as i32 > allowed(e) {
                    return Flow::Unported;
                }
                let Some(w) = selected_word(eligible(e), chosen) else { return Flow::Unported };
                e.p[SELECTED] = w;
                choice_made = true;
                if result == result::SOLID_DEFENCE {
                    set_turn_mode(pos, TurnMode::SolidDefence);
                }
            }
            _ => {}
        }
        execute(ctx, e, fx, choice_made, placed)
    }

    /// `count_active_players_on_field`: the playing team's active players on the pitch.
    fn active_on_field(pos: &Position) -> i32 {
        let mut n = 0;
        for s in team_slots(pos.g.home_playing) {
            if pos.board.coord(s as Slot).is_on_pitch() && pos.board.state(s as Slot).is_some_and(|st| st.is_active()) {
                n += 1;
            }
        }
        n
    }

    fn moved(e: &Entry) -> i32 {
        (e.p[STATE] >> MOVED_SHIFT & 15) as i32
    }

    /// `execute_step`. `placed`: the Quick Snap placement of this command (`moved_player`,
    /// `to_coordinate`; the command's square, the away team's still to be mirrored).
    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, choice_made: bool, placed: Option<(Slot, crate::geom::Coord)>) -> Flow {
        let touchback = e.p[STATE] & S_TOUCHBACK != 0;
        let end_kickoff = e.p[STATE] & S_END_KICKOFF != 0;
        let bounds = (e.p[RESULT] >> 8) as i32;
        let home = ctx.pos.g.home_playing;
        match (e.p[RESULT] & 0xff) as i32 {
            0 => Flow::Continue,
            result::GET_THE_REF => {
                ctx.pos.turn[0].bribes += 1;
                ctx.pos.turn[1].bribes += 1;
                if D::RECORDS {
                    // (F17.2 W2) `handle_get_the_ref`: the bribes' value one more in both sets.
                    use crate::report::{ind_op, inducement};
                    inducement(&mut ctx.dice, true, crate::state::ity::BRIBES, ind_op::ADD_VALUE, 1, 0);
                    inducement(&mut ctx.dice, false, crate::state::ity::BRIBES, ind_op::ADD_VALUE, 1, 0);
                }
                Flow::Next
            }
            result::TIME_OUT => {
                let pos = &mut ctx.pos;
                let kicking_turn = pos.turn[!home as usize].turn_nr;
                let modifier = if kicking_turn >= 6 { -1 } else { 1 };
                pos.turn[0].turn_nr += modifier;
                pos.turn[1].turn_nr += modifier;
                // `ReportKickoffTimeout(kickingTeamTurn, turnModifier)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::KickoffTimeout { turn: kicking_turn as i8, modifier: modifier as i8 });
                }
                Flow::Next
            }
            result::SOLID_DEFENCE => {
                let pos = &mut ctx.pos;
                if pos.g.turn_mode == TurnMode::SolidDefence {
                    if end_kickoff {
                        // `validSolidDefence` holds (see `command`): the setup decides.
                        if crate::steps::setup::check_setup(pos, home, pos.g.kicking_swarmers as i32) {
                            return leave_solid_defence(pos);
                        }
                        e.p[STATE] &= !S_END_KICKOFF;
                        return Flow::Continue;
                    }
                    if !choice_made {
                        return Flow::Continue;
                    }
                    let chosen = selected(e);
                    if chosen == 0 {
                        return leave_solid_defence(pos);
                    }
                    // The chosen players on the pitch to the reserves box, the others there
                    // inactive.
                    for s in team_slots(home) {
                        if !pos.board.coord(s as Slot).is_on_pitch() {
                            continue;
                        }
                        let Some(st) = pos.board.state(s as Slot) else { continue };
                        if chosen >> (s % TEAM_SLOTS) & 1 == 1 {
                            pos.board.set_state(s as Slot, st.change_base(RESERVE));
                            crate::steps::end_turn::put_player_into_box(pos, s as Slot);
                        } else {
                            pos.board.set_state(s as Slot, st.change_active(false));
                        }
                    }
                    return Flow::Continue;
                }
                if eligible(e) != 0 {
                    return Flow::Continue;
                }
                let free = free_on_pitch(pos, home);
                for s in team_slots(home) {
                    if pos.board.coord(s as Slot).is_on_pitch() {
                        continue;
                    }
                    if let Some(st) = pos.board.state(s as Slot) {
                        if st.base() == RESERVE {
                            pos.board.set_state(s as Slot, st.change_base(PRONE));
                        }
                    }
                }
                let roll = ctx.dice.d3(RollKind::Kickoff);
                let allowed_n = (roll + 3).min(free.count_ones() as i32);
                set_allowed(e, allowed_n);
                set_eligible(e, free);
                // `ReportSolidDefenceRoll(acting team, roll, nrOfPlayersAllowed)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::SolidDefenceRoll { team: !home as u8, roll: roll as i8, amount: allowed_n as i8 });
                }
                if free == 0 {
                    Flow::Next
                } else {
                    // The SOLID_DEFENCE player choice.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                    }
                    Flow::Continue
                }
            }
            result::HIGH_KICK => {
                let pos = &mut ctx.pos;
                if pos.g.turn_mode == TurnMode::HighKick {
                    if !end_kickoff {
                        return Flow::Continue;
                    }
                    pos.g.home_playing = !home;
                    set_turn_mode(pos, TurnMode::Kickoff);
                    return Flow::Next;
                }
                let catcher = pos.g.ball.is_some() && pos.board.player_at(pos.g.ball) != crate::board::NO_SLOT;
                if touchback || catcher {
                    return Flow::Next;
                }
                // The receiving team plays; `pin_players_in_tacklezones`.
                pos.g.home_playing = !home;
                set_turn_mode(pos, TurnMode::HighKick);
                for s in team_slots(!home) {
                    let Some(st) = pos.board.state(s as Slot) else { continue };
                    let c = pos.board.coord(s as Slot);
                    if st.is_active() && c.is_some() && adjacent_with_tacklezones(pos, home, c) != 0 {
                        pos.board.set_state(s as Slot, st.change_active(false));
                    }
                }
                let any_active = team_slots(!home).any(|s| pos.board.state(s as Slot).is_some_and(|st| st.is_active()));
                if any_active {
                    return Flow::Continue;
                }
                pos.g.home_playing = home;
                set_turn_mode(pos, TurnMode::Kickoff);
                Flow::Next
            }
            result::CHEERING_FANS => {
                let mut rolls = [0i32; 2];
                let mut rerolled = 0u8;
                for t in 0..2 {
                    rolls[t] = ctx.dice.d6(RollKind::Kickoff);
                    if rolls[t] == 1 && ctx.pos.turn[t].inducements & ind::REROLL_CHEERING_FANS != 0 {
                        rerolled |= 1 << t;
                        rolls[t] = ctx.dice.d6(RollKind::Kickoff);
                    }
                }
                let pos = &mut ctx.pos;
                let total_home = rolls[0] + pos.g.cheerleaders[0] as i32 + pos.turn[0].add_cheerleaders as i32;
                let total_away = rolls[1] + pos.g.cheerleaders[1] as i32 + pos.turn[1].add_cheerleaders as i32;
                let mut winners = 0u8;
                if total_home >= total_away {
                    pos.g.home_additional_assists += 1;
                    winners |= 1;
                }
                if total_away >= total_home {
                    pos.g.away_additional_assists += 1;
                    winners |= 2;
                }
                pos.turn[0].cheering_fans_block_assist = pos.g.home_additional_assists;
                pos.turn[1].cheering_fans_block_assist = pos.g.away_additional_assists;
                // `ReportCheeringFans(winners, rollHome, rollAway, rerolled)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::CheeringFans { roll_home: rolls[0] as i8, roll_away: rolls[1] as i8, winners, rerolled });
                }
                Flow::Next
            }
            result::BRILLIANT_COACHING => {
                let roll_home = ctx.dice.d6(RollKind::Kickoff);
                let roll_away = ctx.dice.d6(RollKind::Kickoff);
                let pos = &mut ctx.pos;
                let total_home = roll_home + pos.g.assistant_coaches[0] as i32 + pos.turn[0].add_coaches as i32;
                let total_away = roll_away + pos.g.assistant_coaches[1] as i32 + pos.turn[1].add_coaches as i32;
                if total_home >= total_away {
                    pos.turn[0].rerolls += 1;
                    pos.turn[0].rerolls_brilliant_coaching_one_drive += 1;
                }
                if total_away >= total_home {
                    pos.turn[1].rerolls += 1;
                    pos.turn[1].rerolls_brilliant_coaching_one_drive += 1;
                }
                // `ReportKickoffExtraReRoll(rollHome, rollAway, the higher total's team or none)`.
                if D::RECORDS {
                    let team = if total_home == total_away { 2 } else if total_home > total_away { 0 } else { 1 };
                    ctx.dice.report(crate::report::Rep::ExtraReRoll { roll_home: roll_home as i8, roll_away: roll_away as i8, team });
                }
                Flow::Next
            }
            result::WEATHER_CHANGE => {
                let d1 = ctx.dice.d6(RollKind::Weather);
                let d2 = ctx.dice.d6(RollKind::Weather);
                let total = d1 + d2;
                // `ReportWeather(weather, weatherRoll)`, before the weather's changes.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::Weather { d1: d1 as i8, d2: d2 as i8 });
                }
                // `Weather::for_roll`
                let weather = match total {
                    2 => Weather::SwelteringHeat,
                    3 => Weather::VerySunny,
                    11 => Weather::PouringRain,
                    12 => Weather::Blizzard,
                    _ => Weather::Nice,
                };
                ctx.pos.g.weather = weather;
                if weather == Weather::SwelteringHeat {
                    for s in 0..crate::board::SLOTS {
                        if let Some(st) = ctx.pos.board.state(s as Slot) {
                            if st.base() == EXHAUSTED {
                                ctx.pos.board.set_state(s as Slot, st.change_base(RESERVE));
                            }
                        }
                    }
                }
                let mut touchback = touchback;
                if !touchback && weather == Weather::Nice && ctx.pos.g.ball.is_some() {
                    let mut last_valid = ctx.pos.g.ball;
                    let mut i = 0;
                    // The gust's rolls, the one that leaves the bounds included (the report's).
                    let mut gust = [0i8; 3];
                    while i < 3 {
                        i += 1;
                        let roll = ctx.dice.scatter_direction();
                        gust[i - 1] = roll as i8;
                        let candidate = last_valid.step(DIRECTIONS[(roll - 1) as usize], 1);
                        let inside = match bounds {
                            BOUNDS_HALF_HOME => within(candidate, 0, 0, 12, 14),
                            BOUNDS_HALF_AWAY => within(candidate, 13, 0, 25, 14),
                            _ => candidate.is_on_pitch(),
                        };
                        touchback = !inside;
                        if inside {
                            last_valid = candidate;
                            ctx.pos.g.ball = candidate;
                        } else {
                            ctx.pos.g.ball = last_valid;
                            break;
                        }
                    }
                    // `ReportScatterBall` of the gust of wind.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::ScatterBall { rolls: gust, n: i as u8, gust: true, carried: false });
                    }
                }
                e.p[STATE] = (e.p[STATE] & !S_TOUCHBACK) | touchback as i16;
                fx.publish(ParamKey::Touchback, touchback as i32);
                Flow::Next
            }
            result::QUICK_SNAP => {
                if end_kickoff {
                    return Flow::Next;
                }
                let pos = &mut ctx.pos;
                if pos.g.turn_mode == TurnMode::QuickSnap {
                    // `handleQuickSnap` :582-645.
                    let Some((slot, to)) = placed else {
                        return Flow::Continue;
                    };
                    let mut moved_one = false;
                    if moved(e) < allowed(e) {
                        let normalized = if crate::board::is_home_slot(slot) { to } else { to.transform() };
                        // The same square again, or an occupied one: the engine waits with the
                        // moved player kept in its JSON, which the payload does not hold.
                        if pos.board.coord(slot) == normalized || pos.board.player_at(normalized) != crate::board::NO_SLOT {
                            return Flow::Unported;
                        }
                        let n = moved(e) + 1;
                        e.p[STATE] = (e.p[STATE] & !(15 << MOVED_SHIFT)) | ((n as i16 & 15) << MOVED_SHIFT);
                        crate::steps::setup::setup_player(pos, slot, to);
                        let active = active_on_field(pos);
                        if D::RECORDS {
                            // `ReportKickoffSequenceActivationsCount(moved, activeOnField, allowed)`.
                            ctx.dice.report(crate::report::Rep::KickoffActivationsCount { amount: n as i8, available: active as i8, limit: allowed(e) as i8 });
                        }
                        if n == allowed(e) || active == 0 {
                            e.p[STATE] |= S_END_KICKOFF;
                            if D::RECORDS {
                                // `ReportKickoffSequenceActivationsExhausted(limitReached)`.
                                ctx.dice.report(crate::report::Rep::KickoffActivationsExhausted { limit_reached: n == allowed(e) });
                            }
                        }
                        // This step goes back on the stack under TRAP_DOOR and
                        // APOTHECARY(TRAP_DOOR), PLAYER_ENTERING_SQUARE = the moved player.
                        use crate::enums::{ApothecaryMode, StepId};
                        use crate::steps::apothecary;
                        fx.push_self();
                        fx.push(&[
                            Entry::new(StepId::TrapDoor),
                            Entry::new(StepId::Apothecary).with(apothecary::APOTHECARY_MODE, ApothecaryMode::TrapDoor as i16 + 1),
                        ]);
                        fx.publish(ParamKey::PlayerEnteringSquare, slot as i32);
                        moved_one = true;
                    }
                    if e.p[STATE] & S_END_KICKOFF != 0 {
                        pos.g.home_playing = !pos.g.home_playing;
                        set_turn_mode(pos, TurnMode::Kickoff);
                        return Flow::Next;
                    }
                    return if moved_one { Flow::Next } else { Flow::Continue };
                }
                pos.g.home_playing = !home;
                set_turn_mode(pos, TurnMode::QuickSnap);
                let roll = ctx.dice.d3(RollKind::Kickoff);
                set_allowed(e, roll + 3);
                // `ReportQuickSnapRoll(the receiving team, now acting, roll, roll + 3)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::QuickSnapRoll { team: home as u8, roll: roll as i8, amount: (roll + 3) as i8 });
                }
                let pos = &mut ctx.pos;
                // The receiving team (now playing): next to a tackle zone of the kicking team.
                for s in team_slots(!home) {
                    let c = pos.board.coord(s as Slot);
                    if c.is_none() || adjacent_with_tacklezones(pos, home, c) == 0 {
                        continue;
                    }
                    if let Some(st) = pos.board.state(s as Slot) {
                        pos.board.set_state(s as Slot, st.change_active(false));
                    }
                }
                let any_active = team_slots(!home).any(|s| pos.board.state(s as Slot).is_some_and(|st| st.is_active()));
                if any_active {
                    return Flow::Continue;
                }
                if D::RECORDS {
                    // `ReportKickoffSequenceActivationsExhausted(false)`.
                    ctx.dice.report(crate::report::Rep::KickoffActivationsExhausted { limit_reached: false });
                }
                let pos = &mut ctx.pos;
                e.p[STATE] |= S_END_KICKOFF;
                pos.g.home_playing = home;
                set_turn_mode(pos, TurnMode::Kickoff);
                Flow::Next
            }
            result::CHARGE => {
                if eligible(e) == 0 {
                    let roll = ctx.dice.d3(RollKind::Kickoff);
                    let free = free_on_pitch(&ctx.pos, home);
                    let allowed_n = (roll + 3).min(free.count_ones() as i32);
                    set_allowed(e, allowed_n);
                    set_eligible(e, free);
                    // `ReportBlitzRoll(kicking team, nrOfPlayersAllowed, roll)`.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::BlitzRoll { team: !home as u8, roll: roll as i8, amount: allowed_n as i8 });
                    }
                    let pos = &mut ctx.pos;
                    if free == 0 {
                        set_turn_mode(pos, TurnMode::Kickoff);
                        return Flow::Next;
                    }
                    // The CHARGE player choice.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                    }
                    return Flow::Continue;
                }
                if !choice_made {
                    return Flow::Continue;
                }
                let chosen = selected(e);
                let pos = &mut ctx.pos;
                if chosen == 0 {
                    // Nobody chosen: no blitz turn.
                    set_turn_mode(pos, TurnMode::Kickoff);
                    return Flow::Next;
                }
                // The team's players on the pitch who were not chosen lose their activation.
                for s in team_slots(home) {
                    if !pos.board.coord(s as Slot).is_on_pitch() || chosen >> (s % TEAM_SLOTS) & 1 == 1 {
                        continue;
                    }
                    if let Some(st) = pos.board.state(s as Slot) {
                        pos.board.set_state(s as Slot, st.change_active(false));
                    }
                }
                Flow::Goto(goto_on_blitz(e))
            }
            result::DODGY_SNACK => {
                let roll_home = ctx.dice.d6(RollKind::Kickoff);
                let roll_away = ctx.dice.d6(RollKind::Kickoff);
                // The team with the lower roll (both on a tie) has a random player on the
                // pitch targeted: both picks first, the home team's before the away team's.
                let mut picked = [crate::board::NO_SLOT; 2];
                for (i, of_home) in [true, false].into_iter().enumerate() {
                    let targeted = if of_home { roll_away >= roll_home } else { roll_home >= roll_away };
                    if !targeted {
                        continue;
                    }
                    let mut on_pitch = [crate::board::NO_SLOT; TEAM_SLOTS];
                    let mut n = 0;
                    for s in team_slots(of_home) {
                        if ctx.pos.board.coord(s as Slot).is_on_pitch() {
                            on_pitch[n] = s as Slot;
                            n += 1;
                        }
                    }
                    if n > 0 {
                        picked[i] = on_pitch[ctx.dice.range(n as u32, RollKind::Kickoff) as usize];
                    }
                }
                // `ReportKickoffDodgySnack(rollHome, rollAway, the picks)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::KickoffDodgySnack { roll_home: roll_home as i8, roll_away: roll_away as i8, players: picked });
                }
                // Then a d6 for each: a 1 sends him to the reserves, anything else is the
                // snack (MA - 1 and AV - 1 for the drive; nothing for a player who has it).
                let mut held = true;
                for slot in picked {
                    if slot == crate::board::NO_SLOT {
                        continue;
                    }
                    let roll = ctx.dice.d6(RollKind::Kickoff);
                    // `ReportDodgySnackRoll(roll, player)`.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::DodgySnackRoll { slot, roll: roll as i8 });
                    }
                    let pos = &mut ctx.pos;
                    if roll == 1 {
                        if let Some(st) = pos.board.state(slot) {
                            pos.board.set_state(slot, st.change_base(RESERVE));
                        }
                        crate::steps::end_turn::put_player_into_box(pos, slot);
                    } else {
                        held &= pos.g.overlay.add(slot, ov::SNACK, 0);
                    }
                }
                // The overlay is full, or the partner enhancement is in play: after the dice.
                if !held {
                    return Flow::Unported;
                }
                if !super::update_player_state_dependent_properties(&mut ctx.pos, &mut ctx.dice) {
                    debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                Flow::Next
            }
            result::PITCH_INVASION => {
                let roll_home = ctx.dice.d6(RollKind::Kickoff);
                let roll_away = ctx.dice.d6(RollKind::Kickoff);
                let total_home = roll_home + ctx.pos.g.fan_factor[0] as i32;
                let total_away = roll_away + ctx.pos.g.fan_factor[1] as i32;
                let stunned = ctx.dice.d3(RollKind::Kickoff);
                // The lower total (both on a tie) has up to d3 random standing players stunned,
                // the home team's first.
                for of_home in [true, false] {
                    let hit = if of_home { total_home <= total_away } else { total_home >= total_away };
                    if hit && stun_players(ctx, fx, of_home, stunned).is_err() {
                        // (a) `stun_player` refuses only a Ball & Chain player in the mode
                        // THROWN_PLAYER; these are the team modes.
                        debug_assert!(false, "stun_player refused a team apothecary mode");
                        return Flow::Unported;
                    }
                }
                // `ReportKickoffPitchInvasion(rollHome, rollAway, affected.len(), affected)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::KickoffPitchInvasion { roll_home: roll_home as i8, roll_away: roll_away as i8 });
                }
                Flow::Next
            }
            // No bb2025 roll gives another result; the engine goes to GOTO_LABEL_ON_END.
            _ => Flow::Goto(goto_on_end(e)),
        }
    }

    /// `set_parameter`: the labels, KICKOFF_RESULT, TOUCHBACK, KICKOFF_BOUNDS; not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[LABELS] = (e.p[LABELS] & !0xff) | (p.v as i16 & 0xff),
            ParamKey::GotoLabelOnBlitz => e.p[LABELS] = (e.p[LABELS] & 0xff) | ((p.v as i16 & 0xff) << 8),
            ParamKey::KickoffResult => e.p[RESULT] = (e.p[RESULT] & !0xff) | (p.v as i16 & 0xff),
            ParamKey::Touchback => e.p[STATE] = (e.p[STATE] & !S_TOUCHBACK) | (p.v != 0) as i16,
            ParamKey::KickoffBounds => e.p[RESULT] = (e.p[RESULT] & 0xff) | ((p.v as i16) << 8),
            _ => {}
        }
        Recv::Pass
    }
}

/// bb2025 `StepBlitzTurn` (`ffb-engine/src/step/bb2025/kickoff/step_blitz_turn.rs`): the Charge
/// turn; the kick-off sequence jumps over it unless a Charge is played. Ported whole: in BLITZ
/// mode (the turn is over) KICKOFF mode and on; else the kicking team's active players next to
/// an opposing tackle zone, or with MOVES_RANDOMLY, lose their activation
/// (`pin_players_in_tacklezones_chain` with the Ball & Chain on), BLITZ mode, `start_turn`, and
/// the step goes back under a Select sequence (UPDATE_PERSISTENCE). (The turn timer is not
/// state.) It takes no parameter (`set_parameter` is `false`) and has no payload.
pub mod blitz_turn {
    use super::team_slots;
    use crate::board::Slot;
    use crate::dice::Dice;
    use crate::enums::TurnMode;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::moves::adjacent_with_tacklezones;
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::end_turn::{set_turn_mode, start_turn};
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if pos.g.turn_mode == TurnMode::Blitz {
            set_turn_mode(pos, TurnMode::Kickoff);
            return Flow::Next;
        }
        let home = pos.g.home_playing;
        // Every player to pin is found first, then each loses his activation.
        let mut pin = 0u64;
        for s in team_slots(home) {
            let Some(st) = pos.board.state(s as Slot) else { continue };
            let c = pos.board.coord(s as Slot);
            if !st.is_active() || c.is_none() {
                continue;
            }
            if adjacent_with_tacklezones(pos, !home, c) != 0 || pos.players[s].has_prop(prop::MOVES_RANDOMLY) {
                pin |= 1 << s;
            }
        }
        for s in team_slots(home) {
            if pin >> s & 1 == 1 {
                if let Some(st) = pos.board.state(s as Slot) {
                    pos.board.set_state(s as Slot, st.change_active(false));
                }
            }
        }
        set_turn_mode(pos, TurnMode::Blitz);
        start_turn(pos);
        fx.push_self();
        crate::seqs::select(fx, &crate::seqs::SelectParams { update_persistence: true, is_blitz_move: false });
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepKickoffAnimation`: `ffb-engine/src/step/phase/kickoff/step_kickoff_animation.rs`.
///
/// Ported whole: the ball is in play; without a touchback CATCH_SCATTER_THROW_IN_MODE
/// (CATCH_KICKOFF) is published. The kicked player's coordinate (KICKED_PLAYER_COORDINATE) only
/// feeds the animation and is not held; a step that has one is not entered.
pub mod animation {
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::Field;

    pub const TOUCHBACK: usize = 0;

    pub const FIELDS: &[Field] = &[Field::flag("touchback", TOUCHBACK)];
    pub const UNSET: &[&str] = &["kickingPlayerCoordinate"];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        ctx.pos.g.ball_in_play = true;
        if e.p[TOUCHBACK] == 0 {
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_KICKOFF - 1) as i32);
        }
        Flow::Next
    }

    /// `set_parameter`: KICKED_PLAYER_COORDINATE (display only, not held), TOUCHBACK.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::Touchback {
            e.p[TOUCHBACK] = p.v as i16;
        }
        Recv::Pass
    }
}

/// `StepTouchback` on the newest bb2025 revision:
/// `ffb-engine/src/step/phase/kickoff/step_touchback.rs`.
///
/// Ported whole. No touchback: the next step. A touchback without a square: the ball leaves the
/// pitch, TOUCHBACK mode, wait; `act::TOUCHBACK` names the player whose square it is. With the
/// square: the ball goes there and is no longer out of bounds; a player on it who may hold the
/// ball and has tackle zones holds it, any other player publishes CATCH_SCATTER_THROW_IN_MODE
/// (CATCH_KICKOFF), an empty square keeps the ball as it is; KICKOFF mode.
pub mod touchback {
    use crate::board::{Slot, NO_SLOT};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, TurnMode};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    pub const TOUCHBACK: usize = 0;
    pub const COORDINATE: usize = 1;
    pub const PH_COORDINATE: u8 = 1;

    pub const FIELDS: &[Field] = &[
        Field::flag("touchback", TOUCHBACK),
        Field::new("touchbackCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    ];
    pub const UNSET: &[&str] = &[];

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if e.p[TOUCHBACK] == 0 {
            return Flow::Next;
        }
        if e.phase & PH_COORDINATE == 0 {
            pos.g.ball = Coord::NONE;
            set_turn_mode(pos, TurnMode::Touchback);
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::TOUCHBACK, false);
            }
            return Flow::Continue;
        }
        let c = Coord::unpack(e.p[COORDINATE]);
        pos.g.out_of_bounds = false;
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        pos.g.ball = c;
        let under = pos.board.player_at(c);
        let mut publish = false;
        if under != NO_SLOT {
            let holds = !pos.players[under as usize].has_prop(prop::PREVENT_HOLD_BALL)
                && pos.board.state(under).is_some_and(|s| s.has_tacklezones());
            if holds {
                pos.g.ball_moving = false;
            } else {
                publish = true;
            }
        }
        set_turn_mode(pos, TurnMode::Kickoff);
        if publish {
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_KICKOFF - 1) as i32);
        }
        Flow::Next
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    /// `handle_command`: TOUCHBACK takes the named player's coordinate (none: no square).
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if a.kind == act::TOUCHBACK {
            let c = if a.a == NO_PLAYER { Coord::NONE } else { ctx.pos.board.coord(a.a as Slot) };
            if c.is_some() {
                e.p[COORDINATE] = c.pack();
                e.phase |= PH_COORDINATE;
            } else {
                e.p[COORDINATE] = 0;
                e.phase &= !PH_COORDINATE;
            }
        }
        execute(ctx, e, fx)
    }

    /// `set_parameter`: TOUCHBACK, not consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::Touchback {
            e.p[TOUCHBACK] = p.v as i16;
        }
        Recv::Pass
    }
}

/// `StepEndKickoff` (`ffb-engine/src/step/phase/kickoff/step_end_kickoff.rs`), ported whole:
/// the end-turn sequence (no forgo check), and on top of it the AFTER_KICKOFF_TO_OPPONENT
/// inducement sequence of the kicking team.
pub mod end_kickoff {
    use crate::dice::Dice;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::init_inducement::{inducement, phase};
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
        crate::seqs::end_turn(fx, false);
        inducement(fx, phase::AFTER_KICKOFF_TO_OPPONENT, ctx.pos.g.home_playing, false);
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::{Dice, SeededDice};
    use crate::enums::{ParamKey, StepId, TurnMode};
    use crate::geom::{Coord, Path, RSV_HOME_X};
    use crate::machine::{Flow, Fx, Param};
    use crate::pstate::{PState, RESERVE, STANDING};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{ind, PlayerData, SkillSet};
    use crate::props::PropSet;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// step_dwarfen_wisdom.rs `without_a_dwarfen_wisdom_inducement_the_step_passes`: no die;
    /// the away team's inducement is met by the receiving team's step (home kicks), which shows
    /// the dialog with the play handed to that team.
    #[test]
    fn dwarfen_wisdom_without_the_inducement_goes_on() {
        let mut c = ctx();
        c.pos.g.home_playing = true;
        let mut e = Entry::new(StepId::DwarfenWisdom);
        assert_eq!(dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        c.pos.turn[1].inducements = ind::RESETUP;
        let mut e = Entry::new(StepId::DwarfenWisdom);
        assert_eq!(dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        let mut e = Entry::new(StepId::DwarfenWisdom);
        dwarfen_wisdom::set_param(&mut e, &Param { key: ParamKey::HandleReceivingTeam, v: 1 });
        assert_eq!(dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert!(!c.pos.g.home_playing, "the receiving team plays the dialog");
        assert_eq!(e.p[dwarfen_wisdom::STATE] >> dwarfen_wisdom::TEAM_SHIFT & 3, 1);
    }

    /// Home kicks with two players on the line and one in reserve; home holds Dwarfen Wisdom.
    fn wisdom_ctx() -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.g.home_playing = true;
        c.pos.g.turn_mode = TurnMode::Kickoff;
        c.pos.g.max_players_on_field = 2;
        c.pos.g.min_players_on_los = 2;
        c.pos.g.max_players_in_wide_zone = 2;
        stand(&mut c, 0, Coord::new(12, 7));
        stand(&mut c, 1, Coord::new(12, 8));
        c.pos.board.set_coord(2, Coord::new(RSV_HOME_X, 0));
        c.pos.board.set_state(2, PState(RESERVE));
        c.pos.turn[0].inducements = ind::RESETUP;
        c
    }

    /// step_dwarfen_wisdom.rs `a_declined_dialog_leaves_and_restores_the_playing_team`: the
    /// receiving team's dialog declined (no type, or the acknowledge) leaves with the play back.
    #[test]
    fn a_declined_wisdom_dialog_leaves_and_restores_the_playing_team() {
        for decline in [Action::new(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::NONE, 0), Action::new(act::ACKNOWLEDGE, 0, 0)] {
            let mut c = wisdom_ctx();
            c.pos.g.home_playing = false; // home receives
            let mut e = Entry::new(StepId::DwarfenWisdom);
            dwarfen_wisdom::set_param(&mut e, &Param { key: ParamKey::HandleReceivingTeam, v: 1 });
            assert_eq!(dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert!(c.pos.g.home_playing);
            // another command keeps the dialog
            assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
            assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &decline, &mut Fx::new()), Flow::Next);
            assert!(!c.pos.g.home_playing);
            assert_eq!((c.dice.calls, c.pos.turn[0].inducements), (0, ind::RESETUP));
        }
    }

    /// step_dwarfen_wisdom.rs `the_re_setup_reactivates_locked_players_only_from_its_switch`
    /// (the newest revision): used -> a d3, the players on the pitch eligible, the reserve
    /// PRONE; the choice boxes the chosen, deactivates the rest, uses the inducement; the chosen
    /// back on his square and END_TURN leave: PRONE back to RESERVE, KICKOFF mode, the locked
    /// player active again.
    #[test]
    fn the_wisdom_re_setup_reactivates_the_locked_players() {
        use crate::steps::init_inducement::ty;
        let mut c = wisdom_ctx();
        let mut e = Entry::new(StepId::DwarfenWisdom);
        assert_eq!(dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let used = Action::new(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0);
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &used, &mut Fx::new()), Flow::Continue);
        let roll = dwarfen_wisdom::roll(&e);
        assert!((1..=3).contains(&roll));
        assert_eq!((c.dice.calls, dwarfen_wisdom::allowed(&e)), (1, roll.min(2)));
        assert_eq!(dwarfen_wisdom::eligible(&e), 0b11);
        assert_eq!(c.pos.board.state(2).unwrap().base(), crate::pstate::PRONE);
        // a player who is not eligible, or nobody: the engine throws
        let choose = |slots: &[Slot]| Action { path: crate::steps::pick_me_up::selection(slots).unwrap(), ..Action::new(act::DWARFEN_WISDOM_CHOICE, 0, 0) };
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e.clone(), &choose(&[2]), &mut Fx::new()), Flow::Unported);
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e.clone(), &choose(&[]), &mut Fx::new()), Flow::Unported);
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &choose(&[0]), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::DwarfenWisdom);
        assert_eq!(c.pos.board.state(0).unwrap().base(), RESERVE);
        assert!(c.pos.board.coord(0).is_box());
        assert!(!c.pos.board.state(1).unwrap().is_active());
        assert_eq!(c.pos.turn[0].inducements & ind::RESETUP, 0);
        // the locked player moves: not held
        let place1 = Action::new(act::PLACE_PLAYER, 1, Coord::new(10, 7).pack());
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e.clone(), &place1, &mut Fx::new()), Flow::Unported);
        // the chosen one back on his square, then the end
        let place0 = Action::new(act::PLACE_PLAYER, 0, Coord::new(12, 7).pack());
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &place0, &mut Fx::new()), Flow::Continue);
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        assert_eq!(c.pos.board.state(2).unwrap().base(), RESERVE);
        assert!(c.pos.board.state(1).unwrap().is_active());
        assert_eq!(c.dice.calls, 1);
    }

    /// step_dwarfen_wisdom.rs: an illegal re-setup (the chosen player left in the box) keeps the
    /// step waiting; a second choice past the allowed number is not held.
    #[test]
    fn an_illegal_wisdom_re_setup_waits() {
        use crate::steps::init_inducement::ty;
        let mut c = wisdom_ctx();
        let mut e = Entry::new(StepId::DwarfenWisdom);
        dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new());
        dwarfen_wisdom::command(&mut c, &mut e, &Action::new(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0), &mut Fx::new());
        let choose = |slots: &[Slot]| Action { path: crate::steps::pick_me_up::selection(slots).unwrap(), ..Action::new(act::DWARFEN_WISDOM_CHOICE, 0, 0) };
        let allowed = dwarfen_wisdom::allowed(&e);
        if allowed < 2 {
            assert_eq!(dwarfen_wisdom::command(&mut c, &mut e.clone(), &choose(&[0, 1]), &mut Fx::new()), Flow::Unported);
        }
        dwarfen_wisdom::command(&mut c, &mut e, &choose(&[0]), &mut Fx::new());
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &Action::new(act::CONFIRM_SETUP, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[dwarfen_wisdom::STATE] & dwarfen_wisdom::S_END_TURN, 0);
        assert_eq!(c.pos.g.turn_mode, TurnMode::DwarfenWisdom);
        // an answer to the dialog after it was answered is not held
        let again = Action::new(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0);
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &again, &mut Fx::new()), Flow::Unported);
    }

    /// step_dwarfen_wisdom.rs `an_end_turn_outside_the_re_setup_is_ignored_from_the_validator_switch`.
    #[test]
    fn an_end_turn_outside_the_wisdom_re_setup_is_ignored() {
        let mut c = wisdom_ctx();
        let mut e = Entry::new(StepId::DwarfenWisdom);
        dwarfen_wisdom::start(&mut c, &mut e, &mut Fx::new());
        assert_eq!(dwarfen_wisdom::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[dwarfen_wisdom::STATE] & dwarfen_wisdom::S_END_TURN, 0);
    }

    /// engine: step_init_kickoff.rs::start_returns_next_step_and_pushes_two_inducement_sequences
    /// engine: step_init_kickoff.rs::non_start_game_mode_unchanged
    /// engine: step_init_kickoff.rs::start_game_mode_does_not_recompute_single_use_rerolls
    #[test]
    fn init_kickoff_pushes_two_inducement_sequences() {
        let inducement_windows = |fx: &Fx| fx.pushed().iter().filter(|e| e.step == StepId::InitInducement).count();
        // KICKOFF mode: the mode stays, the two windows are pushed.
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        let mut fx = Box::new(Fx::new());
        assert_eq!(init_kickoff::start(&mut c, &mut Entry::new(StepId::InitKickoff), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        assert_eq!(inducement_windows(&fx), 2);
        // START_GAME mode: the first half starts (SETUP mode), the single-use re-rolls stay.
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::StartGame;
        c.pos.turn[0].single_use_rerolls = 99;
        c.pos.turn[1].single_use_rerolls = 99;
        let mut fx = Box::new(Fx::new());
        assert_eq!(init_kickoff::start(&mut c, &mut Entry::new(StepId::InitKickoff), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Setup);
        assert_eq!((c.pos.turn[0].single_use_rerolls, c.pos.turn[1].single_use_rerolls), (99, 99));
        assert_eq!(inducement_windows(&fx), 2);
    }

    /// engine: step_swarming.rs::handle_receiving_team_parameter_accepted
    /// engine: step_swarming.rs::handle_receiving_team_false_by_default
    #[test]
    fn swarming_takes_the_receiving_team_flag() {
        let mut e = Entry::new(StepId::Swarming);
        assert_eq!(e.p[swarming::HANDLE_RECEIVING_TEAM], 0);
        assert_eq!(swarming::set_param(&mut e, &Param { key: ParamKey::HandleReceivingTeam, v: 1 }), crate::machine::Recv::Pass);
        assert_eq!(e.p[swarming::HANDLE_RECEIVING_TEAM], 1);
    }

    /// step_swarming.rs `no_swarming_players_advances_immediately`, the kicking team's reset of
    /// the swarmer count, and a swarming team with a lineman in the reserves (the roll).
    #[test]
    fn swarming_goes_on_without_swarmers() {
        let mut c = ctx();
        c.pos.g.kicking_swarmers = 2;
        let mut receiving = Entry::new(StepId::Swarming);
        swarming::set_param(&mut receiving, &Param { key: ParamKey::HandleReceivingTeam, v: 1 });
        assert_eq!(swarming::start(&mut c, &mut receiving, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.kicking_swarmers, 2);
        let mut e = Entry::new(StepId::Swarming);
        assert_eq!(swarming::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.kicking_swarmers, 0);
        // a swarming team without a lineman reserve
        c.pos.g.swarming_team = [true, false];
        c.pos.board.set_coord(1, Coord::new(RSV_HOME_X, 0));
        c.pos.board.set_state(1, PState(RESERVE));
        assert_eq!(swarming::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        // the receiving team is the other one
        c.pos.players[1].lineman = true;
        assert_eq!(swarming::start(&mut c, &mut receiving, &mut Fx::new()), Flow::Next);
        assert_eq!(receiving.p[swarming::TEAM], 1);
    }

    /// step_swarming.rs `swarming_team_with_reserves_enters_swarming_mode`, `end_turn_with_
    /// valid_setup_leaves`, `too_many_swarmers_stays`: the d3, the players on the pitch
    /// inactive, the other reserves PRONE; a placement waits; the end checks the count and
    /// the setup, and leaves with the swarmers counted.
    #[test]
    fn a_swarming_team_places_its_linemen() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        c.pos.g.swarming_team = [true, false];
        c.pos.g.max_players_on_field = 11;
        c.pos.g.max_players_in_wide_zone = 2;
        c.pos.g.min_players_on_los = 3;
        // eleven on the pitch, three of them on the line; a lineman and a positional in reserve
        for i in 0..11usize {
            let at = if i < 3 { Coord::new(12, 5 + i as i8) } else { Coord::new(3 + (i as i8 - 3), 7) };
            stand(&mut c, i as Slot, at);
        }
        for s in [11, 12] {
            c.pos.board.set_coord(s, Coord::new(RSV_HOME_X, s as i8 - 11));
            c.pos.board.set_state(s, PState(RESERVE));
        }
        c.pos.players[11].lineman = true;
        let mut e = Entry::new(StepId::Swarming);
        assert_eq!(swarming::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.dice.calls, e.p[swarming::TEAM]), (TurnMode::Swarming, 1, 2));
        assert!((1..=3).contains(&e.p[swarming::ROLL]));
        assert!(!c.pos.board.state(0).unwrap().is_active());
        assert_eq!(c.pos.board.state(12).unwrap().base(), crate::pstate::PRONE);
        assert_eq!(c.pos.board.state(11).unwrap().base(), RESERVE);
        // any command but the two waits on
        assert_eq!(swarming::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        let place = Action::new(act::PLACE_PLAYER, 11, Coord::new(1, 4).pack());
        assert_eq!(swarming::command(&mut c, &mut e, &place, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.board.coord(11), Coord::new(1, 4));
        assert!(c.pos.board.state(11).unwrap().is_active());
        assert_eq!(swarming::command(&mut c, &mut e, &Action::new(act::CONFIRM_SETUP, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.kicking_swarmers, c.pos.g.home_playing), (TurnMode::Kickoff, 1, true));
        assert_eq!(c.pos.board.state(12).unwrap().base(), RESERVE);
        assert!(c.pos.board.state(0).unwrap().is_active());
        assert_eq!(c.dice.calls, 1);
    }

    fn leader() -> PlayerData {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leader);
        PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY)
    }

    /// step_master_chef.rs: no chef rolls no dice; the leaders are marked used and those on the
    /// pitch registered; later drives and overtime do nothing.
    #[test]
    fn master_chef_registers_the_leaders_on_the_first_drive() {
        let mut c = ctx();
        c.pos.players[2] = leader();
        c.pos.players[3] = leader();
        c.pos.players[40] = leader();
        c.pos.board.set_coord(2, Coord::new(5, 5));
        c.pos.board.set_state(2, PState(STANDING));
        c.pos.board.set_coord(3, Coord::new(RSV_HOME_X, 0));
        c.pos.board.set_state(3, PState(RESERVE));
        c.pos.board.set_coord(40, Coord::new(20, 5));
        c.pos.board.set_state(40, PState(STANDING));
        let mut later = Ctx { pos: c.pos, dice: SeededDice::new(0), path: Path::EMPTY };
        later.pos.turn[0].turn_nr = 1;
        let mut e = Entry::new(StepId::MasterChef);
        assert_eq!(master_chef::start(&mut later, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(later.pos.g.leaders, [0, 0]);
        assert_eq!(master_chef::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.g.leaders, [1 << 2, 1 << 8]);
        assert!(c.pos.used[2].has(SkillId::Leader) && c.pos.used[3].has(SkillId::Leader));
        // a second run finds no unused Leader
        c.pos.g.leaders = [0, 0];
        assert_eq!(master_chef::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.leaders, [0, 0]);
    }

    /// step_master_chef.rs `handle_chef_rolls`: three d6 a chef, each above 3 steals one; the
    /// loser cannot go below zero.
    #[test]
    fn master_chef_steals_re_rolls() {
        let mut c = ctx();
        c.pos.turn[0].chefs = 2;
        c.pos.turn[0].rerolls = 1;
        c.pos.turn[1].rerolls = 1;
        let mut probe = SeededDice::new(0);
        let stolen = (0..6).filter(|_| probe.d6(crate::dice::RollKind::Kickoff) > 3).count() as i8;
        assert_eq!(master_chef::start(&mut c, &mut Entry::new(StepId::MasterChef), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 6);
        assert_eq!(c.pos.turn[0].rerolls, 1 + stolen);
        assert_eq!(c.pos.turn[1].rerolls, (1 - stolen).max(0));
    }

    fn with_prop(p: Prop) -> PlayerData {
        let mut t = PropSet::EMPTY;
        t.0[p.0 as usize >> 6] |= 1 << (p.0 as usize & 63);
        PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, t)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|n| fx.published(n)).map(|p| (p.key, p.v)).collect()
    }

    fn stand(c: &mut Ctx<SeededDice>, s: Slot, at: Coord) {
        c.pos.board.set_coord(s, at);
        c.pos.board.set_state(s, PState(STANDING | crate::pstate::BIT_ACTIVE));
    }

    /// step_kickoff_scatter_roll.rs `start_without_coordinate_waits`, `scatter_rolls_two_dice`,
    /// `ball_is_placed_not_in_play`, `touchback_when_ball_leaves_the_receiving_half`,
    /// `kicker_prefers_the_centre_field`: the flight from the kick square by the two dice.
    #[test]
    fn the_scatter_roll_places_the_ball() {
        for seed in 0..40 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            stand(&mut c, 3, Coord::new(12, 7));
            stand(&mut c, 5, Coord::new(6, 6));
            let mut e = Entry::new(StepId::KickoffScatterRoll);
            assert_eq!(scatter_roll::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let from = Coord::new(19, 7);
            scatter_roll::set_param(&mut e, &Param { key: ParamKey::KickoffStartCoordinate, v: from.pack() as i32 });
            let mut probe = SeededDice::new(seed);
            let dir = crate::steps::catch_scatter_throw_in::DIRECTIONS[(probe.scatter_direction() - 1) as usize];
            let dist = probe.d6(crate::dice::RollKind::Kickoff);
            let end = from.step(dir, dist as i8);
            let mut fx = Box::new(Fx::new());
            assert_eq!(scatter_roll::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.dice.calls, 2);
            assert!(c.pos.g.ball.is_on_pitch() && c.pos.g.ball_moving && !c.pos.g.ball_in_play);
            let inside = end.is_on_pitch() && end.x >= 13;
            assert_eq!(c.pos.g.out_of_bounds, !inside);
            if end.is_on_pitch() {
                assert_eq!(c.pos.g.ball, end);
            }
            let p = published(&fx);
            // the centre-field player kicks, not the one on the line
            assert_eq!(p[0], (ParamKey::KickingPlayerCoordinate, Coord::new(6, 6).pack() as i32));
            assert_eq!(p[1], (ParamKey::Touchback, !inside as i32));
            assert_eq!(p.get(2).copied(), inside.then_some((ParamKey::KickoffBounds, BOUNDS_HALF_AWAY)));
        }
    }

    /// step_kickoff_scatter_roll.rs `kick_skill_player_waits_for_choice`,
    /// `kick_skill_player_preferred_over_earlier_non_kick_player_in_same_bounds`: a kicker with
    /// Kick is asked first (no die), a command that is not the Kick answer asks again; used, the
    /// distance is a d3, declined a d6.
    #[test]
    fn a_kicker_with_kick_is_asked_first() {
        use crate::enums::SkillId;
        let kick = SkillId::Kick as i32;
        assert!(crate::props::skill_props(SkillId::Kick).has(prop::CAN_REDUCE_KICK_DISTANCE));
        for (used, seed) in [(true, 3u64), (false, 3), (true, 11)] {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            stand(&mut c, 3, Coord::new(5, 6));
            stand(&mut c, 5, Coord::new(6, 6));
            c.pos.players[5] = with_prop(prop::CAN_REDUCE_KICK_DISTANCE);
            let mut e = Entry::new(StepId::KickoffScatterRoll);
            let from = Coord::new(19, 7);
            scatter_roll::set_param(&mut e, &Param { key: ParamKey::KickoffStartCoordinate, v: from.pack() as i32 });
            assert_eq!(scatter_roll::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            // the Kick player, not the first of the team
            assert_eq!(crate::steps::word_sq(e.p[scatter_roll::KICKER]), Coord::new(6, 6));
            assert_eq!(c.dice.calls, 0);
            // another command, and an answer for another skill: asked again
            for a in [Action::new(act::END_TURN, 0, 0), Action::new(act::USE_SKILL, 1, SkillId::Block as i16)] {
                assert_eq!(scatter_roll::command(&mut c, &mut e, &a, &mut Fx::new()), Flow::Continue);
            }
            assert_eq!(c.dice.calls, 0);
            let mut probe = SeededDice::new(seed);
            let dir = crate::steps::catch_scatter_throw_in::DIRECTIONS[(probe.scatter_direction() - 1) as usize];
            let dist = if used { probe.d3(crate::dice::RollKind::Kickoff) } else { probe.d6(crate::dice::RollKind::Kickoff) };
            let end = from.step(dir, dist as i8);
            let mut fx = Box::new(Fx::new());
            assert_eq!(scatter_roll::command(&mut c, &mut e, &Action::new(act::USE_SKILL, used as i16, kick as i16), &mut fx), Flow::Next);
            assert_eq!(c.dice, probe);
            if end.is_on_pitch() {
                assert_eq!(c.pos.g.ball, end);
            }
            assert_eq!(published(&fx)[0], (ParamKey::KickingPlayerCoordinate, Coord::new(6, 6).pack() as i32));
        }
    }

    /// step_kickoff_scatter_roll_ask_after.rs: the d8 and the d6 first; a Kick kicker is asked
    /// then, any UseSkill answers (used: half the d6, rounded up), any other command goes on
    /// without Kick; without a Kick kicker the ball lands at once.
    #[test]
    fn ask_after_rolls_first_and_halves_the_distance() {
        use scatter_roll_ask_after as s;
        let from = Coord::new(19, 7);
        for (kick, answer, seed) in [(true, Some(true), 3u64), (true, Some(false), 3), (true, None, 5), (false, None, 7)] {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            stand(&mut c, 5, Coord::new(6, 6));
            if kick {
                c.pos.players[5] = with_prop(prop::CAN_REDUCE_KICK_DISTANCE);
            }
            let mut e = Entry::new(StepId::KickoffScatterRollAskAfter);
            assert_eq!(s::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            s::set_param(&mut e, &Param { key: ParamKey::KickoffStartCoordinate, v: from.pack() as i32 });
            let mut probe = SeededDice::new(seed);
            let dir_roll = probe.scatter_direction();
            let d6 = probe.d6(crate::dice::RollKind::Kickoff);
            let mut fx = Box::new(Fx::new());
            let flow = s::start(&mut c, &mut e, &mut fx);
            assert_eq!(c.dice, probe);
            let dist = if kick {
                assert_eq!(flow, Flow::Continue);
                assert_eq!((e.p[s::DIRECTION] as i32, e.p[s::DISTANCE] as i32), (dir_roll, d6));
                assert_eq!(crate::steps::word_sq(e.p[s::KICKER]), Coord::new(6, 6));
                let a = match answer {
                    Some(used) => Action::new(act::USE_SKILL, used as i16, crate::enums::SkillId::Block as i16),
                    None => Action::new(act::END_TURN, 0, 0),
                };
                assert_eq!(s::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
                if answer == Some(true) { (d6 + 1) / 2 } else { d6 }
            } else {
                assert_eq!(flow, Flow::Next);
                d6
            };
            assert_eq!(c.dice, probe);
            let end = from.step(crate::steps::catch_scatter_throw_in::DIRECTIONS[(dir_roll - 1) as usize], dist as i8);
            if end.is_on_pitch() {
                assert_eq!(c.pos.g.ball, end);
            }
            assert_eq!(published(&fx)[0], (ParamKey::KickingPlayerCoordinate, Coord::new(6, 6).pack() as i32));
        }
    }

    /// step_kickoff_return.rs `no_kickoff_return_player_advances`, `touchback_skips_the_window`,
    /// the window for a free Kick-Off Return player, and a marked one staying passive.
    #[test]
    fn kickoff_return_goes_on_without_a_free_player() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::KickoffReturn);
        stand(&mut c, 40, Coord::new(20, 7));
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        c.pos.players[40] = with_prop(prop::CAN_MOVE_DURING_KICK_OFF_SCATTER);
        stand(&mut c, 2, Coord::new(19, 7));
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        c.pos.board.set_coord(2, Coord::new(5, 7));
        kickoff_return::set_param(&mut e, &Param { key: ParamKey::Touchback, v: 1 });
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::Regular, true));
    }

    /// step_kickoff_return.rs `execute_step`: the window opens for a free Kick-Off Return
    /// player (the others of his team on the pitch go inactive, the receiving team plays in
    /// KICKOFF_RETURN mode, a Select sequence over the step), stays open while a player is let
    /// go before he acted, and closes on END_TURN.
    #[test]
    fn the_kickoff_return_window_opens_and_closes() {
        let pushed = |fx: &Fx| (fx.pushed().len(), fx.pushed().first().map(|e| e.step));
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        let mut e = Entry::new(StepId::KickoffReturn);
        stand(&mut c, 40, Coord::new(20, 7));
        stand(&mut c, 41, Coord::new(20, 9));
        stand(&mut c, 42, Coord::new(14, 3));
        stand(&mut c, 2, Coord::new(13, 3));
        stand(&mut c, 3, Coord::new(5, 5));
        c.pos.players[40] = with_prop(prop::CAN_MOVE_DURING_KICK_OFF_SCATTER);
        // A second one next to an opposing tackle zone is passive.
        c.pos.players[42] = with_prop(prop::CAN_MOVE_DURING_KICK_OFF_SCATTER);
        let mut fx = Box::new(Fx::new());
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(pushed(&fx), (19, Some(StepId::InitSelecting)));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::KickoffReturn, false));
        let active = |c: &Ctx<SeededDice>, s: Slot| c.pos.board.state(s).unwrap().is_active();
        assert!(active(&c, 40) && !active(&c, 41) && !active(&c, 42) && active(&c, 2) && active(&c, 3));
        // The step met again with nothing published: the next step, the window as it is.
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::KickoffReturn);
        // END_PLAYER_ACTION of a player who has not acted: a new Select sequence.
        kickoff_return::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(pushed(&fx), (19, Some(StepId::InitSelecting)));
        assert_eq!(c.pos.g.turn_mode, TurnMode::KickoffReturn);
        // END_TURN closes the window: the play goes back, the players are refreshed.
        kickoff_return::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(kickoff_return::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().len(), 0);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::Kickoff, true));
        assert!(active(&c, 40) && active(&c, 41) && active(&c, 42));
    }

    /// step_kickoff_result_roll.rs `rolls_two_dice_and_publishes_the_result`,
    /// `overtime_option_skips_the_roll`.
    #[test]
    fn the_result_roll_publishes_the_total() {
        let mut c = ctx();
        let mut probe = SeededDice::new(0);
        let total = probe.d6(crate::dice::RollKind::Kickoff) + probe.d6(crate::dice::RollKind::Kickoff);
        let mut fx = Box::new(Fx::new());
        assert_eq!(result_roll::start(&mut c, &mut Entry::new(StepId::KickoffResultRoll), &mut fx), Flow::Next);
        assert_eq!(published(&fx), [(ParamKey::KickoffResult, total)]);
        c.pos.g.half = 3;
        // The dialog (blitzOrSolidDefence): the step waits, no dice.
        let mut e = Entry::new(StepId::KickoffResultRoll);
        assert_eq!(result_roll::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        c.pos.g.options |= crate::state::opt::OVERTIME_KICKOFF_ALL;
        assert_eq!(result_roll::start(&mut c, &mut Entry::new(StepId::KickoffResultRoll), &mut Fx::new()), Flow::Next);
    }

    /// step_kickoff_result_roll.rs `overtime_blitz_option_maps_to_charge_result`,
    /// `overtime_choice_asks_the_coach`; the random pair (`randomBlitzOrSolidDefence`): one d6,
    /// the pairs of 1-3 sum to 4 (Solid Defence), of 4-6 to 10 (Charge).
    #[test]
    fn the_overtime_options_fix_or_ask_the_result() {
        use crate::state::opt;
        let mut c = ctx();
        c.pos.g.half = 3;
        let mut fx = Box::new(Fx::new());
        c.pos.g.options |= opt::OVERTIME_KICKOFF_BLITZ;
        assert_eq!(result_roll::start(&mut c, &mut Entry::new(StepId::KickoffResultRoll), &mut fx), Flow::Next);
        assert_eq!(published(&fx), [(ParamKey::KickoffResult, result::CHARGE)]);
        c.pos.g.options ^= opt::OVERTIME_KICKOFF_BLITZ | opt::OVERTIME_KICKOFF_SOLID_DEFENCE;
        let mut fx = Box::new(Fx::new());
        assert_eq!(result_roll::start(&mut c, &mut Entry::new(StepId::KickoffResultRoll), &mut fx), Flow::Next);
        assert_eq!(published(&fx), [(ParamKey::KickoffResult, result::SOLID_DEFENCE)]);
        c.pos.g.options ^= opt::OVERTIME_KICKOFF_SOLID_DEFENCE | opt::OVERTIME_KICKOFF_RANDOM;
        for seed in 0..20 {
            c.dice = SeededDice::new(seed);
            let mut probe = SeededDice::new(seed);
            let d = probe.d6(crate::dice::RollKind::Kickoff);
            let mut fx = Box::new(Fx::new());
            assert_eq!(result_roll::start(&mut c, &mut Entry::new(StepId::KickoffResultRoll), &mut fx), Flow::Next);
            let want = if d <= 3 { result::SOLID_DEFENCE } else { result::CHARGE };
            assert_eq!(published(&fx), [(ParamKey::KickoffResult, want)]);
        }
        c.pos.g.options &= !opt::OVERTIME_KICKOFF_RANDOM;
        let mut e = Entry::new(StepId::KickoffResultRoll);
        assert_eq!(result_roll::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // Any other command: the dialog stays open.
        let other = crate::rules::Action::new(crate::rules::act::END_TURN, 0, 0);
        assert_eq!(result_roll::command(&mut c, &mut e, &other, &mut Fx::new()), Flow::Continue);
        let choice = crate::rules::Action::new(crate::rules::act::KICKOFF_RESULT_CHOICE, result::CHARGE as i16, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(result_roll::command(&mut c, &mut e, &choice, &mut fx), Flow::Next);
        assert_eq!(published(&fx), [(ParamKey::KickoffResult, result::CHARGE)]);
    }

    fn apply(c: &mut Ctx<SeededDice>, r: i32, fx: &mut Fx) -> (Flow, Entry) {
        let mut e = Entry::new(StepId::ApplyKickoffResult);
        apply_kickoff_result::set_param(&mut e, &Param { key: ParamKey::KickoffResult, v: r });
        (apply_kickoff_result::start(c, &mut e, fx), e)
    }

    /// step_apply_kickoff_result.rs `start_without_kickoff_result_waits`,
    /// `timeout_increments_turn_on_early_turn`, `timeout_decrements_turn_on_late_turn`,
    /// `get_the_ref_creates_bribe_when_none_exist`, `get_the_ref_increments_existing_bribes`.
    #[test]
    fn get_the_ref_and_time_out() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::ApplyKickoffResult);
        assert_eq!(apply_kickoff_result::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        c.pos.turn[1].bribes = 2;
        assert_eq!(apply(&mut c, result::GET_THE_REF, &mut Fx::new()).0, Flow::Next);
        assert_eq!((c.pos.turn[0].bribes, c.pos.turn[1].bribes), (1, 3));
        c.pos.turn[0].turn_nr = 3;
        c.pos.turn[1].turn_nr = 3;
        assert_eq!(apply(&mut c, result::TIME_OUT, &mut Fx::new()).0, Flow::Next);
        assert_eq!((c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr), (4, 4));
        c.pos.turn[0].turn_nr = 6;
        c.pos.turn[1].turn_nr = 7;
        assert_eq!(apply(&mut c, result::TIME_OUT, &mut Fx::new()).0, Flow::Next);
        assert_eq!((c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr), (5, 6));
    }

    /// step_apply_kickoff_result.rs `brilliant_coaching_grants_reroll_to_higher_total`,
    /// `brilliant_coaching_tie_follows_the_edition` (bb2025: both on a tie),
    /// `cheering_fans_mirror_the_assist_into_turn_data_from_the_switch_on`.
    #[test]
    fn brilliant_coaching_and_cheering_fans() {
        for seed in 0..30 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            let mut probe = SeededDice::new(seed);
            let (h, a) = (probe.d6(crate::dice::RollKind::Kickoff), probe.d6(crate::dice::RollKind::Kickoff));
            assert_eq!(apply(&mut c, result::BRILLIANT_COACHING, &mut Fx::new()).0, Flow::Next);
            assert_eq!(c.pos.turn[0].rerolls, (h >= a) as i8);
            assert_eq!(c.pos.turn[1].rerolls, (a >= h) as i8);
            assert_eq!(c.pos.turn[0].rerolls_brilliant_coaching_one_drive, (h >= a) as i8);
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            c.pos.g.cheerleaders = [0, 6];
            assert_eq!(apply(&mut c, result::CHEERING_FANS, &mut Fx::new()).0, Flow::Next);
            assert_eq!(c.dice.calls, 2);
            assert_eq!((c.pos.g.home_additional_assists, c.pos.g.away_additional_assists), ((h >= a + 6) as i8, 1));
            assert_eq!(c.pos.turn[1].cheering_fans_block_assist, 1);
            assert_eq!(c.pos.turn[0].cheering_fans_block_assist, c.pos.g.home_additional_assists);
        }
    }

    /// step_apply_kickoff_result.rs `dodgy_snack_targets_lower_roll_team_player`,
    /// `dodgy_snack_roll_of_one_benches_the_player`, `dodgy_snack_applies_the_stat_limits`: the
    /// dice in the engine's order (d6 home, d6 away, the picks home then away, a d6 each).
    #[test]
    fn dodgy_snack_benches_or_feeds_a_random_player_of_the_lower_team() {
        use crate::dice::RollKind::Kickoff as K;
        use crate::state::{ov, stat};
        let (mut benched, mut fed) = (0, 0);
        for seed in 0..60 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            // Three home players and two away players on the pitch, one more of each in a box.
            let on: [Slot; 5] = [1, 4, 6, 33, 40];
            for (i, s) in on.into_iter().enumerate() {
                stand(&mut c, s, Coord::new(3 + i as i8, 5));
                c.pos.players[s as usize].stats[stat::MA] = 6;
                c.pos.players[s as usize].stats[stat::AV] = 9;
            }
            c.pos.board.set_state(2, PState(crate::pstate::RESERVE));
            c.pos.board.set_coord(2, Coord::new(crate::geom::RSV_HOME_X, 0));
            let mut probe = SeededDice::new(seed);
            let (h, a) = (probe.d6(K), probe.d6(K));
            let mut want = Vec::new();
            if a >= h {
                want.push([1, 4, 6][probe.range(3, K) as usize]);
            }
            if h >= a {
                want.push([33, 40][probe.range(2, K) as usize]);
            }
            let rolls: Vec<i32> = want.iter().map(|_| probe.d6(K)).collect();
            assert_eq!(apply(&mut c, result::DODGY_SNACK, &mut Fx::new()).0, Flow::Next);
            assert_eq!(c.dice.calls, probe.calls, "seed {seed}");
            for s in on {
                let at = want.iter().position(|w| *w == s);
                let roll = at.map(|i| rolls[i]);
                let is_benched = roll == Some(1);
                let is_fed = roll.is_some_and(|r| r > 1);
                assert_eq!(c.pos.board.state(s).unwrap().base() == crate::pstate::RESERVE, is_benched, "seed {seed} slot {s}");
                assert_eq!(c.pos.board.coord(s).is_box(), is_benched);
                assert_eq!(c.pos.g.overlay.has(s, ov::SNACK), is_fed);
                assert_eq!((c.pos.ma(s), c.pos.av(s)), if is_fed { (5, 8) } else { (6, 9) });
                benched += is_benched as u32;
                fed += is_fed as u32;
            }
        }
        assert!(benched > 3 && fed > 30, "benched {benched}, fed {fed}");
        // The limits of the stats (`stat_limit`: MA 1 to 9, AV 3 to 11), and 0 stays 0.
        use crate::state::snacked;
        assert_eq!((snacked(1, 1, 9), snacked(2, 1, 9), snacked(0, 1, 9), snacked(11, 1, 9)), (1, 1, 0, 9));
        assert_eq!((snacked(3, 3, 11), snacked(4, 3, 11), snacked(12, 3, 11), snacked(13, 3, 11)), (3, 3, 11, 11));
    }

    /// step_apply_kickoff_result.rs `pitch_invasion_returns_next_step` and
    /// `a_pitch_invasion_pushes_an_apothecary_step_per_stunned_player_from_the_switch_on` (the
    /// newest revision; a Ball & Chain player is unported): the dice in the engine's order (d6
    /// home, d6 away, d3, a pick per stunned player, home first), the lower total (fan factor
    /// added; both on a tie) has that many standing players STUNNED and inactive, and each gets
    /// an APOTHECARY of the team's mode with a CONSUME_PARAMETER below it.
    #[test]
    fn pitch_invasion_stuns_random_standing_players_of_the_lower_team() {
        use crate::dice::RollKind::Kickoff as K;
        use crate::steps::{apothecary, consume_parameter};
        let mut stunned_total = 0;
        for seed in 0..60 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            c.pos.g.fan_factor = [(seed % 3) as i8, 1];
            // Three standing home players, two standing away players, one prone away player.
            let home: [Slot; 3] = [1, 4, 6];
            let away: [Slot; 2] = [33, 40];
            for (i, s) in home.iter().chain(away.iter()).enumerate() {
                stand(&mut c, *s, Coord::new(3 + i as i8, 5));
            }
            stand(&mut c, 35, Coord::new(12, 9));
            c.pos.board.set_state(35, PState(crate::pstate::PRONE));
            let mut probe = SeededDice::new(seed);
            let (h, a) = (probe.d6(K) + c.pos.g.fan_factor[0] as i32, probe.d6(K) + 1);
            let n = probe.d3(K);
            let mut want: Vec<(Slot, bool)> = Vec::new();
            for (of_home, hit) in [(true, h <= a), (false, h >= a)] {
                if !hit {
                    continue;
                }
                let mut left: Vec<Slot> = if of_home { home.to_vec() } else { away.to_vec() };
                for _ in 0..n {
                    if left.is_empty() {
                        break;
                    }
                    want.push((left.remove(probe.range(left.len() as u32, K) as usize), of_home));
                }
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(apply(&mut c, result::PITCH_INVASION, &mut fx).0, Flow::Next);
            assert_eq!(c.dice.calls, probe.calls, "seed {seed}");
            for s in home.iter().chain(away.iter()) {
                let st = c.pos.board.state(*s).unwrap();
                let hit = want.iter().any(|w| w.0 == *s);
                assert_eq!(st.base() == crate::pstate::STUNNED, hit, "seed {seed} slot {s}");
                assert_eq!(st.is_active(), !hit);
            }
            assert_eq!(c.pos.board.state(35).unwrap().base(), crate::pstate::PRONE);
            let pushed = fx.pushed();
            assert_eq!(pushed.len(), 2 * want.len());
            for (i, (_, of_home)) in want.iter().enumerate() {
                let mode = if *of_home { crate::enums::ApothecaryMode::Home } else { crate::enums::ApothecaryMode::Away };
                assert_eq!(pushed[2 * i], Entry::new(StepId::Apothecary).with(apothecary::APOTHECARY_MODE, mode as i16 + 1));
                assert_eq!(pushed[2 * i + 1], consume_parameter::injury_result_consumer());
            }
            stunned_total += want.len();
        }
        assert!(stunned_total > 40, "{stunned_total}");
        // A Ball & Chain player picked is not stunned: his own injury reaches the Apothecary
        // step pushed for him (`injury::stun_player`), with a niggling injury too (bb2025
        // injury_modifiers.rs `no_niggling_modifiers`).
        for niggling in [0, 1] {
            let mut c = ctx();
            stand(&mut c, 1, Coord::new(5, 5));
            stand(&mut c, 33, Coord::new(6, 5));
            for s in [1, 33] {
                c.pos.players[s] = with_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
                c.pos.players[s].niggling = niggling;
            }
            let mut fx = Box::new(Fx::new());
            let flow = apply(&mut c, result::PITCH_INVASION, &mut fx).0;
            assert_eq!(flow, Flow::Next);
            assert_eq!(fx.pushed().len(), 2 * (0..4).filter_map(|i| fx.published(i)).filter(|p| p.key == ParamKey::InjuryResult).count());
            for s in [1, 33] {
                assert_eq!(c.pos.board.state(s as crate::board::Slot).unwrap().base(), crate::pstate::STANDING);
            }
        }
    }

    /// step_apply_kickoff_result.rs `weather_change_sets_weather_field`, and the gust: in nice
    /// weather without a touchback the ball moves up to three squares; TOUCHBACK is published.
    #[test]
    fn weather_change_rolls_the_weather_and_the_gust() {
        for seed in 0..40 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            c.pos.g.ball = Coord::new(20, 7);
            let mut probe = SeededDice::new(seed);
            let total = probe.d6(crate::dice::RollKind::Weather) + probe.d6(crate::dice::RollKind::Weather);
            let mut fx = Box::new(Fx::new());
            assert_eq!(apply(&mut c, result::WEATHER_CHANGE, &mut fx).0, Flow::Next);
            let nice = (4..=10).contains(&total);
            assert_eq!(c.pos.g.weather == crate::enums::Weather::Nice, nice);
            assert_eq!(c.dice.calls, if nice { 5 } else { 2 });
            assert_eq!(c.pos.g.ball == Coord::new(20, 7), !nice || c.pos.g.ball == Coord::new(20, 7));
            assert!(c.pos.g.ball.distance_in_steps(Coord::new(20, 7)) <= 3);
            assert_eq!(published(&fx), [(ParamKey::Touchback, 0)]);
        }
    }

    /// step_apply_kickoff_result.rs `high_kick_skips_when_touchback`, `high_kick_waits_for_
    /// receiving_team` (unported), `charge_asks_the_coach_and_deactivates_the_unchosen` (the
    /// choice: unported; nobody free: on), `quick_snap_ends_when_active_players_exhausted`.
    #[test]
    fn the_events_with_a_prompt_go_on_only_when_nothing_is_asked() {
        use apply_kickoff_result as akr;
        let end_turn = Action::new(act::END_TURN, 0, 0);
        let nobody = Action::new(act::SELECT_NONE, 0, 0);
        // High Kick: nobody of the receiving team is active: on at once, the play comes back
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        c.pos.g.ball = Coord::new(20, 7);
        assert_eq!(apply(&mut c, result::HIGH_KICK, &mut Fx::new()).0, Flow::Next);
        assert!(c.pos.g.home_playing);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Kickoff, Some(TurnMode::HighKick)));
        // a free receiving player: the receiving team plays until END_TURN; a marked one is pinned
        stand(&mut c, 41, Coord::new(22, 3));
        stand(&mut c, 42, Coord::new(13, 7));
        stand(&mut c, 2, Coord::new(12, 7));
        let (f, mut e) = apply(&mut c, result::HIGH_KICK, &mut Fx::new());
        assert_eq!((f, c.pos.g.home_playing, c.pos.g.turn_mode), (Flow::Continue, false, TurnMode::HighKick));
        assert!(c.pos.board.state(41).unwrap().is_active() && !c.pos.board.state(42).unwrap().is_active());
        // the move under the ball (CLIENT_SETUP_PLAYER, the away square mirrored): placed, the
        // step is not executed and waits on
        let under_ball = Action::new(act::PLACE_PLAYER, 41, Coord::new(5, 7).pack());
        assert_eq!(akr::command(&mut c, &mut e, &under_ball, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.board.coord(41), Coord::new(20, 7));
        assert!(c.pos.board.state(41).unwrap().is_active());
        assert_eq!(c.pos.g.turn_mode, TurnMode::HighKick);
        assert_eq!(akr::command(&mut c, &mut e, &end_turn, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.home_playing, c.pos.g.turn_mode), (true, TurnMode::Kickoff));
        // a player under the ball: nothing
        let mut c = ctx();
        c.pos.g.ball = Coord::new(20, 7);
        stand(&mut c, 40, Coord::new(20, 7));
        assert_eq!(apply(&mut c, result::HIGH_KICK, &mut Fx::new()).0, Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        // Charge: nobody of the kicking team on the pitch
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        let (f, e) = apply(&mut c, result::CHARGE, &mut Fx::new());
        assert_eq!((f, akr::allowed(&e), c.dice.calls), (Flow::Next, 0, 1));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        // a free player: the choice; nobody chosen ends it; a chosen player is the blitz turn
        stand(&mut c, 2, Coord::new(5, 5));
        c.pos.g.turn_mode = TurnMode::Setup;
        let (f, mut e) = apply(&mut c, result::CHARGE, &mut Fx::new());
        assert_eq!((f, akr::allowed(&e), akr::eligible(&e), c.pos.g.turn_mode), (Flow::Continue, 1, 1 << 2, TurnMode::Setup));
        let mut chosen = e;
        chosen.p[akr::LABELS] = (crate::enums::Label::BLITZ_TURN as i16) << 8;
        assert_eq!(
            akr::command(&mut c, &mut chosen, &Action::new(act::SELECT_PLAYER, 2, 0), &mut Fx::new()),
            Flow::Goto(crate::enums::Label::BLITZ_TURN)
        );
        let mut other = e;
        assert_eq!(akr::command(&mut c, &mut other, &Action::new(act::SELECT_PLAYER, 3, 0), &mut Fx::new()), Flow::Next);
        c.pos.g.turn_mode = TurnMode::Setup;
        let calls = c.dice.calls;
        assert_eq!(akr::command(&mut c, &mut e, &nobody, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.dice.calls), (TurnMode::Kickoff, calls));
        // Quick Snap: the one receiving player is marked
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        stand(&mut c, 40, Coord::new(13, 7));
        stand(&mut c, 2, Coord::new(12, 7));
        let (f, e) = apply(&mut c, result::QUICK_SNAP, &mut Fx::new());
        assert_eq!(f, Flow::Next);
        assert!((4..=6).contains(&akr::allowed(&e)));
        assert!(e.p[akr::STATE] & akr::S_END_KICKOFF != 0);
        assert!(c.pos.g.home_playing);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Kickoff, Some(TurnMode::QuickSnap)));
        assert!(!c.pos.board.state(40).unwrap().is_active());
        // a free receiving player: the receiving team plays until END_TURN
        let mut c = ctx();
        stand(&mut c, 40, Coord::new(20, 7));
        let (f, mut e) = apply(&mut c, result::QUICK_SNAP, &mut Fx::new());
        assert_eq!((f, c.pos.g.home_playing, c.pos.g.turn_mode), (Flow::Continue, false, TurnMode::QuickSnap));
        assert_eq!(akr::command(&mut c, &mut e, &end_turn, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.home_playing, c.pos.g.turn_mode), (true, TurnMode::Kickoff));
    }

    /// step_apply_kickoff_result.rs `quick_snap_move_pushes_trap_door_and_re_enters` and
    /// `quick_snap_ends_when_active_players_exhausted_before_cap`: a move to the player's own
    /// square waits (with the moved player kept in the engine's JSON: unported here); a real
    /// move re-pushes the step under TRAP_DOOR + APOTHECARY(TRAP_DOOR) and publishes
    /// PLAYER_ENTERING_SQUARE, the moved player is no longer active; with no active player left
    /// the Quick Snap ends before the cap.
    #[test]
    fn a_quick_snap_move_pushes_the_trap_door_and_comes_back() {
        use apply_kickoff_result as akr;
        use crate::enums::ApothecaryMode;
        let mut c = ctx();
        for (s, x) in [(40, 20), (41, 18), (42, 16)] {
            stand(&mut c, s, Coord::new(x, 5));
        }
        let (f, mut e) = apply(&mut c, result::QUICK_SNAP, &mut Fx::new());
        assert_eq!((f, c.pos.g.home_playing, c.pos.g.turn_mode), (Flow::Continue, false, TurnMode::QuickSnap));
        // the own square (the command's square is the home side: 25 - 20 = 5)
        let mut same = e;
        let own = Action::new(act::PLACE_PLAYER, 40, Coord::new(5, 5).pack());
        assert_eq!(akr::command(&mut c, &mut same, &own, &mut Fx::new()), Flow::Unported);
        // a real move
        let mut fx = Box::new(Fx::new());
        let step = Action::new(act::PLACE_PLAYER, 40, Coord::new(5, 6).pack());
        assert_eq!(akr::command(&mut c, &mut e, &step, &mut fx), Flow::Next);
        assert!(fx.pushes_self());
        let pushed = fx.pushed();
        assert_eq!((pushed[0].step, pushed[1].step), (StepId::TrapDoor, StepId::Apothecary));
        assert_eq!(pushed[1].p[crate::steps::apothecary::APOTHECARY_MODE], ApothecaryMode::TrapDoor as i16 + 1);
        assert_eq!(published(&fx), [(ParamKey::PlayerEnteringSquare, 40)]);
        assert_eq!(e.p[akr::STATE] >> akr::MOVED_SHIFT & 15, 1);
        assert_eq!(c.pos.board.coord(40), Coord::new(20, 6));
        assert!(!c.pos.board.state(40).unwrap().is_active());
        assert_eq!(c.pos.g.turn_mode, TurnMode::QuickSnap, "41 and 42 are still active, 1 < cap");
        // back from the trap door: the step waits again
        assert_eq!(akr::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // the other two move: nobody active is left, the Quick Snap ends
        let mut fx = Box::new(Fx::new());
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::PLACE_PLAYER, 41, Coord::new(7, 6).pack()), &mut fx), Flow::Next);
        let mut fx = Box::new(Fx::new());
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::PLACE_PLAYER, 42, Coord::new(9, 6).pack()), &mut fx), Flow::Next);
        assert!(fx.pushes_self());
        assert!(e.p[akr::STATE] & akr::S_END_KICKOFF != 0);
        assert_eq!((c.pos.g.home_playing, c.pos.g.turn_mode), (true, TurnMode::Kickoff));
        // back from the trap door: the step is done
        assert_eq!(akr::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        // a placement in a Quick Snap of another result is not played
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::QuickSnap;
        let mut e = Entry::new(StepId::ApplyKickoffResult);
        e.p[akr::RESULT] = result::HIGH_KICK as i16;
        assert_eq!(akr::command(&mut c, &mut e, &step, &mut Fx::new()), Flow::Unported);
    }

    /// step_apply_kickoff_result.rs `solid_defence_empty_choice_leaves`, and the first half of
    /// `solid_defence_stays_active_when_setup_invalid` (the roll, the reserves kept out, the
    /// choice): nobody chosen leaves at once, the reserves back in the reserves.
    #[test]
    fn solid_defence_with_nobody_chosen_leaves() {
        use apply_kickoff_result as akr;
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        c.pos.g.kicking_swarmers = 1;
        stand(&mut c, 2, Coord::new(5, 5));
        stand(&mut c, 3, Coord::new(12, 7));
        stand(&mut c, 40, Coord::new(13, 7));
        c.pos.board.set_coord(4, Coord::new(RSV_HOME_X, 0));
        c.pos.board.set_state(4, PState(RESERVE));
        let (f, mut e) = apply(&mut c, result::SOLID_DEFENCE, &mut Fx::new());
        assert_eq!((f, akr::allowed(&e), akr::eligible(&e), c.dice.calls), (Flow::Continue, 1, 1 << 2, 1));
        assert_eq!(c.pos.board.state(4).unwrap().base(), crate::pstate::PRONE);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        // any other command waits on; the eligible player cannot be moved before the choice
        let mut waiting = e;
        assert_eq!(akr::command(&mut c, &mut waiting, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        let mut moved = e;
        assert_eq!(akr::command(&mut c, &mut moved, &Action::new(act::PLACE_PLAYER, 2, Coord::new(5, 6).pack()), &mut Fx::new()), Flow::Unported);
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Kickoff, Some(TurnMode::SolidDefence)));
        assert_eq!((c.pos.board.state(4).unwrap().base(), c.pos.g.kicking_swarmers, c.dice.calls), (RESERVE, 0, 1));
    }

    /// step_apply_kickoff_result.rs `solid_defence_stays_active_when_setup_invalid` (the
    /// chosen player to the reserves box in SOLID_DEFENCE mode, the setup checked at END_TURN:
    /// an illegal one keeps the mode and the step waiting, a legal one leaves) and
    /// `handleSolidDefense`'s placements: a chosen player is set up again; an eligible player
    /// who was not chosen moving, or more players chosen than allowed, is not ported.
    #[test]
    fn solid_defence_chosen_players_set_up_again() {
        use apply_kickoff_result as akr;
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        // Three free home players and one in an away tackle zone.
        for (s, x) in [(1, 3), (2, 5), (3, 7), (5, 12)] {
            stand(&mut c, s, Coord::new(x, 7));
        }
        stand(&mut c, 40, Coord::new(13, 7));
        let (f, e) = apply(&mut c, result::SOLID_DEFENCE, &mut Fx::new());
        assert_eq!((f, akr::eligible(&e)), (Flow::Continue, 0b1110));
        assert!(akr::allowed(&e) == 3);
        // a choice of the Charge mode is not ported; two chosen, one of them twice, and one
        // player who is not eligible (left out)
        let pick = |slots: &[Slot]| Action {
            path: crate::steps::pick_me_up::selection(slots).unwrap(),
            ..Action::new(act::KICKOFF_CHOICE, 0, 0)
        };
        let mut charge = e;
        let charge_mode = Action { b: 1, ..pick(&[1]) };
        assert_eq!(akr::command(&mut c, &mut charge, &charge_mode, &mut Fx::new()), Flow::Unported);
        let mut few = e;
        few.p[akr::STATE] = (few.p[akr::STATE] & !(15 << akr::ALLOWED_SHIFT)) | (1 << akr::ALLOWED_SHIFT);
        assert_eq!(akr::command(&mut c, &mut few, &pick(&[1, 2]), &mut Fx::new()), Flow::Unported);
        let mut e = e;
        let before = c.pos.clone();
        assert_eq!(akr::command(&mut c, &mut e, &pick(&[3, 1, 3, 5]), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::SolidDefence);
        assert_eq!((akr::selected(&e), e.p[akr::SELECTED]), (0b1010, 0b101));
        for s in [1, 3] {
            assert_eq!(c.pos.board.state(s).unwrap().base(), RESERVE);
            assert!(c.pos.board.coord(s).is_box());
        }
        for s in [2, 5] {
            assert!(!c.pos.board.state(s).unwrap().is_active());
            assert_eq!(c.pos.board.coord(s), before.board.coord(s));
        }
        // the not chosen eligible player does not move; a chosen one and a tackle-zone one do
        let mut other = e;
        assert_eq!(akr::command(&mut c, &mut other, &Action::new(act::PLACE_PLAYER, 2, Coord::new(5, 8).pack()), &mut Fx::new()), Flow::Unported);
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::PLACE_PLAYER, 1, Coord::new(3, 7).pack()), &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.board.coord(1), c.pos.board.state(1).unwrap().base()), (Coord::new(3, 7), STANDING));
        // END_TURN: three players on the pitch (1, 2, 5) is an illegal setup: the step waits
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[akr::STATE] & akr::S_END_KICKOFF, 0);
        assert_eq!(c.pos.g.turn_mode, TurnMode::SolidDefence);
        // any other command executes the step again: the chosen ones on the pitch to the box
        assert_eq!(akr::command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut Fx::new()), Flow::Continue);
        assert!(c.pos.board.coord(1).is_box());
        // a legal setup leaves
        let mut legal = e;
        let mut cl = Ctx { pos: c.pos.clone(), dice: SeededDice::new(0), path: Path::EMPTY };
        let legal_now = crate::steps::setup::check_setup(&cl.pos, true, 0);
        let f = akr::command(&mut cl, &mut legal, &Action::new(act::CONFIRM_SETUP, 0, 0), &mut Fx::new());
        assert_eq!(f, if legal_now { Flow::Next } else { Flow::Continue });
        if legal_now {
            assert_eq!(cl.pos.g.turn_mode, TurnMode::Kickoff);
        }
    }

    /// step_apply_kickoff_result.rs `charge_asks_the_coach_and_deactivates_the_unchosen`: the
    /// chosen players keep their activation, the team's other players on the pitch lose it, and
    /// the step goes to GOTO_LABEL_ON_BLITZ.
    #[test]
    fn charge_deactivates_the_unchosen() {
        use apply_kickoff_result as akr;
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        for (s, x) in [(1, 3), (2, 5), (5, 12)] {
            stand(&mut c, s, Coord::new(x, 7));
        }
        stand(&mut c, 40, Coord::new(13, 7));
        let (f, mut e) = apply(&mut c, result::CHARGE, &mut Fx::new());
        assert_eq!((f, akr::eligible(&e)), (Flow::Continue, 0b110));
        e.p[akr::LABELS] = (crate::enums::Label::BLITZ_TURN as i16) << 8;
        let mut sd_mode = e;
        let wrong = Action { path: crate::steps::pick_me_up::selection(&[2]).unwrap(), ..Action::new(act::KICKOFF_CHOICE, 0, 0) };
        assert_eq!(akr::command(&mut c, &mut sd_mode, &wrong, &mut Fx::new()), Flow::Unported);
        let choice = Action { b: 1, ..wrong };
        assert_eq!(akr::command(&mut c, &mut e, &choice, &mut Fx::new()), Flow::Goto(crate::enums::Label::BLITZ_TURN));
        assert!(c.pos.board.state(2).unwrap().is_active());
        assert!(!c.pos.board.state(1).unwrap().is_active() && !c.pos.board.state(5).unwrap().is_active());
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
    }

    /// step_blitz_turn.rs `first_entry_sets_blitz_mode`, `second_entry_restores_kickoff_mode`,
    /// `bb2025_blitz_turn_rolls_nothing`, `first_entry_pushes_itself_back_under_the_select_sequence`,
    /// `start_returns_next_step`, and `pin_players_in_tacklezones_chain` with the Ball & Chain: the marked and the randomly
    /// moving players lose their activation, the turn starts, no dice.
    #[test]
    fn the_blitz_turn_pins_starts_and_comes_back() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        stand(&mut c, 1, Coord::new(12, 7));
        stand(&mut c, 2, Coord::new(5, 5));
        stand(&mut c, 3, Coord::new(5, 9));
        c.pos.players[3] = with_prop(crate::props::prop::MOVES_RANDOMLY);
        stand(&mut c, 40, Coord::new(13, 7));
        c.pos.acting.slot = 2;
        c.pos.turn[0].flags |= crate::state::td::BLITZ_USED;
        let mut e = Entry::labelled(StepId::BlitzTurn, crate::enums::Label::BLITZ_TURN);
        let mut fx = Box::new(Fx::new());
        assert_eq!(blitz_turn::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushes_self());
        assert_eq!(fx.pushed()[0].step, StepId::InitSelecting);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Blitz, Some(TurnMode::Kickoff)));
        assert!(!c.pos.board.state(1).unwrap().is_active());
        assert!(c.pos.board.state(2).unwrap().is_active());
        assert!(!c.pos.board.state(3).unwrap().is_active());
        assert!(c.pos.board.state(40).unwrap().is_active());
        assert_eq!((c.pos.acting.slot, c.pos.turn[0].flags & crate::state::td::BLITZ_USED), (crate::board::NO_SLOT, 0));
        assert_eq!(c.dice.calls, 0);
        // back after the turn
        assert_eq!(blitz_turn::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
    }

    /// step_kickoff_animation.rs `start_sets_ball_in_play`, `publishes_catch_kickoff_without_
    /// touchback`, `touchback_publishes_nothing`.
    #[test]
    fn the_animation_puts_the_ball_in_play() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::KickoffAnimation);
        let mut fx = Box::new(Fx::new());
        assert_eq!(animation::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.g.ball_in_play);
        assert_eq!(published(&fx), [(ParamKey::CatchScatterThrowInMode, 6)]);
        assert_eq!(crate::steps::catch_scatter_throw_in::MODE_NAMES[7], "catchKickoff");
        animation::set_param(&mut e, &Param { key: ParamKey::Touchback, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(animation::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(published(&fx).is_empty());
    }

    /// step_touchback.rs `no_touchback_advances`, `touchback_without_coordinate_waits`,
    /// `touchback_gives_the_ball_to_a_player_with_tacklezones`, `a_prone_player_publishes_
    /// catch_kickoff`, and the bb2025 turn mode (KICKOFF).
    #[test]
    fn the_touchback_gives_the_ball_to_the_named_player() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::Touchback);
        assert_eq!(touchback::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        touchback::set_param(&mut e, &Param { key: ParamKey::Touchback, v: 1 });
        c.pos.g.ball = Coord::new(13, 0);
        c.pos.g.ball_moving = true;
        c.pos.g.out_of_bounds = true;
        assert_eq!(touchback::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert!(c.pos.g.ball.is_none());
        assert_eq!(c.pos.g.turn_mode, TurnMode::Touchback);
        stand(&mut c, 40, Coord::new(20, 7));
        let mut fx = Box::new(Fx::new());
        let mut held = e;
        assert_eq!(touchback::command(&mut c, &mut held, &Action::new(act::TOUCHBACK, 40, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.pos.g.out_of_bounds), (Coord::new(20, 7), false, false));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        assert!(published(&fx).is_empty());
        // a prone player cannot hold it
        c.pos.g.ball_moving = true;
        c.pos.board.set_state(40, PState(crate::pstate::PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(touchback::command(&mut c, &mut e, &Action::new(act::TOUCHBACK, 40, 0), &mut fx), Flow::Next);
        assert!(c.pos.g.ball_moving);
        assert_eq!(published(&fx), [(ParamKey::CatchScatterThrowInMode, 6)]);
    }

    /// (m39 f17_cov_rare) step_touchback.rs `handle_command` reads CLIENT_TOUCHBACK only: an
    /// Acknowledge (the engine agents' answer at a touchback with no eligible receiver) runs the
    /// step again, which waits as before.
    #[test]
    fn an_acknowledge_at_the_touchback_changes_nothing() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::Touchback);
        touchback::set_param(&mut e, &Param { key: ParamKey::Touchback, v: 1 });
        assert_eq!(touchback::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let hash = |c: &Ctx<SeededDice>, e: &Entry| {
            let m: crate::machine::Machine<Action> = crate::machine::Machine::at_decision(crate::stack::Stack::new(), *e);
            crate::state_hash::state_hash(&c.pos, &m, &c.path)
        };
        let before = hash(&c, &e);
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(hash(&c, &e), before);
        assert!(published(&fx).is_empty());
    }

    /// step_end_kickoff.rs `pushes_end_turn_and_inducement_sequences`: the inducement sequence
    /// is pushed last (it runs first).
    #[test]
    fn end_kickoff_pushes_the_end_turn_and_the_inducement_window() {
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_kickoff::start(&mut c, &mut Entry::new(StepId::EndKickoff), &mut fx), Flow::Next);
        let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
        let n = ids.len();
        assert!(ids[..n - 5].contains(&StepId::EndTurn) && !ids[n - 5..].contains(&StepId::EndTurn));
        assert_eq!((ids[n - 5], ids[n - 1]), (StepId::InitInducement, StepId::EndInducement));
    }

    /// step_kickoff.rs `start_without_coordinate_sets_turn_mode_kickoff`,
    /// `kick_ball_action_publishes_coordinate`, `kick_ball_pushes_two_inducement_sequences`,
    /// and the away team's mirrored square; bb2025 `update_leader_re_rolls_for_team`.
    #[test]
    fn the_kick_square_is_published_and_the_leader_re_roll_granted() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        c.pos.g.leaders = [1 << 2, 0];
        c.pos.board.set_coord(2, Coord::new(5, 5));
        c.pos.board.set_state(2, PState(STANDING));
        c.pos.turn[1].leader_state = LeaderState::Available;
        c.pos.turn[1].rerolls = 2;
        let mut e = Entry::new(StepId::Kickoff);
        assert_eq!(kick::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Kickoff);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::KICK_BALL, Coord::new(18, 7).pack(), 0);
        assert_eq!(kick::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::KickoffStartCoordinate, v: Coord::new(18, 7).pack() as i32 }));
        assert_eq!(fx.pushed().len(), 10);
        assert_eq!((c.pos.turn[0].leader_state, c.pos.turn[0].rerolls), (LeaderState::Available, 1));
        assert_eq!((c.pos.turn[1].leader_state, c.pos.turn[1].rerolls), (LeaderState::None, 1));
        // the away team kicks: the square is mirrored
        let mut c = ctx();
        c.pos.g.home_playing = false;
        let mut e = Entry::new(StepId::Kickoff);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::KICK_BALL, Coord::new(18, 7).pack(), 0);
        assert_eq!(kick::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
        assert_eq!(Coord::unpack(fx.published(0).unwrap().v as i16), Coord::new(18, 7).transform());
    }

    /// The legal-action self-play's "stopped Empty" after END_TURN in a kick-off Blitz turn
    /// (12-26): on the whole machine, the kick-off from BLITZ_TURN on, END_TURN at the
    /// selection (nobody declared, or a player declared) ends the Blitz turn, StepBlitzTurn
    /// puts the KICKOFF mode back and the kick-off goes on to the receiving team's first turn,
    /// as in the engine (`StepInitSelecting` END_TURN: goto the end label, END_TURN published;
    /// `StepEndFeeding` in BLITZ mode pushes nothing; `StepBlitzTurn` second entry).
    #[test]
    fn end_turn_in_the_kickoff_blitz_turn_goes_on_with_the_kickoff() {
        use crate::machine::{Halt, Machine};
        use crate::rules::Bb25;
        type R = Bb25<SeededDice>;
        for declared in [false, true] {
            let mut c = ctx();
            c.pos.g.turn_mode = TurnMode::Kickoff;
            c.pos.g.home_playing = true;
            c.pos.turn[0].turn_nr = 0;
            c.pos.turn[1].turn_nr = 0;
            for (s, x, y) in [(0, 10, 3), (1, 10, 7), (2, 10, 11), (40, 16, 3), (41, 16, 7), (42, 16, 11)] {
                c.pos.players[s] = PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, PropSet::EMPTY);
                stand(&mut c, s as Slot, Coord::new(x, y));
            }
            c.pos.g.ball = Coord::new(20, 7);
            let mut fx = Box::new(Fx::new());
            crate::seqs::kickoff(&mut fx, false, false);
            let all = fx.pushed().to_vec();
            let at = all.iter().position(|e| e.step == StepId::BlitzTurn).expect("the Blitz turn");
            let mut m: Machine<Action> = Machine::new();
            assert!(m.stack.push_sequence(&all[at..]));
            let mut fx = Box::new(Fx::new());
            assert_eq!(m.run::<R>(&mut c, &mut fx), Halt::Decision);
            assert_eq!((m.current().map(|e| e.step), c.pos.g.turn_mode), (Some(StepId::InitSelecting), TurnMode::Blitz));
            if declared {
                let a = Action::new(act::ACTIVATE, 1, crate::enums::PlayerAction::Move as i16);
                assert_eq!(m.apply::<R>(&mut c, a, &mut fx), Halt::Decision);
                assert_eq!(c.pos.acting.slot, 1);
            }
            let h = m.apply::<R>(&mut c, Action::new(act::END_TURN, 0, 0), &mut fx);
            assert_eq!(h, Halt::Decision, "declared {declared}");
            assert!(m.is_waiting(), "declared {declared}");
            assert_ne!(c.pos.g.turn_mode, TurnMode::Blitz, "declared {declared}");
            assert_eq!(c.pos.acting.slot, crate::board::NO_SLOT);
        }
    }
}
