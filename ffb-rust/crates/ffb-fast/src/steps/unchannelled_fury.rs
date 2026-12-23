//! bb2025 `StepUnchannelledFury`: `ffb-engine/src/step/mixed/step_unchannelled_fury.rs` with
//! `skill_behaviour/bb2025/unchannelled_fury_behaviour.rs`.
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Unchannelled Fury, already rolled this activation), the roll (one d6; 2+ on a blitz or block
//! action, else 4+), and the failed roll when the engine can offer no re-roll and no Fury of
//! the Blood God choice: the action is cancelled, the step goes to its failure label and
//! publishes END_PLAYER_ACTION.
//!
//! Unported: a failed roll after which the engine may offer a re-roll ([`no_re_roll_offer`]),
//! and a failed roll on a block action of a player with an unused Fury of the Blood God (a
//! skill-use dialog). The answer to that dialog (`status`) and the re-roll fields are not held
//! (`UNSET`).
//!
//! Payload: the failure label.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PRONE, STANDING};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, td, Position};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE)];
/// `AbstractStepWithReRoll`'s keys and the answer to the Fury of the Blood God dialog: set
/// only while the step waits.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "status"];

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

/// `DiceInterpreter::is_skill_roll_successful`.
fn skill_roll_successful(roll: i32, minimum: i32) -> bool {
    roll == 6 || (roll != 1 && roll >= minimum)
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
fn good_conditions(a: Option<PlayerAction>) -> bool {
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

/// Whether `ask_for_reroll_if_available` for a failed roll of the acting player is certain to
/// offer nothing; see `bone_head::no_re_roll_offer`, of which this is a copy.
fn no_re_roll_offer(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.is_active_team(slot) {
        return false;
    }
    let player = &pos.players[slot as usize];
    if player.has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) || player.has_prop(prop::CAN_REROLL_ONCE_PER_TURN) {
        return false;
    }
    let turn = &pos.turn[!pos.g.home_playing as usize];
    turn.flag(td::REROLL_USED)
        || matches!(
            pos.g.turn_mode,
            TurnMode::Kickoff | TurnMode::DumpOff | TurnMode::QuickSnap | TurnMode::BetweenTurns
        )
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
    // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
    if pos.acting.used_skills.has(SkillId::UnchannelledFury) {
        return Flow::Next;
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    let action = pos.acting.action;
    // `minimum_roll_confusion`
    let minimum = if good_conditions(action) { 2 } else { 4 };
    let successful = skill_roll_successful(roll, minimum);
    pos.acting.used_skills.insert(SkillId::UnchannelledFury);
    if successful {
        return Flow::Next;
    }
    if !no_re_roll_offer(pos) {
        return Flow::Unported;
    }
    // `has_unused_fury_of_blood_god` on a block action: the skill-use dialog.
    let player = &pos.players[slot as usize];
    let unused_fury = player.has_skill(SkillId::FuryOfTheBloodGod)
        && !player.used.has(SkillId::FuryOfTheBloodGod)
        && !pos.acting.used_skills.has(SkillId::FuryOfTheBloodGod);
    if unused_fury && action.is_some_and(is_block_action) {
        return Flow::Unported;
    }
    cancel_player_action(pos);
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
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
        type Action = u8;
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
        fn command(_c: &mut C, _e: &mut Entry, _a: &u8, _fx: &mut Fx) -> Flow {
            Flow::Next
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
        let mut m: Machine<u8> = Machine::new();
        let seq = [entry(), Entry::new(StepId::NoOp), Entry::labelled(StepId::NoOp, Label::END_SELECTING)];
        assert!(m.stack.push_sequence(&seq));
        let mut c = C { c, got: Vec::new() };
        let mut fx = Fx::new();
        let halt = m.run::<T>(&mut c, &mut fx);
        let label = m.current().map(|e| e.label).unwrap_or(Label::None);
        (halt, label, c)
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
        assert!(c.c.pos.players[P as usize].used.is_empty());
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

    /// An unused Fury of the Blood God on a block action opens a dialog: unported. Used, or on
    /// another action, the action is cancelled.
    #[test]
    fn fury_of_the_blood_god_on_a_block_is_unported() {
        let mut c = ctx(&[1], PlayerAction::Block);
        with_fury(&mut c);
        assert_eq!(drive(c).0, Halt::Unported(STEP));
        let mut c = ctx(&[1], PlayerAction::Stab);
        with_fury(&mut c);
        assert_eq!(drive(c).0, Halt::Unported(STEP));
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
        c.pos.players[P as usize].used.insert(SkillId::FuryOfTheBloodGod);
        assert_eq!(outcome(c), FAILED);
        let mut c = ctx(&[1], PlayerAction::Block);
        with_fury(&mut c);
        c.pos.acting.used_skills.insert(SkillId::FuryOfTheBloodGod);
        assert_eq!(outcome(c), FAILED);
    }

    /// A failed roll with a re-roll that may be on offer is not decided here.
    #[test]
    fn a_failed_roll_with_a_possible_re_roll_is_unported() {
        let mut c = ctx(&[3], PlayerAction::Move);
        c.pos.turn[0].flags = 0;
        let (halt, _, c) = drive(c);
        assert_eq!(halt, Halt::Unported(STEP));
        assert_eq!(c.c.dice.n, 1);
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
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
