//! bb2025 `StepUnchannelledFury`: `ffb-engine/src/step/mixed/step_unchannelled_fury.rs` with
//! `skill_behaviour/bb2025/unchannelled_fury_behaviour.rs`.
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Unchannelled Fury, already rolled this activation), the roll (one d6; 2+ on a blitz or block
//! action, else 4+), and the failed roll when the engine can offer no re-roll and no Fury of
//! the Blood God choice: the action is cancelled, the step goes to its failure label and
//! publishes END_PLAYER_ACTION.
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits with the re-rolled action
//! and the team re-roll as source; a decline clears the source; an accept uses the source (the
//! team re-roll, with the Loner roll) and, when that works, rolls again; the second roll is
//! final.
//!
//! The Fury of the Blood God skill-use dialog (12-26): a failed roll with no offer on a block
//! action, or a declined / failed re-roll on BLOCK itself, of a player with an unused Fury of the
//! Blood God: the step waits; the answer (`command`) is played at once, so `status` never rests
//! in a waiting step (`UNSET`).
//!
//! Unported: a failed first roll whose offer `reroll::offer` does not decide, a command other
//! than the three answers.
//!
//! Payload: the failure label; the re-roll state ([`RR`]).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PRONE, STANDING};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, td, Position};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE), reroll::action_field(RR, 0), reroll::source_field(RR, 0)];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets, and the answer to the Fury of the
/// Blood God dialog (set only while the step waits on it).
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "status"];

/// `TurnMode::check_negatraits`.
fn check_negatraits(m: TurnMode) -> bool {
    !matches!(
        m,
        TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::DumpOffPassBlock
            | TurnMode::BombHome
            | TurnMode::BombHomeBlitz
            | TurnMode::BombAway
            | TurnMode::BombAwayBlitz
    )
}

/// `PlayerAction::is_block_action`.
fn is_block_action(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Block
            | PlayerAction::ViciousVines
            | PlayerAction::BreatheFire
            | PlayerAction::Chainsaw
            | PlayerAction::Stab
            | PlayerAction::ProjectileVomit
            | PlayerAction::Chomp
    )
}

/// `good_conditions_for_uf`: BLITZ_MOVE, kicking a downed player, BLITZ, a block action,
/// MULTIPLE_BLOCK, STAND_UP_BLITZ.
pub(crate) fn good_conditions(a: Option<PlayerAction>) -> bool {
    match a {
        Some(a) => {
            matches!(
                a,
                PlayerAction::BlitzMove
                    | PlayerAction::KickEmBlitz
                    | PlayerAction::KickEmBlock
                    | PlayerAction::Blitz
                    | PlayerAction::MultipleBlock
                    | PlayerAction::StandUpBlitz
            ) || is_block_action(a)
        }
        None => false,
    }
}

/// `cancel_unchannelled_fury_action` (bb2025): as Bone Head's, but STAND_UP_BLITZ keeps the
/// blitz, and the player ends standing (prone when standing up), inactive and not confused.
fn cancel_player_action(pos: &mut Position) {
    let slot = pos.acting.slot;
    let used = match pos.acting.action {
        Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => td::BLITZ_USED,
        Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => td::KTM_USED,
        Some(PlayerAction::Pass | PlayerAction::PassMove) => td::PASS_USED,
        Some(PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => td::TTM_USED,
        Some(PlayerAction::HandOver | PlayerAction::HandOverMove) => td::HAND_OVER_USED,
        Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
            if pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                0
            } else {
                td::FOUL_USED
            }
        }
        Some(PlayerAction::SecureTheBall) => td::SECURE_THE_BALL_USED,
        Some(PlayerAction::Punt | PlayerAction::PuntMove) => td::PUNT_USED,
        _ => 0,
    };
    if used == td::BLITZ_USED {
        pos.set_blitz_used(true);
    } else if used != 0 {
        pos.active_turn().set_flag(used, true);
    }
    if let Some(state) = pos.board.state(slot) {
        let base = if pos.acting.flag(ap::STANDING_UP) { PRONE } else { STANDING };
        pos.board.set_state(slot, state.change_base(base).change_active(false));
    }
    pos.g.pass_coordinate = Coord::NONE;
    // `targetSelectionState.failed()`
    pos.fail_target();
}

/// `has_unused_fury_of_blood_god`: unused in the player's own set and in the activation's.
fn unused_fury(pos: &Position) -> bool {
    let player = &pos.players[pos.acting.slot as usize];
    player.has_skill(SkillId::FuryOfTheBloodGod)
        && !pos.used[pos.acting.slot as usize].has(SkillId::FuryOfTheBloodGod)
        && !pos.acting.used_skills.has(SkillId::FuryOfTheBloodGod)
}

/// (m37 r10) The dialog of a waiting step (the legal list's dialog rule): `true` the re-roll
/// dialog (the re-rolled action UNCHANNELLED_FURY with a source and the offer still open, as
/// `go_for_it::dialog` reads it), `false` the Fury of the Blood God skill-use dialog. The step
/// waits only at those two: after a declined or spent re-roll, or with none offered, it waits
/// on the Fury dialog alone (star oracle: 8 agent misses, the skill's use not listed).
/// The step's own mark ([`PH_FURY`]) tells them apart: after an accepted re-roll that failed
/// again the re-roll state still reads UNCHANNELLED_FURY with the team re-roll.
pub fn re_roll_dialog(_pos: &Position, e: &Entry) -> bool {
    e.phase & PH_FURY == 0
}

/// (m37 r10) `Entry::phase`: the step waits at the Fury of the Blood God dialog (set when it
/// asks; the bridge loads it from the engine's prompt, a skill-use prompt, and compares it).
pub const PH_FURY: u8 = 1 << 0;

/// The failed roll: the action is cancelled, the failure label.
fn fail(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    cancel_player_action(pos);
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    // The two `status` branches (the dialog's answer) come here in the engine; a step with a
    // status is not entered.
    if !pos.players[slot as usize].has_skill(SkillId::UnchannelledFury) {
        return Flow::Next;
    }
    let answered = reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::UNCHANNELLED_FURY);
    match answered {
        // The declined or failed re-roll asks for Fury of the Blood God on BLOCK alone.
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            if unused_fury(pos) && pos.acting.action == Some(PlayerAction::Block) {
                // The Fury of the Blood God dialog (12-26), the timer stopped.
                e.phase |= PH_FURY;
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                }
                return Flow::Continue;
            }
            return fail(pos, e, fx);
        }
        Answered::ReRoll => {}
        // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
        Answered::First => {
            if pos.acting.used_skills.has(SkillId::UnchannelledFury) {
                return Flow::Next;
            }
        }
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    let action = pos.acting.action;
    // `minimum_roll_confusion`
    let minimum = if good_conditions(action) { 2 } else { 4 };
    let successful = reroll::skill_roll_successful(roll, minimum);
    pos.acting.used_skills.insert(SkillId::UnchannelledFury);
    if D::RECORDS {
        let re_rolled = answered == Answered::ReRoll;
        ctx.dice.report(crate::report::Rep::ConfusionRoll { slot, ok: successful, roll: roll as i8, minimum: minimum as i8, re_rolled, skill: SkillId::UnchannelledFury });
    }
    if successful {
        return Flow::Next;
    }
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[RR], 0, action::UNCHANNELLED_FURY) {
        Offer::Asked => return Flow::Continue,
        // (a): Unknown is never produced since m37 (every offer is decided).
        o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
    }
    // `has_unused_fury_of_blood_god` on a block action: the skill-use dialog.
    if unused_fury(pos) && action.is_some_and(is_block_action) {
        // The Fury of the Blood God dialog (12-26), the timer stopped.
        e.phase |= PH_FURY;
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
        }
        return Flow::Continue;
    }
    fail(pos, e, fx)
}

/// `handle_command`: a declined offer clears the source; the step runs again. The answer to
/// the Fury of the Blood God dialog (12-26) sets `status`, which `execute_step` reads first
/// (after the turn-mode and acting-player checks): used, the skill is marked used and
/// ALLOW_SECOND_BLOCK_ACTION goes out, the next step; declined, the failed roll's end. The status
/// never rests in a waiting step.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == crate::rules::act::USE_SKILL && a.b == SkillId::FuryOfTheBloodGod as i16 {
        // `ReportSkillUse(acting, the skill, used, PERFORM_SECOND_TWO_BLOCKS)`, in
        // `handle_command` before the step runs again.
        if D::RECORDS {
            use crate::report::{su, Rep};
            let slot = ctx.pos.acting.slot;
            ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::FuryOfTheBloodGod, used: a.a != 0, use_: su::PERFORM_SECOND_TWO_BLOCKS, null_skill: false });
        }
        let pos = &mut ctx.pos;
        let slot = pos.acting.slot;
        if !check_negatraits(pos.g.turn_mode) || slot == NO_SLOT {
            return Flow::Next;
        }
        if a.a != 0 {
            reroll::mark_skill_used(pos, slot, SkillId::FuryOfTheBloodGod);
            fx.publish(ParamKey::AllowSecondBlockAction, 1);
            return Flow::Next;
        }
        return fail(pos, e, fx);
    }
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: GOTO_LABEL_ON_FAILURE is stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::pstate::{PState, BIT_ACTIVE};
    use crate::reroll::source;
    use crate::rules::act;
    use crate::state::SkillSet;

    const STEP: StepId = StepId::UnchannelledFury;
    const SKILL: SkillId = SkillId::UnchannelledFury;
    const P: u8 = 3;

    /// The dice of a test: the listed rolls, in order. A roll the test did not list panics.
    struct Fixed {
        rolls: &'static [i32],
        n: usize,
    }

    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            let r = self.rolls[self.n];
            self.n += 1;
            r
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.n as u64
        }
    }

    /// The step under test over two waiting steps, the lower one labelled END_SELECTING. They
    /// record the parameters that reach them.
    struct T;
    struct C {
        c: Ctx<Fixed>,
        got: Vec<(Label, Param)>,
    }

    impl Steps for T {
        type Ctx = C;
        type Action = Action;
        fn ported(_step: StepId) -> bool {
            true
        }
        fn start(c: &mut C, e: &mut Entry, fx: &mut Fx) -> Flow {
            if e.step == STEP {
                super::start(&mut c.c, e, fx)
            } else {
                Flow::Continue
            }
        }
        fn command(c: &mut C, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
            if e.step == STEP {
                super::command(&mut c.c, e, a, fx)
            } else {
                Flow::Next
            }
        }
        fn set_param(c: &mut C, e: &mut Entry, p: &Param) -> Recv {
            if e.step == STEP {
                super::set_param(e, p)
            } else {
                c.got.push((e.label, *p));
                Recv::Pass
            }
        }
        fn on_push(_c: &mut C, _seq: &[Entry]) {}
        fn finished(_c: &C) -> bool {
            false
        }
    }

    /// A standing, active player `P` with the skill at (5,5), acting with `action`, in a
    /// regular home turn whose team re-roll was used (so no re-roll can be offered).
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        pos.turn[0].set_flag(td::REROLL_USED, true);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(STEP);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        e
    }

    fn drive(c: Ctx<Fixed>) -> (Halt, Label, C) {
        let (halt, label, c, _) = drive_answer(c, None);
        (halt, label, c)
    }

    /// [`drive`], and with `answer` the step must wait with the re-roll offer, which is then
    /// answered with that action kind. Also the step the machine stands at.
    fn drive_answer(c: Ctx<Fixed>, answer: Option<u8>) -> (Halt, Label, C, StepId) {
        let mut m: Machine<Action> = Machine::new();
        let seq = [entry(), Entry::new(StepId::NoOp), Entry::labelled(StepId::NoOp, Label::END_SELECTING)];
        assert!(m.stack.push_sequence(&seq));
        let mut c = C { c, got: Vec::new() };
        let mut fx = Fx::new();
        let mut halt = m.run::<T>(&mut c, &mut fx);
        if let Some(kind) = answer {
            assert_eq!(halt, Halt::Decision);
            let e = *m.current().unwrap();
            assert_eq!(e.step, STEP);
            assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
            assert_ne!(reroll::action_of(e.p[RR], 0), action::NONE);
            halt = m.apply::<T>(&mut c, Action::new(kind, 0, 0), &mut fx);
        }
        let (label, step) = m.current().map(|e| (e.label, e.step)).unwrap_or((Label::None, StepId::NoOp));
        (halt, label, c, step)
    }

    /// A regular home turn with `rerolls` team re-rolls and none used.
    fn with_bank(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut c = ctx(rolls, PlayerAction::Move);
        c.pos.turn[0].flags = 0;
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    const PASSED: (Halt, Label) = (Halt::Decision, Label::None);
    const FAILED: (Halt, Label) = (Halt::Decision, Label::END_SELECTING);

    fn outcome(c: Ctx<Fixed>) -> (Halt, Label) {
        let (halt, label, _) = drive(c);
        (halt, label)
    }

    fn with_fury(c: &mut Ctx<Fixed>) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::FuryOfTheBloodGod);
        c.pos.players[P as usize].set_skills(skills);
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), PASSED);
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.c.pos.acting.used_skills.is_empty());
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(outcome(c), PASSED);
    }

    #[test]
    fn turn_modes_without_negative_traits_skip_the_roll() {
        for mode in [
            TurnMode::KickoffReturn,
            TurnMode::PassBlock,
            TurnMode::DumpOffPassBlock,
            TurnMode::BombHome,
            TurnMode::BombHomeBlitz,
            TurnMode::BombAway,
            TurnMode::BombAwayBlitz,
        ] {
            let mut c = ctx(&[], PlayerAction::Move);
            c.pos.g.turn_mode = mode;
            assert_eq!(outcome(c), PASSED, "{mode:?}");
        }
    }

    #[test]
    fn a_skill_used_this_activation_is_not_rolled_again() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        assert_eq!(outcome(c), PASSED);
    }

    /// 2+ on a blitz or block action, 4+ on anything else.
    #[test]
    fn the_target_follows_the_action() {
        for action in [
            PlayerAction::BlitzMove,
            PlayerAction::KickEmBlitz,
            PlayerAction::KickEmBlock,
            PlayerAction::Blitz,
            PlayerAction::Block,
            PlayerAction::ViciousVines,
            PlayerAction::BreatheFire,
            PlayerAction::Chainsaw,
            PlayerAction::Stab,
            PlayerAction::ProjectileVomit,
            PlayerAction::Chomp,
            PlayerAction::MultipleBlock,
            PlayerAction::StandUpBlitz,
        ] {
            assert_eq!(outcome(ctx(&[2], action)), PASSED, "{action:?}");
            assert_eq!(outcome(ctx(&[1], action)), FAILED, "{action:?}");
        }
        for action in [PlayerAction::Move, PlayerAction::Pass, PlayerAction::Foul, PlayerAction::StandUp] {
            assert_eq!(outcome(ctx(&[3], action)), FAILED, "{action:?}");
            assert_eq!(outcome(ctx(&[4], action)), PASSED, "{action:?}");
            assert_eq!(outcome(ctx(&[6], action)), PASSED, "{action:?}");
        }
    }

    #[test]
    fn a_passed_roll_marks_the_skill_on_the_acting_player() {
        let (_, _, c) = drive(ctx(&[4], PlayerAction::Move));
        assert!(c.c.pos.acting.used_skills.has(SKILL));
        assert!(c.c.pos.used[P as usize].is_empty());
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// A failed roll with nothing to offer: standing, inactive, not confused; the failure label;
    /// END_PLAYER_ACTION published.
    #[test]
    fn a_failed_roll_cancels_the_action() {
        let mut c = ctx(&[3], PlayerAction::Move);
        c.pos.g.pass_coordinate = Coord::new(9, 9);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), FAILED);
        let p = Param { key: ParamKey::EndPlayerAction, v: 1 };
        assert_eq!(c.got, [(Label::None, p), (Label::END_SELECTING, p)]);
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING)));
        assert_eq!(c.c.pos.g.pass_coordinate, Coord::NONE);
        assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED);
        // Standing up: back to prone, inactive.
        let mut c = ctx(&[3], PlayerAction::Move);
        c.pos.board.set_state(P, PState(crate::pstate::MOVING | BIT_ACTIVE));
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        let (_, label, c) = drive(c);
        assert_eq!(label, Label::END_SELECTING);
        assert_eq!(c.c.pos.board.state(P), Some(PState(PRONE)));
    }

    /// The action of the turn is spent; STAND_UP_BLITZ is not in the engine's list.
    #[test]
    fn a_failed_roll_spends_the_action_of_the_turn() {
        for (action, bit) in [
            (PlayerAction::Blitz, td::BLITZ_USED),
            (PlayerAction::BlitzMove, td::BLITZ_USED),
            (PlayerAction::KickEmBlitz, td::BLITZ_USED),
            (PlayerAction::StandUpBlitz, 0),
            (PlayerAction::KickTeamMateMove, td::KTM_USED),
            (PlayerAction::PassMove, td::PASS_USED),
            (PlayerAction::ThrowTeamMateMove, td::TTM_USED),
            (PlayerAction::HandOverMove, td::HAND_OVER_USED),
            (PlayerAction::FoulMove, td::FOUL_USED),
            (PlayerAction::SecureTheBall, td::SECURE_THE_BALL_USED),
            (PlayerAction::PuntMove, td::PUNT_USED),
            (PlayerAction::Block, 0),
        ] {
            let (halt, label, c) = drive(ctx(&[1], action));
            assert_eq!((halt, label), FAILED, "{action:?}");
            assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED | bit, "{action:?}");
        }
    }

    /// The answer to the Fury of the Blood God dialog, after a failed roll on `action`.
    fn fury_answer(action: PlayerAction, used: bool) -> (Halt, Label, C) {
        let mut c = ctx(&[1], action);
        with_fury(&mut c);
        let mut m: Machine<Action> = Machine::new();
        let seq = [entry(), Entry::new(StepId::NoOp), Entry::labelled(StepId::NoOp, Label::END_SELECTING)];
        assert!(m.stack.push_sequence(&seq));
        let mut c = C { c, got: Vec::new() };
        let mut fx = Fx::new();
        assert_eq!(m.run::<T>(&mut c, &mut fx), Halt::Decision);
        assert_eq!(m.current().unwrap().step, STEP);
        let halt = m.apply::<T>(&mut c, Action::new(act::USE_SKILL, used as i16, SkillId::FuryOfTheBloodGod as i16), &mut fx);
        let label = m.current().map_or(Label::None, |e| e.label);
        (halt, label, c)
    }

    /// `fury_of_the_blood_god_yes_*` / `_no_*`: an unused Fury of the Blood God on a block
    /// action opens the dialog (the step waits); used, the skill is marked used (once per game:
    /// the player's set too) and ALLOW_SECOND_BLOCK_ACTION goes out; declined, the action is
    /// cancelled. Used, or on another action, no dialog.
    #[test]
    fn fury_of_the_blood_god_on_a_block_asks() {
        for action in [PlayerAction::Block, PlayerAction::Stab] {
            let (halt, label, c) = fury_answer(action, true);
            assert_eq!((halt, label), PASSED, "{action:?}");
            let p = Param { key: ParamKey::AllowSecondBlockAction, v: 1 };
            assert_eq!(c.got, [(Label::None, p), (Label::END_SELECTING, p)]);
            assert!(c.c.pos.acting.used_skills.has(SkillId::FuryOfTheBloodGod));
            assert!(c.c.pos.used[P as usize].has(SkillId::FuryOfTheBloodGod));
            assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
            let (halt, label, c) = fury_answer(action, false);
            assert_eq!((halt, label), FAILED, "{action:?}");
            assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING)));
        }
        // A passed roll never asks.
        let mut c = ctx(&[2], PlayerAction::Block);
        with_fury(&mut c);
        assert_eq!(outcome(c), PASSED);
        // Not a block action.
        let mut c = ctx(&[1], PlayerAction::Blitz);
        with_fury(&mut c);
        assert_eq!(outcome(c), FAILED);
        // Used earlier in the game, or this activation.
        let mut c = ctx(&[1], PlayerAction::Block);
        with_fury(&mut c);
        c.pos.used[P as usize].insert(SkillId::FuryOfTheBloodGod);
        assert_eq!(outcome(c), FAILED);
        let mut c = ctx(&[1], PlayerAction::Block);
        with_fury(&mut c);
        c.pos.acting.used_skills.insert(SkillId::FuryOfTheBloodGod);
        assert_eq!(outcome(c), FAILED);
    }

    /// (m37 r10) The two dialogs told apart ([`re_roll_dialog`]): the re-roll offer of a failed
    /// block roll, then, the re-roll accepted (two team re-rolls, one left) and failed again,
    /// the Fury of the Blood God dialog, although the re-roll state still reads
    /// UNCHANNELLED_FURY with the team re-roll and an offer is still open (star oracle: eight
    /// agent misses). The Loner-less re-roll spends one of the two.
    #[test]
    fn the_fury_dialog_after_a_spent_re_roll_is_told_from_the_re_roll_offer() {
        let mut c = with_bank(&[1, 1], 2);
        c.pos.acting.action = Some(PlayerAction::Block);
        with_fury(&mut c);
        let mut m: Machine<Action> = Machine::new();
        let seq = [entry(), Entry::new(StepId::NoOp), Entry::labelled(StepId::NoOp, Label::END_SELECTING)];
        assert!(m.stack.push_sequence(&seq));
        let mut c = C { c, got: Vec::new() };
        let mut fx = Fx::new();
        assert_eq!(m.run::<T>(&mut c, &mut fx), Halt::Decision);
        let e = *m.current().unwrap();
        assert!(re_roll_dialog(&c.c.pos, &e));
        assert_eq!(m.apply::<T>(&mut c, Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Halt::Decision);
        let e = *m.current().unwrap();
        assert_eq!((e.step, c.c.dice.n, c.c.pos.turn[0].rerolls), (STEP, 2, 1));
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::UNCHANNELLED_FURY, source::TEAM));
        assert_eq!(reroll::offer(&c.c.pos, action::UNCHANNELLED_FURY, false), Offer::Asked);
        assert!(!re_roll_dialog(&c.c.pos, &e));
    }

    /// A failed roll with a team re-roll waits; the die was rolled, the player not touched
    /// yet. A decline cancels the action and spends nothing.
    #[test]
    fn a_declined_re_roll_cancels_the_action() {
        let (halt, label, c, step) = drive_answer(with_bank(&[3], 2), None);
        assert_eq!((halt, label, step), (Halt::Decision, Label::None, STEP));
        assert_eq!(c.c.dice.n, 1);
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        let (halt, label, c, _) = drive_answer(with_bank(&[3], 2), Some(act::DECLINE_RE_ROLL));
        assert_eq!((halt, label), FAILED);
        assert_eq!(c.got.len(), 2);
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING)));
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (2, 1));
    }

    /// An accepted team re-roll takes one from the bank and rolls again; a second failure is
    /// final (no second offer).
    #[test]
    fn an_accepted_re_roll_rolls_again() {
        let (halt, label, c, step) = drive_answer(with_bank(&[3, 4], 2), Some(act::USE_RE_ROLL));
        assert_eq!((halt, label, step), (Halt::Decision, Label::None, StepId::NoOp));
        assert!(c.got.is_empty());
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (1, 2));
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        let (halt, label, c, _) = drive_answer(with_bank(&[3, 3], 2), Some(act::USE_RE_ROLL));
        assert_eq!((halt, label), FAILED);
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (1, 2));
        // An empty bank with a mascot: the offer comes, the team re-roll does not work, no die.
        let mut c = with_bank(&[3], 0);
        c.pos.turn[0].inducements = crate::state::ind::MASCOT;
        let (halt, label, c, _) = drive_answer(c, Some(act::USE_RE_ROLL));
        assert_eq!((halt, label), FAILED);
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (0, 1));
    }

    /// An acting player who is not on the playing team: no team re-roll is his
    /// (`re_roll_offer`), so no offer with both banks full; any other command at an offer is
    /// unported.
    #[test]
    fn an_undecided_offer_is_unported() {
        let mut c = ctx(&[3], PlayerAction::Move);
        c.pos.g.home_playing = false;
        c.pos.turn[0].rerolls = 2;
        c.pos.turn[1].rerolls = 2;
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), FAILED);
        assert_eq!(c.c.dice.n, 1);
        assert_eq!(drive_answer(with_bank(&[3], 2), Some(act::END_TURN)).0, Halt::Unported(STEP));
    }

    #[test]
    fn only_the_failure_label_is_stored() {
        let mut e = entry();
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_SELECTING as i16);
        let before = e;
        for key in [ParamKey::EndPlayerAction, ParamKey::AllowSecondBlockAction, ParamKey::BlockDefenderId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
