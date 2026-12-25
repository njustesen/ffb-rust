//! bb2025 `StepInitScatterPlayer`:
//! `ffb-engine/src/step/bb2025/ttm/step_init_scatter_player.rs`, on the newest revision
//! (BULLSEYE_SCATTER_CHOICE, DWARFEN_GRIT, ILL_CARRY_YOU and CROWD_TURNOVER_BB2025 on).
//!
//! Ported: a picked-up player is in the air; the scatter of the thrown player (the throw
//! scatter: up to three D8 from the target square, the roll that leaves the pitch is drawn and
//! ends it; a bounce: one D8 from the player's square); the landing on a free square (the
//! player gets his square and state, the defender is cleared) and on another player (the hit:
//! `injury::handle_ttm_hit`, the steady-footing context with the drop-player context of the
//! player landed upon, the thrown player on top of him), with the parameters of
//! `handle_landing` in the engine's order; a scatter that leaves the pitch (the crowd:
//! `TtmToCrowdHandler`, see [`to_crowd`]).
//!
//! Unported, each at its branch: a thrower with Bullseye on a throw scatter (the reduction and
//! re-roll choices) and a Bullseye choice the step already holds; the Swoop flight
//! (`Recv::Unknown` for DIRECTION); a crowd injury `injury::handle_ttm_crowd` does not hold
//! (after the scatter dice); a hit that counts for star player points (Lethal Flight, a kick by a Violent
//! Innovator); a hit player or outcome `injury::handle_ttm_hit` does not hold.
//!
//! Payload: the thrown player's state and his state before the throw (`PlayerState` ids; held
//! when `PH_STATE` / `PH_OLD` of `Entry::phase` are set), his coordinate (held with
//! `PH_COORDINATE`), the flags with the Bullseye choice and the pass result, the thrown player
//! (slot + 1) and the scatter count. Not held: the Swoop direction and result, the re-roll
//! state (Swoop's distance) and the scatter squares of an open Bullseye choice.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::geom::Coord;
use crate::dice::RollKind;
use crate::geom::Dir;
use crate::injury::{handle_ttm_crowd, handle_ttm_hit, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, FALLING, IN_THE_AIR, PICKED_UP};
use crate::reroll::{self, Offer};
use crate::rules::{act, Action};
use crate::state::MoveSq;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::pushback::{DIRS, DIR_NAMES};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::opt;
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::catch_scatter_throw_in::DIRECTIONS;
use crate::steps::dispatch_scatter_player::usable_in;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const THROWN_STATE: usize = 0;
pub const OLD_STATE: usize = 1;
pub const COORDINATE: usize = 2;
/// Bits 0 to 4: the flags. Bits 5 and 6: the Bullseye choice (0 none, 1 declined, 2 used).
/// Bits 7 and 8: the pass result ([`PASS_RESULT_NAMES`], 0 = none).
pub const FLAGS: usize = 3;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 4;
/// Bits 0 to 7: the scatter count. Bits 8 and 9: the swoop's scatter result (bit 8 held, bit
/// 9 `outOfBounds`; its square is the thrown player's coordinate).
pub const SCATTER_COUNT: usize = 5;
const COUNT_MASK: i16 = 0xff;
const SR_HELD: i16 = 1 << 8;
const SR_OUT: i16 = 1 << 9;
/// Bits 9 to 12 of [`FLAGS`]: the swoop direction (DIRECTION, `Direction` in the engine's
/// order + 1, 0 = none). Bit 13: `reRolledAction` is SWOOP_DISTANCE. Bit 14: `reRollSource` is
/// the team re-roll.
const DIR_SHIFT: u8 = 9;
const DIR_MASK: i16 = 15 << DIR_SHIFT;
pub const F_RE_ROLLED: i16 = 1 << 13;
pub const F_SOURCE_TEAM: i16 = 1 << 14;

pub const F_HAS_BALL: i16 = 1 << 0;
pub const F_THROW_SCATTER: i16 = 1 << 1;
pub const F_KICKED: i16 = 1 << 2;
pub const F_USING_SWOOP: i16 = 1 << 3;
pub const F_CARRIED: i16 = 1 << 4;
const BULLSEYE_SHIFT: u8 = 5;
const BULLSEYE_MASK: i16 = 3 << BULLSEYE_SHIFT;
const RESULT_SHIFT: u8 = 7;
const RESULT_MASK: i16 = 3 << RESULT_SHIFT;

pub const PH_COORDINATE: u8 = 1 << 0;
pub const PH_STATE: u8 = 1 << 1;
pub const PH_OLD: u8 = 1 << 2;

/// `step_json::pass_result`; the first entry stands for "none".
pub const PASS_RESULT_NAMES: &[&str] = &["", "ACCURATE", "INACCURATE", "FUMBLE"];

/// `THROW_SCATTERS`.
const THROW_SCATTERS: i16 = 3;

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0).written(PH_STATE),
    Field::new("oldDefenderState", OLD_STATE, FieldKind::State, 0).written(PH_OLD),
    Field::new("thrownPlayerCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    Field::bit("thrownPlayerHasBall", FLAGS, 0),
    Field::bit("throwScatter", FLAGS, 1),
    Field::bit("isKickedPlayer", FLAGS, 2),
    Field::bit("usingSwoop", FLAGS, 3),
    Field::bit("isCarriedPlayer", FLAGS, 4),
    Field::new("usingBullseye", FLAGS, FieldKind::Bool, 0).plus_one().packed(BULLSEYE_SHIFT, 2),
    Field::new("passResult", FLAGS, FieldKind::Names(PASS_RESULT_NAMES), 0).packed(RESULT_SHIFT, 2),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::new("scatterCount", SCATTER_COUNT, FieldKind::Int, 0).packed(0, 8),
    Field::new("scatterResult", SCATTER_COUNT, FieldKind::ScatterResult, 0).packed(8, 2),
    Field::new("scatterDirection", FLAGS, FieldKind::Names(&DIR_NAMES), 0).plus_one().packed(DIR_SHIFT, 4),
    Field::new("reRolledAction", FLAGS, FieldKind::Names(&["Swoop Distance"]), 0).plus_one().packed(13, 1),
    Field::new("reRollSource", FLAGS, FieldKind::Names(&["Team ReRoll"]), 0).plus_one().packed(14, 1),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "coordinateFrom", "coordinateTo", "reRolling"];

fn flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

fn direction_of(e: &Entry) -> Option<Dir> {
    match (e.p[FLAGS] & DIR_MASK) >> DIR_SHIFT {
        0 => None,
        d => Some(DIRS[(d - 1) as usize & 7]),
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let thrown = if e.p[THROWN] == 0 { NO_SLOT } else { (e.p[THROWN] - 1) as Slot };
    let swooping = direction_of(e).is_some() && e.p[FLAGS] & F_USING_SWOOP != 0;
    if !swooping && thrown != NO_SLOT && e.phase & PH_STATE != 0 {
        let state = word_state(e.p[THROWN_STATE]);
        if state.base() == PICKED_UP {
            let up = state.change_base(IN_THE_AIR);
            // (`change_base` yields only bits a state word holds.)
            let Some(w) = state_word(up.0 as i32) else { return Flow::Unported };
            e.p[THROWN_STATE] = w;
            ctx.pos.board.set_state(thrown, up);
        }
    }
    if thrown == NO_SLOT || e.phase & PH_COORDINATE == 0 {
        return Flow::Next;
    }
    let throw_scatter = e.p[FLAGS] & F_THROW_SCATTER != 0;
    let mut start = Coord::unpack(e.p[COORDINATE]);
    if throw_scatter {
        ctx.pos.move_squares.clear();
        if ctx.pos.g.pass_coordinate.is_some() {
            start = ctx.pos.g.pass_coordinate;
        }
    }
    let (end, in_bounds) = if swooping {
        match swoop(ctx, e, thrown, start) {
            Some(Some(scatter)) => scatter,
            Some(None) => return Flow::Continue,
            None => return Flow::Unported,
        }
    } else if throw_scatter {
        // `scatter_thrown_player`: the reduction and the re-rolls are the thrower's Bullseye.
        let thrower = ctx.pos.acting.slot;
        if e.p[FLAGS] & BULLSEYE_MASK != 0
            || (thrower != NO_SLOT && ctx.pos.players[thrower as usize].has_prop(prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
        {
            return Flow::Unported;
        }
        let mut at = start;
        let mut in_bounds = true;
        while in_bounds && e.p[SCATTER_COUNT] & COUNT_MASK < THROW_SCATTERS {
            let roll = ctx.dice.scatter_direction();
            let to = at.step(DIRECTIONS[(roll - 1) as usize], 1);
            in_bounds = to.is_on_pitch();
            if in_bounds {
                at = to;
            }
            e.p[SCATTER_COUNT] += 1;
        }
        (at, in_bounds)
    } else {
        // `scatter_player` without the throw scatter: one square.
        let roll = ctx.dice.scatter_direction();
        let to = start.step(DIRECTIONS[(roll - 1) as usize], 1);
        if to.is_on_pitch() {
            (to, true)
        } else {
            (start, false)
        }
    };
    if !in_bounds {
        return to_crowd(ctx, e, fx, thrown, end);
    }
    handle_landing(ctx, e, fx, thrown, end)
}

/// The swoop branch of `execute_step` (a DIRECTION from `StepSwoop` and USING_SWOOP): the
/// distance (the `swoopDistance` option, `Scalars::swoop_distance`; **D6** when it is 0, the
/// default) along the direction from `start`; the thrown player's coordinate becomes the last
/// square of that line on the pitch, which is the move square when the line ends on the pitch;
/// the scatter result is kept. A rolled distance (only) is offered the re-roll once (`reroll::offer` for SWOOP_DISTANCE: the
/// swooping player is the acting player); the answer rolls again with a team re-roll
/// `reroll::use_team` grants, else keeps the result. Then the player is in the air.
///
/// `Some(Some((end, in_bounds)))`: the scatter; `Some(None)`: the step waits for the re-roll
/// answer; `None`: unported (a thrown player who is not the acting player, a re-roll use or an
/// offer not decided here, a negative `swoopDistance`).
fn swoop<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, thrown: Slot, start: Coord) -> Option<Option<(Coord, bool)>> {
    if ctx.pos.acting.slot != thrown {
        return None;
    }
    let do_roll = e.p[FLAGS] & F_RE_ROLLED == 0
        || (e.p[FLAGS] & F_SOURCE_TEAM != 0 && reroll::use_team(&mut ctx.pos, &mut ctx.dice, thrown)?);
    if do_roll || e.p[SCATTER_COUNT] & SR_HELD == 0 {
        let dir = direction_of(e)?;
        let fixed = ctx.pos.g.swoop_distance;
        if fixed < 0 {
            return None;
        }
        let distance = if fixed != 0 { fixed } else { ctx.dice.d6(RollKind::Scatter) as i8 };
        let end = start.step(dir, distance);
        let (mut last, mut valid) = (end, distance);
        while !last.is_on_pitch() && valid > 0 {
            valid -= 1;
            last = start.step(dir, valid);
        }
        let in_bounds = end.is_on_pitch();
        e.p[COORDINATE] = last.pack();
        let pos = &mut ctx.pos;
        pos.move_squares.clear();
        if in_bounds {
            pos.move_squares.add(MoveSq { c: last, dodge: 0, gfi: 0 });
        }
        e.p[SCATTER_COUNT] = e.p[SCATTER_COUNT] & COUNT_MASK | SR_HELD | if in_bounds { 0 } else { SR_OUT };
        if fixed == 0 && e.p[FLAGS] & F_RE_ROLLED == 0 {
            // SWOOP_DISTANCE is a passive re-roll action: no Pro.
            match reroll::offer_passive(pos) {
                Offer::Unknown => return None,
                Offer::Asked => {
                    e.p[FLAGS] |= F_RE_ROLLED | F_SOURCE_TEAM;
                    return Some(None);
                }
                Offer::None => {}
            }
        }
    }
    if e.phase & PH_STATE != 0 {
        let up = word_state(e.p[THROWN_STATE]).change_base(IN_THE_AIR);
        e.p[THROWN_STATE] = state_word(up.0 as i32)?;
        ctx.pos.board.set_state(thrown, up);
    }
    Some(Some((Coord::unpack(e.p[COORDINATE]), e.p[SCATTER_COUNT] & SR_OUT == 0)))
}

/// `handle_command` (`execute_step` again) for the answer to the swoop distance re-roll: a
/// decline drops the source. Any other command is unported.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let waiting = e.p[FLAGS] & (F_RE_ROLLED | F_USING_SWOOP) == F_RE_ROLLED | F_USING_SWOOP
        && e.p[SCATTER_COUNT] & SR_HELD != 0
        && direction_of(e).is_some();
    if !waiting || !matches!(a.kind, act::USE_RE_ROLL | act::DECLINE_RE_ROLL) {
        return Flow::Unported;
    }
    if a.kind == act::DECLINE_RE_ROLL {
        e.p[FLAGS] &= !F_SOURCE_TEAM;
    }
    start(ctx, e, fx)
}

/// The crowd branch of `execute_step` (`TtmToCrowdHandler::handle` with `InjuryTypeCrowdPush`):
/// the thrown player is FALLING where he is (his square does not change: the THROWN_PLAYER
/// apothecary step applies the result), the crowd injury at the last square on the pitch is
/// published, a ball carrier's ball is thrown in from there and ends the turn; then
/// (CROWD_TURNOVER_BB2025) a player of the playing team ends the turn, and the step's four
/// parameters. `Unported`: an injury `injury::handle_ttm_crowd` does not hold.
fn to_crowd<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, thrown: Slot, end: Coord) -> Flow {
    ctx.pos.board.set_state(thrown, PState(FALLING));
    let Some(injury) = handle_ttm_crowd(ctx, thrown) else { return Flow::Unported };
    fx.publish(ParamKey::InjuryResult, injury.pack());
    let has_ball = e.p[FLAGS] & F_HAS_BALL != 0;
    if has_ball {
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1);
        fx.publish(ParamKey::ThrowInCoordinate, end.pack() as i32);
        fx.publish(ParamKey::EndTurn, 1);
    }
    fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
    if ctx.pos.is_active_team(thrown) {
        fx.publish(ParamKey::EndTurn, 1);
    }
    fx.publish(ParamKey::ThrownPlayerId, thrown as i32);
    fx.publish(ParamKey::ThrownPlayerState, if e.phase & PH_STATE != 0 { word_state(e.p[THROWN_STATE]).0 as i32 } else { 0 });
    fx.publish(ParamKey::ThrownPlayerHasBall, has_ball as i32);
    fx.publish(ParamKey::IsKickedPlayer, (e.p[FLAGS] & F_KICKED != 0) as i32);
    Flow::Next
}

/// `handle_landing`.
fn handle_landing<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, thrown: Slot, end: Coord) -> Flow {
    let at_end = ctx.pos.board.player_at(end);
    let kicked = e.p[FLAGS] & F_KICKED != 0;
    let carried = e.p[FLAGS] & F_CARRIED != 0;
    if at_end != NO_SLOT && at_end != thrown {
        let hit = at_end;
        fx.publish(ParamKey::DropThrownPlayer, 1);
        let pos = &ctx.pos;
        let vs_opponent = is_home_slot(hit) != pos.g.home_playing;
        let old = if e.phase & PH_OLD != 0 { e.p[OLD_STATE] } else { 0 };
        let lethal = vs_opponent && !carried && usable_in(pos, thrown, prop::GRANTS_SPP_WHEN_HITTING_OPPONENT_ON_TTM, old);
        let thrower = pos.acting.slot;
        let violent = vs_opponent
            && kicked
            && thrower != NO_SLOT
            && pos.players[thrower as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS);
        if lethal || violent {
            return Flow::Unported;
        }
        let Some(injury) = handle_ttm_hit(ctx, hit) else { return Flow::Unported };
        let pos = &ctx.pos;
        let turn_over = pos.g.options & opt::END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM != 0 || !vs_opponent;
        let context = DropCtx {
            injury,
            end_turn: false,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        debug_assert!(injury.mode == ApothecaryMode::HitPlayer);
        fx.publish(ParamKey::SteadyFootingContext, if turn_over { Sfc::DropTurnOver(context) } else { Sfc::Drop(context) }.pack());
        fx.publish(ParamKey::ThrownPlayerCoordinate, end.pack() as i32);
        fx.publish(ParamKey::PlayerEnteringSquare, thrown as i32);
    } else {
        let pos = &mut ctx.pos;
        pos.board.set_coord(thrown, end);
        if e.phase & PH_STATE != 0 {
            pos.board.set_state(thrown, word_state(e.p[THROWN_STATE]));
        }
        pos.g.defender = NO_SLOT;
        fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
        fx.publish(ParamKey::PlayerEnteringSquare, thrown as i32);
    }
    fx.publish(ParamKey::ThrownPlayerId, thrown as i32);
    fx.publish(ParamKey::ThrownPlayerState, if e.phase & PH_STATE != 0 { word_state(e.p[THROWN_STATE]).0 as i32 } else { 0 });
    fx.publish(ParamKey::ThrownPlayerHasBall, (e.p[FLAGS] & F_HAS_BALL != 0) as i32);
    fx.publish(ParamKey::IsKickedPlayer, kicked as i32);
    fx.publish(ParamKey::UsingSwoop, (e.p[FLAGS] & F_USING_SWOOP != 0) as i32);
    if e.phase & PH_OLD != 0 {
        fx.publish(ParamKey::OldDefenderState, word_state(e.p[OLD_STATE]).0 as i32);
    }
    fx.publish(ParamKey::IsCarriedPlayer, carried as i32);
    ctx.pos.board.set_coord(thrown, end);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId | ParamKey::KickedPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            }
        }
        ParamKey::ThrownPlayerHasBall | ParamKey::KickedPlayerHasBall => flag(e, F_HAS_BALL, p.v != 0),
        ParamKey::ThrownPlayerCoordinate | ParamKey::KickedPlayerCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[COORDINATE] = 0;
                e.phase &= !PH_COORDINATE;
            } else {
                e.p[COORDINATE] = c.pack();
                e.phase |= PH_COORDINATE;
            }
        }
        ParamKey::ThrownPlayerState | ParamKey::KickedPlayerState => match state_word(p.v) {
            Some(w) => {
                e.p[THROWN_STATE] = w;
                e.phase |= PH_STATE;
            }
            None => return Recv::Unknown,
        },
        ParamKey::ThrowScatter => flag(e, F_THROW_SCATTER, p.v != 0),
        ParamKey::IsKickedPlayer => flag(e, F_KICKED, p.v != 0),
        // The swoop direction (`Dir as i32`, the engine's order), from StepSwoop.
        ParamKey::Direction => {
            if !(0..8).contains(&p.v) {
                return Recv::Unknown;
            }
            e.p[FLAGS] = e.p[FLAGS] & !DIR_MASK | (p.v as i16 + 1) << DIR_SHIFT;
        }
        ParamKey::UsingBullseye => {
            e.p[FLAGS] = e.p[FLAGS] & !BULLSEYE_MASK | (1 + (p.v != 0) as i16) << BULLSEYE_SHIFT;
        }
        ParamKey::PassResultParam => {
            // The `PassOutcome` discriminant: 0 complete, 1 inaccurate, 2 fumble.
            if !(0..=2).contains(&p.v) {
                return Recv::Unknown;
            }
            e.p[FLAGS] = e.p[FLAGS] & !RESULT_MASK | (p.v as i16 + 1) << RESULT_SHIFT;
        }
        ParamKey::UsingSwoop => flag(e, F_USING_SWOOP, p.v != 0),
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => {
                e.p[OLD_STATE] = w;
                e.phase |= PH_OLD;
            }
            None => return Recv::Unknown,
        },
        ParamKey::IsCarriedPlayer => flag(e, F_CARRIED, p.v != 0),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::RollKind;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};
    use crate::state::{stat, Position};

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const OTHER: Slot = 3;
    const FOE: Slot = 40;

    const E: i32 = 3;
    const W: i32 = 7;
    const N: i32 = 1;

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// The thrower at (4,6), the team-mate picked up at (5,6), a throw to (10,6).
    fn game(dice: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(THROWER, Coord::new(4, 6));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(5, 6));
        pos.board.set_state(MATE, PState(PICKED_UP | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        pos.g.defender = MATE;
        pos.g.pass_coordinate = Coord::new(10, 6);
        for s in [OTHER, FOE] {
            pos.players[s as usize].stats[stat::AV] = 9;
        }
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step(throw_scatter: bool) -> Entry {
        let mut e = Entry::new(StepId::InitScatterPlayer);
        for (key, v) in [
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::ThrowScatter, throw_scatter as i32),
            (ParamKey::ThrownPlayerId, MATE as i32),
            (ParamKey::ThrownPlayerState, (PICKED_UP | BIT_ACTIVE) as i32),
            (ParamKey::ThrownPlayerCoordinate, Coord::new(5, 6).pack() as i32),
            (ParamKey::PassResultParam, 0),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
        ] {
            assert_eq!(give(&mut e, key, v), Recv::Pass);
        }
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn tail(coordinate: Coord) -> Vec<(ParamKey, i32)> {
        vec![
            (ParamKey::ThrownPlayerCoordinate, coordinate.pack() as i32),
            (ParamKey::PlayerEnteringSquare, MATE as i32),
            (ParamKey::ThrownPlayerId, MATE as i32),
            // `change_base` keeps only the flags the new base allows.
            (ParamKey::ThrownPlayerState, IN_THE_AIR as i32),
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::IsKickedPlayer, 0),
            (ParamKey::UsingSwoop, 0),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
            (ParamKey::IsCarriedPlayer, 0),
        ]
    }

    /// `no_thrown_player_returns_next_step`; without a coordinate the picked-up player is in
    /// the air and nothing else happens.
    #[test]
    fn without_a_player_or_a_square_the_step_goes_on() {
        let mut c = game(&[]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::InitScatterPlayer), &mut fx), Flow::Next);
        let mut e = step(true);
        give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.board.state(MATE), Some(PState(IN_THE_AIR)));
        assert!(published(&fx).is_empty());
        assert_eq!(c.dice.1, 0);
    }

    /// `without_bullseye_the_throw_scatter_is_unchanged_by_the_switch`,
    /// `picked_up_changes_to_in_the_air_when_not_swooping`,
    /// `scatter_in_bounds_places_player_and_publishes_id`: three D8 from the target square; the
    /// player lands on the free square in the air, the defender is cleared.
    #[test]
    fn a_throw_scatters_three_times_from_the_target() {
        let mut c = game(&[E, N, W]);
        let mut e = step(true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let end = Coord::new(10, 5);
        assert_eq!(c.pos.board.coord(MATE), end);
        assert_eq!(c.pos.board.state(MATE), Some(PState(IN_THE_AIR)));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(published(&fx), tail(Coord::NONE));
        assert_eq!((c.dice.1, e.p[SCATTER_COUNT]), (3, 3));
    }

    /// A bounce (no throw scatter): one D8 from the player's square.
    #[test]
    fn a_bounce_is_one_square_from_the_players_square() {
        let mut c = game(&[E]);
        let mut e = step(false);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(MATE), Coord::new(6, 6));
        assert_eq!(published(&fx), tail(Coord::NONE));
        assert_eq!(c.dice.1, 1);
    }

    /// `landing_on_hit_player_publishes_steady_footing_context_and_drop_thrown`,
    /// `hit_player_injury_is_deferred_not_applied_inline`,
    /// `the_landed_upon_player_is_a_drop_player_context_from_the_switch_on`: the hit player is
    /// not touched; the context is his drop-player context (HIT_PLAYER, eligible for Safe Pair
    /// of Hands), with the turn-over command for a team-mate; the thrown player is on his
    /// square and the scatter goes on from there.
    #[test]
    fn landing_on_a_player_publishes_his_drop_context() {
        for (hit, turn_over) in [(FOE, false), (OTHER, true)] {
            // Armour 2 + 3 holds against 9.
            let mut c = game(&[E, E, E, 2, 3]);
            let land = Coord::new(13, 6);
            c.pos.board.set_coord(hit, land);
            c.pos.board.set_state(hit, PState(STANDING | BIT_ACTIVE));
            let mut e = step(true);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.pos.board.state(hit), Some(PState(STANDING | BIT_ACTIVE)));
            assert_eq!(c.pos.board.coord(MATE), land);
            assert_eq!(c.pos.board.player_at(land), MATE);
            assert_eq!(c.pos.g.defender, MATE);
            let p = published(&fx);
            assert_eq!(p[0], (ParamKey::DropThrownPlayer, 1));
            assert_eq!(p[1].0, ParamKey::SteadyFootingContext);
            let context = match Sfc::unpack(p[1].1) {
                Some(Sfc::Drop(d)) if !turn_over => d,
                Some(Sfc::DropTurnOver(d)) if turn_over => d,
                other => panic!("{other:?}"),
            };
            assert_eq!((context.injury.defender, context.injury.mode), (hit, ApothecaryMode::HitPlayer));
            assert_eq!((context.injury.base, context.injury.armor_broken, context.injury.attacker), (PRONE, false, NO_SLOT));
            assert_eq!(context.injury.kind, crate::injury::kind::TTM_HIT_PLAYER);
            assert!(context.eligible_for_safe_pair_of_hands && !context.end_turn && !context.already_dropped);
            assert_eq!(p[2..], tail(land)[..]);
            assert_eq!(c.dice.1, 5);
        }
    }

    /// `ttm_to_crowd_handler.rs` (`handle` publishes the injury, the throw-in of a carrier, the
    /// null coordinate) with `CROWD_TURNOVER_BB2025`: a scatter off the pitch makes the player
    /// FALLING where he is, publishes his crowd injury (THROWN_PLAYER, armour broken, a stun is
    /// a RESERVE) and the turn-over of a player of the playing team; with the ball, the throw-in
    /// from the last square on the pitch.
    #[test]
    fn a_scatter_off_the_pitch_goes_to_the_crowd() {
        for has_ball in [false, true] {
            let mut c = game(&[N, 3, 3]);
            c.pos.g.pass_coordinate = Coord::new(10, 0);
            let mut e = step(true);
            give(&mut e, ParamKey::ThrownPlayerHasBall, has_ball as i32);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.pos.board.state(MATE), Some(PState(FALLING)));
            assert_eq!(c.pos.board.coord(MATE), Coord::new(5, 6));
            let injury = crate::injury::Injury {
                defender: MATE,
                mode: ApothecaryMode::ThrownPlayer,
                base: crate::pstate::RESERVE,
                armor_broken: true,
                attacker: NO_SLOT,
                request: false,
                kind: crate::injury::kind::CROWD_PUSH,
            };
            let mut want = vec![(ParamKey::InjuryResult, injury.pack())];
            if has_ball {
                want.push((ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1));
                want.push((ParamKey::ThrowInCoordinate, Coord::new(10, 0).pack() as i32));
                want.push((ParamKey::EndTurn, 1));
            }
            want.extend([
                (ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32),
                (ParamKey::EndTurn, 1),
                (ParamKey::ThrownPlayerId, MATE as i32),
                (ParamKey::ThrownPlayerState, IN_THE_AIR as i32),
                (ParamKey::ThrownPlayerHasBall, has_ball as i32),
                (ParamKey::IsKickedPlayer, 0),
            ]);
            assert_eq!(published(&fx), want);
            assert_eq!(c.dice.1, 3);
        }
    }

    /// A swoop east from `pass` (the swooping player is the acting player), `rerolls` team
    /// re-rolls.
    fn swooping(dice: &'static [i32], pass: Coord, rerolls: i8) -> (Ctx<Fixed>, Entry) {
        let mut c = game(dice);
        c.pos.g.pass_coordinate = pass;
        c.pos.board.set_coord(MATE, pass);
        c.pos.acting.slot = MATE;
        c.pos.turn[0].rerolls = rerolls;
        let mut e = step(true);
        assert_eq!(give(&mut e, ParamKey::Direction, Dir::East as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::UsingSwoop, 1), Recv::Pass);
        (c, e)
    }

    fn swoop_tail(coordinate: Coord) -> Vec<(ParamKey, i32)> {
        tail(coordinate).into_iter().map(|(k, v)| if k == ParamKey::UsingSwoop { (k, 1) } else { (k, v) }).collect()
    }

    /// `swoop_scatter_returns_scatter_result`, `handle_landing_publishes_using_swoop`: the D6
    /// distance along the direction from the pass square; the player lands there in the air
    /// (the change to IN_THE_AIR comes after the scatter) and USING_SWOOP true goes out.
    #[test]
    fn a_swoop_flies_the_rolled_distance() {
        let (mut c, mut e) = swooping(&[3], Coord::new(10, 6), 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(MATE), Coord::new(13, 6));
        assert_eq!(c.pos.board.state(MATE), Some(PState(IN_THE_AIR)));
        assert_eq!(published(&fx), swoop_tail(Coord::NONE));
        assert_eq!(e.p[SCATTER_COUNT], SR_HELD);
        assert_eq!(c.dice.1, 1);
    }

    /// `swoop_scatter`: a line that ends off the pitch leaves the player on its last square on
    /// the pitch, out of bounds: the crowd.
    #[test]
    fn a_swoop_off_the_pitch_goes_to_the_crowd() {
        let (mut c, mut e) = swooping(&[5, 3, 3], Coord::new(23, 6), 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(Coord::unpack(e.p[COORDINATE]), Coord::new(25, 6));
        assert_eq!(e.p[SCATTER_COUNT], SR_HELD | SR_OUT);
        assert_eq!(c.pos.board.state(MATE), Some(PState(FALLING)));
        assert_eq!(published(&fx)[0].0, ParamKey::InjuryResult);
        assert_eq!(c.dice.1, 3);
    }

    /// The SWOOP_DISTANCE offer (`ask_for_reroll_if_available_for` with the team re-roll): the
    /// step waits with the result kept, the re-rolled action and the team re-roll recorded;
    /// declined, the result stands without a die; used, the distance is rolled again.
    #[test]
    fn the_swoop_distance_is_offered_the_team_re_roll() {
        let (mut c, mut e) = swooping(&[2], Coord::new(10, 6), 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[FLAGS] & (F_RE_ROLLED | F_SOURCE_TEAM), F_RE_ROLLED | F_SOURCE_TEAM);
        assert_eq!((Coord::unpack(e.p[COORDINATE]), e.p[SCATTER_COUNT]), (Coord::new(12, 6), SR_HELD));
        assert_eq!(c.pos.board.state(MATE), Some(PState(PICKED_UP | BIT_ACTIVE)));
        assert!(published(&fx).is_empty());
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(MATE), Coord::new(12, 6));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));

        let (mut c, mut e) = swooping(&[2, 4], Coord::new(10, 6), 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(MATE), Coord::new(14, 6));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
    }

    /// `swoop_scatter` with `swoopDistance` set: the distance is the option's value, no die, and
    /// the fixed distance is not offered the re-roll (`get_int_option(SWOOP_DISTANCE) == 0` only).
    #[test]
    fn a_set_swoop_distance_flies_that_far_without_a_die() {
        let (mut c, mut e) = swooping(&[], Coord::new(10, 6), 1);
        c.pos.g.swoop_distance = 2;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(MATE), Coord::new(12, 6));
        assert_eq!(e.p[FLAGS] & F_RE_ROLLED, 0);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (0, 1));
    }

    /// Bullseye is not held.
    #[test]
    fn the_branches_that_are_not_ported() {
        let mut fx = Box::new(Fx::new());
        let mut c = game(&[]);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Bullseye);
        c.pos.players[THROWER as usize].set_skills(skills);
        assert!(c.pos.players[THROWER as usize].has_prop(prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW));
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Unported);
        assert_eq!(c.dice.1, 0);

        let mut e = step(true);
        assert_eq!(give(&mut e, ParamKey::Direction, 8), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::UsingBullseye, 0), Recv::Pass);
        let mut c = game(&[]);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
    }

    /// `kicked_player_aliases_work`, `set_using_swoop_accepted`,
    /// `set_old_defender_state_accepted`: the parameters land in the payload.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::InitScatterPlayer);
        for (key, v) in [
            (ParamKey::KickedPlayerId, MATE as i32),
            (ParamKey::KickedPlayerHasBall, 1),
            (ParamKey::KickedPlayerState, 0x115),
            (ParamKey::KickedPlayerCoordinate, Coord::new(3, 4).pack() as i32),
            (ParamKey::IsKickedPlayer, 1),
            (ParamKey::UsingSwoop, 1),
            (ParamKey::IsCarriedPlayer, 1),
            (ParamKey::PassResultParam, 2),
            (ParamKey::OldDefenderState, 0x101),
        ] {
            assert_eq!(give(&mut e, key, v), Recv::Pass);
        }
        assert_eq!(e.p[THROWN], MATE as i16 + 1);
        assert_eq!(e.p[FLAGS], F_HAS_BALL | F_KICKED | F_USING_SWOOP | F_CARRIED | 3 << RESULT_SHIFT);
        assert_eq!((e.p[THROWN_STATE], e.p[OLD_STATE], e.p[COORDINATE]), (state_word(0x115).unwrap(), state_word(0x101).unwrap(), Coord::new(3, 4).pack()));
        assert_eq!(e.phase, PH_COORDINATE | PH_STATE | PH_OLD);
        assert_eq!(PASS_RESULT_NAMES[3], "FUMBLE");
    }
}
