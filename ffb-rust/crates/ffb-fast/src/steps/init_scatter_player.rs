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
//! `handle_landing` in the engine's order.
//!
//! Unported, each at its branch: a thrower with Bullseye on a throw scatter (the reduction and
//! re-roll choices) and a Bullseye choice the step already holds; the Swoop flight
//! (`Recv::Unknown` for DIRECTION); a scatter that leaves the pitch (the crowd, after its
//! dice); a hit that counts for star player points (Lethal Flight, a kick by a Violent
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
use crate::injury::{handle_ttm_hit, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{IN_THE_AIR, PICKED_UP};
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
pub const SCATTER_COUNT: usize = 5;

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
    Field::new("scatterCount", SCATTER_COUNT, FieldKind::Int, 0),
];
pub const UNSET: &[&str] = &[
    "reRolledAction",
    "reRollSource",
    "playerIdSingleUseReRoll",
    "scatterDirection",
    "scatterResult",
    "coordinateFrom",
    "coordinateTo",
    "reRolling",
];

fn flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

/// `start` (`execute_step`; the step never has a Swoop direction).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let thrown = if e.p[THROWN] == 0 { NO_SLOT } else { (e.p[THROWN] - 1) as Slot };
    if thrown != NO_SLOT && e.phase & PH_STATE != 0 {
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
    let (end, in_bounds) = if throw_scatter {
        // `scatter_thrown_player`: the reduction and the re-rolls are the thrower's Bullseye.
        let thrower = ctx.pos.acting.slot;
        if e.p[FLAGS] & BULLSEYE_MASK != 0
            || (thrower != NO_SLOT && ctx.pos.players[thrower as usize].has_prop(prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
        {
            return Flow::Unported;
        }
        let mut at = start;
        let mut in_bounds = true;
        while in_bounds && e.p[SCATTER_COUNT] < THROW_SCATTERS {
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
        // `TtmToCrowdHandler`: the crowd injury and the throw-in.
        return Flow::Unported;
    }
    handle_landing(ctx, e, fx, thrown, end)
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
        // The Swoop flight is not held.
        ParamKey::Direction => return Recv::Unknown,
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

    /// A scatter off the pitch draws its die and is not ported; Bullseye and the Swoop
    /// direction are not held.
    #[test]
    fn the_branches_that_are_not_ported() {
        let mut c = game(&[N]);
        c.pos.g.pass_coordinate = Coord::new(10, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Unported);
        assert_eq!(c.dice.1, 1);

        let mut c = game(&[]);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Bullseye);
        c.pos.players[THROWER as usize].set_skills(skills);
        assert!(c.pos.players[THROWER as usize].has_prop(prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW));
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Unported);
        assert_eq!(c.dice.1, 0);

        let mut e = step(true);
        assert_eq!(give(&mut e, ParamKey::Direction, 2), Recv::Unknown);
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
