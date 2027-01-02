//! bb2025 `StepFollowup`: `ffb-engine/src/step/bb2025/block/step_followup.rs`.
//!
//! Ported: a choice given by a parameter is carried out at once. Else Fend: a defender on his
//! feet before and after the push is asked (`act::USE_SKILL`), unless a blitzing Juggernaut
//! cancels it or he had no tackle zones; used, the attacker stays. Then an attacker who must
//! follow up (`forceFollowup`, Frenzy) follows; then Taunt: the defender is asked, and used
//! it makes the attacker follow; else the step waits for the coach. Following up moves the attacker to the defender's old
//! square (a ball at rest on his square goes along) and publishes COORDINATE_FROM and
//! PLAYER_ENTERING_SQUARE; staying publishes COORDINATE_FROM (none); both publish the
//! defender's square as DEFENDER_POSITION.
//!
//! Unported, each before the step changes anything:
//! - no acting player; the Multiple Block action (it forces "no"; with a pinned attacker
//!   twice). The Vicious Vines action forces "no" as a pinned attacker does (12-26);
//! - a defender who has one of the two properties without the skill Fend / Taunt, or no state
//!   on the pitch (Fend without an old defender state is impossible by construction, m37: a
//!   debug assertion);
//! - an attacker who moves randomly and has Squig Rage while no choice is held (the Squig Rage
//!   rule of the forced follow-up; a Ball & Chain player without it is played as any other);
//! - any command but the follow-up choice.
//!
//! A Taunt answer "yes" that the step can no longer use (the engine waits without a dialog) is
//! never so (m37, class a): a debug assertion, and the wait.
//!
//! Left out (no state a rule reads): the track number of a blitz, the sound, the reports.
//!
//! Payload: the two squares (0 while none, with a bit of `Entry::phase` for "set"), the old
//! defender state, and the three answers (unset 0, false 1, true 2).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::pstate::PState;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const COORDINATE_FROM: usize = 0;
pub const DEFENDER_POSITION: usize = 1;
/// `using_skill_preventing_follow_up`: unset 0, false 1, true 2.
pub const USING_FEND: usize = 2;
/// `followup_choice`: unset 0, false 1, true 2.
pub const FOLLOWUP_CHOICE: usize = 3;
pub const OLD_DEFENDER_STATE: usize = 4;
/// `using_skill_forcing_follow_up`: unset 0, false 1, true 2.
pub const USING_TAUNT: usize = 5;

/// `Entry::phase`: `coordinate_from` / `defender_position` hold a square.
pub const PH_FROM: u8 = 1 << 0;
pub const PH_DEFENDER_POSITION: u8 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::new("coordinateFrom", COORDINATE_FROM, FieldKind::Coord, 0).written(PH_FROM),
    Field::new("defenderPosition", DEFENDER_POSITION, FieldKind::Coord, 0).written(PH_DEFENDER_POSITION),
    Field::flag("usingFend", USING_FEND).plus_one(),
    Field::flag("followupChoice", FOLLOWUP_CHOICE).plus_one(),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::flag("usingTaunt", USING_TAUNT).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `execute_step`; `answered` is the choice a command just gave (published first).
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, answered: Option<bool>) -> Flow {
    let pos = &mut ctx.pos;
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return Flow::Unported;
    }
    let action = pos.acting.action;
    // (m37 round 4, class a) A MULTIPLE_BLOCK never reaches a Followup step: only the Block and
    // Blitz Block sequences hold one, and the fast core pushes them for a blitz (InitSelecting's
    // CLIENT_BLOCK with a target selection, InitMoving, EndMoving), a declared Block / Vicious
    // Vines, or EndBlocking's Frenzy block, which a multiple block never gets; the multiple
    // block's own sequences (`seqs::multi_block`, `multiple_block_fork`, `block_evaluation`)
    // have none, and the CLIENT_BLOCK of a parked player that dispatches BLOCK under any
    // declaration is refused at InitSelecting. A debug assertion (off in the unit tests); the
    // engine's answer is then "no follow-up", which the arm below gives as it does for a pinned
    // attacker.
    let multiple = action == Some(PlayerAction::MultipleBlock);
    #[cfg(not(test))]
    debug_assert!(!multiple, "Followup in a MULTIPLE_BLOCK");
    let defender = pos.g.defender;
    // A pinned attacker (rooted or chomped), or one using Vicious Vines (12-26: the engine's one
    // `is_pinned() || ViciousVines` arm), cannot follow up: the choice is "no", whatever a
    // parameter or a command gave, and neither Fend nor Taunt is asked.
    if pos.board.state(attacker).is_some_and(|s| s.is_pinned()) || action == Some(PlayerAction::ViciousVines) || multiple {
        if let Some(choice) = answered {
            fx.publish(ParamKey::FollowupChoice, choice as i32);
        }
        fx.publish(ParamKey::FollowupChoice, 0);
        fx.publish(ParamKey::CoordinateFrom, Coord::NONE.pack() as i32);
        if defender != NO_SLOT {
            let square = pos.board.coord(defender);
            if square.is_some() {
                fx.publish(ParamKey::DefenderPosition, square.pack() as i32);
            }
        }
        return Flow::Next;
    }
    // The choice a skill makes (published after the coach's).
    let mut forced: Option<bool> = None;
    if e.p[FOLLOWUP_CHOICE] == 0 {
        let a = &pos.players[attacker as usize];
        // A Ball & Chain block forced by Squig Rage does not force the follow-up
        // (`is_block_action_forced_by_squig_rage`); without the Squig Rage skill it is never
        // forced. The Squig Rage roll is not held.
        if a.has_prop(prop::MOVES_RANDOMLY) && a.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
            debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        // The engine finds Fend and Taunt by the property lists of all editions; only the
        // two skills themselves are taken.
        let (mut fend, mut taunt) = (false, false);
        let mut state = PState(0);
        if defender != NO_SLOT {
            let d = &pos.players[defender as usize];
            fend = d.has_skill(SkillId::Fend);
            taunt = d.has_skill(SkillId::Taunt);
            // (m37 r5, class a) Fend and Taunt are the one skills with the two properties in
            // every edition's lists, and bb2025 grants temporary properties only by Incorporeal
            // and Baleful Hex: a debug assertion, refused.
            let elsewhere = d.has_prop(prop::PREVENT_OPPONENT_FOLLOWING_UP) != fend || d.has_prop(prop::FORCE_OPPONENT_TO_FOLLOW_UP) != taunt;
            #[cfg(not(test))]
            debug_assert!(!elsewhere, "Followup: Fend's or Taunt's property without the skill");
            if elsewhere {
                return Flow::Unported;
            }
            // A defender without a state has the engine's default state (not held).
            match pos.board.state(defender) {
                Some(s) => state = s,
                None if fend || taunt => return Flow::Unported,
                None => {}
            }
        }
        let old = crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]);
        // (Class a, m37) Followup is only in the Block and BlitzBlock sequences, after
        // InitBlocking, which published the old defender state on every path here.
        debug_assert!(!fend || e.p[OLD_DEFENDER_STATE] != 0, "Followup with Fend and no old defender state");
        let (mut using_fend, mut using_taunt) = (e.p[USING_FEND], e.p[USING_TAUNT]);
        // Fend: asked of a defender on his feet before and after the push, unless a blitzing
        // (or moving and blocking) Juggernaut cancels it or he had no tackle zones.
        if fend && !state.is_prone_or_stunned() && !old.is_prone_or_stunned() {
            use crate::report::{su, Rep};
            let cancels = a.has_prop(prop::CANCELS_PREVENT_OPPONENT_FOLLOWING_UP)
                && (action == Some(PlayerAction::Blitz)
                    || (action == Some(PlayerAction::Move) && a.has_prop(prop::BLOCKS_DURING_MOVE)));
            let mut cancel_used = false;
            if using_fend == 0 && cancels {
                using_fend = 1;
                cancel_used = true;
                // `ReportSkillUse(attacker, the cancelling skill, true, CANCEL_FEND)`.
                if D::RECORDS {
                    let cancel = SkillId::ALL.iter().copied().find(|s| a.has_skill(*s) && crate::props::skill_props(*s).has(prop::CANCELS_PREVENT_OPPONENT_FOLLOWING_UP));
                    if let Some(skill) = cancel {
                        ctx.dice.report(Rep::SkillUse { slot: attacker, skill, used: true, use_: su::CANCEL_FEND, null_skill: false });
                    }
                }
            }
            if using_fend == 0 {
                if old.has_tacklezones() {
                    // The Fend question (a skill-use dialog to the defender's coach, the timer
                    // stopped).
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                    }
                    return Flow::Continue;
                }
                using_fend = 1;
                // `ReportSkillUse(defender, Fend, false, NO_TACKLEZONE)`.
                if D::RECORDS {
                    ctx.dice.report(Rep::SkillUse { slot: defender, skill: SkillId::Fend, used: false, use_: su::NO_TACKLEZONE, null_skill: false });
                }
            } else {
                if using_fend == 2 {
                    forced = Some(false);
                }
                // `ReportSkillUse(defender, Fend, used, STAY_AWAY_FROM_OPPONENT)` unless the
                // cancel was used in this run.
                if D::RECORDS && !cancel_used {
                    ctx.dice.report(Rep::SkillUse { slot: defender, skill: SkillId::Fend, used: using_fend == 2, use_: su::STAY_AWAY_FROM_OPPONENT, null_skill: false });
                }
            }
        } else {
            using_fend = 1;
        }
        if using_fend == 1 && a.has_prop(prop::FORCE_FOLLOWUP) {
            forced = Some(true);
        }
        // Taunt: asked when nothing has decided yet.
        // A distracted defender is not asked (TAUNT_NOT_WHEN_DISTRACTED, on in the newest
        // revision, which the fast core is).
        if taunt && !state.is_distracted() && forced.is_none() && using_fend == 1 {
            if using_taunt == 0 {
                e.p[USING_FEND] = using_fend;
                // The Taunt question (a skill-use dialog to the defender's coach, the timer
                // stopped).
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                }
                return Flow::Continue;
            }
            if using_taunt == 2 {
                forced = Some(true);
            }
            // `ReportSkillUse(defender, Taunt, used, FORCE_FOLLOW_UP)`.
            if D::RECORDS {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot: defender, skill: SkillId::Taunt, used: using_taunt == 2, use_: su::FORCE_FOLLOW_UP, null_skill: false });
            }
        } else if using_taunt == 0 {
            using_taunt = 1;
        }
        if forced.is_none() {
            if using_taunt == 2 {
                // The engine waits here without a dialog. (m37, class a) "Taunt used" is set
                // only by the answer to the Taunt question, which is asked in the branch above
                // that then forces the follow-up; a debug assertion, and the wait.
                debug_assert!(false, "Followup: Taunt used without the follow-up forced");
                return Flow::Continue;
            }
            e.p[USING_FEND] = using_fend;
            e.p[USING_TAUNT] = using_taunt;
            // The follow-up dialog (the timer running).
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::FOLLOWUP_CHOICE, false);
            }
            return Flow::Continue;
        }
        e.p[USING_FEND] = using_fend;
        e.p[USING_TAUNT] = using_taunt;
        e.p[FOLLOWUP_CHOICE] = forced.unwrap_or(false) as i16 + 1;
    }
    let follow = e.p[FOLLOWUP_CHOICE] == 2;
    if let Some(choice) = answered {
        fx.publish(ParamKey::FollowupChoice, choice as i32);
    }
    if let Some(choice) = forced {
        fx.publish(ParamKey::FollowupChoice, choice as i32);
    }
    if follow {
        if e.phase & PH_DEFENDER_POSITION != 0 {
            let from = pos.board.coord(attacker);
            let to = Coord::unpack(e.p[DEFENDER_POSITION]);
            fx.publish(ParamKey::CoordinateFrom, from.pack() as i32);
            if from.is_some() {
                e.p[COORDINATE_FROM] = from.pack();
                e.phase |= PH_FROM;
            } else {
                e.p[COORDINATE_FROM] = 0;
                e.phase &= !PH_FROM;
            }
            if !pos.g.ball_moving && from.is_some() && from == pos.g.ball {
                pos.g.ball = to;
            }
            pos.board.set_coord(attacker, to);
            // (m37) `update_move_squares` refuses nothing.
            let _ = update_move_squares(pos, false);
            fx.publish(ParamKey::PlayerEnteringSquare, attacker as i32);
        }
    } else {
        fx.publish(ParamKey::CoordinateFrom, Coord::NONE.pack() as i32);
    }
    if defender != NO_SLOT {
        let square = pos.board.coord(defender);
        if square.is_some() {
            fx.publish(ParamKey::DefenderPosition, square.pack() as i32);
        }
    }
    Flow::Next
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx, None)
}

/// `handle_command`: CLIENT_FOLLOWUP_CHOICE.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    let answered = match a.kind {
        act::FOLLOWUP => {
            let choice = a.a != 0;
            e.p[FOLLOWUP_CHOICE] = choice as i16 + 1;
            Some(choice)
        }
        // CLIENT_USE_SKILL: Fend's answer when the command names Fend or Fend has none, else
        // Taunt's when it names Taunt or Taunt has none (the agents name a placeholder skill).
        act::USE_SKILL => {
            let word = (a.a != 0) as i16 + 1;
            if a.b == SkillId::Fend as i16 || e.p[USING_FEND] == 0 {
                e.p[USING_FEND] = word;
            } else if a.b == SkillId::Taunt as i16 || e.p[USING_TAUNT] == 0 {
                e.p[USING_TAUNT] = word;
            }
            None
        }
        // Any other command changes nothing (`_ => {}`) and the step runs again; of those only
        // a push square is taken here (an agent answers the follow-up dialog with one).
        act::PUSH_TO => None,
        _ => return Flow::Unported,
    };
    let flow = execute(ctx, e, fx, answered);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let square = |e: &mut Entry, at: usize, bit: u8| {
        let c = Coord::unpack(p.v as i16);
        if c.is_some() {
            e.p[at] = p.v as i16;
            e.phase |= bit;
        } else {
            e.p[at] = 0;
            e.phase &= !bit;
        }
    };
    match p.key {
        ParamKey::CoordinateFrom => square(e, COORDINATE_FROM, PH_FROM),
        ParamKey::DefenderPosition => square(e, DEFENDER_POSITION, PH_DEFENDER_POSITION),
        ParamKey::FollowupChoice => e.p[FOLLOWUP_CHOICE] = (p.v != 0) as i16 + 1,
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: Slot = 1;
    const DEF: Slot = 40;
    const FROM: Coord = Coord::new(5, 5);
    const OLD_SQUARE: Coord = Coord::new(6, 5);
    const PUSHED_TO: Coord = Coord::new(7, 5);

    /// The defender was pushed from (6, 5) to (7, 5); the attacker stands on (5, 5).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, FROM);
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, PUSHED_TO);
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::Followup);
        assert_eq!(give(&mut e, ParamKey::DefenderPosition, OLD_SQUARE.pack() as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32), Recv::Pass);
        e
    }

    fn skilled(slot: Slot, id: SkillId) -> Ctx<SeededDice> {
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[slot as usize].set_skills(skills);
        c
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, follow: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::FOLLOWUP, follow as i16, 0), &mut fx);
        (flow, published(&fx))
    }

    /// `no_choice_set_stays_cont`: the dialog; Fend and Taunt are answered "no".
    #[test]
    fn without_a_choice_the_step_waits() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Continue);
        assert!(out.is_empty());
        assert_eq!(e.p, [0, OLD_SQUARE.pack(), 1, 0, state_word((STANDING | BIT_ACTIVE) as i32).unwrap(), 1]);
        assert_eq!(c.pos.board.coord(ATT), FROM);
    }

    /// `followup_choice_true_moves_attacker_to_defender_position`,
    /// `follow_up_command_true_moves_attacker`.
    #[test]
    fn following_up_moves_the_attacker() {
        let mut c = game();
        c.pos.g.ball = FROM;
        let mut e = step();
        run(&mut c, &mut e);
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
        assert_eq!(c.pos.g.ball, OLD_SQUARE);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 1),
                (ParamKey::CoordinateFrom, FROM.pack() as i32),
                (ParamKey::PlayerEnteringSquare, ATT as i32),
                (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
            ]
        );
        assert_eq!((e.p[COORDINATE_FROM], e.phase & PH_FROM), (FROM.pack(), PH_FROM));
        // A choice given as a parameter needs no command.
        let mut c = game();
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::FollowupChoice, 1), Recv::Pass);
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::CoordinateFrom, FROM.pack() as i32));
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
    }

    /// `followup_choice_false_does_not_move_attacker`, `follow_up_command_false_stays`.
    #[test]
    fn staying_publishes_no_square() {
        let mut c = game();
        let mut e = step();
        run(&mut c, &mut e);
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), FROM);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32),
                (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
            ]
        );
    }

    /// `frenzy_forces_followup`: the choice is published and carried out.
    #[test]
    fn frenzy_follows_up_without_a_question() {
        let mut c = skilled(ATT, SkillId::Frenzy);
        let mut e = step();
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::FollowupChoice, 1));
        assert_eq!(out[1], (ParamKey::CoordinateFrom, FROM.pack() as i32));
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
    }

    fn use_skill(c: &mut Ctx<SeededDice>, e: &mut Entry, yes: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, yes as i16, SkillId::Block as i16), &mut fx);
        (flow, published(&fx))
    }

    /// `fend_prompts_the_defender`, `fend_used_prevents_follow_up`, the declined Fend, the
    /// Juggernaut blitz and the defender without tackle zones.
    #[test]
    fn fend_is_asked_and_keeps_the_attacker_away() {
        let mut c = skilled(DEF, SkillId::Fend);
        let mut e = step();
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!(e, step());
        let (flow, out) = use_skill(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32),
                (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
            ]
        );
        assert_eq!(c.pos.board.coord(ATT), FROM);
        // Declined: the follow-up dialog.
        let mut e = step();
        assert_eq!(use_skill(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT], e.p[FOLLOWUP_CHOICE]), (1, 1, 0));
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
        // A blitzing Juggernaut cancels Fend; a blocking one does not.
        let mut c = skilled(DEF, SkillId::Fend);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Juggernaut);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut e = step();
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(e.p[USING_FEND], 0);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT]), (1, 1));
        // No tackle zones before the block: not asked. Prone after it: not asked.
        let mut c = skilled(DEF, SkillId::Fend);
        let mut e = step();
        give(&mut e, ParamKey::OldDefenderState, (STANDING | crate::pstate::BIT_CONFUSED) as i32);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(e.p[USING_FEND], 1);
        let mut e = step();
        c.pos.board.set_state(DEF, PState(crate::pstate::PRONE));
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(e.p[USING_FEND], 1);
    }

    /// `taunt_prompts_the_defender`, `taunt_used_forces_follow_up`; Fend is asked first.
    #[test]
    fn taunt_is_asked_and_forces_the_follow_up() {
        let mut c = skilled(DEF, SkillId::Taunt);
        let mut e = step();
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT]), (1, 0));
        let (flow, out) = use_skill(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::FollowupChoice, 1));
        assert_eq!(out[1], (ParamKey::CoordinateFrom, FROM.pack() as i32));
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
        // Declined: the follow-up dialog.
        let mut c = skilled(DEF, SkillId::Taunt);
        let mut e = step();
        run(&mut c, &mut e);
        assert_eq!(use_skill(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT], e.p[FOLLOWUP_CHOICE]), (1, 1, 0));
        // Both skills: Fend first, then Taunt.
        let mut c = skilled(DEF, SkillId::Taunt);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Taunt);
        skills.insert(SkillId::Fend);
        c.pos.players[DEF as usize].set_skills(skills);
        let mut e = step();
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT]), (0, 0));
        assert_eq!(use_skill(&mut c, &mut e, false).0, Flow::Continue);
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT]), (1, 0));
        assert_eq!(use_skill(&mut c, &mut e, true).0, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
        // A distracted defender is not asked: the follow-up dialog.
        let mut c = skilled(DEF, SkillId::Taunt);
        c.pos.board.set_state(DEF, PState(STANDING | crate::pstate::BIT_CONFUSED));
        let mut e = step();
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_FEND], e.p[USING_TAUNT]), (1, 1));
    }

    /// engine: step_followup.rs::a_distracted_defender_gets_no_taunt_dialog_from_the_switch_on
    /// (the newest revision): a falling Confused Taunt defender is not asked, a falling one
    /// that is not distracted still is.
    #[test]
    fn a_falling_distracted_defender_gets_no_taunt_question() {
        use crate::pstate::FALLING;
        for confused in [true, false] {
            let mut c = skilled(DEF, SkillId::Taunt);
            c.pos.acting.action = Some(PlayerAction::Blitz);
            c.pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
            c.pos.board.set_state(DEF, PState(FALLING).change_confused(confused));
            let mut e = Entry::new(StepId::Followup);
            give(&mut e, ParamKey::DefenderPosition, OLD_SQUARE.pack() as i32);
            give(&mut e, ParamKey::OldDefenderState, PState(STANDING).change_confused(confused).0 as i32);
            assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
            // Asked: USING_TAUNT stays unset; not asked: answered "no" and the follow-up dialog.
            assert_eq!(e.p[USING_TAUNT], if confused { 1 } else { 0 }, "confused {confused}");
        }
    }

    /// A rooted or chomped attacker stays: FOLLOWUP_CHOICE false, no COORDINATE_FROM, the
    /// defender's square; nobody is asked, not even a Fend or Taunt defender, and a choice
    /// given by a parameter does not count.
    #[test]
    fn a_pinned_attacker_does_not_follow() {
        use crate::pstate::{BIT_CHOMPED, BIT_ROOTED};
        for bit in [BIT_ROOTED, BIT_CHOMPED] {
            for skill in [None, Some(SkillId::Fend), Some(SkillId::Taunt)] {
                let mut c = match skill {
                    Some(s) => skilled(DEF, s),
                    None => game(),
                };
                c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE | bit));
                let mut e = step();
                assert_eq!(give(&mut e, ParamKey::FollowupChoice, 1), Recv::Pass);
                let (flow, out) = run(&mut c, &mut e);
                assert_eq!(flow, Flow::Next);
                assert_eq!(
                    out,
                    vec![
                        (ParamKey::FollowupChoice, 0),
                        (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32),
                        (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
                    ]
                );
                assert_eq!(c.pos.board.coord(ATT), FROM);
            }
        }
    }

    /// The random mover with Squig Rage and the two actions: unported. A Ball & Chain attacker
    /// without Squig Rage is never forced by it (`is_block_action_forced_by_squig_rage` needs
    /// the rolled skill): Ball & Chain forces the follow-up (`forceFollowup`).
    #[test]
    fn the_unported_branches_change_nothing() {
        let mut chained = skilled(ATT, SkillId::BallAndChain);
        assert!(chained.pos.players[ATT as usize].has_prop(prop::FORCE_FOLLOWUP));
        let mut e = step();
        let (flow, out) = run(&mut chained, &mut e);
        assert_eq!((flow, out[0]), (Flow::Next, (ParamKey::FollowupChoice, 1)));
        assert_ne!(chained.pos.board.coord(ATT), FROM);
        let mut raging = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        skills.insert(SkillId::SquigRage);
        raging.pos.players[ATT as usize].set_skills(skills);
        assert!(raging.pos.players[ATT as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION));
        // (m37) Squig Rage is refused at entry: the site is asserted.
        crate::entry::assert_refused_at_entry((Flow::Unported, vec![]), || run(&mut raging, &mut step()));
        let mut cases = vec![];
        // (class a) A MULTIPLE_BLOCK attacker, which cannot reach the step, does not follow up.
        let mut multiple = game();
        multiple.pos.acting.action = Some(PlayerAction::MultipleBlock);
        let mut e = step();
        let (flow, out) = run(&mut multiple, &mut e);
        assert_eq!((flow, out[0]), (Flow::Next, (ParamKey::FollowupChoice, 0)));
        assert_eq!(multiple.pos.board.coord(ATT), FROM);
        let mut c = game();
        c.pos.acting.slot = NO_SLOT;
        cases.push(c);
        for mut c in cases {
            let mut e = step();
            assert_eq!(run(&mut c, &mut e), (Flow::Unported, vec![]));
            assert_eq!(e, step());
            assert_eq!(c.pos.board.coord(ATT), FROM);
        }
        // Another command.
        let mut c = game();
        let mut e = step();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
        assert_eq!(e, step());
    }

    /// `vicious_vines_forces_no_followup` (12-26): "no", the attacker stays, nothing asked.
    #[test]
    fn vicious_vines_forces_no_followup() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::ViciousVines);
        let mut e = step();
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::FollowupChoice, 0));
        assert_eq!(out[1], (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32));
        assert_eq!(out[2].0, ParamKey::DefenderPosition);
        assert_eq!(c.pos.board.coord(ATT), FROM);
    }

    /// `set_parameter`: the four keys, none consumed.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Followup);
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, FROM.pack() as i32), Recv::Pass);
        assert_eq!((e.p[COORDINATE_FROM], e.phase), (FROM.pack(), PH_FROM));
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, Coord::NONE.pack() as i32), Recv::Pass);
        assert_eq!((e.p[COORDINATE_FROM], e.phase), (0, 0));
        assert_eq!(give(&mut e, ParamKey::FollowupChoice, 0), Recv::Pass);
        assert_eq!(e.p[FOLLOWUP_CHOICE], 1);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e.p, [0, 0, 0, 1, 0, 0]);
    }
}
