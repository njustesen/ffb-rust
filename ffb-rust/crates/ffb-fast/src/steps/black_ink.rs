//! bb2025 `StepBlackInk`: `ffb-engine/src/step/bb2025/step_black_ink.rs`, in full, on the
//! newest revision (TRICKSTER_GAZE on). The twin of `auto_gaze_zoat` (12-25).
//!
//! No acting player, or one without Black Ink or whose own set has it used: the next step. The
//! end of the turn or of the action, or a player standing up: GOTO_LABEL_ON_FAILURE. Without a
//! chosen player: the players of the other team next to him who are standing or prone and not
//! distracted (`find_adjacent_opponents`); none, the next step; else the step waits (the
//! BLACK_INK player choice). With a chosen player: once, a target with
//! `canMoveBeforeBeingBlocked` first gets a TRICKSTER step (STAR_PLAYER_RULE) over this one,
//! which runs again after it; then the target is confused, Black Ink is marked used and the move
//! squares are worked out. (The sound, the dialog, the dice decorations and the reports are not
//! carried.)
//!
//! Commands: the player (`act::SELECT_PLAYER`), the empty choice (the acting player's old state
//! comes back unless he has acted; the next step), CLIENT_END_TURN; every other command reruns
//! the step.
//!
//! Unported: the move squares `moves::update_move_squares` does not hold, a failure label of
//! none. (The TRICKSTER step it pushes is built with a TARGET_PLAYER_ID, which `trickster` does
//! not hold: it hands back.)
//!
//! Payload: as `auto_gaze_zoat` (the three flags, the failure label, the chosen player, the old
//! player state). The engine's MOVE_SQUARE_ARRAY is always empty.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::reroll::mark_skill_used;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::auto_gaze_zoat::{trickster, FAILURE, FLAGS, F_END_PLAYER_ACTION, F_END_TURN, F_TRICKSTER_HANDLED, OLD, PH_OLD, PLAYER};
use crate::steps::block_ball_and_chain::word_state;
use crate::steps::Field;

pub const FIELDS: &[Field] = crate::steps::auto_gaze_zoat::FIELDS;
pub const UNSET: &[&str] = &[];

/// `find_adjacent_opponents`: a player of the other team next to the acting player who is
/// standing or prone and not distracted.
fn any_target(pos: &Position, acting: Slot) -> bool {
    targets(pos, acting) != 0
}

/// The players of the BLACK_INK player choice ([`any_target`]'s players), a bit a slot: the
/// legal list's dialog rule.
pub fn targets(pos: &Position, acting: Slot) -> u64 {
    let at = pos.board.coord(acting);
    let home = is_home_slot(acting);
    let mut out = 0u64;
    let mut s = 0;
    while s < SLOTS {
        let o = s as Slot;
        s += 1;
        if is_home_slot(o) == home {
            continue;
        }
        let c = pos.board.coord(o);
        if !c.is_some() || !c.is_adjacent(at) {
            continue;
        }
        if pos.board.state(o).is_some_and(|ps| (ps.is_standing() || ps.is_prone()) && !ps.is_distracted()) {
            out |= 1 << o;
        }
    }
    out
}

/// `start` (`execute_step`), on copies: nothing changes when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let (mut pos, mut entry) = (ctx.pos, *e);
    let flow = execute(&mut pos, &mut entry, fx);
    if flow != Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    }
    // The wait for the choice (only there): `ReportSkillUse(acting, Black Ink, true,
    // DISTRACT_OPPONENT)`.
    if D::RECORDS && flow == Flow::Continue {
        ctx.dice.report(crate::report::Rep::SkillUse { slot: ctx.pos.acting.slot, skill: SkillId::BlackInk, used: true, use_: crate::report::su::DISTRACT_OPPONENT, null_skill: false });
        // `DialogPlayerChoiceParameter(acting team, BLACK_INK, ..)`, no timer stop.
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
    }
    flow
}

fn execute(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    // `p.has_skill(BlackInk) && !p.used_skills.contains(BlackInk)`: the player's own set.
    if !pos.players[acting as usize].has_skill(SkillId::BlackInk) || pos.used[acting as usize].has(SkillId::BlackInk) {
        return Flow::Next;
    }
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 || pos.acting.flag(ap::STANDING_UP) {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None {
            // (a) `seqs::black_ink` pushes the step with the failure label END_SELECTING.
            debug_assert!(false, "a star-skill step without its failure label");
            return Flow::Unported;
        }
        return Flow::Goto(failure);
    }
    if e.p[PLAYER] == 0 {
        let at = pos.board.coord(acting);
        if !at.is_some() || !any_target(pos, acting) {
            return Flow::Next;
        }
        return Flow::Continue;
    }
    let target = (e.p[PLAYER] - 1) as Slot;
    if e.p[FLAGS] & F_TRICKSTER_HANDLED == 0 {
        e.p[FLAGS] |= F_TRICKSTER_HANDLED;
        if pos.players[target as usize].has_prop(crate::props::prop::CAN_MOVE_BEFORE_BEING_BLOCKED) {
            trickster(fx, target);
            fx.push_self();
            return Flow::Next;
        }
    }
    if let Some(state) = pos.board.state(target) {
        pos.board.set_state(target, state.change_confused(true));
    }
    mark_skill_used(pos, acting, SkillId::BlackInk);
    let jumping = pos.acting.flag(ap::JUMPING);
    if crate::moves::update_move_squares(pos, jumping).is_err() {
        return Flow::Unported;
    }
    Flow::Next
}

/// `handle_command`: the player, the empty choice (the old state back unless the acting player
/// has acted; the next step), the end of the turn; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::SELECT_NONE => {
            let acting = ctx.pos.acting.slot;
            // `ReportSkillUse(acting, Black Ink, false, DISTRACT_OPPONENT)` with an acting player.
            if D::RECORDS && acting != NO_SLOT {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: acting, skill: SkillId::BlackInk, used: false, use_: crate::report::su::DISTRACT_OPPONENT, null_skill: false });
            }
            if !crate::acting::acted(&ctx.pos) && acting != NO_SLOT && e.phase & PH_OLD != 0 {
                ctx.pos.board.set_state(acting, word_state(e.p[OLD]));
            }
            return Flow::Next;
        }
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a as usize >= SLOTS {
                return Flow::Unported;
            }
            e.p[PLAYER] = a.a + 1;
        }
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: stored, nothing consumed (as `auto_gaze_zoat`).
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    crate::steps::auto_gaze_zoat::set_param(e, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::Coord;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ACT: Slot = 0;
    const OPP: Slot = 40;

    /// After `make_game_with_black_ink`: the inker at (10,7), acting a MOVE.
    fn game() -> Ctx<crate::dice::SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BlackInk);
        pos.players[ACT as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(ACT, Coord::new(10, 7));
        pos.board.set_state(ACT, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ACT;
        pos.acting.action = Some(crate::enums::PlayerAction::Move);
        Ctx { pos, dice: crate::dice::SeededDice::new(1), path: crate::geom::Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::BlackInk);
        e.p[FAILURE] = Label::END_SELECTING as i16;
        e
    }

    /// step_black_ink.rs `no_skill_returns_next_step`, `end_turn_goes_to_label`,
    /// `end_player_action_goes_to_label`, `no_eligible_opponents_returns_next_step`.
    #[test]
    fn the_gates_before_the_choice() {
        let mut c = game();
        c.pos.players[ACT as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        for bit in [F_END_TURN, F_END_PLAYER_ACTION] {
            let mut c = game();
            let mut e = entry();
            e.p[FLAGS] = bit;
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        }
        let mut c = game();
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
    }

    /// `confuses_auto_selected_target`, `confusing_target_recomputes_move_squares`,
    /// `a_distracted_opponent_is_not_a_target_and_the_use_is_distract_opponent`: one adjacent
    /// target (standing, or prone) still asks; the chosen one is confused and Black Ink is
    /// marked used; a distracted opponent is no target.
    #[test]
    fn the_chosen_opponent_is_confused() {
        for base in [STANDING, PRONE] {
            let mut c = game();
            c.pos.board.set_coord(OPP, Coord::new(11, 7));
            c.pos.board.set_state(OPP, PState(base | BIT_ACTIVE));
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert!(!c.pos.board.state(OPP).unwrap().is_confused());
            let flow = command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut Box::new(Fx::new()));
            assert_eq!(flow, Flow::Next);
            assert!(c.pos.board.state(OPP).unwrap().is_confused());
            assert!(c.pos.acting.used_skills.has(SkillId::BlackInk));
        }
        let mut c = game();
        c.pos.board.set_coord(OPP, Coord::new(11, 7));
        c.pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE).change_confused(true));
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
    }

    /// `a_trickster_target_may_move_before_the_ink_from_the_switch_on`: a TRICKSTER step over
    /// this one, which runs again after it and confuses the target without asking again.
    #[test]
    fn a_trickster_target_moves_first() {
        let mut c = game();
        c.pos.board.set_coord(OPP, Coord::new(11, 7));
        c.pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Trickster);
        c.pos.players[OPP as usize].set_skills(skills);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut fx), Flow::Next);
        assert_eq!(fx.pushed()[0].step, StepId::Trickster);
        assert!(!c.pos.board.state(OPP).unwrap().is_confused());
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert!(c.pos.board.state(OPP).unwrap().is_confused());
    }

    /// `set_parameter_wiring`.
    #[test]
    fn the_parameters_are_stored() {
        use crate::enums::ParamKey as K;
        let mut e = Entry::new(StepId::BlackInk);
        for (key, v) in [(K::EndTurn, 1), (K::EndPlayerAction, 1), (K::GotoLabelOnFailure, Label::END_SELECTING as i32)] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p[FLAGS], F_END_TURN | F_END_PLAYER_ACTION);
        assert_eq!(e.p[FAILURE], Label::END_SELECTING as i16);
    }

    /// `declining_restores_the_old_state_when_not_acted`.
    #[test]
    fn the_decline_gives_the_old_state_back() {
        let mut c = game();
        let mut e = entry();
        assert_eq!(set_param(&mut e, &Param { key: crate::enums::ParamKey::OldPlayerState, v: PRONE as i32 }), Recv::Pass);
        let flow = command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut Box::new(Fx::new()));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(ACT), Some(PState(PRONE)));
    }
}
