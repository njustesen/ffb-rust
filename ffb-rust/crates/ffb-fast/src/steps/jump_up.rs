//! `StepJumpUp`: `ffb-engine/src/step/action/select/step_jump_up.rs` with its bb2025 hook,
//! `ffb-engine/src/skill_behaviour/mixed/jump_up_behaviour.rs` `execute_hook_1121` (the
//! OPTIONAL_DODGE_MODIFIERS flow, on at the newest revision).
//!
//! The paths without a roll: no acting player; no roll kept, no re-roll used and the player
//! not (standing up, not moved, with an unused Jump Up); an action that is not a block action.
//! And the kept failure (`endPlayerAction` set): prone and inactive, END_PLAYER_ACTION, the
//! failure label.
//!
//! The Jump Up roll of a block action, in the engine's order:
//!
//! 1. an answered offer first: declined, or the team re-roll did not work (`crate::reroll`,
//!    with its Loner roll): the failure; else re-roll used and the kept roll cleared;
//! 2. one d6 unless a roll is kept, against the agility with modifiers - 1 (at least 2);
//! 3. Jump Up is marked used;
//! 4. success: has moved, no longer standing up, the next step;
//! 5. failure: the re-rolled action is set; before a re-roll the dialog (`reroll::choice`):
//!    with a prompt the step waits, awaiting set and the source "Team ReRoll"; else the failure.
//!
//! Unported: a roller with Consummate Professional (the dialog's modifier options), an offer
//! `crate::reroll` does not decide, an accepted re-roll that is not the team re-roll, a command
//! that is not a re-roll answer.
//!
//! Payload: the failure label, four of the 1121 state fields (the kept roll, awaiting rescue,
//! re-roll used, end player action) and the re-roll state.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::SKILLS_USAGE_REGULAR;
use crate::pstate::PRONE;
use crate::reroll::{self, action, source, Bare, Choice};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const ROLL: usize = 1;
pub const AWAITING_RESCUE: usize = 2;
pub const RE_ROLL_USED: usize = 3;
pub const END_PLAYER_ACTION: usize = 4;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("jumpUpRoll", ROLL, FieldKind::Int, 0),
    Field::flag("awaitingRescue", AWAITING_RESCUE),
    Field::flag("reRollUsed", RE_ROLL_USED),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets, and the chosen modifier skills.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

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

/// `start` (`execute_step`, then the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // The 1121 `execute_step` sets `game.dialog_parameter = None` on every run (and
    // `fail_jump_up` again): the id stays, nothing is counted.
    if D::RECORDS {
        crate::report::dialog_op(&mut ctx.dice, crate::report::dlg_op::CLEAR_PARAMETER, false);
    }
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if e.p[END_PLAYER_ACTION] != 0 {
        return fail_jump_up(pos, e, fx);
    }
    // The answer to an open offer (no modifier skill is ever selected here).
    if e.p[AWAITING_RESCUE] != 0 {
        let src = reroll::source_of(e.p[RR], 0);
        if reroll::action_of(e.p[RR], 0) != action::JUMP_UP || (e.p[RE_ROLL_USED] != 0 && src != source::NONE) {
            return Flow::Unported;
        }
        e.p[AWAITING_RESCUE] = 0;
        let used = src != source::NONE && super::re_rolled(reroll::use_source(pos, &mut ctx.dice, src));
        if !used {
            return fail_jump_up(pos, e, fx);
        }
        e.p[RE_ROLL_USED] = 1;
        e.p[ROLL] = 0;
    }
    // `execute_hook_1121`
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[slot as usize];
    let jump_up = SkillId::JumpUp;
    let has_unused_jump_up = p.has_skill(jump_up) && !pos.used[slot as usize].has(jump_up) && !pos.acting.used_skills.has(jump_up);
    let entered = e.p[ROLL] > 0
        || e.p[RE_ROLL_USED] != 0
        || (pos.acting.flag(ap::STANDING_UP) && !pos.acting.flag(ap::HAS_MOVED) && has_unused_jump_up);
    if !entered {
        return Flow::Next;
    }
    pos.g.concession_possible = false;
    let player_action = pos.acting.action;
    if !(player_action.is_some_and(is_block_action) || player_action == Some(PlayerAction::MultipleBlock)) {
        return Flow::Next;
    }
    // The optional modifier of Consummate Professional (the dialog's modifier options).
    if p.has_skill(SkillId::ConsummateProfessional) {
        debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // `jump_up_modifier_selection_service::find_modifiers`: the agility with modifiers and the
    // collection's one modifier, "Jump Up" -1.
    let minimum = (p.stats[stat::AG] as i32 - 1).max(2);
    let rolled = e.p[ROLL] == 0;
    if rolled {
        e.p[ROLL] = ctx.dice.d6(RollKind::Other) as i16;
    }
    let successful = reroll::skill_roll_successful(e.p[ROLL] as i32, minimum);
    // `ReportJumpUpRoll(player, successful, roll, minimum, reRollUsed, ["Jump Up"])`, for a
    // roll made now only.
    if D::RECORDS && rolled {
        let re_rolled = e.p[RE_ROLL_USED] != 0;
        ctx.dice.report(crate::report::Rep::JumpUpRoll { slot, ok: successful, roll: e.p[ROLL] as i8, minimum: minimum as i8, re_rolled });
    }
    let pos = &mut ctx.pos;
    // `mark_skill_used`
    pos.acting.used_skills.insert(jump_up);
    if SKILLS_USAGE_REGULAR[jump_up as usize >> 6] >> (jump_up as usize & 63) & 1 == 0 {
        pos.used[slot as usize].insert(jump_up);
    }
    if successful {
        e.p[AWAITING_RESCUE] = 0;
        pos.acting.set_flag(ap::HAS_MOVED, true);
        pos.acting.set_flag(ap::STANDING_UP, false);
        return Flow::Next;
    }
    reroll::set_action(&mut e.p[RR], 0, action::JUMP_UP);
    // `ask_for_re_roll_modifier_choice_for` with no option; no re-roll after a re-roll.
    let asked = e.p[RE_ROLL_USED] == 0
        && match reroll::choice(pos, action::JUMP_UP, false) {
            Choice::Asked(_) => true,
            Choice::None => false,
            Choice::Unknown => {
                // (m37 r6, class a) `reroll::choice` is Unknown only for an acting player off
                // the playing team, which play never makes (the fast path's random positions do).
                #[cfg(not(test))]
                debug_assert!(false, "JumpUp: a player off the playing team");
                return Flow::Unported;
            }
        };
    if !asked {
        return fail_jump_up(pos, e, fx);
    }
    e.p[AWAITING_RESCUE] = 1;
    reroll::set_source(&mut e.p[RR], 0, source::TEAM);
    if D::RECORDS {
        crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
    }
    Flow::Continue
}

/// `fail_jump_up`: prone and inactive, END_PLAYER_ACTION, the failure label.
fn fail_jump_up(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = pos.acting.slot;
    e.p[AWAITING_RESCUE] = 0;
    e.p[END_PLAYER_ACTION] = 1;
    if slot != NO_SLOT {
        if let Some(ps) = pos.board.state(slot) {
            pos.board.set_state(slot, ps.change_base(PRONE).change_active(false));
        }
    }
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `handle_command`: the answer to the re-roll prompt. A bare accept is the team re-roll when
/// the prompt lists one.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if e.p[AWAITING_RESCUE] == 0 || e.p[END_PLAYER_ACTION] != 0 || reroll::action_of(e.p[RR], 0) != action::JUMP_UP {
        return Flow::Unported;
    }
    let src = match a.kind {
        act::DECLINE_RE_ROLL => source::NONE,
        act::USE_RE_ROLL if reroll::choice(&ctx.pos, action::JUMP_UP, false) == Choice::Asked(Bare::Team) => source::TEAM,
        _ => return Flow::Unported,
    };
    reroll::set_source(&mut e.p[RR], 0, src);
    start(ctx, e, fx)
}

/// `set_parameter`: the failure label. Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, STANDING};
    use crate::state::SkillSet;

    const P1: u8 = 3;

    /// The engine tests' `make_game_block_standing_up`: a standing-up blocker that has not
    /// moved, with or without Jump Up.
    fn block_standing_up(jump_up: bool) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.board.set_coord(P1, Coord::new(5, 7));
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE));
        c.pos.players[P1 as usize].stats = [6, 3, 3, 4, 8];
        assert_eq!(c.pos.players[P1 as usize].stats[stat::AG], 3);
        if jump_up {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::JumpUp);
            c.pos.players[P1 as usize].set_skills(skills);
        }
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(PlayerAction::Block);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c.pos.g.concession_possible = true;
        c
    }

    fn step() -> Entry {
        Entry::new(StepId::JumpUp).with(GOTO_ON_FAILURE, Label::END_SELECTING as i16)
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// The pass-through leaves the position as it is.
    fn passes(c: &mut Ctx<SeededDice>) {
        let (acting, state) = (c.pos.acting, c.pos.board.state(P1));
        let mut e = step();
        assert_eq!(run(c, &mut e), Flow::Next);
        assert_eq!(e, step());
        assert_eq!(c.pos.acting, acting);
        assert_eq!(c.pos.board.state(P1), state);
        assert!(c.pos.g.concession_possible);
    }

    /// `no_acting_player_skips`.
    #[test]
    fn no_acting_player_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.acting.slot = NO_SLOT;
        passes(&mut c);
    }

    /// `not_standing_up_skips`, `already_moved_skips`, `no_jump_up_skill_skips`.
    #[test]
    fn a_player_with_nothing_to_roll_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        passes(&mut c);
        let mut c = block_standing_up(true);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        passes(&mut c);
        passes(&mut block_standing_up(false));
    }

    /// `skill_already_used_skips`: used on the player, or in this activation.
    #[test]
    fn a_used_jump_up_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.used[P1 as usize].insert(SkillId::JumpUp);
        passes(&mut c);
        let mut c = block_standing_up(true);
        c.pos.acting.used_skills.insert(SkillId::JumpUp);
        passes(&mut c);
    }

    /// `non_block_action_skips` (bb2025: neither moved nor marked used); the hook has entered,
    /// so a concession is no longer possible.
    #[test]
    fn a_jump_up_player_who_does_not_block_goes_on() {
        for action in [Some(PlayerAction::Move), Some(PlayerAction::Blitz), Some(PlayerAction::Foul), None] {
            let mut c = block_standing_up(true);
            c.pos.acting.action = action;
            let acting = c.pos.acting;
            assert_eq!(run(&mut c, &mut step()), Flow::Next, "{action:?}");
            assert_eq!(c.pos.acting, acting);
            assert!(!c.pos.g.concession_possible);
        }
    }

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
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

    /// The AG 3 blocker with Jump Up, on fixed dice, with `rerolls` team re-rolls.
    fn roller(rolls: &'static [i32], rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: block_standing_up(true).pos, dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn go(c: &mut Ctx<Fixed>, e: &mut Entry) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx)
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, kind: u8) -> Flow {
        let mut fx = Box::new(Fx::new());
        command(c, e, &Action::new(kind, 0, 0), &mut fx)
    }

    const FAILED: Flow = Flow::Goto(Label::END_SELECTING);

    /// `multiple_block_triggers_roll`, `successful_roll_...`: every block action rolls; AG 3
    /// with the -1 of Jump Up succeeds on 2; the skill is used, the player has moved.
    #[test]
    fn a_block_action_rolls_against_the_agility_less_one() {
        for action in [
            PlayerAction::Block,
            PlayerAction::MultipleBlock,
            PlayerAction::ViciousVines,
            PlayerAction::BreatheFire,
            PlayerAction::Chainsaw,
            PlayerAction::Stab,
            PlayerAction::ProjectileVomit,
            PlayerAction::Chomp,
        ] {
            let mut c = roller(&[2], 0);
            c.pos.acting.action = Some(action);
            let mut e = step();
            let (flow, fx) = go(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "{action:?}");
            assert!(fx.published(0).is_none());
            assert_eq!((e.p[ROLL], e.p[RR], c.dice.main_calls()), (2, 0, 1));
            assert!(c.pos.acting.flag(ap::HAS_MOVED) && !c.pos.acting.flag(ap::STANDING_UP));
            assert!(c.pos.acting.used_skills.has(SkillId::JumpUp));
            assert!(!c.pos.g.concession_possible);
        }
        // AG 5: 4+.
        for (roll, ok) in [(3, false), (4, true), (1, false), (6, true)] {
            let rolls: &'static [i32] = Box::leak(Box::new([roll]));
            let mut c = roller(rolls, 0);
            c.pos.players[P1 as usize].stats[stat::AG] = 5;
            assert_eq!(go(&mut c, &mut step()).0, if ok { Flow::Next } else { FAILED }, "{roll}");
        }
        // A kept roll is not drawn again.
        let mut c = roller(&[], 0);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        assert_eq!(go(&mut c, &mut step().with(ROLL, 4)).0, Flow::Next);
    }

    /// `failed_roll_goes_to_label_and_makes_prone`: without an offer the failure, kept.
    #[test]
    fn a_failed_roll_without_a_re_roll_fails_the_jump_up() {
        let mut c = roller(&[1], 0);
        let mut e = step();
        let (flow, fx) = go(&mut c, &mut e);
        assert_eq!(flow, FAILED);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE)));
        assert_eq!((e.p[ROLL], e.p[AWAITING_RESCUE], e.p[END_PLAYER_ACTION]), (1, 0, 1));
        assert_eq!(reroll::action_of(e.p[RR], 0), action::JUMP_UP);
        assert!(c.pos.acting.used_skills.has(SkillId::JumpUp) && c.pos.acting.flag(ap::STANDING_UP));
    }

    /// The team re-roll: offered with the roll kept; accepted, a fresh roll and no second
    /// offer; declined, the failure.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let mut c = roller(&[1, 3], 2);
        let mut e = step();
        assert_eq!(go(&mut c, &mut e).0, Flow::Continue);
        assert_eq!((e.p[ROLL], e.p[AWAITING_RESCUE], e.p[RE_ROLL_USED], e.p[END_PLAYER_ACTION]), (1, 1, 0, 0));
        assert_eq!(e.p[RR], action::JUMP_UP | source::TEAM << 5);
        assert_eq!(c.pos.board.state(P1), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Next);
        assert_eq!((e.p[ROLL], e.p[AWAITING_RESCUE], e.p[RE_ROLL_USED]), (3, 0, 1));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert!(c.pos.acting.flag(ap::HAS_MOVED));
        // Accepted, failed again: no second offer although a re-roll is left.
        let mut c = roller(&[1, 1], 2);
        let mut e = step();
        assert_eq!(go(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, e.p[END_PLAYER_ACTION]), (2, 1, 1));
        // Declined.
        let mut c = roller(&[1], 2);
        let mut e = step();
        assert_eq!(go(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL), FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE)));
        // Another command, and a command at a step that does not wait.
        let mut c = roller(&[1], 2);
        let mut e = step();
        assert_eq!(go(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::END_TURN), Flow::Unported);
        assert_eq!(answer(&mut c, &mut step(), act::USE_RE_ROLL), Flow::Unported);
    }

    #[test]
    fn a_modifier_option_and_an_undecided_offer_are_unported() {
        let mut c = roller(&[], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::JumpUp);
        skills.insert(SkillId::ConsummateProfessional);
        c.pos.players[P1 as usize].set_skills(skills);
        // (m37) Consummate Professional is refused at entry (`entry::class_c`).
        crate::entry::assert_refused_at_entry(Flow::Unported, || go(&mut c, &mut step()).0);
        let mut c = roller(&[1], 2);
        c.pos.g.home_playing = false;
        assert_eq!(go(&mut c, &mut step()).0, Flow::Unported);
        // An open offer whose state is not the Jump Up re-roll.
        let mut c = roller(&[], 0);
        assert_eq!(go(&mut c, &mut step().with(AWAITING_RESCUE, 1)).0, Flow::Unported);
    }

    /// `StepJumpUp::execute_step` with `end_player_action` kept → `fail_jump_up`
    /// (`failed_roll_goes_to_label_and_makes_prone`): prone and inactive with the other flags
    /// kept, END_PLAYER_ACTION, the failure label.
    #[test]
    fn a_kept_failure_fails_again() {
        let mut c = block_standing_up(false);
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE | BIT_ROOTED));
        let mut e = step().with(END_PLAYER_ACTION, 1).with(AWAITING_RESCUE, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ROOTED)));
        assert_eq!((e.p[AWAITING_RESCUE], e.p[END_PLAYER_ACTION]), (0, 1));
        assert!(c.pos.g.concession_possible);
        // The publish reaches the step itself, which stores nothing for it.
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }

    /// `set_parameter_stores_goto_label`.
    #[test]
    fn the_failure_label_is_stored() {
        let mut e = Entry::new(StepId::JumpUp);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e, step());
    }
}
