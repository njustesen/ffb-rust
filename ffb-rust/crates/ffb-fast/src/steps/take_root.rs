//! bb2025 `StepTakeRoot`: `ffb-engine/src/step/bb2025/shared/step_take_root.rs` with the hook
//! `skill_behaviour/bb2025/take_root_behaviour.rs`.
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, the
//! player did not start the activation standing, is rooted already, has no Take Root or rolled
//! it this activation), the roll (one d6, 2+), and the failed roll when the engine can offer no
//! re-roll: the action falls back to its form without a move, the player is rooted, the next
//! step runs (END_PLAYER_ACTION is published for SECURE_THE_BALL).
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits with the re-rolled action
//! and the team re-roll as source; a decline clears the source; an accept uses the source (the
//! team re-roll, with the Loner roll) and, when that works, rolls again; the second roll is
//! final.
//!
//! Unported: a failed first roll whose offer `reroll::offer` does not decide, a command other
//! than the two answers, and whatever `moves::update_move_squares` reports unported.
//!
//! Payload: the base of the OLD_PLAYER_STATE parameter + 1 (0 = none given). The hook reads
//! only the base, and only when the acting player holds no old state of his own. The engine
//! step does not write this field to its JSON. Then the re-roll state ([`RR`]).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::pstate::STANDING;
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::Field;

/// `old_player_state`: its base + 1; 0 = none.
pub const OLD_BASE: usize = 0;

/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 1;

pub const FIELDS: &[Field] = &[reroll::action_field(RR, 0), reroll::source_field(RR, 0)];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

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

/// `cancel_take_root_player_action` (`StepTakeRoot.cancelPlayerAction`).
fn cancel_player_action(pos: &mut Position, fx: &mut Fx) -> Flow {
    let slot = pos.acting.slot;
    pos.acting.set_flag(ap::GOES_FOR_IT, true);
    pos.acting.set_flag(ap::DODGING, false);
    match pos.acting.action {
        Some(PlayerAction::BlitzMove) => pos.acting.action = Some(PlayerAction::Blitz),
        Some(PlayerAction::KickEmBlitz) => pos.acting.action = Some(PlayerAction::KickEmBlock),
        Some(PlayerAction::PassMove) => {
            pos.acting.action = Some(PlayerAction::Pass);
            pos.g.thrower = slot;
            pos.g.thrower_action = Some(PlayerAction::Pass);
        }
        Some(PlayerAction::ThrowTeamMateMove) => pos.acting.action = Some(PlayerAction::ThrowTeamMate),
        Some(PlayerAction::KickTeamMateMove) => pos.acting.action = Some(PlayerAction::KickTeamMate),
        Some(PlayerAction::HandOverMove) => {
            pos.acting.action = Some(PlayerAction::HandOver);
            pos.g.thrower = slot;
            pos.g.thrower_action = Some(PlayerAction::HandOver);
        }
        Some(PlayerAction::FoulMove) => pos.acting.action = Some(PlayerAction::Foul),
        Some(PlayerAction::SecureTheBall | PlayerAction::PuntMove | PlayerAction::Move) => {
            // Before the player is rooted.
            if update_move_squares(pos, false).is_err() {
                return Flow::Unported;
            }
        }
        _ => {}
    }
    if let Some(state) = pos.board.state(slot) {
        pos.board.set_state(slot, state.change_rooted(true));
    }
    if pos.acting.action == Some(PlayerAction::SecureTheBall) {
        fx.publish(ParamKey::EndPlayerAction, 1);
    }
    Flow::Next
}

/// `start` (`execute_step`) and the hook of `TakeRootBehaviour`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    // The acting player's old state, else the step's parameter, else standing.
    let started_standing = match pos.acting.old_state {
        Some(state) => state.base() == STANDING,
        None => e.p[OLD_BASE] == 0 || (e.p[OLD_BASE] - 1) as u32 == STANDING,
    };
    let rooted = pos.board.state(slot).is_some_and(|s| s.is_rooted());
    if !started_standing || rooted {
        return Flow::Next;
    }
    let answered = reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::TAKE_ROOT);
    match answered {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            return cancel_player_action(pos, fx);
        }
        Answered::ReRoll => {}
        // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
        Answered::First => {
            if !pos.players[slot as usize].has_skill(SkillId::TakeRoot) || pos.acting.used_skills.has(SkillId::TakeRoot)
            {
                return Flow::Next;
            }
        }
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    pos.acting.used_skills.insert(SkillId::TakeRoot);
    // `minimum_roll_confusion(true)`
    let successful = reroll::skill_roll_successful(roll, 2);
    if D::RECORDS {
        let re_rolled = answered == Answered::ReRoll;
        ctx.dice.report(crate::report::Rep::ConfusionRoll { slot, ok: successful, roll: roll as i8, minimum: 2, re_rolled, skill: SkillId::TakeRoot });
    }
    if successful {
        return Flow::Next;
    }
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[RR], 0, action::TAKE_ROOT) {
        Offer::Asked => Flow::Continue,
        // (a): Unknown is never produced since m37 (every offer is decided).
        o @ (Offer::None | Offer::Unknown) => {
            debug_assert!(o != Offer::Unknown, "an undecided offer");
            cancel_player_action(pos, fx)
        }
    }
}

/// `handle_command`: a declined offer clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: OLD_PLAYER_STATE is stored (its base; the value is the state's bits);
/// nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::OldPlayerState {
        e.p[OLD_BASE] = (p.v & 0xff) as i16 + 1;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, StepId};
    use crate::geom::{Coord, Path};
    use crate::machine::{Halt, Machine, Steps};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, PRONE};
    use crate::reroll::source;
    use crate::rules::act;
    use crate::state::{td, SkillSet};

    const STEP: StepId = StepId::TakeRoot;
    const SKILL: SkillId = SkillId::TakeRoot;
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

    /// The step under test over a waiting step that records the parameters reaching it.
    struct T;
    struct C {
        c: Ctx<Fixed>,
        got: Vec<Param>,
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
                c.got.push(*p);
                Recv::Pass
            }
        }
        fn on_push(_c: &mut C, _seq: &[Entry]) {}
        fn finished(_c: &C) -> bool {
            false
        }
    }

    /// A standing, active player `P` with the skill at (5,5), acting with `action`, who started
    /// standing, in a regular home turn whose team re-roll was used.
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        pos.acting.old_state = Some(PState(STANDING | BIT_ACTIVE));
        pos.turn[0].set_flag(td::REROLL_USED, true);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn drive_entry(c: Ctx<Fixed>, e: Entry) -> (Halt, C) {
        let (halt, c, _) = drive_answer(c, e, None);
        (halt, c)
    }

    /// With `answer` the step must wait with the re-roll offer, which is then answered with
    /// that action kind. Also the step the machine stands at.
    fn drive_answer(c: Ctx<Fixed>, e: Entry, answer: Option<u8>) -> (Halt, C, StepId) {
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[e, Entry::labelled(StepId::NoOp, Label::END_SELECTING)]));
        let mut c = C { c, got: Vec::new() };
        let mut fx = Fx::new();
        let mut halt = m.run::<T>(&mut c, &mut fx);
        if let Some(kind) = answer {
            assert_eq!(halt, Halt::Decision);
            let e = *m.current().unwrap();
            assert_eq!(e.step, STEP);
            assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
            assert_eq!(reroll::action_of(e.p[RR], 0), action::TAKE_ROOT);
            halt = m.apply::<T>(&mut c, Action::new(kind, 0, 0), &mut fx);
        }
        let step = m.current().map(|e| e.step).unwrap_or(StepId::Kickoff);
        (halt, c, step)
    }

    /// A regular home turn with `rerolls` team re-rolls and none used.
    fn with_bank(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut c = ctx(rolls, PlayerAction::Blitz);
        c.pos.turn[0].flags = 0;
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn drive(c: Ctx<Fixed>) -> (Halt, C) {
        drive_entry(c, Entry::new(STEP))
    }

    fn rooted(c: &C) -> bool {
        c.c.pos.board.state(P).unwrap().is_rooted()
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        let (halt, c) = drive(c);
        assert_eq!(halt, Halt::Decision);
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.c.pos.acting.used_skills.is_empty());
        assert_eq!(c.c.pos.acting.flags, 0);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(drive(c).0, Halt::Decision);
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
            let (halt, c) = drive(c);
            assert_eq!(halt, Halt::Decision, "{mode:?}");
            assert!(c.c.pos.acting.used_skills.is_empty());
        }
    }

    /// No roll for a rooted player, one who rolled this activation, or one who started prone.
    #[test]
    fn rooted_used_or_not_started_standing_skips_the_roll() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.board.set_state(P, PState(STANDING | BIT_ACTIVE | BIT_ROOTED));
        assert_eq!(drive(c).0, Halt::Decision);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        assert_eq!(drive(c).0, Halt::Decision);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.old_state = Some(PState(PRONE | BIT_ACTIVE));
        let (halt, c) = drive(c);
        assert_eq!(halt, Halt::Decision);
        assert!(c.c.pos.acting.used_skills.is_empty());
    }

    /// Without an old state on the acting player the step's parameter decides; without either
    /// the player counts as having started standing.
    #[test]
    fn the_old_state_parameter_counts_only_without_the_acting_players_own() {
        let prone = Param { key: ParamKey::OldPlayerState, v: (PRONE | BIT_ACTIVE) as i32 };
        let standing = Param { key: ParamKey::OldPlayerState, v: (STANDING | BIT_ACTIVE) as i32 };
        // Parameter prone, no own old state: no roll.
        let mut e = Entry::new(STEP);
        assert_eq!(set_param(&mut e, &prone), Recv::Pass);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.old_state = None;
        assert_eq!(drive_entry(c, e).0, Halt::Decision);
        // Parameter standing, no own old state: a roll.
        let mut e = Entry::new(STEP);
        assert_eq!(set_param(&mut e, &standing), Recv::Pass);
        let mut c = ctx(&[4], PlayerAction::Move);
        c.pos.acting.old_state = None;
        assert_eq!(drive_entry(c, e).1.c.dice.n, 1);
        // Neither: a roll.
        let mut c = ctx(&[4], PlayerAction::Move);
        c.pos.acting.old_state = None;
        assert_eq!(drive(c).1.c.dice.n, 1);
        // Own old state standing wins over a prone parameter: a roll.
        let mut e = Entry::new(STEP);
        assert_eq!(set_param(&mut e, &prone), Recv::Pass);
        assert_eq!(drive_entry(ctx(&[4], PlayerAction::Move), e).1.c.dice.n, 1);
    }

    #[test]
    fn a_roll_of_two_or_more_passes() {
        for roll in [&[2][..], &[3], &[4], &[5], &[6]] {
            let (halt, c) = drive(ctx(roll, PlayerAction::BlitzMove));
            assert_eq!(halt, Halt::Decision);
            assert!(c.got.is_empty());
            assert!(c.c.pos.acting.used_skills.has(SKILL));
            assert!(c.c.pos.used[P as usize].is_empty());
            assert!(!rooted(&c));
            assert_eq!(c.c.pos.acting.action, Some(PlayerAction::BlitzMove));
            assert_eq!(c.c.pos.acting.flags, 0);
        }
    }

    /// engine: step_take_root.rs::the_take_root_roll_commits_the_target_selection
    #[test]
    fn the_take_root_roll_commits_the_target_selection() {
        let mut c = ctx(&[4], PlayerAction::BlitzMove);
        c.pos.target = Some(crate::state::TargetSel::NEW);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut Entry::new(STEP), &mut fx), Flow::Next);
        assert_eq!(c.dice.n, 1);
        assert!(c.pos.target.unwrap().committed);
    }

    /// A 1 with no re-roll to offer: rooted, going for it, not dodging, the action without its
    /// move; the next step runs.
    #[test]
    fn a_failed_roll_roots_the_player_and_drops_the_move() {
        for (action, after) in [
            (PlayerAction::BlitzMove, PlayerAction::Blitz),
            (PlayerAction::KickEmBlitz, PlayerAction::KickEmBlock),
            (PlayerAction::PassMove, PlayerAction::Pass),
            (PlayerAction::ThrowTeamMateMove, PlayerAction::ThrowTeamMate),
            (PlayerAction::KickTeamMateMove, PlayerAction::KickTeamMate),
            (PlayerAction::HandOverMove, PlayerAction::HandOver),
            (PlayerAction::FoulMove, PlayerAction::Foul),
            (PlayerAction::Move, PlayerAction::Move),
            (PlayerAction::PuntMove, PlayerAction::PuntMove),
            (PlayerAction::Block, PlayerAction::Block),
            (PlayerAction::Blitz, PlayerAction::Blitz),
        ] {
            let mut c = ctx(&[1], action);
            c.pos.acting.set_flag(ap::DODGING, true);
            let (halt, c) = drive(c);
            assert_eq!(halt, Halt::Decision, "{action:?}");
            assert!(c.got.is_empty(), "{action:?}");
            assert_eq!(c.c.pos.acting.action, Some(after), "{action:?}");
            assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE | BIT_ROOTED)));
            assert_eq!(c.c.pos.acting.flags, ap::GOES_FOR_IT);
            assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED);
            let thrower = match after {
                PlayerAction::Pass | PlayerAction::HandOver => (P, Some(after)),
                _ => (NO_SLOT, None),
            };
            assert_eq!((c.c.pos.g.thrower, c.c.pos.g.thrower_action), thrower, "{action:?}");
        }
    }

    /// SECURE_THE_BALL also ends the player's action.
    #[test]
    fn a_failed_roll_on_secure_the_ball_ends_the_action() {
        let (halt, c) = drive(ctx(&[1], PlayerAction::SecureTheBall));
        assert_eq!(halt, Halt::Decision);
        assert_eq!(c.got, [Param { key: ParamKey::EndPlayerAction, v: 1 }]);
        assert!(rooted(&c));
    }

    /// A failed roll with a team re-roll waits, the player not rooted yet. A decline roots
    /// him and spends nothing.
    #[test]
    fn a_declined_re_roll_roots_the_player() {
        let (halt, c, step) = drive_answer(with_bank(&[1], 2), Entry::new(STEP), None);
        assert_eq!((halt, step), (Halt::Decision, STEP));
        assert_eq!(c.c.dice.n, 1);
        assert!(!rooted(&c));
        let (halt, c, step) = drive_answer(with_bank(&[1], 2), Entry::new(STEP), Some(act::DECLINE_RE_ROLL));
        assert_eq!((halt, step), (Halt::Decision, StepId::NoOp));
        assert!(rooted(&c));
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (2, 1));
    }

    /// An accepted team re-roll takes one from the bank and rolls again; a second failure is
    /// final.
    #[test]
    fn an_accepted_re_roll_rolls_again() {
        let (halt, c, step) = drive_answer(with_bank(&[1, 2], 2), Entry::new(STEP), Some(act::USE_RE_ROLL));
        assert_eq!((halt, step), (Halt::Decision, StepId::NoOp));
        assert!(!rooted(&c));
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (1, 2));
        let (halt, c, _) = drive_answer(with_bank(&[1, 1], 2), Entry::new(STEP), Some(act::USE_RE_ROLL));
        assert_eq!(halt, Halt::Decision);
        assert!(rooted(&c));
        assert_eq!((c.c.pos.turn[0].rerolls, c.c.dice.n), (1, 2));
    }

    /// An acting player who is not on the playing team: no team re-roll is his
    /// (`re_roll_offer`), so no offer with both banks full and he is rooted; any other command
    /// at an offer is unported.
    #[test]
    fn an_undecided_offer_is_unported() {
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.g.home_playing = false;
        c.pos.turn[0].rerolls = 2;
        c.pos.turn[1].rerolls = 2;
        let (halt, c) = drive(c);
        assert_eq!(halt, Halt::Decision);
        assert_eq!(c.c.dice.n, 1);
        assert!(rooted(&c));
        assert_eq!(drive_answer(with_bank(&[1], 2), Entry::new(STEP), Some(act::END_TURN)).0, Halt::Unported(STEP));
    }

    /// `set_parameter`: OLD_PLAYER_STATE only, never consumed.
    #[test]
    fn only_the_old_player_state_is_stored() {
        let mut e = Entry::new(STEP);
        for key in [ParamKey::GotoLabelOnFailure, ParamKey::EndPlayerAction] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, Entry::new(STEP));
    }
}
