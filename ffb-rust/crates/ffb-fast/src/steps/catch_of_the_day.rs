//! bb2025 `StepCatchOfTheDay`: `ffb-engine/src/step/bb2025/step_catch_of_the_day.rs`, in full
//! (12-26). The sequence is `seqs::catch_of_the_day` (the activation, then this step labelled
//! END), pushed by StepEndSelecting over the Select sequence.
//!
//! 1. No acting player: the next step. Without Catch of the Day unused (the skill itself, his
//!    own used set) and not re-rolling: the next step.
//! 2. The end of the turn or of the action: `mark_action_used` (as StepBalefulHex's), the skill
//!    marked used, GOTO_LABEL_ON_FAILURE.
//! 3. Re-rolling (`reRolledAction` CATCH_OF_THE_DAY): a declined offer or a source that does not
//!    work, the next step (nothing marked). Else, first: `mark_action_used` and the skill marked
//!    used.
//! 4. The ball moving within three steps (`distance_in_steps`) of the acting player: one d6,
//!    3 or more: the ball comes to rest on the player. A failed first roll asks for a re-roll
//!    (`askForReRollIfAvailable(.., 3, false)`: the team re-roll, the mascot, Pro; the step
//!    waits with the team re-roll as source). Then the next step. (The reports, the sound and
//!    the dialog are not carried.)
//!
//! Commands: the two re-roll answers; every other command reruns the step.
//!
//! Unported: an offer `reroll::offer_with` does not decide, a source `reroll::answered` does not
//! decide, a failure label of none.
//!
//! Payload: the two flags ([`FLAGS`]), the failure label ([`FAILURE`]), the re-roll state
//! ([`RR`], the `reroll` convention with the step's own action list [`ACTION_NAMES`]).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey as K, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::reroll::{self, mark_skill_used, Answered, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::baleful_hex::mark_action_used;
use crate::steps::{Field, FieldKind};

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const FAILURE: usize = 1;
/// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
pub const RR: usize = 2;

/// The step's re-rolled actions (`re_rolled_actions::java_name`): CATCH_OF_THE_DAY = 1.
pub const ACTION_NAMES: &[&str] = &["com.fumbbl.ffb.skill.mixed.special.CatchOfTheDay"];
const CATCH_OF_THE_DAY: i16 = 1;

pub const FIELDS: &[Field] = &[
    Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
    reroll::source_field(RR, 0),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::label("gotoLabelOnFailure", FAILURE),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// The roll: 3 or more.
const MINIMUM_ROLL: i32 = 3;
/// The range: the ball within three steps.
const RANGE: i8 = 3;

/// `start` (`execute_step`), on copies: nothing changes when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let (mut pos, mut entry) = (ctx.pos, *e);
    let flow = execute(&mut pos, &mut entry, &mut ctx.dice);
    if flow != Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    }
    flow
}

fn execute<D: Dice>(pos: &mut Position, e: &mut Entry, dice: &mut D) -> Flow {
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let skill = SkillId::CatchOfTheDay;
    let re_rolling = reroll::action_of(e.p[RR], 0) == CATCH_OF_THE_DAY;
    let has_skill = pos.players[acting as usize].has_skill(skill) && !pos.used[acting as usize].has(skill);
    if !has_skill && !re_rolling {
        return Flow::Next;
    }
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None {
            // (a) The sequence pushes the step with its failure label.
            debug_assert!(false, "a star-skill step without its failure label");
            return Flow::Unported;
        }
        mark_action_used(pos, acting);
        mark_skill_used(pos, acting, skill);
        return Flow::Goto(failure);
    }
    if re_rolling {
        match reroll::answered(pos, dice, e.p[RR], 0, CATCH_OF_THE_DAY) {
            // (a): Unknown is never produced since m37 (`use_source_of` is total).
            r @ (Answered::Failed | Answered::Unknown) => {
                debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                return Flow::Next;
            }
            Answered::ReRoll | Answered::First => {}
        }
    } else {
        mark_action_used(pos, acting);
        mark_skill_used(pos, acting, skill);
    }
    // `ReportSkillUse(acting, skill, true, GET_BALL_ON_GROUND)`: the skill null on the re-roll's
    // run (the unused skill was looked up before it was marked used).
    if D::RECORDS {
        dice.report(crate::report::Rep::SkillUse { slot: acting, skill, used: true, use_: crate::report::su::GET_BALL_ON_GROUND, null_skill: !has_skill });
    }
    let at = pos.board.coord(acting);
    let ball = pos.g.ball;
    if !at.is_some() || !ball.is_some() {
        return Flow::Next;
    }
    if pos.g.ball_moving && (at.x - ball.x).abs().max((at.y - ball.y).abs()) <= RANGE {
        let roll = dice.d6(RollKind::Other);
        // `ReportCatchOfTheDayRoll(acting, success, roll, 3, re_rolled)`, written after the offer
        // (a failed first roll that raises it reports a re-roll).
        let report = |dice: &mut D, re_rolled: bool| {
            if D::RECORDS {
                use crate::report::{Rep, SkillRollId};
                let ok = roll >= MINIMUM_ROLL;
                dice.report(Rep::SkillRoll { id: SkillRollId::CatchOfTheDay, slot: acting, ok, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: NO_SLOT });
            }
        };
        if roll >= MINIMUM_ROLL {
            pos.g.ball = at;
            pos.g.ball_moving = false;
        } else if !re_rolling {
            match reroll::offer_with(pos, false) {
                Offer::Asked => {
                    reroll::set_action(&mut e.p[RR], 0, CATCH_OF_THE_DAY);
                    reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                    report(dice, true);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(dice, pos, acting);
                    }
                    return Flow::Continue;
                }
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
        report(dice, re_rolling);
    }
    Flow::Next
}

/// `handle_command`: a declined offer (the source cleared), an accepted one; then
/// `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    if matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL) {
        reroll::answer(&mut e.p[RR], 0, a.kind);
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: END_TURN, END_PLAYER_ACTION, GOTO_LABEL_ON_FAILURE; nothing consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        K::EndTurn | K::EndPlayerAction => {
            let bit = if p.key == K::EndTurn { F_END_TURN } else { F_END_PLAYER_ACTION };
            e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        }
        K::GotoLabelOnFailure => e.p[FAILURE] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{td, PlayerData, SkillSet};

    const ACTOR: Slot = 0;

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

    /// `make_game_cotd`: the actor with Catch of the Day at (10,7), acting with MOVE; the ball
    /// at `ball`, moving or not.
    fn game(rolls: &'static [i32], ball: Coord, moving: bool) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::CatchOfTheDay);
        pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(ACTOR, Coord::new(10, 7));
        pos.board.set_state(ACTOR, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ACTOR;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.ball = ball;
        pos.g.ball_moving = moving;
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::CatchOfTheDay);
        set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        e
    }

    /// `no_skill_returns_next_step`, `end_turn_goes_to_label`.
    #[test]
    fn without_the_skill_the_next_step_and_the_end_of_the_turn_the_failure_label() {
        let mut c = game(&[], Coord::new(11, 7), true);
        c.pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        let mut c = game(&[], Coord::new(11, 7), true);
        c.pos.acting.action = Some(PlayerAction::Pass);
        let mut e = entry();
        set_param(&mut e, &Param { key: K::EndTurn, v: 1 });
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::CatchOfTheDay));
        assert!(c.pos.turn[0].flag(td::PASS_USED));
    }

    /// `success_moves_ball_to_player`, `failure_does_not_move_ball`,
    /// `ball_not_moving_does_not_move_ball`, `out_of_range_does_not_move_ball`.
    #[test]
    fn a_three_or_more_brings_the_moving_ball_within_three_squares() {
        let mut c = game(&[3], Coord::new(11, 7), true);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::CatchOfTheDay));
        // No team re-roll: the failed roll stands.
        let mut c = game(&[2], Coord::new(11, 7), true);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));
        for (ball, moving) in [(Coord::new(11, 7), false), (Coord::new(15, 7), true)] {
            let mut c = game(&[], ball, moving);
            assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
            assert_eq!((c.pos.g.ball, c.dice.1), (ball, 0));
            assert!(c.pos.used[ACTOR as usize].has(SkillId::CatchOfTheDay));
        }
    }

    /// `failed_roll_with_team_reroll_available_offers_reroll`,
    /// `declining_reroll_leaves_ball_unmoved_and_returns_next_step`,
    /// `skill_used_is_marked_exactly_once_across_reroll_round_trip`.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll() {
        for accept in [false, true] {
            let mut c = game(&[1, 4], Coord::new(11, 7), true);
            c.pos.turn[0].rerolls = 1;
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(reroll::action_of(e.p[RR], 0), CATCH_OF_THE_DAY);
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));
            let kind = if accept { act::USE_RE_ROLL } else { act::DECLINE_RE_ROLL };
            assert_eq!(command(&mut c, &mut e, &Action::new(kind, 0, 0), &mut Fx::new()), Flow::Next);
            if accept {
                assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.pos.turn[0].rerolls), (Coord::new(10, 7), false, 0));
            } else {
                assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.dice.1), (Coord::new(11, 7), true, 1));
            }
        }
    }
}
