//! Look Into My Eyes (Boa Kon'ssstriktr, 12-27): `StepInitLookIntoMyEyes`
//! (`ffb-engine/src/step/mixed/step_init_look_into_my_eyes.rs`) and the bb2025
//! `StepLookIntoMyEyes` (`ffb-engine/src/step/bb2025/step_look_into_my_eyes.rs`), in full on
//! the path StepEndSelecting opens (`seqs::look_into_my_eyes`: the activation, then
//! INIT_LOOK_INTO_MY_EYES, FOUL_APPEARANCE, TRICKSTER for STAR_PLAYER_RULE, this step labelled END
//! with PUSH_SELECT true and no end label).
//!
//! [`init_look_into_my_eyes`]: the game's defender is cleared; then the opponent who stands on the ball's square
//! next to the acting player and can be blocked (standing or moving) is the defender (only one
//! player can stand on the ball's square, so the engine's order of the adjacent squares does
//! not matter).
//!
//! [`look_into_my_eyes`]:
//! 1. No acting player: the next step. One without the skill or with it used (his own set):
//!    the "failed" dialog (below), the skill not marked.
//! 2. The end of the turn or of the action: the skill marked used, the player's action
//!    cancelled, the EndPlayerAction sequence (no feeding, the two flags).
//! 3. The re-roll answer (`reRolledAction` LOOK_INTO_MY_EYES): a declined offer or a source
//!    that does not work: the skill marked used, the dialog.
//! 4. With a defender: one d6, 2 or more. A success puts the ball on the acting player's square,
//!    marks the skill used, cancels the action and pushes EndPlayerAction (END_PLAYER_ACTION).
//!    A failed first roll asks for a re-roll (`reroll::offer_with`, no skill re-rolls the steal:
//!    the team re-roll, the mascot, Pro; the step waits with the team re-roll as source); a
//!    failed re-roll, or nothing to offer: the skill marked used, the dialog.
//! 5. Without a defender: the skill marked used, the action cancelled, EndPlayerAction
//!    (END_PLAYER_ACTION).
//!
//! The dialog ("Look Into My Eyes failed, you may continue your action"): the step waits
//! ([`PH_DIALOG`]); any command then ends it, with the Select sequence pushed when PUSH_SELECT
//! holds. Cancelling the action: a blitz uses the turn's blitz, a blitz, gaze or keg gives the
//! turn mode its last value and clears the stack; a kick or throw team-mate uses the turn's
//! KTM / TTM; a foul the turn's foul unless the player `allowsAdditionalFoul`.
//!
//! Not in the engine's JSON, so not in the payload: PUSH_SELECT (it is true exactly when the
//! step has no end label: StepEndSelecting pushes `true` with none, StepSelectBlitzTarget
//! `false` with its label, `push_select`), and the dialog wait (the engine's `awaiting_ack`;
//! [`PH_DIALOG`], a phase bit the bridge neither loads nor compares). A waiting entry the fast
//! core did not start itself ([`PH_STARTED`] clear: loaded from the engine) with a re-roll
//! source is either the offer or the dialog after a re-roll that did not work: unported. With
//! no source it can only be the dialog.
//!
//! Payload: the re-roll state ([`RR`], the `reroll` convention with the step's own action list
//! [`ACTION_NAMES`]), the two flags ([`FLAGS`]), the end label ([`GOTO_ON_END`]).

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey as K, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, mark_skill_used, Answered, Offer};
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::Entry;
use crate::state::{td, Position};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::{Field, FieldKind};

/// `StepInitLookIntoMyEyes`.
pub mod init_look_into_my_eyes {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// The opponent on the ball's square next to the acting player who can be blocked.
    pub fn target(pos: &Position) -> Slot {
        let acting = pos.acting.slot;
        if acting == NO_SLOT {
            return NO_SLOT;
        }
        let at = pos.board.coord(acting);
        let ball = pos.g.ball;
        if !at.is_some() || !ball.is_some() || !ball.is_on_pitch() || !ball.is_adjacent(at) {
            return NO_SLOT;
        }
        let p = pos.board.player_at(ball);
        if p == NO_SLOT || is_home_slot(p) == pos.g.home_playing {
            return NO_SLOT;
        }
        if pos.board.state(p).is_some_and(|s| s.can_be_blocked()) {
            p
        } else {
            NO_SLOT
        }
    }

    /// `start` (`execute_step`): the defender cleared, then the target found.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        ctx.pos.g.defender = NO_SLOT;
        ctx.pos.g.defender = target(&ctx.pos);
        Flow::Next
    }

    /// `handle_command` = `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// `set_parameter` is `false`.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
pub const RR: usize = 0;
pub const FLAGS: usize = 1;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const GOTO_ON_END: usize = 2;

/// `Entry::phase`: the step waits in the "failed" dialog (the engine's `awaiting_ack`).
pub const PH_DIALOG: u8 = 1;
/// `Entry::phase`: the fast core started this entry itself (not loaded from the engine).
pub const PH_STARTED: u8 = 2;

/// The step's re-rolled actions (`re_rolled_actions::java_name`): LOOK_INTO_MY_EYES = 1.
pub const ACTION_NAMES: &[&str] = &["Look Into My Eyes"];
const LOOK_INTO_MY_EYES: i16 = 1;

/// The steal succeeds on 2 or more (`roll > 1`).
const MINIMUM_ROLL: i32 = 2;

/// `StepLookIntoMyEyes`.
pub mod look_into_my_eyes {
    use super::*;

    pub const FIELDS: &[Field] = &[
        Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
        reroll::source_field(RR, 0),
        Field::bit("endTurn", FLAGS, 0),
        Field::bit("endPlayerAction", FLAGS, 1),
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
    ];
    /// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// PUSH_SELECT: true exactly when the step has no end label (the module note).
    pub fn push_select(e: &Entry) -> bool {
        Label::from_u8(e.p[GOTO_ON_END] as u8) == Label::None
    }

    /// `start` (`execute_step`), on copies: nothing changes when it is unported.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let (mut pos, mut entry) = (ctx.pos, *e);
        entry.phase |= PH_STARTED;
        let flow = execute(&mut pos, &mut entry, &mut ctx.dice, fx);
        if flow != Flow::Unported {
            (ctx.pos, *e) = (pos, entry);
        }
        flow
    }

    fn execute<D: Dice>(pos: &mut Position, e: &mut Entry, dice: &mut D, fx: &mut Fx) -> Flow {
        let acting = pos.acting.slot;
        if acting == NO_SLOT {
            return Flow::Next;
        }
        let skill = SkillId::LookIntoMyEyes;
        if !pos.players[acting as usize].has_skill(skill) || pos.used[acting as usize].has(skill) {
            return leave(pos, e, fx, acting, false, false, false);
        }
        if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
            let (epa, et) = (e.p[FLAGS] & F_END_PLAYER_ACTION != 0, e.p[FLAGS] & F_END_TURN != 0);
            return leave(pos, e, fx, acting, true, epa, et);
        }
        let re_rolling = reroll::action_of(e.p[RR], 0) == LOOK_INTO_MY_EYES;
        if re_rolling {
            match reroll::answered(pos, dice, e.p[RR], 0, LOOK_INTO_MY_EYES) {
                Answered::Unknown => return Flow::Unported,
                Answered::Failed => return leave(pos, e, fx, acting, true, false, false),
                Answered::ReRoll | Answered::First => {}
            }
        }
        if pos.g.defender == NO_SLOT {
            return leave(pos, e, fx, acting, true, true, false);
        }
        let roll = dice.d6(RollKind::Other);
        if roll >= MINIMUM_ROLL {
            let at = pos.board.coord(acting);
            if at.is_some() {
                pos.g.ball = at;
            }
            return leave(pos, e, fx, acting, true, true, false);
        }
        if !re_rolling {
            match reroll::offer_with(pos, false) {
                Offer::Unknown => return Flow::Unported,
                Offer::Asked => {
                    reroll::set_action(&mut e.p[RR], 0, LOOK_INTO_MY_EYES);
                    reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                    return Flow::Continue;
                }
                Offer::None => {}
            }
        }
        leave(pos, e, fx, acting, true, false, false)
    }

    /// `leave(actingPlayer, skill, endPlayerAction, endTurn)`.
    #[allow(clippy::too_many_arguments)]
    fn leave(pos: &mut Position, e: &mut Entry, fx: &mut Fx, acting: Slot, has_skill: bool, end_player_action: bool, end_turn: bool) -> Flow {
        if has_skill {
            mark_skill_used(pos, acting, SkillId::LookIntoMyEyes);
        }
        if end_player_action || end_turn {
            if cancel_player_action(pos, acting) {
                fx.clear_stack();
            }
            seqs::end_player_action(
                fx,
                &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action, end_turn, check_forgo: false },
            );
            return Flow::Next;
        }
        e.phase |= PH_DIALOG;
        Flow::Continue
    }

    /// `cancelPlayerAction`; true when the stack is to be cleared.
    fn cancel_player_action(pos: &mut Position, acting: Slot) -> bool {
        let restore = |pos: &mut Position| {
            let m = pos.g.last_turn_mode.unwrap_or(pos.g.turn_mode);
            set_turn_mode(pos, m);
        };
        match pos.acting.action {
            Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => {
                pos.set_blitz_used(true);
                restore(pos);
                true
            }
            Some(PlayerAction::Gaze | PlayerAction::GazeMove | PlayerAction::ThrowKeg) => {
                restore(pos);
                true
            }
            Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => {
                pos.active_turn().set_flag(td::KTM_USED, true);
                false
            }
            Some(PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => {
                pos.active_turn().set_flag(td::TTM_USED, true);
                false
            }
            Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
                if !pos.players[acting as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                    pos.active_turn().set_flag(td::FOUL_USED, true);
                }
                false
            }
            _ => false,
        }
    }

    /// `handle_command`: in the dialog any command ends the step (the Select sequence first when
    /// PUSH_SELECT holds); else a declined offer clears the source, then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let source = reroll::source_of(e.p[RR], 0);
        let dialog = e.phase & PH_DIALOG != 0 || (e.phase & PH_STARTED == 0 && source == reroll::source::NONE);
        if dialog {
            e.phase &= !PH_DIALOG;
            if push_select(e) {
                seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            }
            return Flow::Next;
        }
        if e.phase & PH_STARTED == 0 {
            return Flow::Unported;
        }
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

    /// `set_parameter`: END_TURN, END_PLAYER_ACTION, GOTO_LABEL_ON_END stored (PUSH_SELECT is
    /// the end label's absence); nothing consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            K::EndTurn | K::EndPlayerAction => {
                let bit = if p.key == K::EndTurn { F_END_TURN } else { F_END_PLAYER_ACTION };
                e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
            }
            K::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            _ => {}
        }
        Recv::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{init_look_into_my_eyes as init, look_into_my_eyes as step};
    use crate::enums::{StepId, TurnMode};
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ACT: Slot = 0;
    const OPP: Slot = 40;

    /// Dice in the order they are asked for.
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

    /// `make_game_lime`: the actor at (10,7) with the skill, acting a MOVE, home playing.
    fn game(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::LookIntoMyEyes);
        pos.players[ACT as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(ACT, Coord::new(10, 7));
        pos.board.set_state(ACT, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ACT;
        pos.acting.action = Some(PlayerAction::Move);
        pos.turn[0].rerolls = rerolls;
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn with_carrier(mut c: Ctx<Fixed>) -> Ctx<Fixed> {
        c.pos.board.set_coord(OPP, Coord::new(11, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.g.ball = Coord::new(11, 7);
        c.pos.g.ball_in_play = true;
        c
    }

    fn entry() -> Entry {
        Entry::new(StepId::LookIntoMyEyes)
    }

    fn pushed_end_player_action(fx: &Fx) -> bool {
        fx.pushed().iter().any(|e| e.step == StepId::InitFeeding || e.step == StepId::EndFeeding)
    }

    /// step_init_look_into_my_eyes.rs `adjacent_ball_carrier_becomes_defender`,
    /// `no_adjacent_ball_carrier_clears_defender`, `prone_adjacent_ball_carrier_not_chosen`,
    /// `non_adjacent_ball_carrier_not_chosen`.
    #[test]
    fn the_init_step_finds_the_adjacent_carrier() {
        let mut c = with_carrier(game(&[], 0));
        c.pos.g.defender = 45;
        assert_eq!(init::start(&mut c, &mut Entry::new(StepId::InitLookIntoMyEyes), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.defender, OPP);
        let mut c = game(&[], 0);
        c.pos.g.defender = 45;
        init::start(&mut c, &mut Entry::new(StepId::InitLookIntoMyEyes), &mut Fx::new());
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut c = with_carrier(game(&[], 0));
        c.pos.board.set_state(OPP, PState(PRONE));
        init::start(&mut c, &mut Entry::new(StepId::InitLookIntoMyEyes), &mut Fx::new());
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut c = with_carrier(game(&[], 0));
        c.pos.board.set_coord(OPP, Coord::new(15, 10));
        c.pos.g.ball = Coord::new(15, 10);
        init::start(&mut c, &mut Entry::new(StepId::InitLookIntoMyEyes), &mut Fx::new());
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `success_steals_ball`, `no_defender_leaves_with_end_player_action`: the ball moves to the
    /// actor, the skill is marked used, EndPlayerAction is pushed.
    #[test]
    fn a_success_steals_the_ball() {
        let mut c = with_carrier(game(&[4], 0));
        c.pos.g.defender = OPP;
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.ball, Coord::new(10, 7));
        assert!(c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes));
        assert!(pushed_end_player_action(&fx));
        let mut c = game(&[], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 0);
        assert!(c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes));
        assert!(pushed_end_player_action(&fx));
    }

    /// `failure_without_reroll_available_shows_failed_dialog`,
    /// `no_skill_ack_with_push_select_pushes_select_sequence`: the dialog waits; its
    /// acknowledgement pushes the Select sequence (no end label) and ends the step.
    #[test]
    fn a_failure_without_a_re_roll_shows_the_dialog() {
        let mut c = with_carrier(game(&[1], 0));
        c.pos.g.defender = OPP;
        let mut e = entry();
        assert_eq!(step::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_ne!(e.phase & PH_DIALOG, 0);
        assert_eq!(c.pos.g.ball, Coord::new(11, 7));
        assert!(c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes));
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(fx.pushed()[0].step, StepId::InitSelecting);
        // With an end label: no Select sequence.
        let mut c = game(&[], 0);
        c.pos.players[ACT as usize].set_skills(SkillSet::EMPTY);
        let mut e = entry();
        e.p[GOTO_ON_END] = Label::END_SELECTING as i16;
        assert_eq!(step::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty());
        assert!(!c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes), "no skill, nothing marked");
    }

    /// `failure_with_reroll_available_offers_reroll`, `declining_reroll_shows_failed_dialog`,
    /// `accepting_reroll_consumes_trr_and_rerolls`.
    #[test]
    fn a_failure_and_its_re_roll() {
        let mut c = with_carrier(game(&[1, 4], 1));
        c.pos.g.defender = OPP;
        let mut e = entry();
        assert_eq!(step::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.phase & PH_DIALOG, 0);
        assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
        assert_eq!(c.pos.g.ball, Coord::new(10, 7));
        let mut c = with_carrier(game(&[1], 1));
        c.pos.g.defender = OPP;
        let mut e = entry();
        assert_eq!(step::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_ne!(e.phase & PH_DIALOG, 0);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 1));
    }

    /// `end_turn_returns_next_step_and_marks_used`,
    /// `end_player_action_cancel_sets_blitz_used_and_clears_stack`.
    #[test]
    fn the_end_of_the_turn_cancels_the_action() {
        let mut c = game(&[], 0);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.g.turn_mode = TurnMode::Blitz;
        c.pos.g.last_turn_mode = Some(TurnMode::Regular);
        let mut e = entry();
        e.p[FLAGS] = F_END_TURN;
        let mut fx = Box::new(Fx::new());
        assert_eq!(step::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes));
        assert!(fx.clears_stack());
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        assert!(pushed_end_player_action(&fx));
    }

    /// A waiting entry loaded from the engine: with no source it is the dialog; with one it is
    /// unported (the offer or the dialog after a re-roll that did not work).
    #[test]
    fn a_loaded_wait_is_the_dialog_only_without_a_source() {
        let mut c = game(&[], 0);
        let mut e = entry();
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Box::new(Fx::new())), Flow::Next);
        let mut e = entry();
        reroll::set_action(&mut e.p[RR], 0, LOOK_INTO_MY_EYES);
        reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
        assert_eq!(step::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = entry();
        for (key, v) in [(K::EndTurn, 1), (K::EndPlayerAction, 1), (K::GotoLabelOnEnd, Label::END_SELECTING as i32)] {
            assert_eq!(step::set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p[FLAGS], F_END_TURN | F_END_PLAYER_ACTION);
        assert!(!step::push_select(&e));
        assert_eq!(step::set_param(&mut e, &Param { key: K::PushSelect, v: 1 }), Recv::Pass);
    }
}
