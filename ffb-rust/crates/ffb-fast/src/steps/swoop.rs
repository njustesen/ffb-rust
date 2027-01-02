//! bb2025 `StepSwoop`: `ffb-engine/src/step/bb2025/ttm/step_swoop.rs`, on the newest revision
//! (SWOOP_ANSWER and BULLSEYE_SCATTER_CHOICE on), the first step of the ScatterPlayer sequence
//! of a thrown player who scatters in a single direction.
//!
//! Ported: no thrown player or no coordinate: the next step; the skill-use question (the step
//! waits); the answer: a skill the dialog offers (the thrown player's Swoop, or on an ACCURATE
//! throw the thrower's Bullseye as the alternative), once; not swooping publishes USING_SWOOP
//! false and, with a Bullseye to choose, USING_BULLSEYE, then the next step; swooping, the
//! take-off ([`take_off`]: the thrown player flies to the pass square as the acting player and
//! the step waits for the swoop square), the square (`Action::Swoop`) and the direction roll
//! with its re-roll ([`swoop`], the hook of `skill_behaviour/bb2025/swoop_behaviour.rs`),
//! which publishes DIRECTION and USING_SWOOP true for `StepInitScatterPlayer`.
//!
//! Unported, each at its branch: an answer the dialog does not offer or a second answer (the
//! engine leaves it unhandled and waits); the branches [`take_off`] and [`swoop`] name; every
//! other command (a re-roll answer outside the direction offer among them).
//!
//! Not held: `goToLabelOnFallDown`, which the engine's JSON does not write and which only the
//! swoop reads (the generator always gives APOTHECARY_HIT_PLAYER).
//!
//! Payload: the thrown player (slot + 1), his state (held with `PH_STATE`), his coordinate (held
//! with `PH_COORDINATE`), the flags (the swoop answer, the pass result, the direction, the
//! re-rolled action and the re-roll source), `coordinateFrom` (held with `PH_FROM`) and
//! `coordinateTo` (held with `PH_TO`).

use crate::acting::change_acting_player;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::geom::{Coord, Dir};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::reroll::{self, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{MoveSq, PlayerData};
use crate::steps::block_ball_and_chain::word_state;
use crate::steps::pushback::{DIRS, DIR_NAMES};
use crate::steps::throw_team_mate::{pass_result_of, player_word, state_word_of};
use crate::steps::{Field, FieldKind};

/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 0;
pub const THROWN_STATE: usize = 1;
pub const COORDINATE: usize = 2;
/// Bit 0: `thrown_player_has_ball`. Bit 1: `throw_scatter`. Bits 2 and 3: `using_swoop` (0
/// none, 1 false, 2 true). Bits 4 and 5: the pass result ([`PASS_RESULT_NAMES`], 0 = none).
pub const FLAGS: usize = 3;

pub const F_HAS_BALL: i16 = 1 << 0;
pub const F_THROW_SCATTER: i16 = 1 << 1;
const SWOOP_SHIFT: u8 = 2;
const SWOOP_MASK: i16 = 3 << SWOOP_SHIFT;
const RESULT_SHIFT: u8 = 4;
const RESULT_MASK: i16 = 3 << RESULT_SHIFT;
/// The pass result code of an ACCURATE throw.
const R_ACCURATE: i16 = 1;

/// Bits 6 to 9: the swoop direction (`Direction` in the engine's order + 1, 0 = none).
const DIR_SHIFT: u8 = 6;
const DIR_MASK: i16 = 15 << DIR_SHIFT;
/// Bit 10: `reRolledAction` is SWOOP_DIRECTION.
pub const F_RE_ROLLED: i16 = 1 << 10;
/// Bit 11: `reRollSource` is the team re-roll.
pub const F_SOURCE_TEAM: i16 = 1 << 11;
/// `coordinate_from`: the swooping player's square when the direction was rolled.
pub const FROM: usize = 4;
/// `coordinate_to`: the swoop square the coach chose.
pub const TO: usize = 5;

pub const PH_COORDINATE: u8 = 1 << 0;
pub const PH_STATE: u8 = 1 << 1;
pub const PH_FROM: u8 = 1 << 2;
pub const PH_TO: u8 = 1 << 3;

/// `step_json::pass_result`; the first entry stands for "none".
pub const PASS_RESULT_NAMES: &[&str] = &["", "ACCURATE", "INACCURATE", "FUMBLE"];

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0).written(PH_STATE),
    Field::new("thrownPlayerCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    Field::bit("thrownPlayerHasBall", FLAGS, 0),
    Field::bit("throwScatter", FLAGS, 1),
    Field::new("usingSwoop", FLAGS, FieldKind::Bool, 0).plus_one().packed(SWOOP_SHIFT, 2),
    Field::new("passResult", FLAGS, FieldKind::Names(PASS_RESULT_NAMES), 0).packed(RESULT_SHIFT, 2),
    Field::new("direction", FLAGS, FieldKind::Names(&DIR_NAMES), 0).plus_one().packed(DIR_SHIFT, 4),
    Field::new("reRolledAction", FLAGS, FieldKind::Names(&["Swoop Direction"]), 0).plus_one().packed(10, 1),
    Field::new("reRollSource", FLAGS, FieldKind::Names(&["Team ReRoll"]), 0).plus_one().packed(11, 1),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0).written(PH_FROM),
    Field::new("coordinateTo", TO, FieldKind::Coord, 0).written(PH_TO),
];
pub const UNSET: &[&str] = &[];

/// The first skill of the player (in the engine's skill order) with the property.
fn skill_with(p: &PlayerData, property: Prop) -> Option<SkillId> {
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        if p.has_skill(s) && skill_props(s).has(property) {
            return Some(s);
        }
        i += 1;
    }
    None
}

/// `find_bullseye`: the acting thrower's skill that skips the scatter on a superb throw, on an
/// ACCURATE throw.
fn bullseye<D: Dice>(ctx: &Ctx<D>, e: &Entry) -> Option<SkillId> {
    let thrower = ctx.pos.acting.slot;
    if (e.p[FLAGS] & RESULT_MASK) >> RESULT_SHIFT != R_ACCURATE || thrower == NO_SLOT {
        return None;
    }
    skill_with(&ctx.pos.players[thrower as usize], prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 || e.phase & PH_COORDINATE == 0 {
        return Flow::Next;
    }
    match (e.p[FLAGS] & SWOOP_MASK) >> SWOOP_SHIFT {
        // The skill-use question: `DialogSkillUseParameter(thrown, Swoop, 0)`, the timer stopped
        // when he is not of the acting team.
        0 => {
            if D::RECORDS {
                let stop = crate::board::is_home_slot((e.p[THROWN] - 1) as Slot) != ctx.pos.g.home_playing;
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
            }
            Flow::Continue
        }
        1 => {
            fx.publish(ParamKey::UsingSwoop, 0);
            Flow::Next
        }
        _ => take_off(ctx, e, fx),
    }
}

/// `execute_step` with `using_swoop` true: on a throw scatter the thrown player flies to the
/// pass square and becomes the acting player (SWOOP) with three squares less to move, his ball
/// with him, and the step publishes him again; then the swoop squares (the four squares next to
/// him on the pitch) and USING_SWOOP true, and the step waits for the coach's square.
///
/// A kick-off Blitz turn mode changes nothing (m37 round 8: bb2025 records no BlitzTurnState for
/// the engine's `change_acting_player`).
///
/// `Unported`: no pass square on a throw scatter (the engine publishes without moving him); a
/// square already chosen (only an unrelated command reaches it in the engine).
fn take_off<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let thrown = (e.p[THROWN] - 1) as Slot;
    // (a): the take-off runs once, from the skill answer; the chosen square comes after it,
    // through `command`, which does not run `start` again.
    debug_assert!(e.phase & PH_TO == 0, "a swoop take-off after the square was chosen");
    let pos = &mut ctx.pos;
    if e.p[FLAGS] & F_THROW_SCATTER != 0 {
        let pass = pos.g.pass_coordinate;
        // (m37 round 8) The kick-off Blitz turn mode is held: the engine's
        // `blitz_turn_state.change_acting_player()` runs only with a BlitzTurnState, which no
        // bb2025 step sets (bb2025 `StepBlitzTurn` records none), so it changes nothing.
        if pass.is_none() {
            // (a, m37 r12) A throw scatter comes only from DispatchScatterPlayer in the Throw
            // Team-Mate sequence (`seqs::scatter_player` with `throw_scatter`), after
            // InitThrowTeamMate set the pass square (`init_throw_team_mate` start); no step
            // between them clears it (the clearing steps, Bone Head, Really Stupid, Unchannelled
            // Fury, Animal Savagery, run before the target is chosen and send the action back to
            // InitThrowTeamMate when it goes on).
            debug_assert!(false, "a swoop from a throw scatter without a pass square");
            return Flow::Unported;
        }
        pos.move_squares.clear();
        pos.board.set_coord(thrown, pass);
        // (m37, class a) Total: its one refusal, the Wisdom grant's removal, cannot happen (a
        // table with the grant knows the table without it, `acting::cleanup_granted_skills_on_deselect`).
        let changed = change_acting_player(pos, thrown, PlayerAction::Swoop, false);
        debug_assert!(changed.is_ok(), "change_acting_player refused");
        if e.p[FLAGS] & F_HAS_BALL != 0 {
            pos.g.ball = pass;
        }
        pos.acting.current_move = pos.ma(thrown) as i16 - 3;
        fx.publish(ParamKey::ThrownPlayerId, thrown as i32);
        fx.publish(ParamKey::ThrownPlayerState, if e.phase & PH_STATE != 0 { word_state(e.p[THROWN_STATE]).0 as i32 } else { 0 });
        fx.publish(ParamKey::ThrownPlayerHasBall, (e.p[FLAGS] & F_HAS_BALL != 0) as i32);
    }
    // `UtilServerPlayerSwoop::update_swoop_squares`.
    pos.move_squares.clear();
    let at = pos.board.coord(thrown);
    if at.is_on_pitch() && pos.players[thrown as usize].has_prop(prop::TTM_SCATTERS_IN_SINGLE_DIRECTION) {
        for d in [Dir::West, Dir::East, Dir::North, Dir::South] {
            let c = at.step(d, 1);
            if c.is_on_pitch() {
                pos.move_squares.add(MoveSq { c, dodge: 0, gfi: 0 });
            }
        }
    }
    fx.publish(ParamKey::UsingSwoop, 1);
    Flow::Continue
}

/// `ThrowInMechanic::interpret_throw_in_direction_roll_with_template`.
fn swoop_direction(template: Dir, roll: i32) -> Dir {
    let third = ((roll - 1) / 2).clamp(0, 2) as usize;
    match template {
        Dir::East => [Dir::Northeast, Dir::East, Dir::Southeast][third],
        Dir::West => [Dir::Southwest, Dir::West, Dir::Northwest][third],
        Dir::North => [Dir::Northwest, Dir::North, Dir::Northeast][third],
        _ => [Dir::Southeast, Dir::South, Dir::Southwest][third],
    }
}

fn direction_of(e: &Entry) -> Option<Dir> {
    match (e.p[FLAGS] & DIR_MASK) >> DIR_SHIFT {
        0 => None,
        d => Some(DIRS[(d - 1) as usize & 7]),
    }
}

/// The step's end: DIRECTION and USING_SWOOP true.
fn fly(fx: &mut Fx, dir: Dir) -> Flow {
    fx.publish(ParamKey::Direction, dir as i32);
    fx.publish(ParamKey::UsingSwoop, 1);
    Flow::Next
}

/// `execute_swoop_bb2025`: the hook of `swoop_behaviour.rs` for the acting player (the swooping
/// one). A re-roll answer: declined, or a team re-roll `reroll::use_team` does not grant, keeps
/// the direction; else the direction is rolled (**D6** against the template of the chosen
/// square seen from his square), the square in that direction is the move square, and the
/// first roll is offered the re-roll (`reroll::offer` for SWOOP_DIRECTION, recorded with the
/// team re-roll as its source; the re-rolled action stays unset until the answer).
///
/// `Unported`: no acting player, or one who is not swooping (the hook sets no outcome); a
/// re-roll use or an offer not decided here.
fn swoop<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let player = pos.acting.slot;
    if player == NO_SLOT || !pos.players[player as usize].has_prop(prop::TTM_SCATTERS_IN_SINGLE_DIRECTION) {
        return Flow::Unported;
    }
    if e.p[FLAGS] & F_RE_ROLLED != 0 {
        // (a): `use_team` is total since m37.
        let used = e.p[FLAGS] & F_SOURCE_TEAM != 0 && {
            let used = reroll::use_team(pos, &mut ctx.dice, player);
            debug_assert!(used.is_some(), "use_team undecided");
            used.unwrap_or(false)
        };
        if !used {
            return fly(fx, direction_of(e).unwrap_or(Dir::East));
        }
    }
    let pos = &mut ctx.pos;
    let from = pos.board.coord(player);
    if from.is_none() {
        return Flow::Unported;
    }
    e.p[FROM] = from.pack();
    e.phase |= PH_FROM;
    let roll = ctx.dice.d6(RollKind::ThrowIn);
    let to = Coord::unpack(e.p[TO]);
    let template = if from.x < to.x {
        Dir::East
    } else if from.x > to.x {
        Dir::West
    } else if from.y < to.y {
        Dir::South
    } else {
        Dir::North
    };
    let dir = swoop_direction(template, roll);
    e.p[FLAGS] = e.p[FLAGS] & !DIR_MASK | (dir as i16 + 1) << DIR_SHIFT;
    let pos = &mut ctx.pos;
    pos.move_squares.clear();
    let indicator = from.step(dir, 1);
    if indicator.is_on_pitch() {
        pos.move_squares.add(MoveSq { c: indicator, dodge: 0, gfi: 0 });
    }
    // `ReportSwoopDirection(direction, roll, player, outOfBounds)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::SwoopDirectionRoll { slot: player, direction: dir as i8 + 1, roll: roll as i8, out: !indicator.is_on_pitch() });
    }
    let pos = &mut ctx.pos;
    if e.p[FLAGS] & F_RE_ROLLED == 0 {
        // SWOOP_DIRECTION is a passive re-roll action: no Pro.
        let offer = reroll::offer_passive(pos);
        debug_assert!(offer != Offer::Unknown, "an undecided offer");
        if offer == Offer::Asked {
            e.p[FLAGS] |= F_SOURCE_TEAM;
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, player);
            }
            return Flow::Continue;
        }
    }
    fly(fx, dir)
}

/// `handle_command`: the answer to the skill-use question; the swoop square (`Action::Swoop`,
/// transformed for a player of the away team); the answer to the direction re-roll.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 || e.phase & PH_COORDINATE == 0 {
        return Flow::Unported;
    }
    let swooping = (e.p[FLAGS] & SWOOP_MASK) >> SWOOP_SHIFT == 2;
    match a.kind {
        act::SWOOP if swooping => {
            let c = Coord::unpack(a.a);
            let thrown = (e.p[THROWN] - 1) as Slot;
            let to = if is_home_slot(thrown) { c } else { c.transform() };
            e.p[TO] = to.pack();
            e.phase |= PH_TO;
            return swoop(ctx, e, fx);
        }
        // Only while the re-roll is open (the engine takes the answer at any time and runs the
        // hook; outside the offer nothing here has been checked against it).
        act::USE_RE_ROLL | act::DECLINE_RE_ROLL if swooping && e.p[FLAGS] & (F_SOURCE_TEAM | F_RE_ROLLED) == F_SOURCE_TEAM => {
            e.p[FLAGS] |= F_RE_ROLLED;
            if a.kind == act::DECLINE_RE_ROLL {
                e.p[FLAGS] &= !F_SOURCE_TEAM;
            }
            return swoop(ctx, e, fx);
        }
        _ => {}
    }
    if a.kind != act::USE_SKILL || e.p[FLAGS] & SWOOP_MASK != 0 {
        return Flow::Unported;
    }
    let thrown = (e.p[THROWN] - 1) as Slot;
    let skill = if a.b >= 0 && (a.b as usize) < SkillId::COUNT { SkillId::ALL[a.b as usize] } else { return Flow::Unported };
    let swoop = skill_with(&ctx.pos.players[thrown as usize], prop::TTM_SCATTERS_IN_SINGLE_DIRECTION);
    let bullseye = bullseye(ctx, e);
    // `OfferedSkillService::is_offered`: the dialog's skill or its alternative.
    if Some(skill) != swoop && Some(skill) != bullseye {
        return Flow::Unported;
    }
    let used = a.a != 0;
    let using_bullseye = bullseye.is_some() && used && bullseye == Some(skill);
    let using_swoop = used && !using_bullseye;
    e.p[FLAGS] = e.p[FLAGS] & !SWOOP_MASK | (1 + using_swoop as i16) << SWOOP_SHIFT;
    let flow = start(ctx, e, fx);
    if let Some(b) = bullseye.filter(|_| !using_swoop) {
        // After `execute_step`: `ReportSkillUse(acting, Bullseye, using, REDUCE_TTM_SCATTER)`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::SkillUse { slot: ctx.pos.acting.slot, skill: b, used: using_bullseye, use_: crate::report::su::REDUCE_TTM_SCATTER, null_skill: false });
        }
        fx.publish(ParamKey::UsingBullseye, using_bullseye as i32);
    }
    flow
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId => e.p[THROWN] = player_word(p.v),
        ParamKey::ThrownPlayerHasBall => e.p[FLAGS] = e.p[FLAGS] & !F_HAS_BALL | if p.v != 0 { F_HAS_BALL } else { 0 },
        ParamKey::ThrowScatter => e.p[FLAGS] = e.p[FLAGS] & !F_THROW_SCATTER | if p.v != 0 { F_THROW_SCATTER } else { 0 },
        ParamKey::ThrownPlayerCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[COORDINATE] = 0;
                e.phase &= !PH_COORDINATE;
            } else {
                e.p[COORDINATE] = c.pack();
                e.phase |= PH_COORDINATE;
            }
        }
        ParamKey::ThrownPlayerState => {
            e.p[THROWN_STATE] = state_word_of(p.v);
            e.phase |= PH_STATE;
        }
        // The `PassOutcome` discriminant: 0 complete, 1 inaccurate, 2 fumble.
        ParamKey::PassResultParam => {
            e.p[FLAGS] = e.p[FLAGS] & !RESULT_MASK | (pass_result_of(p.v) as i16 + 1) << RESULT_SHIFT;
        }
        ParamKey::GotoLabelOnFallDown => {}
        ParamKey::CoordinateFrom => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[FROM] = 0;
                e.phase &= !PH_FROM;
            } else {
                e.p[FROM] = c.pack();
                e.phase |= PH_FROM;
            }
        }
        // The engine's parameter always carries a square: (a), so do the fast publishers.
        ParamKey::CoordinateTo => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                crate::steps::throw_team_mate::bad_value("a COORDINATE_TO without a square");
            } else {
                e.p[TO] = c.pack();
                e.phase |= PH_TO;
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const AT: Coord = Coord::new(4, 6);

    fn game(thrower_skill: Option<SkillId>) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = THROWER;
        pos.board.set_coord(THROWER, AT);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Swoop);
        pos.players[MATE as usize].set_skills(skills);
        if let Some(s) = thrower_skill {
            let mut skills = SkillSet::EMPTY;
            skills.insert(s);
            pos.players[THROWER as usize].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// The generator's parameters (`ScatterPlayer::build_sequence` with `has_swoop`), then
    /// PASS_RESULT from StepDispatchScatterPlayer.
    fn step(result: i32) -> Entry {
        let mut e = Entry::new(StepId::Swoop);
        for (key, v) in [
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::ThrowScatter, 1),
            (ParamKey::GotoLabelOnFallDown, crate::enums::Label::APOTHECARY_HIT_PLAYER as i32),
            (ParamKey::ThrownPlayerId, MATE as i32),
            (ParamKey::ThrownPlayerState, (STANDING | BIT_ACTIVE) as i32),
            (ParamKey::ThrownPlayerCoordinate, AT.pack() as i32),
            (ParamKey::PassResultParam, result),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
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

    fn answer(skill: SkillId, used: bool) -> Action {
        Action::new(act::USE_SKILL, used as i16, skill as i16)
    }

    /// `execute_step`: no thrown player or no coordinate goes on; else the question waits.
    #[test]
    fn the_question_waits() {
        let mut c = game(None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::Swoop), &mut fx), Flow::Next);
        let mut e = step(1);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert_eq!(e, step(1));
    }

    /// `decline_publishes_using_swoop_false`: declined, USING_SWOOP false and the next step; a
    /// second answer, an answer the dialog does not offer and the swoop are unported.
    #[test]
    fn a_declined_swoop_goes_on() {
        let mut c = game(None);
        let mut e = step(1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &answer(SkillId::Swoop, false), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::UsingSwoop, 0)]);
        assert_eq!(command(&mut c, &mut e, &answer(SkillId::Swoop, false), &mut fx), Flow::Unported);
        assert_eq!(command(&mut c, &mut step(1), &answer(SkillId::Block, false), &mut fx), Flow::Unported);
    }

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

    const PASS: Coord = Coord::new(10, 6);

    /// The thrower moving at (4,6), the picked-up Swoop player (MA 6) at (5,6), a throw to
    /// (10,6); `rerolls` team re-rolls.
    fn flight(dice: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        use crate::pstate::{MOVING, PICKED_UP};
        let mut c = game(None);
        let pos = &mut c.pos;
        pos.board.set_state(THROWER, crate::pstate::PState(MOVING | BIT_ACTIVE));
        pos.acting.action = Some(PlayerAction::ThrowTeamMate);
        pos.board.set_coord(MATE, Coord::new(5, 6));
        pos.board.set_state(MATE, crate::pstate::PState(PICKED_UP | BIT_ACTIVE));
        pos.players[MATE as usize].stats[crate::state::stat::MA] = 6;
        pos.g.pass_coordinate = PASS;
        pos.turn[0].rerolls = rerolls;
        Ctx { pos: c.pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    /// `using_swoop_true_with_no_coord_to_publishes_using_swoop_true`,
    /// `a_landing_swoop_retires_the_thrower_standing_and_inactive`: Swoop used on a throw
    /// scatter: the thrown player is on the pass square, the acting player (SWOOP, MA - 3 to
    /// move), the thrower is retired; the step publishes him again and USING_SWOOP true, the four
    /// squares next to him are the move squares, and the step waits for the square.
    #[test]
    fn a_swoop_takes_off_and_waits_for_the_square() {
        let mut c = flight(&[], 0);
        let mut e = step(1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &answer(SkillId::Swoop, true), &mut fx), Flow::Continue);
        assert_eq!(c.pos.board.coord(MATE), PASS);
        assert_eq!((c.pos.acting.slot, c.pos.acting.action, c.pos.acting.current_move), (MATE, Some(PlayerAction::Swoop), 3));
        // (He has not acted in this fixture: retired, he stays active.)
        assert_eq!(c.pos.board.state(THROWER).map(|s| s.base()), Some(STANDING));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::ThrownPlayerId, MATE as i32),
                (ParamKey::ThrownPlayerState, (STANDING | BIT_ACTIVE) as i32),
                (ParamKey::ThrownPlayerHasBall, 0),
                (ParamKey::UsingSwoop, 1),
            ]
        );
        let mut squares: Vec<Coord> = c.pos.move_squares.sorted().iter().map(|m| m.c).filter(|c| c.is_some()).collect();
        squares.sort_by_key(|c| (c.x, c.y));
        assert_eq!(squares, vec![Coord::new(9, 6), Coord::new(10, 5), Coord::new(10, 7), Coord::new(11, 6)]);
        assert_eq!((e.p[FLAGS] & SWOOP_MASK) >> SWOOP_SHIFT, 2);
        assert_eq!(c.dice.1, 0);
    }

    fn flying(dice: &'static [i32], rerolls: i8) -> (Ctx<Fixed>, Entry) {
        let mut c = flight(dice, rerolls);
        let mut e = step(1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &answer(SkillId::Swoop, true), &mut fx), Flow::Continue);
        (c, e)
    }

    /// `normal_path_sets_swoop_direction_and_publishes_next_step`,
    /// `normal_path_clears_move_squares_before_adding`, `coordinate_from_is_set_from_field_model`:
    /// the square east of him: a D6 against the east template (3 and 4 east), the square in that
    /// direction is the move square; without a re-roll DIRECTION and USING_SWOOP true go out.
    #[test]
    fn the_direction_is_rolled_against_the_square() {
        for (roll, dir) in [(1, Dir::Northeast), (4, Dir::East), (6, Dir::Southeast)] {
            let dice: &'static [i32] = match roll {
                1 => &[1],
                4 => &[4],
                _ => &[6],
            };
            let (mut c, mut e) = flying(dice, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SWOOP, Coord::new(11, 6).pack(), 0), &mut fx), Flow::Next);
            assert_eq!(published(&fx), vec![(ParamKey::Direction, dir as i32), (ParamKey::UsingSwoop, 1)]);
            assert_eq!((Coord::unpack(e.p[FROM]), Coord::unpack(e.p[TO])), (PASS, Coord::new(11, 6)));
            assert_eq!(e.phase & (PH_FROM | PH_TO), PH_FROM | PH_TO);
            let squares: Vec<Coord> = c.pos.move_squares.sorted().iter().map(|m| m.c).filter(|c| c.is_some()).collect();
            assert_eq!(squares, vec![PASS.step(dir, 1)]);
            assert_eq!(c.dice.1, 1);
        }
    }

    /// `reroll_declined_branch_publishes_direction_and_next_step`: with a team re-roll the first
    /// roll is offered it (source TRR, the re-rolled action unset); declined, the direction
    /// stands without a die; used, the team re-roll is spent and the direction rolled again, with
    /// no second offer.
    #[test]
    fn the_direction_roll_is_offered_the_team_re_roll() {
        let north = Action::new(act::SWOOP, Coord::new(10, 4).pack(), 0);
        let (mut c, mut e) = flying(&[3], 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &north, &mut fx), Flow::Continue);
        assert_eq!(e.p[FLAGS] & (F_SOURCE_TEAM | F_RE_ROLLED), F_SOURCE_TEAM);
        assert_eq!(direction_of(&e), Some(Dir::North));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::Direction, Dir::North as i32), (ParamKey::UsingSwoop, 1)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));

        let (mut c, mut e) = flying(&[3, 6], 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &north, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::Direction, Dir::Northeast as i32), (ParamKey::UsingSwoop, 1)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(e.p[FLAGS] & (F_SOURCE_TEAM | F_RE_ROLLED), F_SOURCE_TEAM | F_RE_ROLLED);
    }

    /// `set_coordinate_from_accepted`, `set_coordinate_to_accepted`; the away coach's square is
    /// transformed (`Action::Swoop` of a thrown away player).
    #[test]
    fn the_squares_are_stored_and_an_away_square_is_transformed() {
        let mut e = step(1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(3, 4).pack() as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateTo, v: Coord::new(5, 6).pack() as i32 }), Recv::Pass);
        assert_eq!((e.p[FROM], e.p[TO], e.phase & (PH_FROM | PH_TO)), (Coord::new(3, 4).pack(), Coord::new(5, 6).pack(), PH_FROM | PH_TO));

        let (mut c, mut e) = flying(&[4], 0);
        e.p[THROWN] = 40 + 1;
        c.pos.acting.slot = MATE;
        let mut fx = Box::new(Fx::new());
        let _ = command(&mut c, &mut e, &Action::new(act::SWOOP, Coord::new(11, 6).pack(), 0), &mut fx);
        assert_eq!(Coord::unpack(e.p[TO]), Coord::new(11, 6).transform());
    }

    /// `handle_skill_choice` (BULLSEYE_SCATTER_CHOICE): on an ACCURATE throw the thrower's
    /// Bullseye is the alternative answer: used, no swoop and USING_BULLSEYE true; Swoop
    /// declined, USING_BULLSEYE false. On another result the Bullseye is not offered.
    #[test]
    fn the_bullseye_answer_is_no_swoop() {
        let mut c = game(Some(SkillId::Bullseye));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(0), &answer(SkillId::Bullseye, true), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::UsingSwoop, 0), (ParamKey::UsingBullseye, 1)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(0), &answer(SkillId::Swoop, false), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::UsingSwoop, 0), (ParamKey::UsingBullseye, 0)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(1), &answer(SkillId::Bullseye, true), &mut fx), Flow::Unported);
        assert_eq!(command(&mut c, &mut step(1), &answer(SkillId::Swoop, false), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::UsingSwoop, 0)]);
    }
}
