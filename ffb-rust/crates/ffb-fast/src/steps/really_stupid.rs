//! bb2025 `StepReallyStupid`: `ffb-engine/src/step/action/common/step_really_stupid.rs` with
//! the hook `skill_behaviour/bb2025/really_stupid_behaviour.rs` and
//! `cancel_negatrait_player_action` (`step/action/common/mod.rs`).
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Really Stupid, already rolled this activation), the roll (one d6; 2+ with a helping
//! team-mate next to the player or on a THROW_TEAM_MATE / KICK_TEAM_MATE action, else 4+), and
//! the failed roll when the engine can offer no re-roll: the action is cancelled, the step goes
//! to its failure label and publishes END_PLAYER_ACTION.
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits with the re-rolled action
//! and the team re-roll as source; a decline clears the source; an accept uses the source (the
//! team re-roll, with the Loner roll) and, when that works, rolls again; the second roll is
//! final.
//!
//! Unported: a failed first roll whose offer `reroll::offer` does not decide, a command other
//! than the two answers.
//!
//! Payload: the failure label; the re-roll state ([`RR`]).

use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, SKILLS_USAGE_REGULAR};
use crate::pstate::PRONE;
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

/// `util_server_steps::mark_skill_used` for the acting player: the activation's set, and the
/// player's own set when the skill's usage is tracked outside the activation.
pub(crate) fn mark_skill_used(pos: &mut Position, skill: SkillId) {
    pos.acting.used_skills.insert(skill);
    let regular = SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 1;
    if !regular {
        let slot = pos.acting.slot;
        pos.used[slot as usize].insert(skill);
    }
}

/// `cancel_negatrait_player_action`; a copy of `bone_head::cancel_player_action`.
fn cancel_player_action(pos: &mut Position) {
    let slot = pos.acting.slot;
    let used = match pos.acting.action {
        Some(
            PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz | PlayerAction::StandUpBlitz,
        ) => td::BLITZ_USED,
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
        let state = if pos.acting.flag(ap::STANDING_UP) {
            state.change_base(PRONE).change_confused(true).change_active(false)
        } else {
            state.change_confused(true).change_active(false)
        };
        pos.board.set_state(slot, state);
    }
    pos.g.pass_coordinate = Coord::NONE;
}

/// `has_helping_adjacent_teammate(game, player, true)` (REALLY_STUPID_DISTRACTED_NO_HELP on): a
/// team-mate on an adjacent square who can be blocked (standing or moving), is not distracted
/// and is not Really Stupid himself.
pub(crate) fn has_helping_adjacent_teammate(pos: &Position, slot: Slot) -> bool {
    let coord = pos.board.coord(slot);
    if coord.is_none() {
        return false;
    }
    let first = if is_home_slot(slot) { 0 } else { TEAM_SLOTS };
    let mut i = first;
    while i < first + TEAM_SLOTS {
        let mate = i as Slot;
        i += 1;
        if mate == slot {
            continue;
        }
        let at = pos.board.coord(mate);
        if at.is_none() || !at.is_adjacent(coord) {
            continue;
        }
        let Some(state) = pos.board.state(mate) else { continue };
        if state.can_be_blocked()
            && !state.is_distracted()
            && !pos.players[mate as usize].has_skill(SkillId::ReallyStupid)
        {
            return true;
        }
    }
    false
}

/// The failed roll: the action is cancelled, the failure label.
fn fail(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    cancel_player_action(pos);
    // `mark_target_selection_failed`
    pos.fail_target();
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `start` (`execute_step`): the hook of `ReallyStupidBehaviour`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !pos.players[slot as usize].has_skill(SkillId::ReallyStupid) {
        return Flow::Next;
    }
    let answered = reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::REALLY_STUPID);
    match answered {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            return fail(pos, e, fx);
        }
        Answered::ReRoll => {}
        // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
        Answered::First => {
            if pos.acting.used_skills.has(SkillId::ReallyStupid) {
                return Flow::Next;
            }
        }
    }
    // Forced for THROW_TEAM_MATE / KICK_TEAM_MATE, not for their move forms.
    let good_conditions = matches!(pos.acting.action, Some(PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate))
        || has_helping_adjacent_teammate(pos, slot);
    // `minimum_roll_confusion`
    let minimum = if good_conditions { 2 } else { 4 };
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    let successful = reroll::skill_roll_successful(roll, minimum);
    mark_skill_used(pos, SkillId::ReallyStupid);
    if D::RECORDS {
        let re_rolled = answered == Answered::ReRoll;
        ctx.dice.report(crate::report::Rep::ConfusionRoll { slot, ok: successful, roll: roll as i8, minimum: minimum as i8, re_rolled, skill: SkillId::ReallyStupid });
    }
    if successful {
        return Flow::Next;
    }
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[RR], 0, action::REALLY_STUPID) {
        Offer::Asked => Flow::Continue,
        // (a): Unknown is never produced since m37 (every offer is decided).
        o @ (Offer::None | Offer::Unknown) => {
            debug_assert!(o != Offer::Unknown, "an undecided offer");
            fail(pos, e, fx)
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
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_HYPNOTIZED, MOVING, STANDING};
    use crate::reroll::source;
    use crate::rules::act;
    use crate::state::SkillSet;

    const STEP: StepId = StepId::ReallyStupid;
    const SKILL: SkillId = SkillId::ReallyStupid;
    const P: u8 = 3;
    const MATE: u8 = 4;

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

    fn skill_set(s: SkillId) -> SkillSet {
        let mut set = SkillSet::EMPTY;
        set.insert(s);
        set
    }

    /// A standing, active player `P` with the skill at (5,5), alone, acting with `action`, in a
    /// regular home turn whose team re-roll was used (so no re-roll can be offered).
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        pos.players[P as usize].set_skills(skill_set(SKILL));
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        pos.turn[0].set_flag(td::REROLL_USED, true);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn place(c: &mut Ctx<Fixed>, slot: u8, at: Coord, state: u32) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(state));
    }

    fn entry() -> Entry {
        let mut e = Entry::new(STEP);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        e
    }

    /// Runs the step through the machine: the halt, the label of the step the machine stands
    /// at, and the context.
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
            let (halt, label, c) = drive(c);
            assert_eq!((halt, label), PASSED, "{mode:?}");
            assert!(c.c.pos.acting.used_skills.is_empty());
        }
    }

    #[test]
    fn a_skill_used_this_activation_is_not_rolled_again() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        assert_eq!(outcome(c), PASSED);
    }

    /// Alone the player needs 4+; the skill is marked on the acting player only.
    #[test]
    fn alone_the_roll_is_four_plus() {
        for (roll, want) in [(&[1][..], FAILED), (&[2], FAILED), (&[3], FAILED), (&[4], PASSED), (&[5], PASSED), (&[6], PASSED)] {
            let (halt, label, c) = drive(ctx(roll, PlayerAction::Move));
            assert_eq!((halt, label), want, "{roll:?}");
            assert_eq!(c.c.dice.n, 1);
            assert!(c.c.pos.acting.used_skills.has(SKILL));
            assert!(c.c.pos.used[P as usize].is_empty());
        }
    }

    /// A standing team-mate without the skill on an adjacent square makes it 2+.
    #[test]
    fn a_helping_team_mate_makes_it_two_plus() {
        for (roll, want) in [(&[1][..], FAILED), (&[2], PASSED), (&[3], PASSED)] {
            let mut c = ctx(roll, PlayerAction::Move);
            place(&mut c, MATE, Coord::new(6, 6), STANDING);
            assert_eq!(outcome(c), want, "{roll:?}");
        }
        // A moving team-mate can be blocked too.
        let mut c = ctx(&[2], PlayerAction::Move);
        place(&mut c, MATE, Coord::new(4, 5), MOVING);
        assert_eq!(outcome(c), PASSED);
    }

    /// Who does not help: a team-mate two squares away, prone, confused, hypnotized or Really
    /// Stupid himself, and any opponent.
    /// engine: really_stupid_behaviour.rs::a_distracted_team_mate_gives_no_help_from_the_switch_on (the 1121 row)
    #[test]
    fn who_does_not_help() {
        let mut c = ctx(&[3], PlayerAction::Move);
        place(&mut c, MATE, Coord::new(7, 5), STANDING);
        assert_eq!(outcome(c), FAILED);
        for state in [PRONE, STANDING | BIT_CONFUSED, STANDING | BIT_HYPNOTIZED] {
            let mut c = ctx(&[3], PlayerAction::Move);
            place(&mut c, MATE, Coord::new(6, 5), state);
            assert_eq!(outcome(c), FAILED, "{state:#x}");
        }
        let mut c = ctx(&[3], PlayerAction::Move);
        place(&mut c, MATE, Coord::new(6, 5), STANDING);
        c.pos.players[MATE as usize].set_skills(skill_set(SKILL));
        assert_eq!(outcome(c), FAILED);
        let mut c = ctx(&[3], PlayerAction::Move);
        place(&mut c, 40, Coord::new(6, 5), STANDING);
        assert_eq!(outcome(c), FAILED);
    }

    /// One helper is enough when another adjacent team-mate does not help.
    #[test]
    fn one_helper_among_several_is_enough() {
        let mut c = ctx(&[2], PlayerAction::Move);
        place(&mut c, MATE, Coord::new(6, 5), PRONE);
        place(&mut c, 9, Coord::new(4, 4), STANDING);
        assert_eq!(outcome(c), PASSED);
    }

    /// THROW_TEAM_MATE and KICK_TEAM_MATE force the good conditions; their move forms do not.
    /// engine: really_stupid_behaviour.rs::a_lone_ttm_move_thrower_rolls_without_good_conditions
    #[test]
    fn throwing_or_kicking_a_team_mate_is_two_plus() {
        for action in [PlayerAction::ThrowTeamMate, PlayerAction::KickTeamMate] {
            assert_eq!(outcome(ctx(&[2], action)), PASSED, "{action:?}");
        }
        for action in [PlayerAction::ThrowTeamMateMove, PlayerAction::KickTeamMateMove] {
            assert_eq!(outcome(ctx(&[3], action)), FAILED, "{action:?}");
        }
    }

    /// The away team's helper is found among the away slots.
    #[test]
    fn an_away_player_is_helped_by_an_away_team_mate() {
        let mut c = ctx(&[2], PlayerAction::Move);
        c.pos.g.home_playing = false;
        c.pos.turn[1].set_flag(td::REROLL_USED, true);
        place(&mut c, 40, Coord::new(10, 10), STANDING | BIT_ACTIVE);
        c.pos.players[40].set_skills(skill_set(SKILL));
        c.pos.acting.slot = 40;
        place(&mut c, 41, Coord::new(11, 10), STANDING);
        assert_eq!(outcome(c), PASSED);
    }

    /// A failed roll with no re-roll to offer: confused and inactive, the action of the turn
    /// spent, the failure label, END_PLAYER_ACTION published.
    #[test]
    fn a_failed_roll_cancels_the_action() {
        let mut c = ctx(&[3], PlayerAction::BlitzMove);
        c.pos.g.pass_coordinate = Coord::new(9, 9);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), FAILED);
        let p = Param { key: ParamKey::EndPlayerAction, v: 1 };
        assert_eq!(c.got, [(Label::None, p), (Label::END_SELECTING, p)]);
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_CONFUSED)));
        assert_eq!(c.c.pos.g.pass_coordinate, Coord::NONE);
        assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED | td::BLITZ_USED);
        // Standing up: prone, confused, inactive.
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        let (_, label, c) = drive(c);
        assert_eq!(label, Label::END_SELECTING);
        assert_eq!(c.c.pos.board.state(P), Some(PState(PRONE | BIT_CONFUSED)));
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
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_CONFUSED)));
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
        for key in [ParamKey::EndPlayerAction, ParamKey::GotoLabelOnEnd, ParamKey::BlockDefenderId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
