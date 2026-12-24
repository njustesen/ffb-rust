//! bb2025 `StepSwoop`: `ffb-engine/src/step/bb2025/ttm/step_swoop.rs`, on the newest revision
//! (SWOOP_ANSWER and BULLSEYE_SCATTER_CHOICE on), the first step of the ScatterPlayer sequence
//! of a thrown player who scatters in a single direction.
//!
//! Ported: no thrown player or no coordinate: the next step; the skill-use question (the step
//! waits); the answer: a skill the dialog offers (the thrown player's Swoop, or on an ACCURATE
//! throw the thrower's Bullseye as the alternative), once; not swooping publishes USING_SWOOP
//! false and, with a Bullseye to choose, USING_BULLSEYE, then the next step.
//!
//! Unported, each at its branch: the swoop itself (the thrown player becomes the acting player
//! and flies to the pass square, the swoop square, the direction roll and its re-roll); an
//! answer the dialog does not offer or a second answer (the engine leaves it unhandled and
//! waits); every other command.
//!
//! Not held: `goToLabelOnFallDown`, which the engine's JSON does not write and which only the
//! swoop reads (the generator always gives APOTHECARY_HIT_PLAYER); the swoop's squares, direction
//! and re-roll state (`UNSET`: set only once the player swoops).
//!
//! Payload: the thrown player (slot + 1), his state (held with `PH_STATE`), his coordinate (held
//! with `PH_COORDINATE`), the flags with the swoop answer and the pass result.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::PlayerData;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind, NO_PLAYER};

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

pub const PH_COORDINATE: u8 = 1 << 0;
pub const PH_STATE: u8 = 1 << 1;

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
];
pub const UNSET: &[&str] = &["coordinateFrom", "coordinateTo", "direction", "reRolledAction", "reRollSource"];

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
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 || e.phase & PH_COORDINATE == 0 {
        return Flow::Next;
    }
    match (e.p[FLAGS] & SWOOP_MASK) >> SWOOP_SHIFT {
        // The skill-use question.
        0 => Flow::Continue,
        1 => {
            fx.publish(ParamKey::UsingSwoop, 0);
            Flow::Next
        }
        // The swoop.
        _ => Flow::Unported,
    }
}

/// `handle_command`: the answer to the skill-use question.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::USE_SKILL || e.p[FLAGS] & SWOOP_MASK != 0 || e.p[THROWN] == 0 || e.phase & PH_COORDINATE == 0 {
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
    if used && !using_bullseye {
        return Flow::Unported;
    }
    e.p[FLAGS] = e.p[FLAGS] & !SWOOP_MASK | 1 << SWOOP_SHIFT;
    let flow = start(ctx, e, fx);
    if bullseye.is_some() {
        fx.publish(ParamKey::UsingBullseye, using_bullseye as i32);
    }
    flow
}

/// `set_parameter`; nothing is consumed. COORDINATE_FROM and COORDINATE_TO, which only the
/// swoop sets, are not held (`Recv::Unknown`).
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            }
        }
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
        ParamKey::ThrownPlayerState => match state_word(p.v) {
            Some(w) => {
                e.p[THROWN_STATE] = w;
                e.phase |= PH_STATE;
            }
            None => return Recv::Unknown,
        },
        ParamKey::PassResultParam => {
            // The `PassOutcome` discriminant: 0 complete, 1 inaccurate, 2 fumble.
            if !(0..=2).contains(&p.v) {
                return Recv::Unknown;
            }
            e.p[FLAGS] = e.p[FLAGS] & !RESULT_MASK | (p.v as i16 + 1) << RESULT_SHIFT;
        }
        ParamKey::GotoLabelOnFallDown => {}
        ParamKey::CoordinateFrom | ParamKey::CoordinateTo => return Recv::Unknown,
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
        let mut e = step(1);
        assert_eq!(command(&mut c, &mut e, &answer(SkillId::Swoop, true), &mut fx), Flow::Unported);
        assert_eq!(e, step(1));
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
