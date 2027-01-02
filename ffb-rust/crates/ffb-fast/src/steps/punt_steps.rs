//! The steps of the bb2025 Punt sequence (`generator/bb2025/punt.rs`, [`crate::seqs::punt`]),
//! one module a step:
//!
//! - [`init_punt`]: `step/bb2025/punt/step_init_punt.rs`;
//! - [`punt_direction`]: `step/bb2025/punt/step_punt_direction.rs`;
//! - [`punt_distance`]: `step/bb2025/punt/step_punt_distance.rs`;
//! - [`end_punt`]: `step/bb2025/punt/step_end_punt.rs`.
//!
//! The newest revision: PUNT_CLEARS_OUT_OF_BOUNDS is on (a direction or a distance that lands
//! on the pitch clears the out-of-bounds mark). Reports and the pass animation are not held.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::SkillId;
use crate::geom::{Coord, Dir};
use crate::props::{prop, skill_props};
use crate::reroll::{self, Offer};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::NO_PLAYER;

/// The `reRollSource` names of the two re-rolling steps: the team re-roll and Kick (the source
/// the skill answer records, `format!("{:?}", SkillId::Kick)`).
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Kick"];
/// The source Kick in [`SOURCE_NAMES`] (index + 1).
pub const SOURCE_KICK: i16 = 2;
/// The source of a skill answer that names another skill (the agents' placeholder Block): the
/// engine records that skill's name and spends it at once (`use_reroll` with the name: the
/// skill branch). The step never waits holding it, so no JSON shows it.
pub const SOURCE_OTHER_SKILL: i16 = 3;

/// The direction of a payload field (`Direction` in the engine's order + 1, 0 = none).
fn dir_of(v: i16) -> Option<Dir> {
    match v {
        1..=8 => Some(crate::steps::pushback::DIRS[(v - 1) as usize]),
        _ => None,
    }
}

/// `ThrowInMechanic::interpret_throw_in_direction_roll_with_template` (bb2025): `None` where the
/// engine panics (a diagonal template).
fn throw_in_direction(template: Dir, roll: i32) -> Option<Dir> {
    let third = ((roll - 1) / 2).clamp(0, 2) as usize;
    Some(match template {
        Dir::East => [Dir::Northeast, Dir::East, Dir::Southeast][third],
        Dir::West => [Dir::Southwest, Dir::West, Dir::Northwest][third],
        Dir::North => [Dir::Northwest, Dir::North, Dir::Northeast][third],
        Dir::South => [Dir::Southeast, Dir::South, Dir::Southwest][third],
        _ => return None,
    })
}

/// The head of a re-rolling punt step: `if reRolledAction == a { if reRollSource == null ||
/// !useReRoll(source) { leave } }`. `answered`: the skill the command's answer named (for
/// [`SOURCE_OTHER_SKILL`]). `Some(true)`: roll (again); `Some(false)`: leave; `None`: not
/// decided here.
fn re_roll_head<D: Dice>(ctx: &mut Ctx<D>, w: i16, a: i16, answered: Option<SkillId>) -> Option<bool> {
    if reroll::action_of(w, 0) != a {
        return Some(true);
    }
    let slot = ctx.pos.acting.slot;
    match (reroll::source_of(w, 0), answered) {
        (reroll::source::NONE, _) => Some(false),
        // (a): `use_team` is total since m37.
        (reroll::source::TEAM, _) => {
            let used = reroll::use_team(&mut ctx.pos, &mut ctx.dice, slot);
            debug_assert!(used.is_some(), "use_team undecided");
            Some(used.unwrap_or(false))
        }
        (SOURCE_KICK, _) => reroll::use_skill(&mut ctx.pos, &mut ctx.dice, slot, SkillId::Kick),
        (SOURCE_OTHER_SKILL, Some(s)) => reroll::use_skill(&mut ctx.pos, &mut ctx.dice, slot, s),
        _ => None,
    }
}

/// The tail of a re-rolling punt step: `if reRolledAction == null { reRolledAction = a; if
/// askForReRollIfAvailable(a) { reRollSource = TRR; wait } }`. `Some(true)`: the step waits.
fn re_roll_tail<D: Dice>(ctx: &mut Ctx<D>, w: &mut i16, a: i16) -> Option<bool> {
    if reroll::action_of(*w, 0) != reroll::action::NONE {
        return Some(false);
    }
    reroll::set_action(w, 0, a);
    match reroll::offer(&ctx.pos, a, false) {
        Offer::Asked => {
            reroll::set_source(w, 0, reroll::source::TEAM);
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
            }
            Some(true)
        }
        // (a): Unknown is never produced since m37 (every offer is decided).
        o @ (Offer::None | Offer::Unknown) => {
            debug_assert!(o != Offer::Unknown, "an undecided offer");
            Some(false)
        }
    }
}

/// `handle_command` of a re-rolling punt step, before `execute_step`: the skill answer records
/// the skill it names as the source (Kick, or [`SOURCE_OTHER_SKILL`] with the skill returned),
/// a decline clears it, any other command leaves it. `Err`: a skill that is no skill.
fn re_roll_answer(w: &mut i16, kind: u8, used: bool, skill: i16) -> Result<Option<SkillId>, ()> {
    match kind {
        crate::rules::act::USE_SKILL if used => {
            if skill < 0 || skill as usize >= SkillId::COUNT {
                return Err(());
            }
            let s = SkillId::ALL[skill as usize];
            if s == SkillId::Kick {
                reroll::set_source(w, 0, SOURCE_KICK);
            } else {
                reroll::set_source(w, 0, SOURCE_OTHER_SKILL);
                return Ok(Some(s));
            }
        }
        crate::rules::act::USE_SKILL | crate::rules::act::DECLINE_RE_ROLL => reroll::set_source(w, 0, reroll::source::NONE),
        _ => {}
    }
    Ok(None)
}

/// The slot of a payload word that holds slot + 1 (0 = none; the tests' reader).
#[cfg(test)]
fn slot_of(word: i16) -> Slot {
    if word == 0 {
        NO_SLOT
    } else {
        (word - 1) as Slot
    }
}

/// Stores a player parameter as slot + 1; `false` for a value that is no slot.
fn put_slot(e: &mut Entry, at: usize, v: i32) -> bool {
    e.p[at] = if v == NO_PLAYER as i32 {
        0
    } else if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        return false;
    };
    true
}

/// The acting player's first skill with `canPunt` that his own set does not hold used
/// (`UtilCards::get_unused_skill_with_property`).
fn unused_punt_skill(pos: &crate::state::Position, slot: Slot) -> Option<SkillId> {
    if slot == NO_SLOT || !pos.players[slot as usize].has_prop(prop::CAN_PUNT) {
        return None;
    }
    let (p, used) = (&pos.players[slot as usize], &pos.used[slot as usize]);
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        if p.has_skill(s) && !used.has(s) && skill_props(s).has(prop::CAN_PUNT) {
            return Some(s);
        }
        i += 1;
    }
    None
}

/// The ball square as THROW_IN_COORDINATE: (0, 0) for none, as the engine publishes it.
fn throw_in_square(ball: Coord) -> i32 {
    if ball.is_none() {
        Coord::new(0, 0).pack() as i32
    } else {
        ball.pack() as i32
    }
}

/// `StepInitPunt`.
///
/// Ported: END_TURN and END_PLAYER_ACTION; no acting player, no PUNT action or no unused punt
/// skill, no square: the label; the punt-to-crowd question for a punter on the sideline or in
/// an end zone (the step waits), the answer (`Action::PuntToCrowd`), a punt into the crowd
/// (TOUCHBACK); the punt squares (the four squares next to him on the pitch, the step waits),
/// the square (`Action::Punt`, transformed for a punter of the away team): COORDINATE_TO and
/// COORDINATE_FROM. Every other command runs the step again, as the engine's does.
///
/// Not ported: the Squig Rage action change (`ChangePlayerAction` and `DeclarePlayer` are not
/// mapped).
///
/// Not in the JSON: `puntToCrowd`, held in `Entry::phase` ([`PH_CROWD_SET`], [`PH_CROWD`]).
/// The bridge does not enter a waiting InitPunt whose punter stands on the boundary (the
/// answer may have been given).
pub mod init_punt {
    use crate::board::{is_home_slot, NO_SLOT};
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey, PlayerAction};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::reroll::has_unused_skill_with;
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::MoveSq;
    use crate::steps::{sq_word, word_sq, Field};

    pub const GOTO_ON_END: usize = 0;
    pub const FLAGS: usize = 1;
    /// `coordinate_to` ([`sq_word`]).
    pub const TO: usize = 2;

    pub const F_END_TURN: i16 = 1 << 0;
    pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
    /// `puntToCrowd` is not `None`.
    pub const PH_CROWD_SET: u8 = 1 << 0;
    /// `puntToCrowd` is `Some(true)`.
    pub const PH_CROWD: u8 = 1 << 1;

    pub const FIELDS: &[Field] = &[
        Field::bit("endTurn", FLAGS, 0),
        Field::bit("endPlayerAction", FLAGS, 1),
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::square("coordinateTo", TO),
    ];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    /// `handle_command`, then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match a.kind {
            act::END_TURN => e.p[FLAGS] |= F_END_TURN,
            act::END_PLAYER_ACTION => e.p[FLAGS] |= F_END_PLAYER_ACTION,
            act::PUNT_TO_CROWD => e.phase = e.phase & !PH_CROWD | PH_CROWD_SET | if a.a != 0 { PH_CROWD } else { 0 },
            act::PUNT => {
                let c = Coord::unpack(a.a);
                let slot = ctx.pos.acting.slot;
                let home = slot == NO_SLOT || is_home_slot(slot);
                e.p[TO] = sq_word(if home { c } else { c.transform() });
            }
            _ => {}
        }
        execute(ctx, e, fx)
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
        if e.p[FLAGS] & F_END_TURN != 0 {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::CheckForgo, 1);
            return Flow::Goto(label);
        }
        if e.p[FLAGS] & F_END_PLAYER_ACTION != 0 {
            fx.publish(ParamKey::EndPlayerAction, 1);
            return Flow::Goto(label);
        }
        let pos = &mut ctx.pos;
        let slot = pos.acting.slot;
        if slot == NO_SLOT {
            return Flow::Goto(label);
        }
        if pos.acting.action != Some(PlayerAction::Punt) || !has_unused_skill_with(pos, slot, prop::CAN_PUNT) {
            return Flow::Goto(label);
        }
        let at = pos.board.coord(slot);
        if at.is_none() {
            return Flow::Goto(label);
        }
        if e.phase & PH_CROWD_SET == 0 && !(at.y == 0 || at.y == 14 || at.x == 0 || at.x == 25) {
            e.phase = e.phase & !PH_CROWD | PH_CROWD_SET;
        }
        if e.phase & PH_CROWD_SET == 0 {
            // The punt-to-crowd question (`DialogPuntToCrowdParameter`, no timer stop).
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PUNT_TO_CROWD, false);
            }
            return Flow::Continue;
        }
        if e.phase & PH_CROWD != 0 {
            fx.publish(ParamKey::Touchback, 1);
            return Flow::Next;
        }
        pos.move_squares.clear();
        if e.p[TO] != 0 {
            fx.publish(ParamKey::CoordinateTo, word_sq(e.p[TO]).pack() as i32);
            fx.publish(ParamKey::CoordinateFrom, at.pack() as i32);
            return Flow::Next;
        }
        // `find_punt_squares`: (+1, 0), (0, +1), (-1, 0), (0, -1) on the pitch; the step waits
        // for the square.
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let c = at.add(dx, dy);
            if c.is_on_pitch() {
                pos.move_squares.add(MoveSq { c, dodge: 0, gfi: 0 });
            }
        }
        Flow::Continue
    }

    /// `set_parameter`: the label; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::GotoLabelOnEnd {
            e.p[GOTO_ON_END] = p.v as i16;
        }
        Recv::Pass
    }
}

/// `StepPuntDirection`.
///
/// Ported: the punt marks (the ball moving, PUNT_USED, the punt skill used); a punt into the
/// crowd (TOUCHBACK: the label, END_TURN and the THROW_IN from the ball's square); the re-roll
/// answer (the team re-roll, Kick, or none) and its use; no square: the next step; the
/// direction roll (**D6** against the template of the punt square seen from the punter's), the
/// ball one square that way on the pitch (else out of bounds), the re-roll offer (PUNT_DIRECTION,
/// Kick its skill: the step waits with the team re-roll recorded); the end: the label, END_TURN
/// and the THROW_IN out of bounds, else DIRECTION.
///
/// Unported: a diagonal template (the engine's throw-in mechanic panics), a skill answer that
/// uses a skill other than Kick, a re-roll offer or use `crate::reroll` does not decide.
pub mod punt_direction {
    use super::{dir_of, re_roll_answer, re_roll_head, re_roll_tail, throw_in_direction, throw_in_square, unused_punt_skill, SOURCE_NAMES};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, SkillId};
    use crate::geom::Dir;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::reroll::{self, action, mark_skill_used};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::state::td;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::pushback::DIR_NAMES;
    use crate::steps::{sq_word, word_sq, Field, FieldKind};

    /// Bits 0 to 7: the re-roll state (`reroll`); bits 8 to 11: the direction ([`dir_of`]);
    /// bit 12: `outOfBounds`.
    pub const STATE: usize = 0;
    /// `coordinate_to` ([`sq_word`]).
    pub const TO: usize = 1;
    /// `coordinate_from` ([`sq_word`]).
    pub const FROM: usize = 2;
    pub const GOTO_ON_END: usize = 3;

    const DIR_SHIFT: u8 = 8;
    const DIR_MASK: i16 = 15 << DIR_SHIFT;
    pub const F_OUT_OF_BOUNDS: i16 = 1 << 12;

    pub const FIELDS: &[Field] = &[
        reroll::action_field(STATE, 0),
        reroll::source_field_named(STATE, 0, SOURCE_NAMES),
        Field::new("direction", STATE, FieldKind::Names(&DIR_NAMES), 0).plus_one().packed(DIR_SHIFT, 4),
        Field::square("coordinateTo", TO),
        Field::square("coordinateFrom", FROM),
        Field::bit("outOfBounds", STATE, 12),
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
    ];
    /// `playerIdSingleUseReRoll` (never set on this edition).
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx, None)
    }

    /// `handle_command`: the re-roll answer, then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match re_roll_answer(&mut e.p[STATE], a.kind, a.a != 0, a.b) {
            Ok(answered) => execute(ctx, e, fx, answered),
            Err(()) => Flow::Unported,
        }
    }

    fn throw_in(ctx: &Ctx<impl Dice>, e: &Entry, fx: &mut Fx) -> Flow {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32);
        fx.publish(ParamKey::ThrowInCoordinate, throw_in_square(ctx.pos.g.ball));
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
    }

    /// `leave`.
    fn leave<D: Dice>(ctx: &Ctx<D>, e: &Entry, fx: &mut Fx) -> Flow {
        if ctx.pos.g.out_of_bounds {
            return throw_in(ctx, e, fx);
        }
        let dir = dir_of((e.p[STATE] & DIR_MASK) >> DIR_SHIFT).unwrap_or(Dir::North);
        fx.publish(ParamKey::Direction, dir as i32);
        Flow::Next
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, answered: Option<SkillId>) -> Flow {
        let pos = &mut ctx.pos;
        pos.g.ball_moving = true;
        pos.active_turn().set_flag(td::PUNT_USED, true);
        let slot = pos.acting.slot;
        if let Some(skill) = unused_punt_skill(pos, slot) {
            mark_skill_used(pos, slot, skill);
        }
        if e.p[STATE] & F_OUT_OF_BOUNDS != 0 {
            // `ReportPuntDirection(null, 0, punter, true)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::PuntDirection { slot, direction: 0, roll: 0, out: true });
            }
            return throw_in(ctx, e, fx);
        }
        match re_roll_head(ctx, e.p[STATE], action::PUNT_DIRECTION, answered) {
            // (a) `re_roll_head` is undecided only for a source the step never records (the
            // offer records "TRR", a skill answer Kick or the other skill it names, with it).
            None => {
                debug_assert!(false, "punt direction: a re-roll source the step never records");
                return Flow::Unported;
            }
            Some(false) => return leave(ctx, e, fx),
            Some(true) => {}
        }
        let (from, to) = (word_sq(e.p[FROM]), word_sq(e.p[TO]));
        if from.is_none() || to.is_none() {
            return Flow::Next;
        }
        let template = from.direction_to(to).unwrap_or(Dir::North);
        if !matches!(template, Dir::North | Dir::East | Dir::South | Dir::West) {
            return Flow::Unported;
        }
        let roll = ctx.dice.d6(RollKind::ThrowIn);
        // (a) The template is orthogonal (checked above).
        let Some(dir) = throw_in_direction(template, roll) else {
            debug_assert!(false, "a diagonal punt template");
            return Flow::Unported;
        };
        e.p[STATE] = e.p[STATE] & !DIR_MASK | (dir as i16 + 1) << DIR_SHIFT;
        let indicator = from.step(dir, 1);
        let pos = &mut ctx.pos;
        if indicator.is_on_pitch() {
            pos.g.ball = indicator;
            pos.g.out_of_bounds = false;
        } else {
            pos.g.out_of_bounds = true;
        }
        // `ReportPuntDirection(direction, roll, punter, outOfBounds)`.
        if D::RECORDS {
            let (slot, out) = (pos.acting.slot, pos.g.out_of_bounds);
            ctx.dice.report(crate::report::Rep::PuntDirection { slot, direction: dir as i8 + 1, roll: roll as i8, out });
        }
        match re_roll_tail(ctx, &mut e.p[STATE], action::PUNT_DIRECTION) {
            // (a) `re_roll_tail` always decides since m37.
            None => {
                debug_assert!(false, "re_roll_tail undecided");
                Flow::Unported
            }
            Some(true) => Flow::Continue,
            Some(false) => leave(ctx, e, fx),
        }
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::CoordinateTo => e.p[TO] = sq_word(crate::geom::Coord::unpack(p.v as i16)),
            ParamKey::CoordinateFrom => e.p[FROM] = sq_word(crate::geom::Coord::unpack(p.v as i16)),
            ParamKey::Touchback => e.p[STATE] = e.p[STATE] & !F_OUT_OF_BOUNDS | if p.v != 0 { F_OUT_OF_BOUNDS } else { 0 },
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepPuntDistance`.
///
/// Ported: the ball moving; the re-roll answer and its use; no direction or no square: the next
/// step; the distance roll (**D6**), the ball that far from the punter on the pitch (clearing
/// the out-of-bounds mark), else on the last square of the line on the pitch (none for a
/// distance of 1) and out of bounds; the re-roll offer (PUNT_DISTANCE); the end: END_TURN and
/// the THROW_IN out of bounds, else CATCH_PUNT.
///
/// Unported: a skill answer that uses a skill other than Kick, a re-roll offer or use
/// `crate::reroll` does not decide.
pub mod punt_distance {
    use super::{dir_of, re_roll_answer, re_roll_head, re_roll_tail, throw_in_square, SOURCE_NAMES};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey, SkillId};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::reroll::{self, action};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::pushback::DIR_NAMES;
    use crate::steps::{sq_word, word_sq, Field, FieldKind};

    /// Bits 0 to 7: the re-roll state (`reroll`); bits 8 to 11: the direction ([`dir_of`]).
    pub const STATE: usize = 0;
    pub const DISTANCE: usize = 1;
    /// `coordinate_from` ([`sq_word`]).
    pub const FROM: usize = 2;

    const DIR_SHIFT: u8 = 8;
    const DIR_MASK: i16 = 15 << DIR_SHIFT;

    pub const FIELDS: &[Field] = &[
        reroll::action_field(STATE, 0),
        reroll::source_field_named(STATE, 0, SOURCE_NAMES),
        Field::new("direction", STATE, FieldKind::Names(&DIR_NAMES), 0).plus_one().packed(DIR_SHIFT, 4),
        Field::new("distance", DISTANCE, FieldKind::Int, 0),
        Field::square("coordinateFrom", FROM),
    ];
    /// `playerIdSingleUseReRoll` (never set on this edition).
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx, None)
    }

    /// `handle_command`: the re-roll answer, then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match re_roll_answer(&mut e.p[STATE], a.kind, a.a != 0, a.b) {
            Ok(answered) => execute(ctx, e, fx, answered),
            Err(()) => Flow::Unported,
        }
    }

    /// `leave`.
    fn leave<D: Dice>(ctx: &Ctx<D>, fx: &mut Fx) -> Flow {
        if ctx.pos.g.out_of_bounds {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32);
            fx.publish(ParamKey::ThrowInCoordinate, throw_in_square(ctx.pos.g.ball));
        } else {
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_PUNT - 1) as i32);
        }
        Flow::Next
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, answered: Option<SkillId>) -> Flow {
        ctx.pos.g.ball_moving = true;
        match re_roll_head(ctx, e.p[STATE], action::PUNT_DISTANCE, answered) {
            // (a) As in StepPuntDirection.
            None => {
                debug_assert!(false, "punt distance: a re-roll source the step never records");
                return Flow::Unported;
            }
            Some(false) => return leave(ctx, fx),
            Some(true) => {}
        }
        let from = word_sq(e.p[FROM]);
        let Some(dir) = dir_of((e.p[STATE] & DIR_MASK) >> DIR_SHIFT) else { return Flow::Next };
        if from.is_none() {
            return Flow::Next;
        }
        let distance = ctx.dice.d6(RollKind::Other);
        e.p[DISTANCE] = distance as i16;
        let landing = from.step(dir, distance as i8);
        let pos = &mut ctx.pos;
        if landing.is_on_pitch() {
            pos.g.out_of_bounds = false;
            pos.g.ball = landing;
        } else {
            // `find_last_on_pitch(from, dir, distance - 1)`.
            let mut last = Coord::NONE;
            let mut d = distance - 1;
            while d > 0 {
                let c = from.step(dir, d as i8);
                if c.is_on_pitch() {
                    last = c;
                    break;
                }
                d -= 1;
            }
            pos.g.out_of_bounds = true;
            pos.g.ball = last;
        }
        // `ReportPuntDistance(distance, outOfBounds)`.
        if D::RECORDS {
            let out = pos.g.out_of_bounds;
            ctx.dice.report(crate::report::Rep::PuntDistance { roll: distance as i8, out });
        }
        match re_roll_tail(ctx, &mut e.p[STATE], action::PUNT_DISTANCE) {
            // (a) `re_roll_tail` always decides since m37.
            None => {
                debug_assert!(false, "re_roll_tail undecided");
                Flow::Unported
            }
            Some(true) => Flow::Continue,
            Some(false) => leave(ctx, fx),
        }
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::Direction => {
                if !(0..8).contains(&p.v) {
                    // (a) DIRECTION is published by StepPuntDirection only: a direction.
                    debug_assert!(false, "a DIRECTION out of range");
                    return Recv::Unknown;
                }
                e.p[STATE] = e.p[STATE] & !DIR_MASK | (p.v as i16 + 1) << DIR_SHIFT;
            }
            ParamKey::CoordinateFrom => e.p[FROM] = sq_word(Coord::unpack(p.v as i16)),
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepEndPunt`: the touchdown check, then the EndPlayerAction sequence (feeding allowed, the
/// action ended, END_TURN as held). CATCHER_ID, PLAYER_ID, END_TURN and BALL_OUT_OF_BOUNDS (which
/// sets END_TURN) are consumed.
pub mod end_punt {
    use super::put_slot;
    #[cfg(test)]
    use super::slot_of;
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::seqs;
    use crate::stack::Entry;
    use crate::steps::end_feeding::check_touchdown;
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;
    pub const FLAGS: usize = 1;
    /// `ball_snatcher_id` (JSON `playerId`): slot + 1, 0 = none.
    pub const PLAYER: usize = 2;

    pub const F_END_TURN: i16 = 1 << 0;

    pub const FIELDS: &[Field] = &[
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::bit("endTurn", FLAGS, 0),
        Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    /// The catcher the step holds (the tests' reader).
    #[cfg(test)]
    pub fn catcher(e: &Entry) -> crate::board::Slot {
        slot_of(e.p[CATCHER])
    }

    /// `handle_command`: `execute_step`, whatever the command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &crate::rules::Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        // `UtilServerDialog.hideDialog`.
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        if check_touchdown(&ctx.pos) {
            e.p[FLAGS] |= F_END_TURN;
        }
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams {
                feeding_allowed: true,
                end_player_action: true,
                end_turn: e.p[FLAGS] & F_END_TURN != 0,
                check_forgo: false,
            },
        );
        Flow::Next
    }

    /// `set_parameter` with `consumes_parameter`: the four keys are consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            ParamKey::PlayerId => {
                if !put_slot(e, PLAYER, p.v) {
                    // (a) PLAYER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "PLAYER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            ParamKey::EndTurn | ParamKey::BallOutOfBounds => {
                e.p[FLAGS] = e.p[FLAGS] & !F_END_TURN | if p.v != 0 { F_END_TURN } else { 0 };
            }
            _ => return Recv::Pass,
        }
        Recv::Consumed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::RollKind;
    use crate::enums::{Label, ParamKey, PlayerAction, StepId};
    use crate::geom::Path;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::rules::{act, Action};
    use crate::state::{td, Position, SkillSet};
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{sq_word, word_sq};

    const PUNTER: Slot = 1;
    const AWAY: Slot = 40;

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

    /// `kick_punter_game`: a home punter with Punt (and Kick when asked) on (12, 7), acting with
    /// PUNT, holding the ball; home playing, no team re-roll.
    fn game(at: Coord, kick: bool, dice: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(PUNTER, at);
        pos.board.set_state(PUNTER, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Punt);
        if kick {
            skills.insert(SkillId::Kick);
        }
        pos.players[PUNTER as usize].set_skills(skills);
        pos.acting.slot = PUNTER;
        pos.acting.action = Some(PlayerAction::Punt);
        pos.g.ball = at;
        pos.g.ball_in_play = true;
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32, set: fn(&mut Entry, &Param) -> Recv) -> Recv {
        set(e, &Param { key, v })
    }

    fn init() -> Entry {
        let mut e = Entry::new(StepId::InitPunt);
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnEnd, Label::END as i32, init_punt::set_param), Recv::Pass);
        e
    }

    fn run_init(c: &mut Ctx<Fixed>, e: &mut Entry, a: Option<Action>) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = match a {
            Some(a) => init_punt::command(c, e, &a, &mut fx),
            None => init_punt::start(c, e, &mut fx),
        };
        assert_eq!(c.dice.1, 0);
        (flow, published(&fx))
    }

    /// step_init_punt.rs `end_turn_goto_label`, `a_deselect_ends_the_player_action`: END_TURN
    /// (with CHECK_FORGO) or END_PLAYER_ACTION and the label.
    #[test]
    fn the_end_of_the_turn_and_the_deselect_go_to_the_label() {
        let mut c = game(Coord::new(12, 7), false, &[]);
        let (flow, out) = run_init(&mut c, &mut init(), Some(Action::new(act::END_TURN, 0, 0)));
        assert_eq!(flow, Flow::Goto(Label::END));
        assert_eq!(out, vec![(ParamKey::EndTurn, 1), (ParamKey::CheckForgo, 1)]);
        let (flow, out) = run_init(&mut c, &mut init(), Some(Action::new(act::END_PLAYER_ACTION, 0, 0)));
        assert_eq!(flow, Flow::Goto(Label::END));
        assert_eq!(out, vec![(ParamKey::EndPlayerAction, 1)]);
    }

    /// step_init_punt.rs `wrong_player_action_goto_end`, `punt_action_without_punt_skill_goes_to_label`:
    /// another action, a used or missing punt skill, or no acting player: the label alone.
    #[test]
    fn no_punt_goes_to_the_label() {
        for case in 0..4 {
            let mut c = game(Coord::new(12, 7), false, &[]);
            match case {
                0 => c.pos.acting.action = Some(PlayerAction::Move),
                1 => c.pos.players[PUNTER as usize].set_skills(SkillSet::EMPTY),
                2 => c.pos.used[PUNTER as usize].insert(SkillId::Punt),
                _ => c.pos.acting.slot = NO_SLOT,
            }
            assert_eq!(run_init(&mut c, &mut init(), None), (Flow::Goto(Label::END), vec![]), "{case}");
        }
    }

    /// step_init_punt.rs `punt_action_interior_waits_for_coord` (and the squares of
    /// `seed16_punt_wait_emits_punt_target_prompt_with_orthogonal_squares`),
    /// `with_coord_publishes_coordinate_to_and_from`: the step waits with the four squares next
    /// to the punter; the square (transformed for the away team) is published with his.
    #[test]
    fn the_punter_waits_for_the_square_and_takes_it() {
        let mut c = game(Coord::new(12, 7), false, &[]);
        let mut e = init();
        assert_eq!(run_init(&mut c, &mut e, None), (Flow::Continue, vec![]));
        let squares: Vec<Coord> = c.pos.move_squares.as_slice().iter().map(|m| m.c).collect();
        assert_eq!(squares, vec![Coord::new(13, 7), Coord::new(12, 8), Coord::new(11, 7), Coord::new(12, 6)]);
        let (flow, out) = run_init(&mut c, &mut e, Some(Action::new(act::PUNT, Coord::new(13, 7).pack(), 0)));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out, vec![(ParamKey::CoordinateTo, Coord::new(13, 7).pack() as i32), (ParamKey::CoordinateFrom, Coord::new(12, 7).pack() as i32)]);
        assert!(c.pos.move_squares.as_slice().is_empty());
        assert_eq!(word_sq(e.p[init_punt::TO]), Coord::new(13, 7));
        // In a corner only two squares; the away punter's square is mirrored.
        let mut c = game(Coord::new(25, 0), false, &[]);
        c.pos.board.set_coord(PUNTER, Coord::NONE);
        c.pos.board.set_coord(AWAY, Coord::new(12, 7));
        c.pos.board.set_state(AWAY, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Punt);
        c.pos.players[AWAY as usize].set_skills(skills);
        c.pos.acting.slot = AWAY;
        c.pos.g.home_playing = false;
        let (flow, out) = run_init(&mut c, &mut init(), Some(Action::new(act::PUNT, Coord::new(12, 7).pack(), 0)));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::CoordinateTo, Coord::new(13, 7).pack() as i32));
    }

    /// step_init_punt.rs `boundary_punter_is_asked_to_punt_to_the_crowd`,
    /// `punt_to_crowd_publishes_touchback`: on the sideline the step asks first; into the crowd
    /// TOUCHBACK, else the squares.
    #[test]
    fn a_boundary_punter_is_asked_and_may_punt_into_the_crowd() {
        let mut c = game(Coord::new(10, 0), false, &[]);
        let mut e = init();
        assert_eq!(run_init(&mut c, &mut e, None), (Flow::Continue, vec![]));
        assert!(c.pos.move_squares.as_slice().is_empty());
        let (flow, out) = run_init(&mut c, &mut e, Some(Action::new(act::PUNT_TO_CROWD, 1, 0)));
        assert_eq!((flow, out), (Flow::Next, vec![(ParamKey::Touchback, 1)]));
        let mut e = init();
        run_init(&mut c, &mut e, None);
        let (flow, out) = run_init(&mut c, &mut e, Some(Action::new(act::PUNT_TO_CROWD, 0, 0)));
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!(c.pos.move_squares.as_slice().len(), 3);
        assert_eq!(e.phase, init_punt::PH_CROWD_SET);
    }

    fn direction() -> Entry {
        let mut e = Entry::new(StepId::PuntDirection);
        let set = punt_direction::set_param;
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnEnd, Label::SCATTER_BALL as i32, set), Recv::Pass);
        e
    }

    fn aimed(from: Coord, to: Coord) -> Entry {
        let mut e = direction();
        let set = punt_direction::set_param;
        assert_eq!(give(&mut e, ParamKey::CoordinateTo, to.pack() as i32, set), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, from.pack() as i32, set), Recv::Pass);
        e
    }

    /// step_punt_direction.rs `direction_rolled_and_published_on_pitch`,
    /// `an_in_bounds_direction_clears_out_of_bounds_from_the_switch_on`,
    /// `execute_step_marks_punt_used_on_turn_data`, `execute_step_marks_punt_skill_used`,
    /// `set_parameter_stores_coordinates`: D6 3 against the east template is east; the ball one
    /// square east, the mark cleared, DIRECTION; PUNT_USED and the punt skill marked.
    #[test]
    fn the_direction_is_rolled_and_published() {
        let from = Coord::new(12, 7);
        let mut c = game(from, false, &[3]);
        c.pos.g.out_of_bounds = true;
        let mut e = aimed(from, Coord::new(13, 7));
        assert_eq!((word_sq(e.p[punt_direction::FROM]), word_sq(e.p[punt_direction::TO])), (from, Coord::new(13, 7)));
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_direction::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::Direction, Dir::East as i32)]);
        assert_eq!(c.pos.g.ball, Coord::new(13, 7));
        assert!(c.pos.g.ball_moving && !c.pos.g.out_of_bounds);
        assert!(c.pos.turn[0].flag(td::PUNT_USED));
        assert!(c.pos.acting.used_skills.has(SkillId::Punt));
        assert_eq!(reroll::action_of(e.p[punt_direction::STATE], 0), reroll::action::PUNT_DIRECTION);
        // A 6 against the north template is north-east; off the pitch the ball stays and the
        // step goes to its label with the throw-in from the ball's square.
        let from = Coord::new(25, 0);
        let mut c = game(from, false, &[6]);
        let mut e = aimed(from, Coord::new(25, -1));
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_direction::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::SCATTER_BALL));
        assert!(c.pos.g.out_of_bounds);
        assert_eq!(c.pos.g.ball, from);
        assert_eq!(
            published(&fx),
            vec![(ParamKey::EndTurn, 1), (ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32), (ParamKey::ThrowInCoordinate, from.pack() as i32)]
        );
    }

    /// step_punt_direction.rs `out_of_bounds_flag_goto_label`,
    /// `set_parameter_touchback_sets_out_of_bounds`, `missing_coord_from_returns_next`: a punt
    /// into the crowd throws in without a die; no square is the next step.
    #[test]
    fn the_crowd_throws_in_and_no_square_is_the_next_step() {
        let mut c = game(Coord::new(10, 0), false, &[]);
        let mut e = direction();
        assert_eq!(give(&mut e, ParamKey::Touchback, 1, punt_direction::set_param), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_direction::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::SCATTER_BALL));
        assert_eq!(published(&fx)[2], (ParamKey::ThrowInCoordinate, Coord::new(10, 0).pack() as i32));
        assert!(c.pos.turn[0].flag(td::PUNT_USED));
        let mut c = game(Coord::new(10, 5), false, &[]);
        let mut e = direction();
        assert_eq!(punt_direction::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.1, 0);
    }

    /// step_punt_direction.rs `a_kick_answer_re_rolls_the_direction_with_kick_not_the_team_re_roll`
    /// and step_punt_distance.rs `a_kick_answer_re_rolls_the_distance_with_kick_not_the_team_re_roll`:
    /// with Kick the roll is offered; the Kick answer re-rolls with the skill (no team re-roll
    /// spent); a declined offer keeps the roll.
    #[test]
    fn a_kick_answer_re_rolls_with_kick() {
        let from = Coord::new(12, 7);
        let mut c = game(from, true, &[1, 3]);
        c.pos.turn[0].rerolls = 1;
        let mut e = aimed(from, Coord::new(13, 7));
        assert_eq!(punt_direction::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.ball, Coord::new(13, 6));
        assert_eq!(reroll::source_of(e.p[punt_direction::STATE], 0), reroll::source::TEAM);
        let mut fx = Box::new(Fx::new());
        let kick = Action::new(act::USE_SKILL, 1, SkillId::Kick as i16);
        assert_eq!(punt_direction::command(&mut c, &mut e, &kick, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::Direction, Dir::East as i32)]);
        assert_eq!(c.pos.g.ball, Coord::new(13, 7));
        assert_eq!(c.pos.turn[0].rerolls, 1);
        assert_eq!(reroll::source_of(e.p[punt_direction::STATE], 0), SOURCE_KICK);
        // The distance: declined, the first roll stands.
        let mut c = game(from, true, &[2]);
        let mut e = Entry::new(StepId::PuntDistance);
        assert_eq!(give(&mut e, ParamKey::Direction, Dir::East as i32, punt_distance::set_param), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, from.pack() as i32, punt_distance::set_param), Recv::Pass);
        assert_eq!(punt_distance::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let decline = Action::new(act::USE_SKILL, 0, SkillId::Kick as i16);
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_distance::command(&mut c, &mut e, &decline, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::CatchScatterThrowInMode, (mode::CATCH_PUNT - 1) as i32)]);
        assert_eq!((c.pos.g.ball, e.p[punt_distance::DISTANCE], c.dice.1), (Coord::new(14, 7), 2, 1));
    }

    fn distance(dir: Dir, from: Coord) -> Entry {
        let mut e = Entry::new(StepId::PuntDistance);
        let set = punt_distance::set_param;
        assert_eq!(give(&mut e, ParamKey::Direction, dir as i32, set), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, from.pack() as i32, set), Recv::Pass);
        e
    }

    /// step_punt_distance.rs `on_pitch_publishes_catch_punt`,
    /// `an_on_pitch_landing_clears_out_of_bounds_from_the_switch_on`, `set_parameter_stores_fields`,
    /// `find_last_on_pitch_stops_at_boundary`, `missing_direction_returns_next`,
    /// `missing_coord_from_returns_next`.
    #[test]
    fn the_distance_lands_the_ball_or_throws_it_in() {
        let from = Coord::new(12, 7);
        let mut c = game(from, false, &[4]);
        c.pos.g.out_of_bounds = true;
        let mut e = distance(Dir::West, from);
        assert_eq!(word_sq(e.p[punt_distance::FROM]), from);
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_distance::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::CatchScatterThrowInMode, (mode::CATCH_PUNT - 1) as i32)]);
        assert_eq!((c.pos.g.ball, c.pos.g.out_of_bounds, c.pos.g.ball_moving), (Coord::new(8, 7), false, true));
        // Off the pitch: the last square of the line on it, END_TURN and the throw-in.
        let from = Coord::new(2, 7);
        let mut c = game(from, false, &[6]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_distance::start(&mut c, &mut distance(Dir::West, from), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.out_of_bounds), (Coord::new(0, 7), true));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::EndTurn, 1), (ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32), (ParamKey::ThrowInCoordinate, Coord::new(0, 7).pack() as i32)]
        );
        // A distance of one off the pitch: no square, the throw-in from (0, 0).
        let from = Coord::new(0, 7);
        let mut c = game(from, false, &[1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(punt_distance::start(&mut c, &mut distance(Dir::West, from), &mut fx), Flow::Next);
        assert!(c.pos.g.ball.is_none());
        assert_eq!(published(&fx)[2], (ParamKey::ThrowInCoordinate, Coord::new(0, 0).pack() as i32));
        // No direction, no square.
        let mut c = game(from, false, &[]);
        let mut e = Entry::new(StepId::PuntDistance);
        assert_eq!(punt_distance::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        e.p[punt_distance::FROM] = sq_word(from);
        assert_eq!(punt_distance::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        crate::entry::assert_impossible(Recv::Unknown, || give(&mut e.clone(), ParamKey::Direction, 8, punt_distance::set_param));
    }

    /// step_end_punt.rs `default_start_pushes_end_player_action_sequence`,
    /// `set_parameter_catcher_id`, `set_parameter_end_turn`, `ball_out_of_bounds_ends_the_turn`,
    /// `set_parameter_player_id`, `handle_command_returns_next_step`: the four keys are consumed;
    /// the EndPlayerAction sequence with END_TURN as held, or after a touchdown.
    #[test]
    fn the_end_of_the_punt_pushes_end_player_action() {
        let want = |end_turn: bool| {
            let mut fx = Box::new(Fx::new());
            crate::seqs::end_player_action(
                &mut fx,
                &crate::seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn, check_forgo: false },
            );
            fx.pushed().to_vec()
        };
        let mut c = game(Coord::new(12, 7), false, &[]);
        let mut e = Entry::new(StepId::EndPunt);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_punt::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), want(false));
        let set = end_punt::set_param;
        assert_eq!(give(&mut e, ParamKey::CatcherId, AWAY as i32, set), Recv::Consumed);
        assert_eq!(end_punt::catcher(&e), AWAY);
        assert_eq!(give(&mut e, ParamKey::PlayerId, PUNTER as i32, set), Recv::Consumed);
        assert_eq!(e.p[end_punt::PLAYER], PUNTER as i16 + 1);
        assert_eq!(give(&mut e, ParamKey::BallOutOfBounds, 1, set), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_punt::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), want(true));
        assert_eq!(give(&mut e, ParamKey::EndTurn, 0, set), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::Direction, 0, set), Recv::Pass);
        // A touchdown ends the turn.
        let mut c = game(Coord::new(25, 7), false, &[]);
        let mut e = Entry::new(StepId::EndPunt);
        let mut fx = Box::new(Fx::new());
        end_punt::start(&mut c, &mut e, &mut fx);
        assert_eq!(fx.pushed().to_vec(), want(true));
    }

    /// generator/bb2025/punt.rs `punt_has_18_steps_with_activation`,
    /// `punt_ends_with_end_punt_labelled_end`, `punt_catch_scatter_is_labelled_scatter_ball`,
    /// `punt_starts_with_init_punt`, `punt_has_punt_direction_and_punt_distance`.
    #[test]
    fn the_punt_sequence_has_its_shape() {
        let mut fx = Box::new(Fx::new());
        crate::seqs::punt(&mut fx);
        let s = fx.pushed();
        assert_eq!(s.len(), 18);
        assert_eq!((s[0].step, s[1].step), (StepId::InitPunt, StepId::InitActivation));
        assert_eq!((s[17].step, s[17].label), (StepId::EndPunt, Label::END));
        assert_eq!((s[16].step, s[16].label), (StepId::CatchScatterThrowIn, Label::SCATTER_BALL));
        assert_eq!((s[14].step, s[15].step), (StepId::PuntDirection, StepId::PuntDistance));
    }
}
