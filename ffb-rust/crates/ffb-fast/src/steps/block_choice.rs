//! bb2025 `StepBlockChoice`: `ffb-engine/src/step/bb2025/block/step_block_choice.rs`, with
//! `UtilBlockSequence::init_pushback` (`step/action/block/util_block_sequence.rs`).
//!
//! Ported: every result of the chosen die for a defender without a skill against Defender
//! Stumbles. Attacker Down: the defender gets his old state back and the attacker is FALLING.
//! Both Down: the jump to the Juggernaut label. Push Back: the old state and the pushback.
//! Defender Stumbles and Defender Down: the defender is FALLING, and the pushback. Defender
//! Stumbles against Dodge (`ignoreDefenderStumblesResult`): the jump to the dodge label (the
//! BlockDodge step, not ported), unless the attacker's Tackle
//! (`cancelsIgnoreDefenderStumblesResult`) applies: then the fall and the pushback. The pushback
//! (`init_pushback`) publishes the starting square: the defender's square with the direction
//! from the attacker.
//!
//! Unported:
//! - no result (the engine step would wait without a question);
//! - Defender Stumbles against a defender without Dodge and with an unused Watch Out
//!   (`ignoresDefenderStumblesResultForFirstBlock`), or with Dodge and Right Stuff against an
//!   attacker whose Tackle applies (the option `rightStuffCancelsTackle` is not held);
//! - a pushback by an attacker with Strip Ball (`forceOpponentToDropBallOnPushback`) of a
//!   defender on the ball's square.
//!
//! Not carried: the pushback squares of the field model, which `init_pushback` clears (see
//! `steps/pushback.rs`), and the report.
//!
//! Payload: the three labels, the old defender state (`PlayerState` id; none and id 0 read
//! alike), the result (discriminant + 1) and one packed word with what only the report reads:
//! the number of dice, the index, the two report flags and the roll id. The dice themselves are
//! not held.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, FALLING};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::block_roll::{result, RESULT_NAMES};
use crate::steps::pushback::square_word;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_DODGE: usize = 0;
pub const GOTO_ON_JUGGERNAUT: usize = 1;
pub const GOTO_ON_PUSHBACK: usize = 2;
pub const OLD_DEFENDER_STATE: usize = 3;
/// `block_result`: discriminant + 1, 0 = none.
pub const BLOCK_RESULT: usize = 4;
/// `nr_of_dice` (bits 0-2, signed), `dice_index` (3-5), `suppress_extra_effect_handling` (6),
/// `show_name_in_report` (7), `block_roll_id` (8-14).
pub const REPORT: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnDodge", GOTO_ON_DODGE),
    Field::label("gotoLabelOnJuggernaut", GOTO_ON_JUGGERNAUT),
    Field::label("gotoLabelOnPushback", GOTO_ON_PUSHBACK),
    // A known key no word holds: it is listed on a word the next field overwrites.
    Field::new("blockRoll", OLD_DEFENDER_STATE, FieldKind::NonEmpty, 0),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::new("blockResult", BLOCK_RESULT, FieldKind::Names(RESULT_NAMES), 0),
    Field::new("nrOfDice", REPORT, FieldKind::Int, 0).packed(0, 3),
    Field::new("diceIndex", REPORT, FieldKind::Int, 0).packed(3, 3),
    Field::bit("suppressExtraEffectHandling", REPORT, 6),
    Field::bit("showNameInReport", REPORT, 7),
    Field::new("blockRollId", REPORT, FieldKind::Int, 0).packed(8, 7),
];
pub const UNSET: &[&str] = &[];

/// Stores `v` in `bits` bits at `shift` of the report word; `false` when it does not fit
/// (`signed`: two's complement).
fn pack(e: &mut Entry, v: i32, shift: u32, bits: u32, signed: bool) -> bool {
    let (lo, hi) = if signed { (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) } else { (0, (1 << bits) - 1) };
    if v < lo || v > hi {
        return false;
    }
    let mask = ((1i32 << bits) - 1) << shift;
    e.p[REPORT] = ((e.p[REPORT] as i32 & !mask) | ((v << shift) & mask)) as i16;
    true
}

/// `UtilBlockSequence::init_pushback`: `false` for the unported Strip Ball case.
pub(crate) fn init_pushback(pos: &Position, fx: &mut Fx) -> bool {
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    if attacker == NO_SLOT || defender == NO_SLOT {
        return true;
    }
    let from = pos.board.coord(attacker);
    let to = pos.board.coord(defender);
    if from.is_none() || to.is_none() {
        return true;
    }
    if pos.players[attacker as usize].has_prop(prop::FORCE_OPPONENT_TO_DROP_BALL_ON_PUSHBACK) && to == pos.g.ball {
        return false;
    }
    // `find_starting_square`: none for two players on one square.
    let word = match from.direction_to(to) {
        Some(dir) => square_word(to, dir, pos.g.home_playing, false, false),
        None => 0,
    };
    fx.publish(ParamKey::StartingPushbackSquare, word as i32);
    true
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[BLOCK_RESULT] == 0 {
        return Flow::Unported;
    }
    let old_state = word_state(e.p[OLD_DEFENDER_STATE]);
    let pushback = Label::from_u8(e.p[GOTO_ON_PUSHBACK] as u8);
    let defender = pos.g.defender;
    let attacker = pos.acting.slot;
    let fall = |pos: &mut Position| {
        if defender != NO_SLOT {
            let state = pos.board.state(defender).unwrap_or(PState(0));
            pos.board.set_state(defender, state.change_base(FALLING));
        }
    };
    match e.p[BLOCK_RESULT] as i32 - 1 {
        result::SKULL => {
            if defender != NO_SLOT {
                pos.board.set_state(defender, old_state);
            }
            if attacker != NO_SLOT {
                let state = pos.board.state(attacker).unwrap_or(PState(0));
                pos.board.set_state(attacker, state.change_base(FALLING));
            }
            Flow::Next
        }
        result::BOTH_DOWN => Flow::Goto(Label::from_u8(e.p[GOTO_ON_JUGGERNAUT] as u8)),
        result::POW_PUSHBACK => {
            if defender != NO_SLOT {
                let d = &pos.players[defender as usize];
                if d.has_prop(prop::IGNORE_DEFENDER_STUMBLES_RESULT) {
                    // Dodge: an attacker who cancels it (Tackle; not one who may block a
                    // team-mate, against a team-mate) knocks the defender down all the same.
                    let tackle = attacker != NO_SLOT && {
                        let a = &pos.players[attacker as usize];
                        a.has_prop(prop::CANCELS_IGNORE_DEFENDER_STUMBLES_RESULT)
                            && !(a.has_prop(prop::CAN_BLOCK_SAME_TEAM_PLAYER) && is_home_slot(attacker) == is_home_slot(defender))
                    };
                    if !tackle {
                        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_DODGE] as u8));
                    }
                    // The option `rightStuffCancelsTackle` is not held.
                    if d.has_prop(prop::IGNORE_TACKLE_WHEN_BLOCKED) {
                        return Flow::Unported;
                    }
                } else if d.has_unused_prop(&pos.used[defender as usize], prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK) {
                    return Flow::Unported;
                }
            }
            if !init_pushback(pos, fx) {
                return Flow::Unported;
            }
            fall(pos);
            Flow::Goto(pushback)
        }
        result::POW => {
            if !init_pushback(pos, fx) {
                return Flow::Unported;
            }
            fall(pos);
            Flow::Goto(pushback)
        }
        result::PUSHBACK => {
            if !init_pushback(pos, fx) {
                return Flow::Unported;
            }
            if defender != NO_SLOT {
                pos.board.set_state(defender, old_state);
            }
            Flow::Goto(pushback)
        }
        _ => Flow::Unported,
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let fits = match p.key {
        ParamKey::BlockResult => {
            if p.v < -1 || p.v > result::POW {
                return Recv::Unknown;
            }
            e.p[BLOCK_RESULT] = p.v as i16 + 1;
            true
        }
        // The dice are not held.
        ParamKey::BlockRoll => true,
        ParamKey::DiceIndex => pack(e, p.v, 3, 3, false),
        ParamKey::NrOfDice => pack(e, p.v, 0, 3, true),
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => {
                e.p[OLD_DEFENDER_STATE] = w;
                true
            }
            None => false,
        },
        ParamKey::GotoLabelOnDodge => {
            e.p[GOTO_ON_DODGE] = p.v as i16;
            true
        }
        ParamKey::GotoLabelOnJuggernaut => {
            e.p[GOTO_ON_JUGGERNAUT] = p.v as i16;
            true
        }
        ParamKey::GotoLabelOnPushback => {
            e.p[GOTO_ON_PUSHBACK] = p.v as i16;
            true
        }
        ParamKey::SuppressExtraEffectHandling => pack(e, (p.v != 0) as i32, 6, 1, false),
        ParamKey::ShowNameInReport => pack(e, (p.v != 0) as i32, 7, 1, false),
        ParamKey::BlockRollId => pack(e, p.v, 8, 7, false),
        _ => true,
    };
    if fits {
        Recv::Pass
    } else {
        Recv::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, SkillId, StepId};
    use crate::geom::{Coord, Dir, Path};
    use crate::pstate::{BIT_ACTIVE, BLOCKED, MOVING, STANDING};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const DEF: Slot = 40;
    const OLD: u32 = STANDING | BIT_ACTIVE;

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 6));
        pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step(block_result: i32) -> Entry {
        let mut e = Entry::new(StepId::BlockChoice);
        for (key, v) in [
            (ParamKey::GotoLabelOnDodge, Label::DODGE_BLOCK as i32),
            (ParamKey::GotoLabelOnJuggernaut, Label::JUGGERNAUT as i32),
            (ParamKey::GotoLabelOnPushback, Label::PUSHBACK as i32),
            (ParamKey::OldDefenderState, OLD as i32),
            (ParamKey::NrOfDice, 2),
            (ParamKey::BlockRoll, 0o23),
            (ParamKey::DiceIndex, 1),
            (ParamKey::BlockResult, block_result),
        ] {
            assert_eq!(give(&mut e, key, v), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    fn square() -> (ParamKey, i32) {
        (ParamKey::StartingPushbackSquare, square_word(Coord::new(6, 6), Dir::Southeast, true, false, false) as i32)
    }

    /// `skull_sets_attacker_falling_and_goes_next`.
    #[test]
    fn attacker_down_drops_the_attacker() {
        let mut c = game();
        let (flow, out) = run(&mut c, &mut step(result::SKULL));
        assert_eq!(flow, Flow::Next);
        assert!(out.is_empty());
        assert_eq!(c.pos.board.state(DEF), Some(PState(OLD)));
        assert_eq!(c.pos.board.state(ATT), Some(PState(FALLING | BIT_ACTIVE)));
    }

    /// `both_down_goes_to_juggernaut_label`.
    #[test]
    fn both_down_goes_to_the_juggernaut_label() {
        let mut c = game();
        let (flow, out) = run(&mut c, &mut step(result::BOTH_DOWN));
        assert_eq!(flow, Flow::Goto(Label::JUGGERNAUT));
        assert!(out.is_empty());
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
    }

    /// `pushback_restores_old_state_and_goes_to_pushback`, `pow_sets_defender_falling_and_goes_
    /// to_pushback`, `pow_pushback_without_dodge_falls`: the starting square is published.
    #[test]
    fn the_three_pushing_results_start_the_pushback() {
        for (r, state) in [(result::PUSHBACK, OLD), (result::POW, FALLING | BIT_ACTIVE), (result::POW_PUSHBACK, FALLING | BIT_ACTIVE)] {
            let mut c = game();
            let (flow, out) = run(&mut c, &mut step(r));
            assert_eq!(flow, Flow::Goto(Label::PUSHBACK));
            assert_eq!(out, vec![square()]);
            assert_eq!(c.pos.board.state(DEF), Some(PState(state)));
            assert_eq!(c.pos.board.state(ATT), Some(PState(MOVING | BIT_ACTIVE)));
        }
    }

    fn skill(c: &mut Ctx<SeededDice>, slot: Slot, ids: &[SkillId]) {
        let mut skills = SkillSet::EMPTY;
        for id in ids {
            skills.insert(*id);
        }
        c.pos.players[slot as usize].set_skills(skills);
    }

    /// `pow_pushback_with_dodge_goes_to_dodge_label` and the Tackle tests: Dodge goes to the
    /// dodge label and changes nothing; Tackle knocks the defender down all the same.
    #[test]
    fn defender_stumbles_against_dodge() {
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::Dodge]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Goto(Label::DODGE_BLOCK), vec![]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
        // Dodge does not matter for the other results.
        assert_eq!(run(&mut c, &mut step(result::POW)).0, Flow::Goto(Label::PUSHBACK));
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::Dodge]);
        skill(&mut c, ATT, &[SkillId::Tackle]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Goto(Label::PUSHBACK), vec![square()]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
        // Right Stuff against Tackle hangs on an option that is not held; without Tackle it
        // does not matter.
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::Dodge, SkillId::RightStuff]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)).0, Flow::Goto(Label::DODGE_BLOCK));
        skill(&mut c, ATT, &[SkillId::Tackle]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Unported, vec![]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
        // An unused Watch Out: unported.
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::WatchOut]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Unported, vec![]));
    }

    /// Strip Ball on the carrier and a step without a result are unported.
    #[test]
    fn the_unported_branches_change_nothing() {
        let skilled = |slot: Slot, id: SkillId| {
            let mut c = game();
            skill(&mut c, slot, &[id]);
            c
        };
        let mut c = skilled(ATT, SkillId::StripBall);
        assert_eq!(run(&mut c, &mut step(result::PUSHBACK)).0, Flow::Goto(Label::PUSHBACK));
        let mut c = skilled(ATT, SkillId::StripBall);
        c.pos.g.ball = Coord::new(6, 6);
        assert_eq!(run(&mut c, &mut step(result::PUSHBACK)), (Flow::Unported, vec![]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
        let mut c = game();
        let mut e = step(result::POW);
        assert_eq!(give(&mut e, ParamKey::BlockResult, -1), Recv::Pass);
        assert_eq!(run(&mut c, &mut e).0, Flow::Unported);
    }

    /// `set_parameter_*`: stored, none consumed; the report word packs as the table says.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = step(result::POW_PUSHBACK);
        assert_eq!(e.p, [Label::DODGE_BLOCK as i16, Label::JUGGERNAUT as i16, Label::PUSHBACK as i16, state_word(OLD as i32).unwrap(), 4, 2 | 1 << 3]);
        assert_eq!(give(&mut e, ParamKey::NrOfDice, -3), Recv::Pass);
        assert_eq!(e.p[REPORT], 0b101 | 1 << 3);
        assert_eq!(give(&mut e, ParamKey::ShowNameInReport, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::SuppressExtraEffectHandling, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::BlockRollId, 3), Recv::Pass);
        assert_eq!(e.p[REPORT], 0b101 | 1 << 3 | 1 << 6 | 1 << 7 | 3 << 8);
        assert_eq!(give(&mut e, ParamKey::BlockRollId, 128), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::NrOfDice, 4), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::BlockResult, 5), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
    }
}
