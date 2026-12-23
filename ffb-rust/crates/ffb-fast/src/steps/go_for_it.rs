//! bb2025 `StepGoForIt`: `ffb-engine/src/step/bb2025/move_/step_go_for_it.rs`.
//!
//! Ported: the choice of which of the sequence's two steps runs (`GO_FOR_IT_AFTER_BLOCK`
//! against `ball_and_chain_gfi`), the no-rush exit, and a rush roll that succeeds, with the
//! second roll of a jump.
//!
//! The rush of a BLITZ (the block of a blitz) uses up the blitz and counts one square first.
//!
//! Unported: a jumping BLITZ (the second roll would repeat the step), a failed roll (drawn first: the re-roll
//! sources, the modifier-ignoring skill dialog, the fall), and a step whose
//! `ball_and_chain_gfi` is not known while it matters (see below).
//!
//! Payload: the failure label, second go for it, the move start (0 = none), the roll.
//! `ball_and_chain_gfi` is not in the engine step's JSON, so it lives in `Entry::phase`:
//! [`BUILT`] is set when a sequence gives the step its failure label, [`BALL_AND_CHAIN`] by
//! BALL_AND_CHAIN_GFI. An entry without [`BUILT`] was loaded from JSON and may be either of the
//! two steps.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_next_move_going_for_it, minimum_roll_gfi};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, stat};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const SECOND_GO_FOR_IT: usize = 1;
/// `Coord::pack`, 0 = none.
pub const MOVE_START: usize = 2;
pub const ROLL: usize = 3;

/// `Entry::phase`: a sequence built the entry, so [`BALL_AND_CHAIN`] is known.
pub const BUILT: u8 = 1;
/// `Entry::phase`: `ball_and_chain_gfi`.
pub const BALL_AND_CHAIN: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("secondGoForIt", SECOND_GO_FOR_IT),
    Field::new("moveStart", MOVE_START, FieldKind::Coord, 0),
    Field::new("roll", ROLL, FieldKind::Int, 0),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "usingModifierIgnoringSkill"];

/// `DiceInterpreter::is_skill_roll_successful`.
fn skill_roll_successful(roll: i32, minimum: i32) -> bool {
    roll == 6 || (roll != 1 && roll >= minimum)
}

/// `start` / `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let after_block = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::GO_FOR_IT_AFTER_BLOCK);
    let known = e.phase & BUILT != 0;
    if known && after_block != (e.phase & BALL_AND_CHAIN != 0) {
        return Flow::Next;
    }
    if pos.acting.action == Some(PlayerAction::Blitz) {
        // Which of the two steps this is decides whether it counts the square; the second
        // roll of a jump would count it again.
        if !known || pos.acting.flag(ap::JUMPING) {
            return Flow::Unported;
        }
        // No re-rolled action is held (`UNSET`).
        pos.set_blitz_used(true);
        pos.acting.current_move += 1;
        let rush = is_next_move_going_for_it(pos);
        pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    }
    let ma = if slot == NO_SLOT { 4 } else { pos.players[slot as usize].stats[stat::MA] as i16 };
    if !pos.acting.flag(ap::GOES_FOR_IT) || pos.acting.current_move <= ma {
        return Flow::Next;
    }
    // Which of the two steps this is decides whether it rolls.
    if !known {
        return Flow::Unported;
    }
    // `rush`
    if e.p[ROLL] == 0 {
        e.p[ROLL] = ctx.dice.d6(RollKind::Rush) as i16;
    }
    let minimum = if slot == NO_SLOT { 2 } else { minimum_roll_gfi(pos) as i32 };
    if !skill_roll_successful(e.p[ROLL] as i32, minimum) {
        return Flow::Unported;
    }
    if pos.acting.flag(ap::JUMPING) && e.p[SECOND_GO_FOR_IT] == 0 && pos.acting.current_move > ma + 1 {
        e.p[SECOND_GO_FOR_IT] = 1;
        e.p[ROLL] = 0;
        return Flow::Repeat;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => {
            e.p[GOTO_ON_FAILURE] = p.v as i16;
            e.phase |= BUILT;
        }
        ParamKey::BallAndChainGfi => {
            if p.v != 0 {
                e.phase |= BALL_AND_CHAIN;
            } else {
                e.phase &= !BALL_AND_CHAIN;
            }
        }
        ParamKey::MoveStart => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[MOVE_START] = 0;
            } else if c.pack() == 0 {
                // Square (0, 0) packs to the word for "none".
                return Recv::Unknown;
            } else {
                e.p[MOVE_START] = c.pack();
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, SkillId, StepId, Weather};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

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

    fn ctx(rolls: &'static [i32]) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.players[3].stats[stat::MA] = 6;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c
    }

    fn first() -> Entry {
        let mut e = Entry::new(StepId::GoForIt);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::STEADY_FOOTING as i32 });
        e
    }

    fn second() -> Entry {
        let mut e = first();
        set_param(&mut e, &Param { key: ParamKey::BallAndChainGfi, v: 1 });
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn no_rush_needed_draws_nothing() {
        let mut c = ctx(&[]);
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        // going for it, but the move is still within the MA
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 6;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn a_rush_rolls_once_in_the_first_step_only() {
        let mut c = ctx(&[2]);
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[ROLL], 2);
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    #[test]
    fn a_ball_and_chain_player_rolls_in_the_second_step() {
        let mut c = ctx(&[6]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(prop::GO_FOR_IT_AFTER_BLOCK));
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    #[test]
    fn a_failed_rush_is_unported_after_the_die() {
        let mut c = ctx(&[1, 2]);
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut first()), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 1);
        // a blizzard makes the 2 fail
        c.pos.g.weather = Weather::Blizzard;
        assert_eq!(run(&mut c, &mut first()), Flow::Unported);
    }

    #[test]
    fn a_jump_past_the_ma_rolls_twice() {
        let mut c = ctx(&[4, 5]);
        c.pos.acting.set_flag(ap::GOES_FOR_IT | ap::JUMPING, true);
        c.pos.acting.current_move = 8;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Repeat);
        assert_eq!((e.p[SECOND_GO_FOR_IT], e.p[ROLL]), (1, 0));
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[ROLL], 5);
    }

    #[test]
    fn a_loaded_entry_is_unported_only_when_a_rush_is_due() {
        let mut c = ctx(&[]);
        let mut e = Entry::new(StepId::GoForIt);
        e.p[GOTO_ON_FAILURE] = Label::STEADY_FOOTING as i16;
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn the_block_of_a_blitz_counts_a_square_and_uses_the_blitz() {
        // step_go_for_it.rs `execute_step` :159-169. Within the MA: no roll.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.pos.acting.current_move, 4);
        c.pos.g.home_playing = true;
        assert!(c.pos.active_turn().flag(crate::state::td::BLITZ_USED));
        assert_eq!(c.pos.active_turn().blitzing, 3);
        assert_eq!(c.dice.main_calls(), 0);
        // The step of the other kind changes nothing.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 6;
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.pos.acting.current_move, 6);
        // At the MA the block is a rush.
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        let mut c2 = ctx(&[3]);
        c2.pos.acting = c.pos.acting;
        assert_eq!(run(&mut c2, &mut first()), Flow::Next);
        assert_eq!((c2.pos.acting.current_move, c2.dice.main_calls()), (7, 1));
        // A loaded entry or a jumping blitzer: unported before anything changes.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::GoForIt)), Flow::Unported);
        c.pos.acting.set_flag(ap::JUMPING, true);
        assert_eq!(run(&mut c, &mut first()), Flow::Unported);
        assert_eq!(c.pos.acting.current_move, 0);
    }

    #[test]
    fn the_move_start_is_stored_with_zero_for_none() {
        let mut e = first();
        let give = |e: &mut Entry, c: Coord| set_param(e, &Param { key: ParamKey::MoveStart, v: c.pack() as i32 });
        assert_eq!(give(&mut e, Coord::new(4, 5)), Recv::Pass);
        assert_eq!(e.p[MOVE_START], Coord::new(4, 5).pack());
        assert_eq!(give(&mut e, Coord::NONE), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
        assert_eq!(give(&mut e, Coord::new(0, 0)), Recv::Unknown);
    }
}
