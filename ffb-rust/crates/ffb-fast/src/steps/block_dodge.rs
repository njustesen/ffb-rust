//! `StepBlockDodge` (bb2020 + bb2025): `ffb-engine/src/step/mixed/step_block_dodge.rs`, with the
//! hook of `skill_behaviour/mixed/abstract_dodging_behaviour.rs` (Dodge, then Watch Out) and
//! `UtilBlockSequence::init_pushback`.
//!
//! Ported: the whole step. The first run decides whether the
//! defender's coach is asked (`ask_for_dodge` of the newest revision with the coach setting
//! `setting.dodgeBlock` unset, which is `find_dodge_choice`): a chain push, a pushback square
//! on the edge of the pitch, or one in the attacker's half in his first turn after the
//! kick-off. A defender with Dodge (or an unused Watch Out) who had tackle zones is then asked
//! (`act::USE_SKILL`); without the question the skill is used when he had tackle zones. Used,
//! the defender gets his old state back; else he is FALLING. Then the pushback
//! (`block_choice::init_pushback`).
//!
//! Grab (`canPushBackToAnySquare`) on a block action against a defender without Side Step:
//! the risk of the question is read from the grab squares (every free square next to the
//! defender; the multiple-block target squares they skip are empty in every entered game).
//!
//! Unported: any command but the skill-use answer. (A missing old defender state is impossible
//! by construction, m37: every path here published one; a debug assertion.)
//!
//! Not carried: the coach setting `setting.dodgeBlock` (the bridge refuses a game that has
//! one), the dialog, the report.
//!
//! Payload: the old defender state (`PlayerState` id), and the two optional flags (unset 0,
//! false 1, true 2).

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::FALLING;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{td, Position};
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::block_choice::init_pushback;
use crate::steps::pushback::DIRS;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `using_dodge`: unset 0, false 1, true 2.
pub const USING_DODGE: usize = 1;
/// `ask_for_skill`: unset 0, false 1, true 2.
pub const ASK_FOR_SKILL: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::flag("usingDodge", USING_DODGE).plus_one(),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::flag("askForSkill", ASK_FOR_SKILL).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `find_dodge_choice` (`is_critical_push` with the sideline rows and the end zones) for an
/// attacker without Grab: the regular pushback squares hold a player (a chain push), or one
/// of them is on the edge of the pitch or in the attacker's half in his first turn after the
/// kick-off.
pub(crate) fn find_dodge_choice(pos: &Position) -> bool {
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    if attacker == NO_SLOT || defender == NO_SLOT {
        return false;
    }
    let from = pos.board.coord(attacker);
    let to = pos.board.coord(defender);
    if from.is_none() || to.is_none() {
        return false;
    }
    let Some(dir) = from.direction_to(to) else { return false };
    // `find_pushback_squares_standard`: the three squares behind the defender that are on
    // the pitch; the free ones if there are any, else all three (none when one is off the
    // pitch).
    let d = dir as usize;
    let squares = [to.step(DIRS[(d + 7) % 8], 1), to.step(dir, 1), to.step(DIRS[(d + 1) % 8], 1)];
    let on_pitch = squares.iter().filter(|c| c.is_on_pitch()).count();
    let free = |c: &crate::geom::Coord| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT;
    if squares.iter().any(free) {
        let first_turn = pos.turn[!is_home_slot(attacker) as usize].flag(td::FIRST_TURN_AFTER_KICKOFF);
        let risky = |c: &crate::geom::Coord| {
            let edge = c.y == 0 || c.y == 14 || c.x == 0 || c.x == 25;
            let attacker_half = if is_home_slot(attacker) { c.x <= 12 } else { c.x >= 13 };
            edge || (attacker_half && first_turn)
        };
        // Grab on a block action against a defender without Side Step: the risk is read from
        // the grab squares (`find_pushback_squares_grab`: every free square next to the
        // defender on the pitch; the multiple-block target squares are empty).
        let grab = pos.acting.action.is_some_and(is_block_action)
            && pos.players[attacker as usize].has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE)
            && !pos.players[defender as usize].has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE);
        if grab {
            to.neighbours().iter().filter(|c| free(c)).any(risky)
        } else {
            squares.iter().filter(|c| free(c)).any(risky)
        }
    } else {
        // All occupied: a chain push when all three are on the pitch, else no square at all.
        on_pitch == 3
    }
}

/// `PlayerAction::is_block_action`.
fn is_block_action(a: crate::enums::PlayerAction) -> bool {
    use crate::enums::PlayerAction as A;
    matches!(a, A::Block | A::ViciousVines | A::BreatheFire | A::Chainsaw | A::Stab | A::ProjectileVomit | A::Chomp)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let defender = pos.g.defender;
    let ask = match e.p[ASK_FOR_SKILL] {
        0 => find_dodge_choice(pos),
        w => w == 2,
    };
    // The hooks: Dodge, then an unused Watch Out.
    let dodging = defender != NO_SLOT && {
        let d = &pos.players[defender as usize];
        d.has_skill(SkillId::Dodge) || (d.has_skill(SkillId::WatchOut) && !pos.used[defender as usize].has(SkillId::WatchOut))
    };
    // (Class a, m37) Every path to this step published the old defender state: InitBlocking
    // publishes it whenever its sequence goes on to the block roll (its other ends jump to the
    // end label), and the multiple block publishes each target's before its BlockEvaluation.
    debug_assert!(!dodging || e.p[OLD_DEFENDER_STATE] != 0, "BlockDodge without an old defender state");
    let old = word_state(e.p[OLD_DEFENDER_STATE]);
    // `hideDialog` before the hooks.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let mut using = e.p[USING_DODGE];
    if using == 0 && dodging {
        if ask && old.has_tacklezones() {
            e.p[ASK_FOR_SKILL] = 2;
            // The skill-use question: `DialogSkillUseParameter(defender, skill, 0)`, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
            }
            return Flow::Continue;
        }
        using = old.has_tacklezones() as i16 + 1;
    }
    e.p[ASK_FOR_SKILL] = ask as i16 + 1;
    e.p[USING_DODGE] = using;
    // (F17.1) The hooks' `ReportSkillUse(defender, skill, usingDodge, AVOID_FALLING or
    // NO_TACKLEZONE)`: Dodge's, then an unused Watch Out!'s (both when he has both).
    if D::RECORDS && defender != NO_SLOT {
        use crate::report::{su, Rep};
        let use_ = if old.has_tacklezones() { su::AVOID_FALLING } else { su::NO_TACKLEZONE };
        let d = &pos.players[defender as usize];
        let hooks = [d.has_skill(SkillId::Dodge).then_some(SkillId::Dodge), (d.has_skill(SkillId::WatchOut) && !pos.used[defender as usize].has(SkillId::WatchOut)).then_some(SkillId::WatchOut)];
        for skill in hooks.into_iter().flatten() {
            ctx.dice.report(Rep::SkillUse { slot: defender, skill, used: using == 2, use_, null_skill: false });
        }
    }
    let pos = &mut ctx.pos;
    if defender != NO_SLOT {
        if using == 2 {
            if e.p[OLD_DEFENDER_STATE] != 0 {
                pos.board.set_state(defender, old);
            }
        } else if let Some(state) = pos.board.state(defender) {
            pos.board.set_state(defender, state.change_base(FALLING));
        }
    }
    // After the defender's state: Strip Ball reads it.
    init_pushback(pos, &mut ctx.dice, fx);
    Flow::Next
}

/// `handle_command`: CLIENT_USE_SKILL is the answer; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::USE_SKILL {
        // The engine runs the step again on any command; the others are not held.
        return Flow::Unported;
    }
    let before = *e;
    e.p[USING_DODGE] = (a.a != 0) as i16 + 1;
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::OldDefenderState {
        match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        }
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Dir, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BLOCKED, PRONE, STANDING};
    use crate::state::SkillSet;
    use crate::steps::pushback::square_word;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The home attacker on (10, 7) blocks the defender on (11, 7), who has `skills`.
    fn game(skills: &[SkillId]) -> (Ctx<SeededDice>, Entry) {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(10, 7));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(11, 7));
        pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE));
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        pos.players[DEF as usize].set_skills(set);
        let mut e = Entry::new(StepId::BlockDodge);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 }), Recv::Pass);
        (Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }, e)
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        assert_eq!(c.dice.calls, 0);
        (flow, out)
    }

    fn square() -> (ParamKey, i32) {
        (ParamKey::StartingPushbackSquare, square_word(Coord::new(11, 7), Dir::East, true, false, false) as i32)
    }

    /// `start_with_dodge_and_tacklezones_restores_old_state`,
    /// `start_without_dodge_sets_defender_falling`, `defaults_using_dodge_false_when_no_tacklezones`.
    #[test]
    fn dodge_is_used_without_a_question_in_the_open() {
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        assert_eq!(run(&mut c, &mut e), (Flow::Next, vec![square()]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!((e.p[USING_DODGE], e.p[ASK_FOR_SKILL]), (2, 1));
        // No Dodge: the fall.
        let (mut c, mut e) = game(&[]);
        assert_eq!(run(&mut c, &mut e), (Flow::Next, vec![square()]));
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
        assert_eq!(e.p[USING_DODGE], 0);
        // No tackle zones before the block: the fall.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        e.p[OLD_DEFENDER_STATE] = PRONE as i16;
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
        assert_eq!(e.p[USING_DODGE], 1);
        // A used Watch Out is no skill; an unused one is.
        let (mut c, mut e) = game(&[SkillId::WatchOut]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        let (mut c, mut e) = game(&[SkillId::WatchOut]);
        c.pos.used[DEF as usize].insert(SkillId::WatchOut);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
    }

    /// `find_dodge_choice`: the chain push, the edge of the pitch and the attacker's half in
    /// his first turn ask the coach; his answer decides.
    #[test]
    fn a_critical_push_asks_the_coach() {
        // A chain push: all three squares behind the defender hold a player.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        for (i, y) in [6, 7, 8].into_iter().enumerate() {
            c.pos.board.set_coord(41 + i as Slot, Coord::new(12, y));
            c.pos.board.set_state(41 + i as Slot, PState(STANDING));
        }
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_DODGE], e.p[ASK_FOR_SKILL]), (0, 2));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(FALLING | BIT_ACTIVE)));
        assert_eq!((e.p[USING_DODGE], e.p[ASK_FOR_SKILL]), (1, 2));
        // One free square: no chain push, no question.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        for (i, y) in [6, 8].into_iter().enumerate() {
            c.pos.board.set_coord(41 + i as Slot, Coord::new(12, y));
            c.pos.board.set_state(41 + i as Slot, PState(STANDING));
        }
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        // The attacker's half in his first turn after the kick-off.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        c.pos.turn[0].set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        // The other team's flag does not count.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        c.pos.turn[1].set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        // The edge of the pitch.
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        c.pos.board.set_coord(ATT, Coord::new(10, 1));
        c.pos.board.set_coord(DEF, Coord::new(11, 1));
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        // A defender without the skill is never asked.
        let (mut c, mut e) = game(&[]);
        c.pos.turn[0].set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(e.p[ASK_FOR_SKILL], 2);
    }

    /// engine: step_block_dodge.rs `is_critical_push` with `use_grab`: Grab on a block action
    /// against a defender without Side Step reads the risk from the free squares next to the
    /// defender (here one in the attacker's half in his first turn after the kick-off), not
    /// from the three behind him; not on a blitz, not against Side Step.
    #[test]
    fn grab_reads_the_risk_from_the_grab_squares() {
        for (action, sidestep, grab, want) in [
            (PlayerAction::Block, false, false, Flow::Next),
            (PlayerAction::Block, false, true, Flow::Continue),
            (PlayerAction::Blitz, false, true, Flow::Next),
            (PlayerAction::Block, true, true, Flow::Next),
        ] {
            let (mut c, mut e) = game(if sidestep { &[SkillId::Dodge, SkillId::Sidestep] } else { &[SkillId::Dodge] });
            assert_eq!(c.pos.players[DEF as usize].has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE), sidestep);
            c.pos.acting.action = Some(action);
            c.pos.board.set_coord(ATT, Coord::new(11, 7));
            c.pos.board.set_coord(DEF, Coord::new(12, 7));
            c.pos.turn[0].set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
            if grab {
                let mut set = SkillSet::EMPTY;
                set.insert(SkillId::Grab);
                c.pos.players[ATT as usize].set_skills(set);
            }
            assert_eq!(run(&mut c, &mut e).0, want, "{action:?} {sidestep} {grab}");
        }
    }

    /// Another command is not held.
    #[test]
    fn the_unported_branches_change_nothing() {
        let (mut c, mut e) = game(&[SkillId::Dodge]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
    }
}
