//! bb2025 `StepBloodLust`: `ffb-engine/src/step/bb2025/shared/step_blood_lust.rs` with the hook
//! `skill_behaviour/bb2025/blood_lust_behaviour.rs`.
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Blood Lust, already rolled this activation): the next step runs and nothing changes. And
//! the roll that succeeds: the target selection is committed, one D6 against `max(2, value of
//! the skill - 1 on a blitz or block action)` (`PlayerData::blood_lust`), the skill is used
//! for this activation, the next step runs.
//!
//! The failed roll: the re-roll offer (`reroll::offer`; the step waits with the status
//! WAITING_FOR_RE_ROLL; accepted, the team re-roll is spent and the die rolled again; declined
//! or not available, the failure stands), then the player suffers Blood Lust and either the
//! action-change dialog is raised (the actions of `shows_action_dialog`; the step waits with
//! the status WAIT_FOR_ACTION_CHANGE) or the failure branch runs: the discard of the first
//! path is owed (`owe_move_stack_discard`), MOVE_STACK empty and a held BLOOD_LUST_ACTION are
//! published, and the step goes to its failure label (the next step without one). The answer
//! "keep the action" to the dialog: a stand-up publishes its action for dispatch, any other
//! action MOVE_STACK empty with the discard owed; BLOOD_LUST_ACTION is published; a passing
//! action (or a held blood-lust action) goes to the failure label, else the next step. The
//! answer "change the action": the declared action's alternate (`get_alternate_action`) becomes
//! the blood-lust action, then the same, without the discard.
//!
//! Unported, each at its branch: an offer `reroll::offer` does not decide (a pass-block or
//! bomb turn mode never gets here; an unused Pro), a re-roll source other than the team
//! re-roll, every other command.
//!
//! Payload: the failure label (none = the engine's `None`, which goes to the next step), the
//! BLOOD_LUST_ACTION as discriminant + 1 (0 = none), the re-roll state with the status.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::reroll::{self, action, skill_roll_successful, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::{Field, FieldKind, NONE};

pub const GOTO_ON_FAILURE: usize = 0;
/// `bloodlust_action`: the `PlayerAction` discriminant + 1; 0 = none.
pub const ACTION: usize = 1;

/// `playerAction` is held as discriminant + 1, so the loader must add 1 (0 when absent).
/// Bits 0 to 7: the re-roll state (`reroll` payload convention, shift 0). Bits 8 to 10: the
/// status ([`STATUS_NAMES`] index + 1, 0 = none).
pub const RR: usize = 2;
const STATUS_SHIFT: u8 = 8;
const STATUS_MASK: i16 = 7 << STATUS_SHIFT;
pub const WAITING_FOR_RE_ROLL: i16 = 1;
pub const WAIT_FOR_ACTION_CHANGE: i16 = 2;

/// The engine's `BloodLustStatus` names, in the order of the status values.
pub const STATUS_NAMES: &[&str] = &["WAITING_FOR_RE_ROLL", "WAIT_FOR_ACTION_CHANGE", "SUCCESS", "FAILURE"];

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("playerAction", ACTION, FieldKind::PlayerAction, 0).plus_one(),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
    Field::new("status", RR, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 3),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

fn status(e: &Entry) -> i16 {
    (e.p[RR] & STATUS_MASK) >> STATUS_SHIFT
}

fn set_status(e: &mut Entry, v: i16) {
    e.p[RR] = e.p[RR] & !STATUS_MASK | v << STATUS_SHIFT;
}

/// `shows_action_dialog` (Java bb2025 :114-116).
fn shows_action_dialog(a: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(
        a,
        ViciousVines | Block | Pass | HandOver | ThrowBomb | ThrowTeamMate | KickTeamMate | Foul | StandUp | StandUpBlitz
            | MultipleBlock | SecureTheBall | Punt
    )
}

/// `get_alternate_action`: the action the dialog's "change" turns the declared one into.
fn alternate_action(a: PlayerAction) -> PlayerAction {
    use PlayerAction::*;
    match a {
        Pass => PassMove,
        HandOver => HandOverMove,
        Foul => FoulMove,
        StandUpBlitz => BlitzSelect,
        ThrowTeamMate => ThrowTeamMateMove,
        KickTeamMate => KickTeamMateMove,
        _ => Move,
    }
}

/// `PlayerAction::is_passing`.
fn is_passing(a: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(a, Pass | DumpOff | HandOver | HailMaryPass | ThrowBomb | HailMaryBomb)
}

/// `owe_move_stack_discard`.
fn owe_move_stack_discard(pos: &mut Position) {
    if pos.acting.flag(ap::MOVE_STACK_AT_SELECTION) {
        pos.acting.set_flag(ap::MOVE_STACK_AT_SELECTION, false);
        return;
    }
    if !pos.acting.flag(ap::HAS_MOVED) && !matches!(pos.acting.action, Some(PlayerAction::Gaze | PlayerAction::RemoveConfusion)) {
        pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, true);
    }
}

fn label_or_next(e: &Entry, goto: bool) -> Flow {
    if goto && e.p[GOTO_ON_FAILURE] != Label::None as i16 {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
    } else {
        Flow::Next
    }
}

/// The answer to the action-change dialog (the engine looks at the status before anything
/// else): the declared action is kept. A changed action is not ported (`command`).
fn action_kept(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    let action = pos.acting.action;
    if action.is_some_and(|a| matches!(a, PlayerAction::StandUp | PlayerAction::StandUpBlitz)) {
        fx.publish(ParamKey::DispatchPlayerAction, action.map_or(NONE as i32, |a| a as i32));
    } else {
        fx.publish(ParamKey::MoveStack, 0);
        if e.p[ACTION] == 0 {
            owe_move_stack_discard(pos);
        }
    }
    fx.publish(ParamKey::BloodLustAction, if e.p[ACTION] == 0 { NONE as i32 } else { e.p[ACTION] as i32 - 1 });
    label_or_next(e, e.p[ACTION] != 0 || action.is_some_and(is_passing))
}

/// `fail_blood_lust`.
fn fail(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    owe_move_stack_discard(pos);
    fx.publish(ParamKey::MoveStack, 0);
    if e.p[ACTION] != 0 {
        fx.publish(ParamKey::BloodLustAction, e.p[ACTION] as i32 - 1);
    }
    label_or_next(e, true)
}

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

/// `start` (`execute_step`): the hook of `BloodLustBehaviour`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if status(e) == WAIT_FOR_ACTION_CHANGE {
        return action_kept(&mut ctx.pos, e, fx);
    }
    if !check_negatraits(ctx.pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let re_rolled = reroll::action_of(e.p[RR], 0) == action::BLOOD_LUST;
    let mut failure = false;
    let do_roll = if re_rolled {
        let used = match reroll::source_of(e.p[RR], 0) {
            source::NONE => false,
            // (a): `use_team` is total since m37.
            source::TEAM => {
                let used = reroll::use_team(&mut ctx.pos, &mut ctx.dice, slot);
                debug_assert!(used.is_some(), "use_team undecided");
                used.unwrap_or(false)
            }
            // (a) The step records the team re-roll as its only source.
            _ => {
                debug_assert!(false, "a Blood Lust re-roll from another source");
                return Flow::Unported;
            }
        };
        if !used {
            failure = true;
            ctx.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        }
        used
    } else {
        // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
        ctx.pos.players[slot as usize].has_skill(SkillId::BloodLust) && !ctx.pos.acting.used_skills.has(SkillId::BloodLust)
    };
    let pos = &mut ctx.pos;
    if do_roll {
        pos.commit_target();
        let good_conditions = pos.acting.action.is_some_and(|a| {
            matches!(
                a,
                PlayerAction::BlitzMove
                    | PlayerAction::KickEmBlitz
                    | PlayerAction::KickEmBlock
                    | PlayerAction::Blitz
                    | PlayerAction::Block
                    | PlayerAction::ViciousVines
                    | PlayerAction::BreatheFire
                    | PlayerAction::Chainsaw
                    | PlayerAction::Stab
                    | PlayerAction::ProjectileVomit
                    | PlayerAction::Chomp
                    | PlayerAction::MultipleBlock
                    | PlayerAction::StandUpBlitz
            )
        });
        let roll = ctx.dice.d6(RollKind::Other);
        // `minimum_roll_blood_lust_with`
        let minimum = (pos.players[slot as usize].blood_lust as i32 - good_conditions as i32).max(2);
        pos.acting.used_skills.insert(SkillId::BloodLust);
        let ok = skill_roll_successful(roll, minimum);
        // `ReportBloodLustRoll(player, successful, roll, minimum, reRolled, [])` (the engine adds
        // it after the re-roll question, which reports nothing).
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::BloodLustRoll { slot, ok, roll: roll as i8, minimum: minimum as i8, re_rolled });
        }
        if !ok {
            failure = true;
            if !re_rolled {
                match reroll::offer(pos, action::BLOOD_LUST, false) {
                    Offer::Asked => {
                        reroll::set_action(&mut e.p[RR], 0, action::BLOOD_LUST);
                        reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                        set_status(e, WAITING_FOR_RE_ROLL);
                        if D::RECORDS {
                            crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                        }
                        return Flow::Continue;
                    }
                    // (a): Unknown is never produced since m37 (every offer is decided).
                    o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
                }
            }
            pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        }
    }
    if !failure {
        // Status SUCCESS, next step.
        return Flow::Next;
    }
    if pos.acting.action.is_some_and(shows_action_dialog) {
        set_status(e, WAIT_FOR_ACTION_CHANGE);
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BLOODLUST_ACTION, false);
        }
        return Flow::Continue;
    }
    fail(pos, e, fx)
}

/// `handle_command`: a declined re-roll clears the source; the answer to the action-change
/// dialog (a change stores the alternate action); the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match (status(e), a.kind) {
        (WAITING_FOR_RE_ROLL, act::DECLINE_RE_ROLL) => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        (WAITING_FOR_RE_ROLL, act::USE_RE_ROLL) => {}
        (WAIT_FOR_ACTION_CHANGE, act::BLOODLUST_ACTION) => {
            // `change`: the alternate action of the declared one becomes the blood-lust action.
            if a.a != 0 {
                if let Some(current) = ctx.pos.acting.action {
                    e.p[ACTION] = alternate_action(current) as i16 + 1;
                }
            }
        }
        _ => return Flow::Unported,
    }
    start(ctx, e, fx)
}

/// `set_parameter`: GOTO_LABEL_ON_FAILURE and BLOOD_LUST_ACTION are stored; nothing is
/// consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::BloodLustAction => e.p[ACTION] = if p.v == NONE as i32 { 0 } else { p.v as i16 + 1 },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const P: u8 = 3;

    /// A standing, active vampire `P` at (5,5), acting with a MOVE in a regular home turn.
    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BloodLust);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.home_playing = true;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut e = Entry::new(StepId::BloodLust);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        let before = e;
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, before);
        flow
    }

    fn unchanged(c: &Ctx<SeededDice>) {
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting.used_skills.is_empty());
        assert_eq!(c.pos.acting.flags, 0);
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx();
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c), Flow::Next);
        unchanged(&c);
        let mut c = ctx();
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
        unchanged(&c);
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
            let mut c = ctx();
            c.pos.g.turn_mode = mode;
            assert_eq!(run(&mut c), Flow::Next, "{mode:?}");
            unchanged(&c);
        }
    }

    /// Rolled once per activation.
    #[test]
    fn a_skill_used_this_activation_is_not_rolled_again() {
        let mut c = ctx();
        c.pos.acting.used_skills.insert(SkillId::BloodLust);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.acting.flags, 0);
    }

    struct Fixed(i32, u64);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    /// The roll of a vampire with Blood Lust `value` on `action` with the die `roll`.
    fn rolled(value: i8, action: PlayerAction, roll: i32) -> (Flow, Ctx<Fixed>) {
        let mut c = Ctx { pos: ctx().pos, dice: Fixed(roll, 0), path: Path::EMPTY };
        c.pos.players[P as usize].blood_lust = value;
        // The player's own used set does not stop the roll.
        c.pos.used[P as usize].insert(SkillId::BloodLust);
        c.pos.acting.action = Some(action);
        let flow = start(&mut c, &mut Entry::new(StepId::BloodLust), &mut Fx::new());
        assert_eq!(c.dice.1, 1);
        assert!(c.pos.acting.used_skills.has(SkillId::BloodLust));
        (flow, c)
    }

    /// blood_lust_behaviour.rs `execute` with `minimum_roll_blood_lust_with`: one D6 against
    /// the skill's value, one less (never below 2) on a blitz or block action; a success goes
    /// on, a failure is unported after its die.
    #[test]
    fn the_roll_succeeds_on_the_skills_value() {
        // A failure without a re-roll: the player suffers; a Move goes on (no label here), a
        // Block or a Pass waits for the action-change dialog.
        for (value, action, roll, flow, suffers) in [
            (2, PlayerAction::Move, 2, Flow::Next, false),
            (2, PlayerAction::Move, 1, Flow::Next, true),
            (3, PlayerAction::Move, 2, Flow::Next, true),
            (3, PlayerAction::Move, 3, Flow::Next, false),
            (3, PlayerAction::Blitz, 2, Flow::Next, false),
            (3, PlayerAction::Block, 2, Flow::Next, false),
            (3, PlayerAction::BlitzMove, 2, Flow::Next, false),
            (2, PlayerAction::Block, 1, Flow::Continue, true),
            (4, PlayerAction::Pass, 3, Flow::Continue, true),
            (4, PlayerAction::StandUpBlitz, 3, Flow::Next, false),
        ] {
            let (got, c) = rolled(value, action, roll);
            assert_eq!(got, flow, "{value} {action:?} {roll}");
            assert_eq!(c.pos.acting.flag(crate::state::ap::SUFFERING_BLOOD_LUST), suffers, "{value} {action:?} {roll}");
        }
        // A target selection is committed by the roll.
        let mut c = ctx();
        c.pos.target = Some(crate::state::TargetSel::NEW);
        let seed = (1..64).find(|s| SeededDice::new(*s).d6(RollKind::Other) >= 2).unwrap();
        c.dice = SeededDice::new(seed);
        assert_eq!(run(&mut c), Flow::Next);
        assert!(c.pos.target.unwrap().committed);
        assert_eq!(c.dice.calls, 1);
    }

    /// engine: step_blood_lust.rs::the_blood_lust_roll_commits_the_target_selection: a failed
    /// roll commits the selection too (the success is in `the_roll_succeeds_on_the_skills_value`);
    /// without the skill there is no roll and no commit.
    #[test]
    fn the_blood_lust_roll_commits_the_target_selection() {
        let (mut c, mut e) = failing(PlayerAction::BlitzMove, 1, 0);
        c.pos.target = Some(crate::state::TargetSel::NEW);
        let _ = start(&mut c, &mut e, &mut Fx::new());
        assert_eq!(c.dice.1, 1);
        assert!(c.pos.target.unwrap().committed);
        let mut c = ctx();
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        c.pos.target = Some(crate::state::TargetSel::NEW);
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.target.unwrap().committed);
    }

    fn failing(action: PlayerAction, dice: i32, rerolls: i8) -> (Ctx<Fixed>, Entry) {
        let mut c = Ctx { pos: ctx().pos, dice: Fixed(dice, 0), path: Path::EMPTY };
        c.pos.acting.action = Some(action);
        c.pos.turn[0].rerolls = rerolls;
        let mut e = Entry::new(StepId::BloodLust);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        (c, e)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `fail_blood_lust`: MOVE_STACK null, the failure label, the discard of the first path
    /// owed (not for a GAZE, nor after a move, nor when the path came with the selection).
    #[test]
    fn a_failed_roll_without_a_dialog_goes_to_the_failure_label() {
        let (mut c, mut e) = failing(PlayerAction::Move, 1, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(published(&fx), vec![(ParamKey::MoveStack, 0)]);
        assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));
        assert_eq!(c.dice.1, 1);

        let (mut c, mut e) = failing(PlayerAction::Gaze, 1, 0);
        set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(published(&fx), vec![(ParamKey::MoveStack, 0), (ParamKey::BloodLustAction, PlayerAction::Move as i32)]);
        assert!(!c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));

        let (mut c, mut e) = failing(PlayerAction::Move, 1, 0);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        assert!(!c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));

        let (mut c, mut e) = failing(PlayerAction::Move, 1, 0);
        c.pos.acting.set_flag(ap::MOVE_STACK_AT_SELECTION, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        assert!(!c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK) && !c.pos.acting.flag(ap::MOVE_STACK_AT_SELECTION));
    }

    /// The re-roll offer (`ask_for_reroll_if_available`, WAITING_FOR_RE_ROLL): accepted, the
    /// team re-roll is spent and the die rolled again; declined, the player suffers.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let (mut c, mut e) = failing(PlayerAction::Move, 1, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((status(&e), reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (WAITING_FOR_RE_ROLL, action::BLOOD_LUST, source::TEAM));
        assert!(!c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        assert!(published(&fx).is_empty());
        let (mut d, mut declined) = (Ctx { pos: c.pos, dice: Fixed(1, 1), path: Path::EMPTY }, e);
        assert_eq!(command(&mut d, &mut declined, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!((d.dice.1, d.pos.turn[0].rerolls), (1, 1));
        assert!(d.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        // Accepted: re-rolled (the same failing die), no second offer.
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        assert_eq!(published(&fx), vec![(ParamKey::MoveStack, 0)]);
        // Any other command is not ported.
        let (mut c, mut e) = failing(PlayerAction::Move, 1, 1);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOODLUST_ACTION, 0, 0), &mut fx), Flow::Unported);
    }

    /// The action-change dialog (WAIT_FOR_ACTION_CHANGE) and its answer "keep": a block goes
    /// on, a pass goes to the failure label, a stand-up dispatches its action again.
    #[test]
    fn the_action_change_dialog_is_answered_with_the_kept_action() {
        let keep = Action::new(act::BLOODLUST_ACTION, 0, 0);
        for (action, flow, first) in [
            (PlayerAction::Block, Flow::Next, (ParamKey::MoveStack, 0)),
            (PlayerAction::Pass, Flow::Goto(Label::END_SELECTING), (ParamKey::MoveStack, 0)),
            (PlayerAction::StandUp, Flow::Next, (ParamKey::DispatchPlayerAction, PlayerAction::StandUp as i32)),
        ] {
            let (mut c, mut e) = failing(action, 1, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue, "{action:?}");
            assert_eq!(status(&e), WAIT_FOR_ACTION_CHANGE);
            assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && published(&fx).is_empty());
            assert_eq!(command(&mut c, &mut e, &keep, &mut fx), flow, "{action:?}");
            assert_eq!(published(&fx), vec![first, (ParamKey::BloodLustAction, NONE as i32)], "{action:?}");
            assert_eq!(c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK), action != PlayerAction::StandUp, "{action:?}");
            assert_eq!(c.dice.1, 1);
        }
    }

    /// `bloodlust_dialog_yes_publishes_alternate_action` and the `get_alternate_action_*` tests:
    /// the answer "change" makes the declared action's alternate the blood-lust action, which is
    /// published, the step goes to its failure label, and no discard is owed (the label's step
    /// pushes a fresh move); a stand-up still dispatches its own action.
    #[test]
    fn the_changed_action_goes_to_the_failure_label() {
        let change = Action::new(act::BLOODLUST_ACTION, 1, 0);
        for (action, alternate) in [
            (PlayerAction::Block, PlayerAction::Move),
            (PlayerAction::Pass, PlayerAction::PassMove),
            (PlayerAction::Foul, PlayerAction::FoulMove),
            (PlayerAction::HandOver, PlayerAction::HandOverMove),
            (PlayerAction::ThrowTeamMate, PlayerAction::ThrowTeamMateMove),
            (PlayerAction::SecureTheBall, PlayerAction::Move),
        ] {
            let (mut c, mut e) = failing(action, 1, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue, "{action:?}");
            assert_eq!(command(&mut c, &mut e, &change, &mut fx), Flow::Goto(Label::END_SELECTING), "{action:?}");
            assert_eq!(published(&fx), vec![(ParamKey::MoveStack, 0), (ParamKey::BloodLustAction, alternate as i32)], "{action:?}");
            assert!(!c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK), "{action:?}");
        }
        assert_eq!(alternate_action(PlayerAction::StandUpBlitz), PlayerAction::BlitzSelect);
        assert_eq!(alternate_action(PlayerAction::KickTeamMate), PlayerAction::KickTeamMateMove);
    }

    /// `set_parameter`: the label and the action; a new entry holds none of either.
    #[test]
    fn the_label_and_the_action_are_stored() {
        let mut e = Entry::new(StepId::BloodLust);
        assert_eq!((e.p[GOTO_ON_FAILURE], e.p[ACTION]), (Label::None as i16, 0));
        let label = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_MOVING as i32 };
        assert_eq!(set_param(&mut e, &label), Recv::Pass);
        let action = Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 };
        assert_eq!(set_param(&mut e, &action), Recv::Pass);
        assert_eq!((e.p[GOTO_ON_FAILURE], e.p[ACTION]), (Label::END_MOVING as i16, PlayerAction::Move as i16 + 1));
        let none = Param { key: ParamKey::BloodLustAction, v: NONE as i32 };
        assert_eq!(set_param(&mut e, &none), Recv::Pass);
        assert_eq!(e.p[ACTION], 0);
        let before = e;
        for key in [ParamKey::EndPlayerAction, ParamKey::MoveStack, ParamKey::BlockDefenderId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
