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
//! Against an opponent, a defender without Dodge and with an unused Watch Out!
//! (`ignoresDefenderStumblesResultForFirstBlock`) is treated as with Dodge, its own cancelling
//! property standing in for Tackle's. With the option `rightStuffCancelsTackle` a defender who
//! ignores Tackle when blocked dodges all the same. The pushback comes after the defender's
//! new state; with Strip Ball it knocks the ball loose (see `init_pushback`).
//!
//! No result (the engine step would wait without a question) is never so in play (m37, class
//! a): a debug assertion, and the wait.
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
use crate::report::Rep;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{opt, Position};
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

/// The player's skill (not a temporary grant) with the property
/// (`player.all_skill_ids().find(..)`; the reports name it).
fn skill_of(p: &crate::state::PlayerData, pr: crate::props::Prop) -> Option<crate::enums::SkillId> {
    if !p.has_prop(pr) {
        return None;
    }
    crate::enums::SkillId::ALL.iter().copied().find(|s| p.has_skill(*s) && crate::props::skill_props(*s).has(pr))
}

/// `UtilBlockSequence::init_pushback`: the starting square, then Strip Ball: an attacker with
/// a skill that forces the ball loose on a pushback, against a defender of the other team on
/// the ball's square, knocks it loose (SCATTER_BALL, BALL_KNOCKED_LOOSE) unless the defender
/// has a skill that cancels it and has tackle zones (in the state he has now).
pub(crate) fn init_pushback<D: Dice>(pos: &Position, dice: &mut D, fx: &mut Fx) {
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    if attacker == NO_SLOT || defender == NO_SLOT {
        return;
    }
    let from = pos.board.coord(attacker);
    let to = pos.board.coord(defender);
    if from.is_some() && to.is_some() {
        // `find_starting_square`: none for two players on one square.
        let word = match from.direction_to(to) {
            Some(dir) => square_word(to, dir, pos.g.home_playing, false, false),
            None => 0,
        };
        fx.publish(ParamKey::StartingPushbackSquare, word as i32);
    }
    let carrier = to.is_some() && to == pos.g.ball;
    if !carrier || is_home_slot(attacker) == is_home_slot(defender) {
        return;
    }
    if let Some(strip) = skill_of(&pos.players[attacker as usize], prop::FORCE_OPPONENT_TO_DROP_BALL_ON_PUSHBACK) {
        let cancel = skill_of(&pos.players[defender as usize], prop::CANCELS_FORCE_OPPONENT_TO_DROP_BALL_ON_PUSHBACK);
        let can_prevent = pos.board.state(defender).is_some_and(|s| s.has_tacklezones());
        use crate::report::su;
        if let (Some(c), true) = (cancel, can_prevent) {
            // `ReportSkillUse(defender, cancelling skill, true, CANCEL_STRIP_BALL)`.
            if D::RECORDS {
                dice.report(Rep::SkillUse { slot: defender, skill: c, used: true, use_: su::CANCEL_STRIP_BALL, null_skill: false });
            }
        } else {
            // `ReportSkillUse(attacker, strip, true, STEAL_BALL)`, and a cancelling skill the
            // defender cannot use (no tackle zones): `(defender, it, false, NO_TACKLEZONE)`.
            if D::RECORDS {
                dice.report(Rep::SkillUse { slot: attacker, skill: strip, used: true, use_: su::STEAL_BALL, null_skill: false });
                if let (Some(c), false) = (cancel, can_prevent) {
                    dice.report(Rep::SkillUse { slot: defender, skill: c, used: false, use_: su::NO_TACKLEZONE, null_skill: false });
                }
            }
            // The parameter value is the mode's discriminant; the payload value is one more.
            fx.publish(ParamKey::CatchScatterThrowInMode, crate::steps::catch_scatter_throw_in::mode::SCATTER_BALL as i32 - 1);
            fx.publish(ParamKey::BallKnockedLoose, 1);
        }
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    // (m37, class a) BlockRoll (and the multiple block) publishes the result before this step
    // runs; without one the engine waits (`None => cont`): a debug assertion, and the wait.
    if e.p[BLOCK_RESULT] == 0 {
        debug_assert!(false, "BlockChoice without a block result");
        return Flow::Continue;
    }
    let flow = choose(&mut ctx.pos, &mut ctx.dice, e, fx);
    // (F17.1) `ReportBlockChoice`, after the result's effects; the dice come from BlockRoll's
    // item record (`Rep::BlockChoiceDice`).
    if D::RECORDS {
        let w = e.p[REPORT] as i32;
        let nr = ((w << 29) >> 29) as i8;
        ctx.dice.report(Rep::BlockChoice {
            nr,
            dice_index: ((w >> 3) & 7) as i8,
            result: (e.p[BLOCK_RESULT] - 1) as i8,
            defender: ctx.pos.g.defender,
            suppress: w & (1 << 6) != 0,
            show_name: w & (1 << 7) != 0,
            id: ((w >> 8) & 0x7f) as i8,
        });
    }
    flow
}

/// The result's effects (`execute_step`'s match on the block result).
fn choose<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx) -> Flow {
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
                // Dodge (`ignoreDefenderStumblesResult`); without it, against an opponent, an
                // unused Watch Out! (`ignoresDefenderStumblesResultForFirstBlock`) stands in.
                let blocked_by_opponent = attacker == NO_SLOT || is_home_slot(attacker) != is_home_slot(defender);
                let dodge = d.has_prop(prop::IGNORE_DEFENDER_STUMBLES_RESULT);
                let watch_out = !dodge
                    && blocked_by_opponent
                    && d.has_unused_prop(&pos.used[defender as usize], prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK);
                if dodge || watch_out {
                    // An attacker who cancels it (Tackle; not one who may block a team-mate,
                    // against a team-mate) knocks the defender down all the same.
                    let cancel = if watch_out {
                        prop::CANCELS_IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK
                    } else {
                        prop::CANCELS_IGNORE_DEFENDER_STUMBLES_RESULT
                    };
                    let tackle = attacker != NO_SLOT && {
                        let a = &pos.players[attacker as usize];
                        a.has_prop(cancel)
                            && !(a.has_prop(prop::CAN_BLOCK_SAME_TEAM_PLAYER) && is_home_slot(attacker) == is_home_slot(defender))
                    };
                    // `rightStuffCancelsTackle` with a defender who ignores Tackle when blocked.
                    let right_stuff = pos.g.options & opt::RIGHT_STUFF_CANCELS_TACKLE != 0 && d.has_prop(prop::IGNORE_TACKLE_WHEN_BLOCKED);
                    // (F17.1) The skill uses, with the literal skills the engine names.
                    if D::RECORDS && tackle {
                        use crate::enums::SkillId;
                        use crate::report::su;
                        let mut rep = |slot, skill, use_| dice.report(Rep::SkillUse { slot, skill, used: true, use_, null_skill: false });
                        if right_stuff {
                            rep(defender, SkillId::RightStuff, su::CANCEL_TACKLE);
                            rep(defender, SkillId::Dodge, su::AVOID_FALLING);
                        } else {
                            rep(attacker, SkillId::Tackle, if watch_out { su::CANCEL_WATCH_OUT } else { su::CANCEL_DODGE });
                        }
                    }
                    if !tackle || right_stuff {
                        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_DODGE] as u8));
                    }
                }
            }
            fall(pos);
            init_pushback(pos, dice, fx);
            Flow::Goto(pushback)
        }
        result::POW => {
            fall(pos);
            init_pushback(pos, dice, fx);
            Flow::Goto(pushback)
        }
        result::PUSHBACK => {
            if defender != NO_SLOT {
                pos.board.set_state(defender, old_state);
            }
            init_pushback(pos, dice, fx);
            Flow::Goto(pushback)
        }
        // (m37, class a) `set_param` holds the five results only.
        _ => {
            debug_assert!(false, "BlockChoice: result {}", e.p[BLOCK_RESULT]);
            Flow::Next
        }
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let fits = match p.key {
        // (m37, class a) The publishers (block_roll.rs, multi_block.rs) send a result of the
        // dice or none; another value is a debug assertion (off in the unit tests, whose
        // interest probe sends every value) and held as none.
        ParamKey::BlockResult => {
            let ok = (-1..=result::POW).contains(&p.v);
            if !cfg!(test) {
                debug_assert!(ok, "BlockChoice: BLOCK_RESULT {}", p.v);
            }
            e.p[BLOCK_RESULT] = if ok { p.v as i16 + 1 } else { 0 };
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
        // Right Stuff against Tackle: Tackle applies unless `rightStuffCancelsTackle` is on;
        // without Tackle it does not matter.
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::Dodge, SkillId::RightStuff]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)).0, Flow::Goto(Label::DODGE_BLOCK));
        skill(&mut c, ATT, &[SkillId::Tackle]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Goto(Label::PUSHBACK), vec![square()]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::Dodge, SkillId::RightStuff]);
        skill(&mut c, ATT, &[SkillId::Tackle]);
        c.pos.g.options |= opt::RIGHT_STUFF_CANCELS_TACKLE;
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Goto(Label::DODGE_BLOCK), vec![]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
    }

    /// The Watch Out tests of `execute_step` (`uses_watch_out`): an unused Watch Out! of a
    /// defender without Dodge dodges a stumble of an opponent (the skill is not marked here);
    /// used, or against a team-mate, he falls.
    #[test]
    fn an_unused_watch_out_dodges_a_stumble() {
        let mut c = game();
        skill(&mut c, DEF, &[SkillId::WatchOut]);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)), (Flow::Goto(Label::DODGE_BLOCK), vec![]));
        assert!(!c.pos.used[DEF as usize].has(SkillId::WatchOut));
        c.pos.used[DEF as usize].insert(SkillId::WatchOut);
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)).0, Flow::Goto(Label::PUSHBACK));
        let mut c = game();
        skill(&mut c, 2, &[SkillId::WatchOut]);
        c.pos.board.set_coord(2, Coord::new(6, 6));
        c.pos.board.set_state(2, PState(BLOCKED | BIT_ACTIVE));
        c.pos.board.remove_coord(DEF);
        c.pos.g.defender = 2;
        assert_eq!(run(&mut c, &mut step(result::POW_PUSHBACK)).0, Flow::Goto(Label::PUSHBACK));
    }

    /// `init_pushback` Strip Ball (`util_block_sequence.rs`): a carrier of the other team is
    /// stripped (SCATTER_BALL, BALL_KNOCKED_LOOSE) after his new state; Sure Hands with tackle
    /// zones cancels it, a fallen Sure Hands carrier is stripped all the same.
    #[test]
    fn strip_ball_knocks_the_ball_loose() {
        let loose = [
            square(),
            (ParamKey::CatchScatterThrowInMode, crate::steps::catch_scatter_throw_in::mode::SCATTER_BALL as i32 - 1),
            (ParamKey::BallKnockedLoose, 1),
        ];
        let mut c = game();
        skill(&mut c, ATT, &[SkillId::StripBall]);
        assert_eq!(run(&mut c, &mut step(result::PUSHBACK)), (Flow::Goto(Label::PUSHBACK), vec![square()]));
        c.pos.g.ball = Coord::new(6, 6);
        assert_eq!(run(&mut c, &mut step(result::PUSHBACK)), (Flow::Goto(Label::PUSHBACK), loose.to_vec()));
        skill(&mut c, DEF, &[SkillId::SureHands]);
        assert_eq!(run(&mut c, &mut step(result::PUSHBACK)), (Flow::Goto(Label::PUSHBACK), vec![square()]));
        assert_eq!(run(&mut c, &mut step(result::POW)), (Flow::Goto(Label::PUSHBACK), loose.to_vec()));
    }

    /// `no_block_result_stays_cont` (m37, class a: never so in play, a debug assertion): a step
    /// without a result waits.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "without a block result")]
    fn a_step_without_a_result_is_a_debug_assertion() {
        let mut c = game();
        let mut e = step(result::POW);
        assert_eq!(give(&mut e, ParamKey::BlockResult, -1), Recv::Pass);
        run(&mut c, &mut e);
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
        // (m37, class a) A result out of range is held as none.
        assert_eq!(give(&mut e, ParamKey::BlockResult, 5), Recv::Pass);
        assert_eq!(e.p[BLOCK_RESULT], 0);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
    }
}
