//! bb2025 `StepBoneHead`: `ffb-engine/src/step/action/common/step_bone_head.rs` with the hook
//! `skill_behaviour/bb2025/bone_head_behaviour.rs` and `cancel_negatrait_player_action`
//! (`step/action/common/mod.rs`).
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Bone Head, already rolled this activation), the roll (one d6, 2+), and the failed roll when
//! the engine can offer no re-roll: the action is cancelled, the step goes to its failure label
//! and publishes END_PLAYER_ACTION.
//!
//! Unported: a failed roll after which the engine may offer a re-roll ([`no_re_roll_offer`]).
//! The re-roll fields of the step are not held (`UNSET`), so a step that waits for the answer
//! is not entered either.
//!
//! Payload: the failure label.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{td, ap, Position};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE)];
/// `AbstractStepWithReRoll`'s keys: set only while the step waits for a re-roll answer.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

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

/// Whether `ask_for_reroll_if_available` for a failed roll of the acting player is certain to
/// offer nothing (`util_server_re_roll.rs` `re_roll_offer`). `false` means "not certain", never
/// "an offer is made". Certain when all of these hold:
///
/// - the player is on the team that is playing (the re-roll team outside a pass block);
/// - the player has no skill that re-rolls a single die once per period (asked first, used or
///   not) and no Pro (`canRerollOncePerTurn`; its other terms are not looked at);
/// - the team re-roll is closed: one was used this turn, or the turn mode prohibits them
///   (KICKOFF, DUMP_OFF, QUICK_SNAP, BETWEEN_TURNS; PASS_BLOCK never gets here). That also
///   closes the mascot, which asks `is_team_re_roll_available_amount(.., 1)`.
///
/// No skill registers a re-roll source for a negative trait roll (`SkillId::reroll_sources`).
/// A team without re-rolls left but with none used is not certain: the mascot (an inducement,
/// not held) could still be on offer.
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

/// `cancel_negatrait_player_action` (bb2025 Bone Head / Really Stupid `cancelPlayerAction`),
/// STAND_UP_CONFUSION on.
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

/// `start` (`execute_step`): the hook of `BoneHeadBehaviour`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !pos.players[slot as usize].has_skill(SkillId::BoneHead) {
        return Flow::Next;
    }
    // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
    if pos.acting.used_skills.has(SkillId::BoneHead) {
        return Flow::Next;
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    // `minimum_roll_confusion(true)`
    let successful = skill_roll_successful(roll, 2);
    pos.acting.used_skills.insert(SkillId::BoneHead);
    if successful {
        return Flow::Next;
    }
    if !no_re_roll_offer(pos) {
        return Flow::Unported;
    }
    cancel_player_action(pos);
    // `mark_target_selection_failed`
    pos.fail_target();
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
    use crate::props::{Prop, PropSet};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, STANDING};
    use crate::state::SkillSet;

    const STEP: StepId = StepId::BoneHead;
    const SKILL: SkillId = SkillId::BoneHead;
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

    /// Runs the step through the machine: the halt, the label of the step the machine stands
    /// at, and the context.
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

    fn end_player_action() -> Param {
        Param { key: ParamKey::EndPlayerAction, v: 1 }
    }

    fn prop_set(p: Prop) -> PropSet {
        let mut s = PropSet::EMPTY;
        s.0[p.0 as usize >> 6] |= 1 << (p.0 as usize & 63);
        s
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        // No Bone Head.
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        let before = c.pos.board.state(P);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), (Halt::Decision, Label::None));
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), before);
        assert!(c.c.pos.acting.used_skills.is_empty());
        // Nobody acting.
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.slot = NO_SLOT;
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), (Halt::Decision, Label::None));
        assert_eq!(c.c.dice.n, 0);
    }

    /// step_bone_head.rs: the turn modes without negative traits skip the roll.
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
            assert_eq!((halt, label), (Halt::Decision, Label::None), "{mode:?}");
            assert!(c.c.pos.acting.used_skills.is_empty());
        }
        // Every other mode rolls (here: a blitz kick-off turn).
        let mut c = ctx(&[4], PlayerAction::Move);
        c.pos.g.turn_mode = TurnMode::Blitz;
        let (_, _, c) = drive(c);
        assert_eq!(c.c.dice.n, 1);
    }

    /// The roll is made once per activation (`hasUnusedSkill` on the acting player).
    #[test]
    fn a_skill_used_this_activation_is_not_rolled_again() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), (Halt::Decision, Label::None));
        assert_eq!(c.c.dice.n, 0);
        // The player's own used set does not count.
        let mut c = ctx(&[5], PlayerAction::Move);
        c.pos.players[P as usize].used.insert(SKILL);
        let (_, _, c) = drive(c);
        assert_eq!(c.c.dice.n, 1);
    }

    /// 2+ succeeds: the skill is marked on the acting player only, the action goes on.
    #[test]
    fn a_roll_of_two_or_more_passes() {
        for roll in [&[2][..], &[3], &[4], &[5], &[6]] {
            let c = ctx(roll, PlayerAction::Blitz);
            let (halt, label, c) = drive(c);
            assert_eq!((halt, label), (Halt::Decision, Label::None));
            assert!(c.got.is_empty());
            assert_eq!(c.c.dice.n, 1);
            assert!(c.c.pos.acting.used_skills.has(SKILL));
            assert!(c.c.pos.players[P as usize].used.is_empty());
            assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
            assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED);
        }
    }

    /// A 1 with no re-roll to offer: confused and inactive, the pass coordinate cleared, the
    /// failure label, END_PLAYER_ACTION published.
    #[test]
    fn a_failed_roll_cancels_the_action() {
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.g.pass_coordinate = Coord::new(9, 9);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), (Halt::Decision, Label::END_SELECTING));
        assert_eq!(c.got, [(Label::None, end_player_action()), (Label::END_SELECTING, end_player_action())]);
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_CONFUSED)));
        assert_eq!(c.c.pos.g.pass_coordinate, Coord::NONE);
        assert!(c.c.pos.acting.used_skills.has(SKILL));
        assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED);
        assert_eq!(c.c.pos.turn[1].flags, 0);
    }

    /// `cancel_negatrait_player_action`: the action of the turn is spent.
    #[test]
    fn a_failed_roll_spends_the_action_of_the_turn() {
        for (action, bit) in [
            (PlayerAction::Blitz, td::BLITZ_USED),
            (PlayerAction::BlitzMove, td::BLITZ_USED),
            (PlayerAction::KickEmBlitz, td::BLITZ_USED),
            (PlayerAction::StandUpBlitz, td::BLITZ_USED),
            (PlayerAction::KickTeamMate, td::KTM_USED),
            (PlayerAction::KickTeamMateMove, td::KTM_USED),
            (PlayerAction::Pass, td::PASS_USED),
            (PlayerAction::PassMove, td::PASS_USED),
            (PlayerAction::ThrowTeamMate, td::TTM_USED),
            (PlayerAction::ThrowTeamMateMove, td::TTM_USED),
            (PlayerAction::HandOver, td::HAND_OVER_USED),
            (PlayerAction::HandOverMove, td::HAND_OVER_USED),
            (PlayerAction::Foul, td::FOUL_USED),
            (PlayerAction::FoulMove, td::FOUL_USED),
            (PlayerAction::SecureTheBall, td::SECURE_THE_BALL_USED),
            (PlayerAction::Punt, td::PUNT_USED),
            (PlayerAction::PuntMove, td::PUNT_USED),
            (PlayerAction::Block, 0),
            (PlayerAction::Move, 0),
            (PlayerAction::StandUp, 0),
            (PlayerAction::KickEmBlock, 0),
        ] {
            let (halt, label, c) = drive(ctx(&[1], action));
            assert_eq!((halt, label), (Halt::Decision, Label::END_SELECTING), "{action:?}");
            assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED | bit, "{action:?}");
        }
    }

    /// The away team's turn data when the away team plays.
    #[test]
    fn the_playing_teams_turn_data_is_marked() {
        let mut c = ctx(&[1], PlayerAction::Blitz);
        let away = 40;
        c.pos.g.home_playing = false;
        c.pos.board.set_coord(away, Coord::new(7, 7));
        c.pos.board.set_state(away, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        c.pos.players[away as usize].set_skills(skills);
        c.pos.acting.slot = away;
        c.pos.turn[0].flags = 0;
        c.pos.turn[1].set_flag(td::REROLL_USED, true);
        let (halt, label, c) = drive(c);
        assert_eq!((halt, label), (Halt::Decision, Label::END_SELECTING));
        assert_eq!(c.c.pos.turn[1].flags, td::REROLL_USED | td::BLITZ_USED);
        assert_eq!(c.c.pos.turn[0].flags, 0);
        assert_eq!(c.c.pos.board.state(away), Some(PState(STANDING | BIT_CONFUSED)));
    }

    /// Sneakiest of the Lot's property keeps the foul.
    #[test]
    fn an_additional_foul_is_not_spent() {
        let mut c = ctx(&[1], PlayerAction::Foul);
        c.pos.players[P as usize].set_temp_props(prop_set(prop::ALLOWS_ADDITIONAL_FOUL));
        let (_, label, c) = drive(c);
        assert_eq!(label, Label::END_SELECTING);
        assert_eq!(c.c.pos.turn[0].flags, td::REROLL_USED);
    }

    /// STAND_UP_CONFUSION: a player who was standing up ends prone, confused and inactive.
    #[test]
    fn a_player_standing_up_stays_down_confused() {
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        let (_, label, c) = drive(c);
        assert_eq!(label, Label::END_SELECTING);
        assert_eq!(c.c.pos.board.state(P), Some(PState(PRONE | BIT_CONFUSED)));
    }

    /// A failed roll with a re-roll that may be on offer is not decided here. The die was
    /// rolled and the skill marked, as in the engine before it asks.
    #[test]
    fn a_failed_roll_with_a_possible_re_roll_is_unported() {
        // The team re-roll is open (none used; whether one is left does not matter: mascot).
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.turn[0].flags = 0;
        let (halt, _, c) = drive(c);
        assert_eq!(halt, Halt::Unported(STEP));
        assert_eq!(c.c.dice.n, 1);
        assert!(c.got.is_empty());
        assert_eq!(c.c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        // A single-die re-roll skill, or Pro.
        for p in [prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD, prop::CAN_REROLL_ONCE_PER_TURN] {
            let mut c = ctx(&[1], PlayerAction::Move);
            c.pos.players[P as usize].set_temp_props(prop_set(p));
            assert_eq!(drive(c).0, Halt::Unported(STEP));
        }
        // The acting player is not on the playing team.
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.g.home_playing = false;
        c.pos.turn[1].set_flag(td::REROLL_USED, true);
        assert_eq!(drive(c).0, Halt::Unported(STEP));
    }

    /// The turn modes that prohibit team re-rolls close the offer without a used re-roll.
    #[test]
    fn a_turn_mode_without_team_re_rolls_needs_no_used_re_roll() {
        for mode in [TurnMode::Kickoff, TurnMode::DumpOff, TurnMode::QuickSnap, TurnMode::BetweenTurns] {
            let mut c = ctx(&[1], PlayerAction::Move);
            c.pos.turn[0].flags = 0;
            c.pos.turn[0].rerolls = 3;
            c.pos.g.turn_mode = mode;
            let (halt, label, _) = drive(c);
            assert_eq!((halt, label), (Halt::Decision, Label::END_SELECTING), "{mode:?}");
        }
    }

    /// `set_parameter`: the failure label only, never consumed.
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
