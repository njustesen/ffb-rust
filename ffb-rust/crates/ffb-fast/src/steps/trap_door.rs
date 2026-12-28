//! `StepTrapDoor`: `ffb-engine/src/step/mixed/move_/step_trap_door.rs`, in full.
//!
//! The only code of the engine that makes trap doors is the Treacherous Trapdoor prayer
//! (`inducements/mixed/prayers/treacherous_trapdoor_handler.rs`), always on the same two
//! squares, (6,1) and (19,13): `Position` holds them as one flag (`g.trap_doors`).
//!
//! 1. The player: the step's `playerId` once resolved; else the last player published as
//!    PLAYER_ENTERING_SQUARE who stands on a trap door (none: the next step). The entering
//!    players are held as a set of slots and the last one published ([`ENTERED`], [`LAST`]).
//!    (m37 r16) Two entering players on the two trap doors of whom neither was published last:
//!    the one whose door entry came later, from the door bits the delivery sets
//!    ([`set_param_at`]: the door of the latest entering player who stood on a door), or for a
//!    step entered from the engine from its order entry ([`order_cont`], the engine's
//!    `entering_square_ids` order; an order too long for it is refused at entry). The resolved
//!    player is kept (`playerId`).
//! 2. `has_ball`: THROWN_PLAYER_HAS_BALL when given, else `UtilPlayer::has_ball`.
//! 3. The re-roll answer (`reRolledAction` TRAP_DOOR): a declined offer, or a team re-roll that
//!    does not work (`reroll::use_team`, with its Loner roll), is the fall without a new die.
//! 4. The roll: one **D6**; anything but a 1 escapes (the player stays on the trap door, the
//!    next step). A failed re-roll falls.
//! 5. A failed first roll: the offer of `ask_for_reroll_if_available_for` for the player
//!    ([`reroll::other_offer`]: his unused single-die re-roll skill, Halfling Luck, which always
//!    raises the bb2025 offer; a team re-roll or the Team Mascot, only listed for a player of the
//!    re-roll team; Pro of the acting player): the step records TRAP_DOOR and the source "TRR"
//!    and waits (an accept that names the mascot or the skill spends it in `reroll::use_team`).
//!    No offer: the fall.
//! 6. The fall (`trap_door_triggered`): `InjuryTypeTrapDoorFall` (no attacker), or
//!    `InjuryTypeTrapDoorFallForSpp` with the acting player as the attacker when the player
//!    was pushed (PLAYER_WAS_PUSHED) and the acting player's team has the Fan Interaction
//!    prayer ([`crate::injury::handle_trap_door`], mode TRAP_DOOR); INJURY_RESULT published;
//!    with the ball CATCH_SCATTER_THROW_IN_MODE SCATTER_BALL; END_TURN for a player of the
//!    playing team, with or without the ball (CROWD_TURNOVER_BB2025); THROWN_PLAYER_COORDINATE
//!    none when THROWN_PLAYER_HAS_BALL was given; the player leaves the pitch (the ball stays
//!    on the square). The next step.
//!
//! Unported: the two entering players nothing orders (class a, asserted in [`start`]), a Pro
//! `reroll::pro_available` does not decide, a turn mode
//! `reroll` does not decide, a recorded source that is not the team re-roll, a use
//! `reroll::use_team` does not decide, a fall `handle_trap_door` does not hold, any command but
//! the two bare re-roll answers.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): [`FLAGS`]
//! (`playerWasPushed`, `thrownPlayerHasBall` + 1, the re-roll state), [`PLAYER`] (`playerId`
//! + 1 in bits 0 to 6; the last entering player + 1 in bits 7 to 13, [`LAST`]; the door bits
//! [`DOOR_SEEN`] and [`DOOR_LATER`] in bits 14 and 15) and the
//! entering players ([`ENTERED`], four words, a bit a slot). The engine keeps the entering
//! players outside its JSON (`entering_square_ids`): the bridge loads them from the engine
//! step's unsaved fields (m34) and compares them; [`HIDDEN`] names the bits the JSON itself
//! does not show.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::injury::handle_trap_door;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::reroll::{self, source, Offer};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::{Field, FieldKind};

/// Bit 0 `playerWasPushed`; bits 1 and 2 `thrownPlayerHasBall` + 1 (0 = not given); the
/// re-roll state from bit [`RR_SHIFT`] (`reroll` convention, the step's own [`ACTION_NAMES`]).
pub const FLAGS: usize = 0;
pub const PUSHED: i16 = 1;
pub const HAS_BALL_SHIFT: u8 = 1;
pub const HAS_BALL_MASK: i16 = 3 << HAS_BALL_SHIFT;
pub const RR_SHIFT: u8 = 3;
/// `playerId` + 1 in bits 0 to 6 (0 = none); [`LAST`] above it.
pub const PLAYER: usize = 1;
pub const PLAYER_MASK: i16 = 0x7f;
/// The last player published as PLAYER_ENTERING_SQUARE + 1, bits 7 to 13 of [`PLAYER`]; not
/// in the engine's JSON.
pub const LAST_SHIFT: u8 = 7;
pub const LAST: i16 = 0x7f << LAST_SHIFT;
/// The players published as PLAYER_ENTERING_SQUARE, slot `s` bit `s % 16` of word
/// `ENTERED + s / 16`; not in the engine's JSON.
pub const ENTERED: usize = 2;

/// The step's re-rolled action (`re_rolled_actions::java_name` of TRAP_DOOR): 1.
pub const ACTION_NAMES: &[&str] = &["Trapdoor"];
const TRAP_DOOR: i16 = 1;

/// The two squares of `TRAPDOOR_COORDINATES`.
pub const TRAP_DOOR_SQUARES: [Coord; 2] = [Coord::new(19, 13), Coord::new(6, 1)];

pub const FIELDS: &[Field] = &[
    Field::bit("playerWasPushed", FLAGS, 0),
    Field::flag("thrownPlayerHasBall", FLAGS).plus_one().packed(HAS_BALL_SHIFT, 2),
    Field::new("reRolledAction", FLAGS, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(RR_SHIFT, 5),
    reroll::source_field(FLAGS, RR_SHIFT),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one().packed(0, 7),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// (m37 r16) Bit 14 of [`PLAYER`]: an entering player stood on a trap door when his
/// PLAYER_ENTERING_SQUARE reached the step ([`set_param_at`]); not in the engine's JSON.
pub const DOOR_SEEN: i16 = 1 << 14;
/// (m37 r16) Bit 15 of [`PLAYER`]: the latest such player stood on `TRAP_DOOR_SQUARES[1]`
/// (clear: on `[0]`).
pub const DOOR_LATER: i16 = i16::MIN;
/// Both door bits.
pub const DOOR_BITS: i16 = DOOR_SEEN | DOOR_LATER;

/// The bits of each payload word the engine's JSON does not show ([`LAST`], the door bits and
/// [`ENTERED`]).
pub const HIDDEN: [i16; crate::stack::PAYLOAD] = [0, LAST | DOOR_BITS, -1, -1, -1, -1];

/// (m37 r16) `Entry::phase` of the step's continuation entry (`stack::F_CONT`, made by the
/// bridge from the engine's `entering_square_ids`): the entering players in the order of their
/// last publish, a byte each (slot + 1; the latest last), at most [`ORDER_MAX`]. The step reads
/// it to order the two players on the trap doors when its door bits were not set by itself
/// (a step entered from the engine).
pub const CONT_ORDER: u8 = 1;
/// The phase bit of an order that held more players than [`ORDER_MAX`] (the earliest left out).
pub const CONT_ORDER_CUT: u8 = 2;
/// The players an order holds: two bytes a payload word.
pub const ORDER_MAX: usize = 2 * crate::stack::PAYLOAD;

/// (m37 r16) The continuation entry of the entering players `ids` (slots, in publish order,
/// repeats allowed): each player at his last publish. `None` for fewer than two players (the
/// order of one decides nothing).
pub fn order_cont(ids: &[Slot]) -> Option<Entry> {
    let mut order = [0u8; ORDER_MAX];
    let mut n = 0usize;
    let mut cut = false;
    for (i, &s) in ids.iter().enumerate().rev() {
        // From the latest publish back: a player's first sighting is his last publish.
        if ids[i + 1..].contains(&s) {
            continue;
        }
        if n == ORDER_MAX {
            cut = true;
            break;
        }
        order[n] = s + 1;
        n += 1;
    }
    if n < 2 {
        return None;
    }
    let mut c = Entry::new(crate::enums::StepId::TrapDoor);
    c.flags |= crate::stack::F_CONT;
    c.phase = CONT_ORDER | if cut { CONT_ORDER_CUT } else { 0 };
    // Stored latest last.
    for k in 0..n {
        let b = order[n - 1 - k] as u16;
        let w = k / 2;
        c.p[w] = (c.p[w] as u16 | b << (8 * (k % 2))) as i16;
    }
    Some(c)
}

/// The players of an order continuation entry, latest last (0 = none).
fn order_of(c: &Entry) -> [u8; ORDER_MAX] {
    let mut o = [0u8; ORDER_MAX];
    for (k, b) in o.iter_mut().enumerate() {
        *b = (c.p[k / 2] as u16 >> (8 * (k % 2))) as u8;
    }
    o
}

/// (m37 r16) Which of the two players on the trap doors (`found`, both entered, neither the
/// last published) made the later door entry: the door index, from the step's door bits, else
/// from an order continuation entry among `conts`. `None`: neither tells.
pub fn later_door(e: &Entry, found: [Slot; 2], conts: &[Entry]) -> Option<usize> {
    if e.p[PLAYER] & DOOR_SEEN != 0 {
        return Some((e.p[PLAYER] & DOOR_LATER != 0) as usize);
    }
    for c in conts.iter().filter(|c| c.step == crate::enums::StepId::TrapDoor && c.phase & CONT_ORDER != 0) {
        let o = order_of(c);
        for &b in o.iter().rev() {
            if b != 0 && b - 1 == found[0] {
                return Some(0);
            }
            if b != 0 && b - 1 == found[1] {
                return Some(1);
            }
        }
    }
    None
}

/// (m37 r16) The two entering players on the trap doors whom the set and [`LAST`] cannot order
/// (`TRAP_DOOR_SQUARES` order), or `None`.
pub fn door_tie(pos: &Position, e: &Entry) -> Option<[Slot; 2]> {
    if e.p[PLAYER] & PLAYER_MASK != 0 || !pos.g.trap_doors {
        return None;
    }
    let last = (e.p[PLAYER] & LAST) >> LAST_SHIFT;
    let mut found = [NO_SLOT; 2];
    for (i, c) in TRAP_DOOR_SQUARES.iter().enumerate() {
        let s = pos.board.player_at(*c);
        if s == NO_SLOT || !entered(e, s) || last == s as i16 + 1 {
            return None;
        }
        found[i] = s;
    }
    Some(found)
}

/// (m37 r16) The payload as the bridge compares it: the door bits only where they decide (a
/// [`door_tie`]), then as [`later_door`] reads them.
pub fn canonical(pos: &Position, e: &Entry, conts: &[Entry]) -> [i16; crate::stack::PAYLOAD] {
    let mut p = e.p;
    p[PLAYER] &= !DOOR_BITS;
    if let Some(found) = door_tie(pos, e) {
        match later_door(e, found, conts) {
            Some(d) => p[PLAYER] |= DOOR_SEEN | if d == 1 { DOOR_LATER } else { 0 },
            None => p[PLAYER] |= DOOR_LATER,
        }
    }
    p
}

fn entered(e: &Entry, s: Slot) -> bool {
    (e.p[ENTERED + s as usize / 16] as u16) >> (s as usize % 16) & 1 == 1
}

/// Whether the step has to read the entering players: the trap doors are on the field, its
/// player is not resolved, and a player stands on a trap door.
pub fn reads_entering(pos: &Position, e: &Entry) -> bool {
    pos.g.trap_doors && e.p[PLAYER] & PLAYER_MASK == 0 && TRAP_DOOR_SQUARES.iter().any(|c| pos.board.player_at(*c) != NO_SLOT)
}

/// The step's player: the resolved one, else the entering player on a trap door
/// (`NO_SLOT`: none). Two on the two doors of whom neither was published last: the one of the
/// later door entry ([`later_door`], m37 r16). `Err`: two that nothing orders.
fn player(pos: &Position, e: &Entry, conts: &[Entry]) -> Result<Slot, ()> {
    let p = e.p[PLAYER] & PLAYER_MASK;
    if p != 0 {
        return Ok((p - 1) as Slot);
    }
    if !pos.g.trap_doors {
        return Ok(NO_SLOT);
    }
    let last = (e.p[PLAYER] & LAST) >> LAST_SHIFT;
    let mut found = [NO_SLOT; 2];
    for (i, c) in TRAP_DOOR_SQUARES.iter().enumerate() {
        let s = pos.board.player_at(*c);
        if s != NO_SLOT && entered(e, s) {
            found[i] = s;
        }
    }
    match found {
        [NO_SLOT, NO_SLOT] => Ok(NO_SLOT),
        [s, NO_SLOT] | [NO_SLOT, s] => Ok(s),
        [a, _] if last == a as i16 + 1 => Ok(a),
        [_, b] if last == b as i16 + 1 => Ok(b),
        f => later_door(e, f, conts).map(|d| f[d]).ok_or(()),
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Ok(slot) = player(&ctx.pos, e, fx.conts()) else {
        // (a, m37 r16) Two entering players on the two doors, neither published last: each
        // stands on the square of his last PLAYER_ENTERING_SQUARE (every move publishes it, and
        // the publish reaches this step after the move), so the later of the two door entries
        // reached the step with its player on a door and set the door bits (`set_param_at`);
        // a step entered from the engine has the order of `entering_square_ids` in its
        // continuation entry (`order_cont`), which holds the latest ORDER_MAX players, and the
        // later of the two is among them unless ORDER_MAX others entered after him, and such an
        // order is refused at entry (`CONT_ORDER_CUT`, the bridge's `trap_door_order_cut`).
        debug_assert!(false, "TrapDoor: two entering players on the doors that nothing orders");
        return Flow::Unported;
    };
    // The order is read once: the player is resolved.
    fx.set_conts(&[]);
    if slot == NO_SLOT {
        return Flow::Next;
    }
    e.p[PLAYER] = e.p[PLAYER] & !PLAYER_MASK | (slot as i16 + 1);
    let at = ctx.pos.board.coord(slot);
    if at == Coord::NONE {
        return Flow::Next;
    }
    let ball = match (e.p[FLAGS] & HAS_BALL_MASK) >> HAS_BALL_SHIFT {
        0 => has_ball(&ctx.pos, slot),
        v => v == 2,
    };
    if !(ctx.pos.g.trap_doors && TRAP_DOOR_SQUARES.contains(&at)) {
        return Flow::Next;
    }
    if reroll::action_of(e.p[FLAGS], RR_SHIFT) == TRAP_DOOR {
        let did = match reroll::source_of(e.p[FLAGS], RR_SHIFT) {
            source::NONE => false,
            source::TEAM => reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, slot),
            // (a) The offer below records "TRR" only.
            _ => {
                debug_assert!(false, "trap door: a re-roll source the step never records");
                return Flow::Unported;
            }
        };
        if !did {
            return triggered(ctx, e, fx, slot, ball);
        }
    }
    let roll = ctx.dice.d6(RollKind::Other);
    if roll != 1 {
        return Flow::Next;
    }
    if reroll::action_of(e.p[FLAGS], RR_SHIFT) != reroll::action::NONE {
        return triggered(ctx, e, fx, slot, ball);
    }
    // The offer for the step's player, as StepGettingEven asks it (with the Team Mascot too
    // the step records "TRR": an accept that names the mascot spends it in `reroll::use_team`).
    match reroll::other_offer(&ctx.pos, slot) {
        Offer::None => triggered(ctx, e, fx, slot, ball),
        Offer::Unknown => {
            debug_assert!(false, "reroll::other_offer is total since m37");
            triggered(ctx, e, fx, slot, ball)
        }
        Offer::Asked => {
            reroll::set_action(&mut e.p[FLAGS], RR_SHIFT, TRAP_DOOR);
            reroll::set_source(&mut e.p[FLAGS], RR_SHIFT, source::TEAM);
            Flow::Continue
        }
    }
}

/// `trap_door_triggered`: the fall's injury, the parameters, the player off the pitch.
fn triggered<D: Dice>(ctx: &mut Ctx<D>, e: &Entry, fx: &mut Fx, slot: Slot, ball: bool) -> Flow {
    let acting = ctx.pos.acting.slot;
    let for_spp = e.p[FLAGS] & PUSHED != 0
        && acting != NO_SLOT
        && ctx.pos.g.fan_interaction[!crate::board::is_home_slot(acting) as usize];
    let attacker = if for_spp { acting } else { NO_SLOT };
    let Some(injury) = handle_trap_door(ctx, attacker, slot) else {
        // handle_trap_door is handle_crowd_push: None only for a defender property no bb2025
        // player has (injury::unfielded_props, the bb2016 cards).
        debug_assert!(false, "TrapDoor: a bb2016 card property is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let pos = &mut ctx.pos;
    fx.publish(ParamKey::InjuryResult, injury.pack());
    if ball {
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
    }
    if pos.is_active_team(slot) {
        fx.publish(ParamKey::EndTurn, 1);
    }
    if e.p[FLAGS] & HAS_BALL_MASK != 0 {
        fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
    }
    pos.board.remove_coord(slot);
    Flow::Next
}

/// `handle_command`: `UseReRoll { false }` clears the source, `UseReRoll { true }` keeps it;
/// the step runs again. Only the step that waits for its own offer is held.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if reroll::action_of(e.p[FLAGS], RR_SHIFT) != TRAP_DOOR || !reroll::answer(&mut e.p[FLAGS], RR_SHIFT, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// (m37 r16) [`set_param`] with the position the parameter reaches the step in: an entering
/// player who stands on a trap door sets the door bits ([`DOOR_SEEN`], [`DOOR_LATER`]), so the
/// later of two door entries is known (`player`).
#[inline]
pub fn set_param_at(pos: &Position, e: &mut Entry, p: &Param) -> Recv {
    let r = set_param(e, p);
    if p.key == ParamKey::PlayerEnteringSquare && r == Recv::Consumed && pos.g.trap_doors {
        let at = pos.board.coord(p.v as Slot);
        if at == TRAP_DOOR_SQUARES[0] {
            e.p[PLAYER] = e.p[PLAYER] & !DOOR_LATER | DOOR_SEEN;
        } else if at == TRAP_DOOR_SQUARES[1] {
            e.p[PLAYER] |= DOOR_BITS;
        }
    }
    r
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PlayerEnteringSquare => {
            if p.v < 0 || p.v >= SLOTS as i32 {
                return Recv::Unknown;
            }
            let s = p.v as usize;
            e.p[ENTERED + s / 16] |= (1u16 << (s % 16)) as i16;
            e.p[PLAYER] = e.p[PLAYER] & !LAST | ((s as i16 + 1) << LAST_SHIFT);
            Recv::Consumed
        }
        ParamKey::ThrownPlayerHasBall => {
            e.p[FLAGS] = e.p[FLAGS] & !HAS_BALL_MASK | ((1 + (p.v != 0) as i16) << HAS_BALL_SHIFT);
            Recv::Pass
        }
        ParamKey::PlayerWasPushed => {
            e.p[FLAGS] = e.p[FLAGS] & !PUSHED | (p.v != 0) as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::Path;
    use crate::injury::{kind, Injury};
    use crate::pstate::{PState, BIT_ACTIVE, KNOCKED_OUT, RESERVE, STANDING};
    use crate::rules::act;
    use crate::state::{ind, stat};

    /// Dice in the order they are asked for.
    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const P1: Slot = 3;
    const AWAY: Slot = 40;
    const DOOR: Coord = TRAP_DOOR_SQUARES[0];
    const OTHER_DOOR: Coord = TRAP_DOOR_SQUARES[1];

    fn game(rolls: &'static [i32]) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.g.home_playing = true;
        c.pos.g.trap_doors = true;
        for s in [P1, AWAY] {
            c.pos.players[s as usize].stats[stat::AV] = 9;
        }
        c
    }

    fn place(c: &mut Ctx<Fixed>, s: Slot, at: Coord) {
        c.pos.board.set_coord(s, at);
        c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn entering(slots: &[Slot]) -> Entry {
        let mut e = Entry::new(StepId::TrapDoor);
        for s in slots {
            assert_eq!(give(&mut e, ParamKey::PlayerEnteringSquare, *s as i32), Recv::Consumed);
        }
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(p) = fx.published(i) {
            out.push((p.key, p.v));
            i += 1;
        }
        out
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.pushed().is_empty());
        (flow, published(&fx))
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, use_it: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let kind = if use_it { act::USE_RE_ROLL } else { act::DECLINE_RE_ROLL };
        let flow = command(c, e, &Action::new(kind, 0, 0), &mut fx);
        (flow, published(&fx))
    }

    fn fall(slot: Slot, base: u32, attacker: Slot) -> i32 {
        Injury { defender: slot, mode: ApothecaryMode::TrapDoor, base, armor_broken: true, attacker, request: false, kind: kind::TRAP_DOOR_FALL }
            .pack()
    }

    /// `no_player_id_returns_next`, `player_not_on_trap_door_returns_next`,
    /// `no_trap_door_report_when_not_on_trap_door`: no entering player on a trap door (or no
    /// trap doors) goes on without a die.
    #[test]
    fn nobody_entering_a_trap_door_goes_on() {
        let mut c = game(&[]);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::TrapDoor)).0, Flow::Next);
        place(&mut c, P1, Coord::new(5, 5));
        // A player on a trap door who did not enter it in this sequence.
        place(&mut c, AWAY, DOOR);
        let mut e = entering(&[P1]);
        assert!(reads_entering(&c.pos, &e));
        assert_eq!(run(&mut c, &mut e), (Flow::Next, vec![]));
        assert_eq!(e.p[PLAYER] & PLAYER_MASK, 0);
        // Without trap doors on the field nobody stands on one.
        let mut c = game(&[]);
        c.pos.g.trap_doors = false;
        place(&mut c, P1, DOOR);
        assert!(!reads_entering(&c.pos, &entering(&[P1])));
        assert_eq!(run(&mut c, &mut entering(&[P1])).0, Flow::Next);
        assert_eq!(c.dice.1, 0);
    }

    /// `follow_up_onto_a_plain_square_does_not_steal_the_trapdoor_victim`: the pushed player on
    /// the trap door is the step's player although the follower was published after him; two
    /// entering players on the two trap doors are ordered by the last one published, else
    /// unported.
    #[test]
    fn the_last_entering_player_on_a_trap_door_is_the_victim() {
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, Coord::new(18, 13));
        let mut e = entering(&[AWAY, P1]);
        assert_eq!(run(&mut c, &mut e), (Flow::Next, vec![]));
        assert_eq!(e.p[PLAYER] & PLAYER_MASK, AWAY as i16 + 1);
        assert!(!reads_entering(&c.pos, &e));
        // Both trap doors taken.
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, OTHER_DOOR);
        let mut e = entering(&[AWAY, P1]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(e.p[PLAYER] & PLAYER_MASK, P1 as i16 + 1);
        // (m37 r16) Neither published last: the later door entry. With the position at each
        // publish (`set_param_at`): AWAY entered his door after P1 entered his.
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, OTHER_DOOR);
        place(&mut c, 7, Coord::new(10, 7));
        let mut e = Entry::new(StepId::TrapDoor);
        for s in [AWAY, P1, AWAY, 7] {
            assert_eq!(set_param_at(&c.pos, &mut e, &Param { key: ParamKey::PlayerEnteringSquare, v: s as i32 }), Recv::Consumed);
        }
        assert_eq!(door_tie(&c.pos, &e), Some([AWAY, P1]));
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(e.p[PLAYER] & PLAYER_MASK, AWAY as i16 + 1);
        // From the engine's order (the bridge's continuation entry): P1 latest of the two.
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, OTHER_DOOR);
        let mut e = entering(&[AWAY, P1, 7]);
        let cont = order_cont(&[P1, AWAY, P1, 7]).unwrap();
        assert_eq!(later_door(&e, [AWAY, P1], &[cont]), Some(1));
        assert_eq!(later_door(&e, [AWAY, P1], &[order_cont(&[P1, AWAY, 7]).unwrap()]), Some(0));
        let mut fx = Box::new(Fx::new());
        fx.set_conts(&[cont]);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[PLAYER] & PLAYER_MASK, P1 as i16 + 1);
        assert!(fx.conts().is_empty());
        // The canonical payload: the door bits as decided, either way.
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, OTHER_DOOR);
        let plain = entering(&[AWAY, P1, 7]);
        let mut bits = plain;
        bits.p[PLAYER] |= DOOR_BITS;
        assert_eq!(canonical(&c.pos, &bits, &[]), canonical(&c.pos, &plain, &[order_cont(&[AWAY, P1, 7]).unwrap()]));
        // Nothing orders them: class a.
        let mut c = game(&[3]);
        place(&mut c, AWAY, DOOR);
        place(&mut c, P1, OTHER_DOOR);
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut entering(&[AWAY, P1, 7])).0);
    }

    /// (m37 r16) The order continuation entry: each player at his last publish, the latest
    /// last; at most ORDER_MAX, the earliest cut; none for one player.
    #[test]
    fn the_order_entry_holds_the_last_publishes() {
        assert!(order_cont(&[4, 4, 4]).is_none());
        let c = order_cont(&[1, 2, 1, 3]).unwrap();
        assert_eq!(c.phase, CONT_ORDER);
        assert_eq!(&order_of(&c)[..4], &[3, 2, 4, 0]);
        let many: Vec<Slot> = (0..20).collect();
        let c = order_cont(&many).unwrap();
        assert_eq!(c.phase, CONT_ORDER | CONT_ORDER_CUT);
        assert_eq!(order_of(&c)[ORDER_MAX - 1], 20);
        assert_eq!(order_of(&c)[0], 20 - ORDER_MAX as u8 + 1);
    }

    /// `player_on_trap_door_rolls_and_emits_event`, `trap_door_report_added_on_roll`: a 2 or
    /// more escapes, the player stays.
    #[test]
    fn anything_but_a_one_escapes() {
        let rolls: [&'static [i32]; 5] = [&[2], &[3], &[4], &[5], &[6]];
        for r in rolls {
            let mut c = game(r);
            place(&mut c, AWAY, DOOR);
            assert_eq!(run(&mut c, &mut entering(&[AWAY])), (Flow::Next, vec![]));
            assert_eq!((c.pos.board.coord(AWAY), c.dice.1), (DOOR, 1));
        }
    }

    /// `trap_door_publishes_the_injury_result_instead_of_applying_it`,
    /// `eligible_for_spp_false_without_fan_interaction`: a 1 for an opponent (no re-roll is
    /// listed for him) falls: the crowd's injury roll, the result published (not applied), the
    /// player off the pitch, no END_TURN.
    #[test]
    fn a_one_falls_through() {
        let mut c = game(&[1, 2, 2]);
        place(&mut c, AWAY, DOOR);
        c.pos.turn[0].rerolls = 3;
        let (flow, out) = run(&mut c, &mut entering(&[AWAY]));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out, vec![(ParamKey::InjuryResult, fall(AWAY, RESERVE, NO_SLOT))]);
        assert_eq!(c.pos.board.coord(AWAY), Coord::NONE);
        assert_eq!(c.pos.board.state(AWAY), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (3, 3));
    }

    /// `a_carrier_who_falls_through_scatters_the_ball_and_ends_the_turn`,
    /// `a_player_without_the_ball_who_falls_through_ends_the_turn_from_the_switch_on`: a player
    /// of the playing team ends the turn, with or without the ball; a carrier's ball scatters
    /// from the square.
    #[test]
    fn a_player_of_the_playing_team_ends_the_turn() {
        for carrier in [false, true] {
            let mut c = game(&[1, 4, 4]);
            place(&mut c, P1, DOOR);
            if carrier {
                c.pos.g.ball = DOOR;
                c.pos.g.ball_in_play = true;
            }
            let ball_before = c.pos.g.ball;
            let (flow, out) = run(&mut c, &mut entering(&[P1]));
            assert_eq!(flow, Flow::Next);
            let mut want = vec![(ParamKey::InjuryResult, fall(P1, KNOCKED_OUT, NO_SLOT))];
            if carrier {
                want.push((ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1));
            }
            want.push((ParamKey::EndTurn, 1));
            assert_eq!(out, want);
            assert_eq!(c.pos.g.ball, ball_before);
            assert_eq!(c.pos.board.coord(P1), Coord::NONE);
        }
    }

    /// `set_parameter_thrown_player_has_ball`: THROWN_PLAYER_HAS_BALL stands for the ball and
    /// clears the thrown player's square at the fall.
    #[test]
    fn a_thrown_player_falls_with_the_ball_he_was_given() {
        let mut c = game(&[1, 2, 2]);
        place(&mut c, AWAY, DOOR);
        let mut e = entering(&[AWAY]);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerHasBall, 1), Recv::Pass);
        let (_, out) = run(&mut c, &mut e);
        assert_eq!(
            out,
            vec![
                (ParamKey::InjuryResult, fall(AWAY, RESERVE, NO_SLOT)),
                (ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1),
                (ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32),
            ]
        );
    }

    /// `trapDoorTriggered`'s `eligibleForSpp`: a pushed player falls "for SPP" with the acting
    /// player as the attacker when the acting player's team has Fan Interaction; not pushed,
    /// or no prayer, without one.
    #[test]
    fn a_pushed_player_falls_for_spp_with_fan_interaction() {
        for (pushed, prayer, attacker) in [(true, true, P1), (false, true, NO_SLOT), (true, false, NO_SLOT)] {
            let mut c = game(&[1, 2, 2]);
            place(&mut c, AWAY, DOOR);
            place(&mut c, P1, Coord::new(18, 13));
            c.pos.acting.slot = P1;
            c.pos.g.fan_interaction[0] = prayer;
            let mut e = entering(&[AWAY]);
            assert_eq!(give(&mut e, ParamKey::PlayerWasPushed, pushed as i32), Recv::Consumed);
            let (_, out) = run(&mut c, &mut e);
            assert_eq!(out, vec![(ParamKey::InjuryResult, fall(AWAY, RESERVE, attacker))]);
        }
    }

    /// `accepting_reroll_offer_stashes_source_and_consumes_trr`,
    /// `declining_reroll_offer_clears_source_and_does_not_consume_trr`: a 1 of a player of the
    /// playing team with a team re-roll waits with TRAP_DOOR / TRR; declined, the fall without
    /// a die; accepted, the re-roll is spent and the roll made again.
    #[test]
    fn a_team_re_roll_is_offered_to_the_playing_team() {
        let offered = |rolls| {
            let mut c = game(rolls);
            place(&mut c, P1, DOOR);
            c.pos.turn[0].rerolls = 1;
            let mut e = entering(&[P1]);
            assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
            assert_eq!(reroll::action_of(e.p[FLAGS], RR_SHIFT), TRAP_DOOR);
            assert_eq!(reroll::source_of(e.p[FLAGS], RR_SHIFT), source::TEAM);
            assert_eq!(e.p[PLAYER] & PLAYER_MASK, P1 as i16 + 1);
            (c, e)
        };
        let (mut c, mut e) = offered(&[1, 2, 2]);
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out[0].0, c.pos.turn[0].rerolls, c.dice.1), (Flow::Next, ParamKey::InjuryResult, 1, 3));
        let (mut c, mut e) = offered(&[1, 5]);
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Next, vec![]));
        assert_eq!((c.pos.turn[0].rerolls, c.pos.board.coord(P1)), (0, DOOR));
        let (mut c, mut e) = offered(&[1, 1, 2, 2]);
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!((flow, out.len(), c.pos.board.coord(P1)), (Flow::Next, 2, Coord::NONE));
        // Another command is not held.
        let (mut c, mut e) = offered(&[1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_APOTHECARY, 0, 0), &mut fx), Flow::Unported);
        // The Team Mascot, no team re-roll left (util_server_re_roll.rs `re_roll_offer`
        // :1004-1016, inducement 2M seed 40607): the offer is raised, recorded "TRR". An accept
        // that names the mascot rolls it (4 or more) and the roll is made again; a failed mascot
        // roll falls; a bare accept finds no team re-roll and falls without a die.
        use crate::reroll::named;
        const MASCOT_CASES: [(u16, &[i32], bool, bool); 3] = [
            (named::TEAM_MASCOT, &[1, 4, 5], true, true),
            (named::TEAM_MASCOT, &[1, 3, 2, 2], false, true),
            (named::NONE, &[1, 2, 2], false, false),
        ];
        for (n, rolls, escapes, spent) in MASCOT_CASES {
            let mut c = game(rolls);
            place(&mut c, P1, DOOR);
            c.pos.turn[0].inducements = ind::MASCOT;
            let mut e = entering(&[P1]);
            assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
            assert_eq!(reroll::source_of(e.p[FLAGS], RR_SHIFT), source::TEAM);
            c.pos.g.named_re_roll = n;
            let (flow, _) = answer(&mut c, &mut e, true);
            assert_eq!(flow, Flow::Next);
            assert_eq!((c.dice.1, c.pos.board.coord(P1) == DOOR), (rolls.len(), escapes), "{n:#x}");
            assert_eq!(c.pos.turn[0].inducements & ind::MASCOT == 0, spent);
        }
    }

    /// util_server_re_roll.rs `re_roll_offer` :915-977 (bb2025): an unused single-die re-roll
    /// skill of the fallen player raises `ReRollOffer { source: "TRR", re_roll_skill: Some(..),
    /// team_re_roll_option: true }` with no team re-roll and for a player of either team; the
    /// step stashes "TRR" (step_trap_door.rs :152-171). `UseSkillReRoll` names the skill: it is
    /// spent and the roll made again (forced3 seed 48138: Puggy Baconbreath's Halfling Luck); a
    /// bare accept is the team re-roll, of which there is none: the fall without a die. A used
    /// skill raises nothing.
    #[test]
    fn a_single_die_skill_raises_the_offer() {
        use crate::enums::SkillId;
        use crate::reroll::named;
        let mut luck = crate::state::SkillSet::EMPTY;
        luck.insert(SkillId::HalflingLuck);
        let offered = |slot: Slot, rolls: &'static [i32]| {
            let mut c = game(rolls);
            place(&mut c, slot, DOOR);
            c.pos.players[slot as usize].set_skills(luck);
            let mut e = entering(&[slot]);
            assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
            assert_eq!(reroll::action_of(e.p[FLAGS], RR_SHIFT), TRAP_DOOR);
            assert_eq!(reroll::source_of(e.p[FLAGS], RR_SHIFT), source::TEAM);
            (c, e)
        };
        for slot in [P1, AWAY] {
            let (mut c, mut e) = offered(slot, &[1, 4]);
            c.pos.g.named_re_roll = named::skill(SkillId::HalflingLuck);
            assert_eq!(answer(&mut c, &mut e, true), (Flow::Next, vec![]));
            assert_eq!((c.dice.1, c.pos.board.coord(slot)), (2, DOOR));
            assert!(c.pos.used[slot as usize].has(SkillId::HalflingLuck));
            // Bare: no team re-roll, the fall without a new die.
            let (mut c, mut e) = offered(slot, &[1, 2, 2]);
            let (flow, out) = answer(&mut c, &mut e, true);
            assert_eq!((flow, out[0].0, c.dice.1, c.pos.board.coord(slot)), (Flow::Next, ParamKey::InjuryResult, 3, Coord::NONE));
            assert!(!c.pos.used[slot as usize].has(SkillId::HalflingLuck));
        }
        // Used this period: no offer, the fall.
        let mut c = game(&[1, 2, 2]);
        place(&mut c, AWAY, DOOR);
        c.pos.players[AWAY as usize].set_skills(luck);
        c.pos.used[AWAY as usize].insert(SkillId::HalflingLuck);
        let (flow, out) = run(&mut c, &mut entering(&[AWAY]));
        assert_eq!((flow, out[0].0), (Flow::Next, ParamKey::InjuryResult));
    }

    /// The parameters are stored and consumed as in the engine: PLAYER_ENTERING_SQUARE (the
    /// set and the last one) and PLAYER_WAS_PUSHED consumed, THROWN_PLAYER_HAS_BALL passed on;
    /// a slot outside the table is not held. The hidden bits are those of the entering players.
    #[test]
    fn the_parameters_are_stored_and_consumed_as_in_the_engine() {
        let mut e = entering(&[P1, 63, P1]);
        assert!(entered(&e, P1) && entered(&e, 63) && !entered(&e, 4));
        assert_eq!((e.p[PLAYER] & LAST) >> LAST_SHIFT, P1 as i16 + 1);
        assert_eq!(e.p[ENTERED + 3], i16::MIN);
        assert_eq!(give(&mut e, ParamKey::PlayerEnteringSquare, 64), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::PlayerWasPushed, 1), Recv::Consumed);
        assert_eq!(e.p[FLAGS] & PUSHED, PUSHED);
        assert_eq!(give(&mut e, ParamKey::PlayerWasPushed, 0), Recv::Consumed);
        assert_eq!(e.p[FLAGS] & PUSHED, 0);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerHasBall, 1), Recv::Pass);
        assert_eq!(e.p[FLAGS] & HAS_BALL_MASK, 2 << HAS_BALL_SHIFT);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerHasBall, 0), Recv::Pass);
        assert_eq!(e.p[FLAGS] & HAS_BALL_MASK, 1 << HAS_BALL_SHIFT);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
        let shown: Vec<i16> = (0..crate::stack::PAYLOAD).map(|w| e.p[w] & !HIDDEN[w]).collect();
        assert_eq!(shown, vec![1 << HAS_BALL_SHIFT, 0, 0, 0, 0, 0]);
    }
}
