//! bb2025 `StepAutoGazeZoat`: `ffb-engine/src/step/bb2025/step_auto_gaze_zoat.rs`, in full, on
//! the newest revision (TRICKSTER_GAZE on).
//!
//! No acting player, or one without an unused skill with `canGazeAutomaticallyThreeSquaresAway`
//! (his own set): the next step. The end of the turn or of the action, or a player standing up:
//! GOTO_LABEL_ON_FAILURE. Without a chosen player: the players of the other team within three
//! squares who are standing and not distracted (`find_players_with_tackle_zones`); none, the
//! next step; else the step waits (the AUTO_GAZE_ZOAT player choice). With a chosen player: once,
//! a target with `canMoveBeforeBeingBlocked` first gets a TRICKSTER step (STAR_PLAYER_RULE) over
//! this one, which runs again after it; then the target is confused, the skill is marked used
//! and the move squares are worked out. (The sound, the dialog, the dice decorations and the
//! reports are not carried.)
//!
//! Commands: the player (`act::SELECT_PLAYER`), the empty choice (the acting player's old state
//! comes back unless he has acted; the next step), CLIENT_END_TURN; every other command reruns
//! the step.
//!
//! Unported: the skill held by several skills or through a temporary property, the move squares
//! `moves::update_move_squares` does not hold, a failure label of none. (The TRICKSTER step it
//! pushes is built with a TARGET_PLAYER_ID, which `trickster` does not hold: it hands back.)
//!
//! Payload: the three flags, the failure label, the chosen player (slot + 1, 0 = none) and the
//! old player state (a state word, held with `PH_OLD`). The engine's MOVE_SQUARE_ARRAY is always
//! empty.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey as K, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{mark_skill_used, only_skill_with};
use crate::rules::{act, Action, Ctx};
use crate::seq::emit;
use crate::seqs::trickster_trigger;
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::{Field, FieldKind};

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const F_TRICKSTER_HANDLED: i16 = 1 << 2;
pub const FAILURE: usize = 1;
/// `player_id`: slot + 1, 0 = none.
pub const PLAYER: usize = 2;
/// `old_player_state`: a state word, held when `PH_OLD` of `Entry::phase` is set.
pub const OLD: usize = 3;
pub const PH_OLD: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::bit("tricksterHandled", FLAGS, 2),
    Field::label("gotoLabelOnFailure", FAILURE),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("playerStateOld", OLD, FieldKind::State, 0).written(PH_OLD),
];
pub const UNSET: &[&str] = &[];

/// `find_players_with_tackle_zones(game, other team, coord, 3)`: a player of the other team
/// within three squares (on the pitch) who is standing and not distracted.
fn any_target(pos: &Position, acting: Slot) -> bool {
    targets(pos, acting) != 0
}

/// The players of the AUTO_GAZE_ZOAT player choice ([`any_target`]'s players), a bit a slot:
/// the legal list's dialog rule.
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
        if !c.is_some() || !c.is_on_pitch() || c == at || (c.x - at.x).abs() > 3 || (c.y - at.y).abs() > 3 {
            continue;
        }
        if pos.board.state(o).is_some_and(|ps| ps.is_standing() && !ps.is_distracted()) {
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
    // The wait for the choice (only there): `ReportSkillUse(acting, skill, true,
    // DISTRACT_OPPONENT)`.
    if D::RECORDS && flow == Flow::Continue {
        report_use(ctx, true);
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
    }
    flow
}

/// `ReportSkillUse(acting, his skill with canGazeAutomaticallyThreeSquaresAway, used,
/// DISTRACT_OPPONENT)`, when he has one.
fn report_use<D: Dice>(ctx: &mut Ctx<D>, used: bool) {
    let acting = ctx.pos.acting.slot;
    if acting == NO_SLOT {
        return;
    }
    if let Some(Some(skill)) = only_skill_with(&ctx.pos, acting, prop::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY) {
        ctx.dice.report(crate::report::Rep::SkillUse { slot: acting, skill, used, use_: crate::report::su::DISTRACT_OPPONENT, null_skill: false });
    }
}

fn execute(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let skill = match only_skill_with(pos, acting, prop::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY) {
        Some(Some(s)) => s,
        Some(None) => return Flow::Next,
        None => {
            // (a) `only_skill_with` is always `Some` since m37.
            debug_assert!(false, "only_skill_with undecided");
            return Flow::Unported;
        }
    };
    if pos.used[acting as usize].has(skill) {
        return Flow::Next;
    }
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 || pos.acting.flag(ap::STANDING_UP) {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None {
            // (a) `seqs::auto_gaze_zoat` pushes the step with the failure label END_SELECTING.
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
        if pos.players[target as usize].has_prop(prop::CAN_MOVE_BEFORE_BEING_BLOCKED) {
            trickster(fx, target);
            fx.push_self();
            return Flow::Next;
        }
    }
    if let Some(state) = pos.board.state(target) {
        pos.board.set_state(target, state.change_confused(true));
    }
    mark_skill_used(pos, acting, skill);
    let jumping = pos.acting.flag(ap::JUMPING);
    if crate::moves::update_move_squares(pos, jumping).is_err() {
        return Flow::Unported;
    }
    Flow::Next
}

/// `TricksterService::trickster_sequence`: TRICKSTER with the trigger STAR_PLAYER_RULE and the
/// target.
pub fn trickster(fx: &mut Fx, target: Slot) {
    static T: crate::seq::Template = crate::seq::Template::new();
    emit(fx, &T, |seq| {
        seq.var(StepId::Trickster, &[(K::TricksterTrigger, trickster_trigger::STAR_PLAYER_RULE), (K::TargetPlayerId, target as i32)])
    });
}

/// `handle_command`: the player, the empty choice (the old state back unless the acting player
/// has acted; the next step), the end of the turn; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::SELECT_NONE => {
            if D::RECORDS {
                report_use(ctx, false);
            }
            let acting = ctx.pos.acting.slot;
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

/// `set_parameter`: stored, nothing consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        K::EndTurn | K::EndPlayerAction => {
            let bit = if p.key == K::EndTurn { F_END_TURN } else { F_END_PLAYER_ACTION };
            e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        }
        K::GotoLabelOnFailure => e.p[FAILURE] = p.v as i16,
        K::OldPlayerState => match state_word(p.v) {
            Some(w) => {
                e.p[OLD] = w;
                e.phase |= PH_OLD;
            }
            None => {
                // (a) The fast core publishes held states only.
                debug_assert!(false, "an OLD_PLAYER_STATE that has no word");
                return Recv::Unknown;
            }
        },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, SkillId};
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ZOAT: Slot = 0;
    const OPP: Slot = 40;

    /// After `add_zoat` / `add_opponent` of the engine's tests: the Zoat at (5,5), acting, an
    /// opponent standing at (6,5).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ExcuseMeAreYouAZoat);
        pos.players[ZOAT as usize] = PlayerData::new([5, 4, 3, 4, 9], skills, PropSet::EMPTY);
        pos.board.set_coord(ZOAT, Coord::new(5, 5));
        pos.board.set_state(ZOAT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(OPP, Coord::new(6, 5));
        pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ZOAT;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::AutoGazeZoat);
        set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry, a: Option<Action>) -> (Flow, Vec<StepId>) {
        let mut fx = Box::new(Fx::new());
        let flow = match a {
            None => start(c, e, &mut fx),
            Some(a) => command(c, e, &a, &mut fx),
        };
        assert_eq!(c.dice.calls, 0);
        (flow, fx.pushed().iter().map(|e| e.step).collect())
    }

    /// `start_returns_next_step_when_no_gaze_skill`, `no_eligible_opponents_returns_next_step`:
    /// no skill, the skill used, nobody within three squares (or only a distracted one).
    #[test]
    fn without_the_skill_or_a_target_it_goes_on() {
        let mut c = game();
        c.pos.players[ZOAT as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.used[ZOAT as usize].insert(SkillId::ExcuseMeAreYouAZoat);
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_coord(OPP, Coord::new(20, 10));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE).change_confused(true));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_coord(OPP, Coord::new(8, 8));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Continue);
    }

    /// `end_turn_with_gaze_skill_goes_to_label_on_failure`, `handle_command_end_turn_returns_next_step`
    /// (with the skill: the failure label).
    #[test]
    fn the_end_goes_to_the_failure_label() {
        for key in [K::EndTurn, K::EndPlayerAction] {
            let mut c = game();
            let mut e = entry();
            set_param(&mut e, &Param { key, v: 1 });
            assert_eq!(run(&mut c, &mut e, None), (Flow::Goto(Label::END_SELECTING), vec![]));
        }
        let mut c = game();
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::END_TURN, 0, 0))).0, Flow::Goto(Label::END_SELECTING));
    }

    /// `with_gaze_skill_and_eligible_opponent_shows_player_choice_dialog`,
    /// `player_chosen_sets_confused_state_and_marks_skill_used`: the step waits; the choice
    /// confuses the target and marks the skill used.
    #[test]
    fn the_choice_confuses_the_target() {
        let mut c = game();
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), (Flow::Continue, vec![]));
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_PLAYER, OPP as i16, 0))), (Flow::Next, vec![]));
        assert!(c.pos.board.state(OPP).unwrap().is_confused());
        assert!(c.pos.acting.used_skills.has(SkillId::ExcuseMeAreYouAZoat));
        assert_eq!(e.p[FLAGS] & F_TRICKSTER_HANDLED, F_TRICKSTER_HANDLED);
    }

    /// `decline_reports_skill_use_false_and_restores_old_state`,
    /// `decline_after_moving_keeps_the_current_state`.
    #[test]
    fn the_empty_choice_restores_the_old_state_unless_he_acted() {
        let mut c = game();
        let mut e = entry();
        set_param(&mut e, &Param { key: K::OldPlayerState, v: PRONE as i32 });
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_NONE, 0, 0))).0, Flow::Next);
        assert_eq!(c.pos.board.state(ZOAT), Some(PState(PRONE)));
        let mut c = game();
        c.pos.acting.set_flag(ap::ACTED, true);
        let mut e = entry();
        set_param(&mut e, &Param { key: K::OldPlayerState, v: PRONE as i32 });
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_NONE, 0, 0))).0, Flow::Next);
        assert_eq!(c.pos.board.state(ZOAT), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// `a_trickster_target_may_move_before_the_zoat_gaze_from_the_switch_on`: a TRICKSTER step
    /// over this one, which runs again after it and confuses the target without asking again.
    #[test]
    fn a_trickster_target_moves_first() {
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Trickster);
        c.pos.players[OPP as usize].set_skills(skills);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut fx), Flow::Next);
        assert_eq!(fx.pushed()[0].step, StepId::Trickster);
        assert_eq!(fx.pushed()[0].p, {
            let mut t = Entry::new(StepId::Trickster);
            crate::steps::init_param(&mut t, &Param { key: K::TricksterTrigger, v: trickster_trigger::STAR_PLAYER_RULE });
            crate::steps::init_param(&mut t, &Param { key: K::TargetPlayerId, v: OPP as i32 });
            t.p
        });
        assert!(!c.pos.board.state(OPP).unwrap().is_confused());
        assert_eq!(run(&mut c, &mut e, None), (Flow::Next, vec![]));
        assert!(c.pos.board.state(OPP).unwrap().is_confused());
    }

    /// `set_parameter_end_turn`, `set_parameter_goto_label_on_failure`,
    /// `set_parameter_end_player_action`, `old_player_state_added_when_some`.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::AutoGazeZoat);
        for (key, v) in [(K::EndTurn, 1), (K::EndPlayerAction, 1), (K::GotoLabelOnFailure, Label::END_SELECTING as i32), (K::OldPlayerState, PRONE as i32)] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p[FLAGS], F_END_TURN | F_END_PLAYER_ACTION);
        assert_eq!((e.p[FAILURE], e.phase), (Label::END_SELECTING as i16, PH_OLD));
        assert_eq!(word_state(e.p[OLD]), PState(PRONE));
    }
}
