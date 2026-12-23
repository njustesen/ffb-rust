//! `StepDumpOff` (common) with the bb2025 `DumpOffBehaviour` hook:
//! `ffb-engine/src/step/action/block/step_dump_off.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/dump_off_behaviour.rs` (`execute`).
//!
//! Ported: the pass block of a dump-off (nothing happens), and the check whether Dump-Off can
//! be offered (the defender has the skill, holds the ball on his square, is not distracted).
//! Unported: the offer itself, the dump-off pass, and the return from it (turn mode DUMP_OFF).
//!
//! Payload: DEFENDER_POSITION. `phase` bits 0-1: `using_dump_off` (0 not asked, 1 no, 2 yes);
//! bit 2: DEFENDER_POSITION was written by a parameter. A new entry's payload is all zero and
//! zero is "no position" (the engine step's default); square (0, 0), whose packed word is zero
//! too, is told apart by the bit. A stack loaded through `FIELDS` has no bit: there a position
//! of square (0, 0) reads as "none".
//!
//! A declined offer commits the target selection. Formerly read as absent; the bridge entered no
//! position that has one.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind};

pub const DEFENDER_POSITION: usize = 0;
/// `Entry::phase` bits 0-1: `using_dump_off`.
pub const PH_USING_MASK: u8 = 0b11;
pub const PH_NOT_ASKED: u8 = 0;
pub const PH_NOT_USING: u8 = 1;
pub const PH_USING: u8 = 2;
/// `Entry::phase` bit: DEFENDER_POSITION arrived as a parameter.
pub const PH_POSITION_WRITTEN: u8 = 1 << 2;

pub const FIELDS: &[Field] = &[Field::new("defenderPosition", DEFENDER_POSITION, FieldKind::Coord, 0).written(PH_POSITION_WRITTEN)];
/// `usingDumpOff: false` loads as "not asked": the engine step never stays on the stack with
/// it (it is set on the way to the next step).
pub const UNSET: &[&str] = &["usingDumpOff", "oldTurnMode"];

/// `can_use_dump_off` for bb2025.
fn can_use_dump_off(pos: &Position, e: &Entry) -> bool {
    let defender = pos.g.defender;
    if defender == NO_SLOT || !pos.players[defender as usize].has_skill(SkillId::DumpOff) {
        return false;
    }
    // `state.defenderPosition`, else the defender's square.
    let word = e.p[DEFENDER_POSITION];
    let position = if word == Coord::NONE.pack() || (word == 0 && e.phase & PH_POSITION_WRITTEN == 0) {
        pos.board.coord(defender)
    } else {
        Coord::unpack(word)
    };
    if position.is_none() {
        return false;
    }
    if pos.g.ball != position || pos.g.ball_moving {
        return false;
    }
    !pos.board.state(defender).is_some_and(|s| s.is_confused() || s.is_hypnotized())
}

/// `start` (`execute_step` → `dump_off_behaviour::execute`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    // Pass blockers moving during a dump-off trigger no second one.
    if pos.g.turn_mode == TurnMode::DumpOffPassBlock {
        return Flow::Next;
    }
    // The pass is done: the turn mode before it is not held.
    if pos.g.turn_mode == TurnMode::DumpOff {
        return Flow::Unported;
    }
    match e.phase & PH_USING_MASK {
        PH_NOT_ASKED => {
            if can_use_dump_off(pos, e) {
                // The offer to the defender's coach.
                return Flow::Unported;
            }
            e.phase = (e.phase & !PH_USING_MASK) | PH_NOT_USING;
            Flow::Next
        }
        // Declined: a report only.
        PH_NOT_USING => {
            ctx.pos.commit_target();
            Flow::Next
        }
        _ => Flow::Unported,
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::DefenderPosition {
        e.p[DEFENDER_POSITION] = p.v as i16;
        e.phase |= PH_POSITION_WRITTEN;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_HYPNOTIZED, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ATT: u8 = 1;
    const DEF: u8 = 40;

    /// step_dump_off.rs `make_game`: the attacker on (5, 5), the defender on (6, 5).
    fn game(defender_skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut set = SkillSet::EMPTY;
        for s in defender_skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[DEF as usize] = PlayerData::new([6, 3, 3, 4, 8], set, SkillSet::EMPTY, PropSet::EMPTY);
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_state(DEF, PState(STANDING));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    /// An entry of the Move sequence: it never got a DEFENDER_POSITION.
    fn entry() -> Entry {
        Entry::new(StepId::DumpOff)
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        start(ctx, e, &mut Box::new(Fx::new()))
    }

    /// step_dump_off.rs `no_dump_off_skill_returns_next_no_event`. Without the skill the
    /// position is never read, so a new entry is exact too.
    #[test]
    fn without_the_skill_the_step_goes_on() {
        let mut ctx = game(&[]);
        let mut e = Entry::new(StepId::DumpOff);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_USING);
        ctx.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::DumpOff)), Flow::Next);
    }

    /// step_dump_off.rs `defender_has_skill_but_no_ball_returns_next_with_declined_event`.
    #[test]
    fn a_defender_without_the_ball_is_not_asked() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(3, 3);
        let mut e = Entry::new(StepId::DumpOff);
        let p = Param { key: ParamKey::DefenderPosition, v: Coord::new(6, 5).pack() as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_USING);
        // A moving ball on his square, or a distracted defender: not asked either.
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.ball_moving = true;
        assert_eq!(run(&mut ctx, &mut entry()), Flow::Next);
        ctx.pos.g.ball_moving = false;
        for bit in [BIT_CONFUSED, BIT_HYPNOTIZED] {
            ctx.pos.board.set_state(DEF, PState(STANDING | bit));
            assert_eq!(run(&mut ctx, &mut entry()), Flow::Next);
        }
    }

    /// step_dump_off.rs `ball_at_defender_with_skill_prompts_skill_use`: the offer is unported,
    /// with the held position and with the defender's own square.
    #[test]
    fn the_offer_is_unported() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        let mut e = entry();
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_ASKED);
        let mut e = Entry::new(StepId::DumpOff);
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(6, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
        // The held position wins over the defender's square.
        let mut e = Entry::new(StepId::DumpOff);
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(7, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        // A new entry holds no position: the defender's square.
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::DumpOff)), Flow::Unported);
    }

    /// dump_off_behaviour.rs `a_dump_off_pass_block_offers_no_dump_off`: turn mode and thrower
    /// stay, nothing is asked.
    #[test]
    fn a_dump_off_pass_block_offers_no_dump_off() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.turn_mode = TurnMode::DumpOffPassBlock;
        ctx.pos.g.thrower = DEF;
        let mut e = entry();
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(ctx.pos.g.turn_mode, TurnMode::DumpOffPassBlock);
        assert_eq!(ctx.pos.g.thrower, DEF);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_ASKED);
    }

    #[test]
    fn the_end_of_the_dump_off_pass_and_a_used_dump_off_are_unported() {
        let mut ctx = game(&[]);
        ctx.pos.g.turn_mode = TurnMode::DumpOff;
        assert_eq!(run(&mut ctx, &mut entry()), Flow::Unported);
        let mut ctx = game(&[]);
        let mut e = entry();
        e.phase = PH_USING;
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
        e.phase = PH_NOT_USING;
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
    }
}
