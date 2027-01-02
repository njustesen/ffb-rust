//! bb2025 `StepBribes`: `ffb-engine/src/step/bb2025/foul/step_bribes.rs`, argue the call and
//! the bribe after the referee spotted a foul.
//!
//! Ported: no acting player, the next step. The argue-the-call question (asked with the option
//! ARGUE_THE_CALL on, the coach not banned and the fouler no casualty; else the answer is
//! "no"), the argue roll (a 6 succeeds, with Friends with the Ref +1 on a roll above 1 and
//! with a Biased Referee's bonus; a natural 1 bans the coach, unless a Bribery and Corruption
//! re-roll is left, which re-rolls it once), the bribe question (asked while
//! the team has a bribe left), the bribe roll (a 1 fails) with the next question after a
//! failed bribe unless ONLY_ONE_BRIBE_PER_SEND_OFF is on, and the three exits: a successful
//! bribe (the end label, FOULER_HAS_BALL), a successful argue (the end label) and no success
//! (the next step, EjectPlayer), both with FOULER_HAS_BALL, ARGUE_THE_CALL_SUCCESSFUL and
//! END_TURN.
//!
//! Not carried: the dialogs, the bribe roll report. Reported (F17.1): `argueTheCall`,
//! `briberyAndCorruptionReRoll`.
//!
//! Unported: the argue roll while `Scalars::argue_unheld`; the bribe question while
//! `TurnData::bribes_used` is -1; a command other than the two answers (the answer to the
//! Bribery and Corruption dialog among them: bb2025 never shows the dialog, because the
//! natural 1 it would be shown for always bans the coach and is then re-rolled unasked).
//!
//! Payload: the end label, the bribe choice and the bribe result (value + 1 in two bits each,
//! 0 = not set). The engine step holds three more values and does not write them to its JSON
//! (`unsaved_json` only, as Java keeps them on the step without saving them): the argue
//! choice, the argue result and FOULER_HAS_BALL. They are kept in `Entry::phase` (value + 1 in
//! two bits each), which the bridge does not compare; a waiting Bribes step is entered when
//! [`load_waiting`] can tell them from the position (else the bridge refuses the entry).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, td, Position};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
pub const STATE: usize = 1;

/// `bribes_choice` in `STATE`: value + 1, 0 = none.
pub const CHOICE_SHIFT: u8 = 0;
/// `bribe_successful` in `STATE`: value + 1, 0 = none.
pub const SUCCESS_SHIFT: u8 = 2;

/// `argue_the_call_choice` in `Entry::phase`: value + 1, 0 = none.
pub const PH_ARGUE_CHOICE_SHIFT: u8 = 0;
/// `argue_the_call_successful` in `Entry::phase`: value + 1, 0 = none.
pub const PH_ARGUE_SUCCESS_SHIFT: u8 = 2;
/// `fouler_has_ball` in `Entry::phase`: value + 1, 0 = none.
pub const PH_HAS_BALL_SHIFT: u8 = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("bribesChoice", STATE, FieldKind::Bool, 0).plus_one().packed(CHOICE_SHIFT, 2),
    Field::new("bribeSuccessful", STATE, FieldKind::Bool, 0).plus_one().packed(SUCCESS_SHIFT, 2),
];
/// The re-roll keys: set only by the answer to the Bribery and Corruption dialog.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// An optional boolean stored as value + 1 in two bits.
const fn opt_of(w: i16, shift: u8) -> Option<bool> {
    match (w >> shift) & 3 {
        0 => None,
        1 => Some(false),
        _ => Some(true),
    }
}

const fn opt_word(v: Option<bool>) -> i16 {
    match v {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }
}

/// The step's five optional booleans, unpacked for one execution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub argue_choice: Option<bool>,
    pub argue_successful: Option<bool>,
    pub bribes_choice: Option<bool>,
    pub bribe_successful: Option<bool>,
    pub fouler_has_ball: Option<bool>,
}

pub const fn state_of(e: &Entry) -> State {
    State {
        argue_choice: opt_of(e.phase as i16, PH_ARGUE_CHOICE_SHIFT),
        argue_successful: opt_of(e.phase as i16, PH_ARGUE_SUCCESS_SHIFT),
        bribes_choice: opt_of(e.p[STATE], CHOICE_SHIFT),
        bribe_successful: opt_of(e.p[STATE], SUCCESS_SHIFT),
        fouler_has_ball: opt_of(e.phase as i16, PH_HAS_BALL_SHIFT),
    }
}

pub fn store(e: &mut Entry, s: &State) {
    e.p[STATE] = opt_word(s.bribes_choice) << CHOICE_SHIFT | opt_word(s.bribe_successful) << SUCCESS_SHIFT;
    e.phase = (opt_word(s.argue_choice) << PH_ARGUE_CHOICE_SHIFT
        | opt_word(s.argue_successful) << PH_ARGUE_SUCCESS_SHIFT
        | opt_word(s.fouler_has_ball) << PH_HAS_BALL_SHIFT) as u8;
}

/// The uses the playing team's bribes have left (`Inducement::get_uses_left`); `None` while
/// the set does not hold them as the one inducement "bribes".
fn bribes_left(pos: &Position) -> Option<i8> {
    let t = &pos.turn[!pos.g.home_playing as usize];
    if t.bribes_used < 0 {
        return None;
    }
    Some(if t.bribes > t.bribes_used { t.bribes - t.bribes_used } else { 0 })
}

/// (a) Only the bridge's converter of a running engine game sets `bribes_used` below 0; the fast
/// core's own inducement purchase never does.
const BRIBES_UNHELD: &str = "bribes that are not held as the one inducement";

/// `ask_for_bribes`: the question while a bribe is left, else the answer is "no".
fn ask_for_bribes(pos: &Position, s: &mut State) -> Result<(), ()> {
    s.bribes_choice = Some(false);
    if bribes_left(pos).ok_or(())? > 0 {
        s.bribes_choice = None;
    }
    Ok(())
}

/// The unsaved state of a Bribes step that waits, from its JSON state and the position: `false`
/// when the position does not tell which question waits.
///
/// FOULER_HAS_BALL is what the first run read: nothing moved since. The step waits for the
/// argue question (no argue state yet) or for the bribe question (the argue answered and not
/// won). The bribe question waits after a failed bribe, and whenever the argue was never asked
/// (the option off, the coach banned or the fouler a casualty: a ban by this argue's own roll
/// also means the argue is done); with no bribe left only the argue question can wait. At the
/// bribe question the argue state is stored as a declined argue: an argued and lost one plays
/// the same from here (the step reads only `argue_successful == Some(true)`).
pub fn load_waiting(pos: &Position, e: &mut Entry) -> bool {
    let mut s = state_of(e);
    let fouler = pos.acting.slot;
    if fouler == NO_SLOT || s.bribes_choice.is_some() || s.bribe_successful == Some(true) {
        return false;
    }
    let Some(left) = bribes_left(pos) else { return false };
    let team = !pos.g.home_playing as usize;
    let at = pos.board.coord(fouler);
    s.fouler_has_ball = Some(at.is_some() && at == pos.g.ball);
    let cased = pos.board.state(fouler).is_some_and(|st| st.is_casualty());
    let argue_unasked = pos.g.options & opt::ARGUE_THE_CALL == 0 || pos.turn[team].flag(td::COACH_BANNED) || cased;
    let bribe_question = if s.bribe_successful == Some(false) || argue_unasked {
        true
    } else if left == 0 {
        false
    } else {
        return false;
    };
    if bribe_question {
        if left == 0 {
            return false;
        }
        s.argue_choice = Some(false);
    }
    store(e, &s);
    true
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let mut s = state_of(e);
    let flow = execute(ctx, e, &mut s, fx);
    store(e, &s);
    flow
}

/// `handle_command`: the answer to the argue or to the bribe question, then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let mut s = state_of(e);
    let acting = ctx.pos.acting.slot;
    // `player_ids.contains(acting)`, the engine's id of no acting player being "".
    let names_acting = acting != NO_SLOT && a.a == acting as i16 + 1;
    match a.kind {
        act::ARGUE_THE_CALL => {
            s.argue_choice = Some(names_acting);
            s.argue_successful = None;
        }
        act::USE_BRIBE => {
            // The answer counts when the team's set holds the named inducement "bribes" with
            // the usage AVOID_BAN; with a bribe left it does.
            match bribes_left(&ctx.pos) {
                Some(left) if left > 0 => {}
                _ => return Flow::Unported,
            }
            s.bribes_choice = Some(names_acting);
            s.bribe_successful = None;
        }
        _ => return Flow::Unported,
    }
    let flow = execute(ctx, e, &mut s, fx);
    store(e, &s);
    flow
}

/// `execute_step_bb2020`, with `re_rolled_argue` and `re_roll_source_bribery` both false.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &Entry, s: &mut State, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let fouler = ctx.pos.acting.slot;
    if fouler == NO_SLOT {
        return Flow::Next;
    }
    let end = Label::from_u8(e.p[GOTO_ON_END] as u8);
    let team = !ctx.pos.g.home_playing as usize;
    if s.bribes_choice.is_none() {
        if s.argue_choice.is_none() {
            let pos = &ctx.pos;
            let at = pos.board.coord(fouler);
            s.fouler_has_ball = Some(at.is_some() && at == pos.g.ball);
            // `ask_for_argue_the_call`.
            s.argue_choice = Some(false);
            let was_cased = pos.board.state(fouler).is_some_and(|st| st.is_casualty());
            if pos.g.options & opt::ARGUE_THE_CALL != 0 && !pos.turn[team].flag(td::COACH_BANNED) && !was_cased {
                s.argue_choice = None;
                // `showDialog(DialogArgueTheCallParameter(..), false)`.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::ARGUE_THE_CALL, false);
                }
            }
        }
        if s.argue_choice == Some(true) {
            // `roll_argue`.
            if ctx.pos.g.argue_unheld {
                // (a) Only the bridge's converter of a running engine game sets it; the fast
                // core's own inducement purchase never does.
                debug_assert!(false, "argue inducements that are not held");
                return Flow::Unported;
            }
            let friends = ctx.pos.g.friends_with_ref[team];
            // The Bribery and Corruption re-roll: of the first roll only.
            let mut bribery = true;
            loop {
                let roll = ctx.dice.d6(RollKind::Other);
                let modified = if friends && roll > 1 { roll + 1 } else { roll } + ctx.pos.turn[team].argue_bonus as i32;
                let successful = modified > 5;
                s.argue_successful = Some(successful);
                if successful {
                    s.bribes_choice = Some(false);
                }
                // The natural roll bans the coach. A natural 1 with a re-roll left is always
                // re-rolled (the engine asks only when the 1 does not ban, which it always
                // does).
                let coach_banned = roll < 2;
                // `ReportArgueTheCallRoll(fouler, successful, coachBanned, roll, true, friends,
                // biasedRefs)`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::ArgueTheCall {
                        slot: fouler,
                        ok: successful,
                        coach_banned,
                        roll: roll as i8,
                        stays_on_pitch: true,
                        friends,
                        biased_refs: ctx.pos.turn[team].argue_bonus as i8,
                    });
                }
                if roll == 1 && bribery && ctx.pos.turn[team].bribery_left > 0 {
                    ctx.pos.turn[team].bribery_left -= 1;
                    // `use_bribery_re_roll`: `ReportBriberyAndCorruptionReRoll(team, "USED")`.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::BriberyReRoll { team: team as u8, used: true });
                        crate::report::inducement(&mut ctx.dice, team == 0, crate::state::ity::BRIBERY_AND_CORRUPTION, crate::report::ind_op::USE, 1, 0);
                    }
                    bribery = false;
                    continue;
                }
                if coach_banned {
                    ctx.pos.turn[team].set_flag(td::COACH_BANNED, true);
                }
                break;
            }
        }
    }
    if s.argue_choice.is_some() && s.argue_successful != Some(true) {
        if s.bribes_choice.is_none() {
            if ask_for_bribes(&ctx.pos, s).is_err() {
                debug_assert!(false, "{}", BRIBES_UNHELD);
                return Flow::Unported;
            }
            // `showDialog(DialogBribesParameter(..), false)` while a bribe is left.
            if D::RECORDS && s.bribes_choice.is_none() {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BRIBES, false);
            }
        }
        if s.bribes_choice == Some(true) && s.bribe_successful.is_none() {
            // `roll_bribes`: one use of the bribes, when one is left.
            match bribes_left(&ctx.pos) {
                None => {
                    debug_assert!(false, "{}", BRIBES_UNHELD);
                    return Flow::Unported;
                }
                Some(left) if left > 0 => {
                    ctx.pos.turn[team].bribes_used += 1;
                    if D::RECORDS {
                        // (F17.2 W2) `use_one_of` of the bribes in the set.
                        crate::report::inducement(&mut ctx.dice, team == 0, crate::state::ity::BRIBES, crate::report::ind_op::USE, 1, 0);
                    }
                    let roll = ctx.dice.d6(RollKind::Other);
                    let successful = roll > 1;
                    // `ReportBribesRoll(fouler, successful, roll)`.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::BribesRoll { slot: fouler, ok: successful, roll: roll as i8 });
                    }
                    s.bribe_successful = Some(successful);
                    let only_one = ctx.pos.g.options & opt::ONLY_ONE_BRIBE_PER_SEND_OFF != 0;
                    if !only_one && !successful {
                        if ask_for_bribes(&ctx.pos, s).is_err() {
                            debug_assert!(false, "{}", BRIBES_UNHELD);
                            return Flow::Unported;
                        }
                        if D::RECORDS && s.bribes_choice.is_none() {
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BRIBES, false);
                        }
                    }
                }
                Some(_) => {}
            }
        }
        if s.bribe_successful == Some(true) {
            // `goto_end`.
            if let Some(b) = s.fouler_has_ball {
                fx.publish(ParamKey::FoulerHasBall, b as i32);
            }
            return Flow::Goto(end);
        }
    }
    if s.bribes_choice.is_some() && s.argue_choice.is_some() {
        // `finish(successful, true, true)`.
        let successful = s.argue_successful == Some(true);
        if let Some(b) = s.fouler_has_ball {
            fx.publish(ParamKey::FoulerHasBall, b as i32);
        }
        fx.publish(ParamKey::ArgueTheCallSuccessful, successful as i32);
        fx.publish(ParamKey::EndTurn, 1);
        return if successful { Flow::Goto(end) } else { Flow::Next };
    }
    Flow::Continue
}

/// `set_parameter`: the end label, consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => {
            e.p[GOTO_ON_END] = p.v as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BADLY_HURT, BIT_ACTIVE, STANDING};

    const FOULER: u8 = 2;
    const END: Flow = Flow::Goto(Label::END_FOULING);

    /// A seed whose game stream starts with these d6.
    fn seed_with_d6s(want: &[i32]) -> u64 {
        let mut seed = 0u64;
        loop {
            let mut d = SeededDice::new(seed);
            if want.iter().all(|w| d.d6(RollKind::Other) == *w) {
                return seed;
            }
            seed += 1;
            assert!(seed < 200_000);
        }
    }

    fn ctx(dice: &[i32]) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed_with_d6s(dice)), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.g.options |= opt::ARGUE_THE_CALL;
        c.pos.acting.slot = FOULER;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(STANDING | BIT_ACTIVE));
        c.pos.g.ball = Coord::new(5, 5);
        c
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::Bribes);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_FOULING as i32 }), Recv::Consumed);
        e
    }

    fn argue(c: &mut Ctx<SeededDice>, e: &mut Entry, fx: &mut Fx, yes: bool) -> Flow {
        command(c, e, &Action::new(act::ARGUE_THE_CALL, if yes { FOULER as i16 + 1 } else { 0 }, 0), fx)
    }

    fn bribe(c: &mut Ctx<SeededDice>, e: &mut Entry, fx: &mut Fx, yes: bool) -> Flow {
        command(c, e, &Action::new(act::USE_BRIBE, if yes { FOULER as i16 + 1 } else { 0 }, 0), fx)
    }

    fn published(fx: &Fx) -> [Option<(ParamKey, i32)>; 4] {
        [0, 1, 2, 3].map(|n| fx.published(n).map(|p| (p.key, p.v)))
    }

    /// `no_acting_player_returns_next`.
    #[test]
    fn without_a_fouler_the_step_goes_on() {
        let mut c = ctx(&[]);
        c.pos.acting.slot = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert!(fx.published(0).is_none());
    }

    /// The argue question is asked; a declined argue without a bribe ejects the fouler.
    #[test]
    fn a_declined_argue_without_bribes_goes_to_the_ejection() {
        let mut c = ctx(&[]);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(state_of(&e).fouler_has_ball, Some(true));
        assert_eq!(state_of(&e).argue_choice, None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(argue(&mut c, &mut e, &mut fx, false), Flow::Next);
        assert_eq!(
            published(&fx),
            [Some((ParamKey::FoulerHasBall, 1)), Some((ParamKey::ArgueTheCallSuccessful, 0)), Some((ParamKey::EndTurn, 1)), None]
        );
        assert_eq!(c.dice.calls, 0);
    }

    /// Without the option, with a banned coach or for a casualty the argue is not asked.
    #[test]
    fn the_argue_is_not_asked_without_the_option_a_coach_or_a_standing_fouler() {
        for case in 0..3 {
            let mut c = ctx(&[]);
            c.pos.g.ball = Coord::new(6, 5);
            match case {
                0 => c.pos.g.options = 0,
                1 => c.pos.turn[0].set_flag(td::COACH_BANNED, true),
                _ => c.pos.board.set_state(FOULER, PState(BADLY_HURT)),
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next, "case {case}");
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::FoulerHasBall, v: 0 }));
            assert_eq!(fx.published(1), Some(Param { key: ParamKey::ArgueTheCallSuccessful, v: 0 }));
        }
    }

    /// A 6 wins the argue: the end label, nobody is ejected.
    #[test]
    fn a_six_wins_the_argue() {
        let mut c = ctx(&[6]);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(argue(&mut c, &mut e, &mut fx, true), END);
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::ArgueTheCallSuccessful, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert!(!c.pos.turn[0].flag(td::COACH_BANNED));
        assert_eq!(c.dice.calls, 1);
    }

    /// A 1 bans the coach; a failed argue with a bribe left asks for the bribe.
    #[test]
    fn a_one_bans_the_coach_and_a_bribe_is_asked() {
        let mut c = ctx(&[1, 2]);
        c.pos.turn[0].bribes = 1;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        start(&mut c, &mut e, &mut fx);
        let mut fx = Box::new(Fx::new());
        assert_eq!(argue(&mut c, &mut e, &mut fx, true), Flow::Continue);
        assert!(c.pos.turn[0].flag(td::COACH_BANNED));
        assert_eq!(state_of(&e).argue_successful, Some(false));
        assert_eq!(state_of(&e).bribes_choice, None);
        // The bribe: a 2 succeeds, the end label with FOULER_HAS_BALL only.
        let mut fx = Box::new(Fx::new());
        assert_eq!(bribe(&mut c, &mut e, &mut fx, true), END);
        assert_eq!(published(&fx), [Some((ParamKey::FoulerHasBall, 1)), None, None, None]);
        assert_eq!(c.pos.turn[0].bribes_used, 1);
        assert_eq!(c.dice.calls, 2);
    }

    /// A failed bribe asks again while a bribe is left, unless only one is allowed.
    #[test]
    fn a_failed_bribe_asks_again_while_one_is_left() {
        for only_one in [false, true] {
            let mut c = ctx(&[1]);
            c.pos.turn[0].bribes = 2;
            if only_one {
                c.pos.g.options |= opt::ONLY_ONE_BRIBE_PER_SEND_OFF;
            }
            let mut e = entry();
            let mut fx = Box::new(Fx::new());
            start(&mut c, &mut e, &mut fx);
            let mut fx = Box::new(Fx::new());
            assert_eq!(argue(&mut c, &mut e, &mut fx, false), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            let flow = bribe(&mut c, &mut e, &mut fx, true);
            assert_eq!(flow, if only_one { Flow::Next } else { Flow::Continue });
            assert_eq!(state_of(&e).bribe_successful, Some(false));
            assert_eq!(c.pos.turn[0].bribes_used, 1);
            if !only_one {
                // The second question declined: the ejection.
                let mut fx = Box::new(Fx::new());
                assert_eq!(bribe(&mut c, &mut e, &mut fx, false), Flow::Next);
                assert_eq!(c.pos.turn[0].bribes_used, 1);
            }
        }
    }

    /// A natural 1 is re-rolled once by Bribery and Corruption; Friends with the Ref and a
    /// Biased Referee add to a roll.
    #[test]
    fn bribery_and_corruption_friends_and_a_biased_referee() {
        // 1, then 1 again: one re-roll used, the coach is banned by the second 1.
        let mut c = ctx(&[1, 1]);
        c.pos.turn[0].bribery_left = 1;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        start(&mut c, &mut e, &mut fx);
        assert_eq!(argue(&mut c, &mut e, &mut fx, true), Flow::Next);
        assert_eq!((c.dice.calls, c.pos.turn[0].bribery_left), (2, 0));
        assert!(c.pos.turn[0].flag(td::COACH_BANNED));
        // 1, then 6: the re-roll wins the argue and nobody is banned.
        let mut c = ctx(&[1, 6]);
        c.pos.turn[0].bribery_left = 1;
        let mut e = entry();
        start(&mut c, &mut e, &mut fx);
        assert_eq!(argue(&mut c, &mut e, &mut fx, true), END);
        assert!(!c.pos.turn[0].flag(td::COACH_BANNED));
        // A 5 with friends, a 4 with friends and a biased referee: both win. A 1 never gains.
        for (roll, bonus, wins) in [(5, 0, true), (4, 1, true), (4, 0, false), (1, 3, false)] {
            let mut c = ctx(&[roll]);
            c.pos.g.friends_with_ref[0] = true;
            c.pos.turn[0].argue_bonus = bonus;
            let mut e = entry();
            start(&mut c, &mut e, &mut fx);
            assert_eq!(argue(&mut c, &mut e, &mut fx, true), if wins { END } else { Flow::Next }, "{roll} {bonus}");
        }
    }

    /// What the position does not hold is not played.
    #[test]
    fn the_unheld_paths_are_unported() {
        let mut c = ctx(&[]);
        c.pos.g.argue_unheld = true;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        crate::entry::assert_impossible(Flow::Unported, || argue(&mut c, &mut e, &mut fx, true));
        assert_eq!(c.dice.calls, 0);
        let mut c = ctx(&[]);
        c.pos.turn[0].bribes_used = -1;
        let mut e = entry();
        start(&mut c, &mut e, &mut fx);
        crate::entry::assert_impossible(Flow::Unported, || argue(&mut c, &mut e, &mut fx, false));
        // A command that is neither answer.
        let mut c = ctx(&[]);
        let mut e = entry();
        start(&mut c, &mut e, &mut fx);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
    }

    /// A waiting step as the stack JSON gives it: the payload only.
    fn reloaded(e: &Entry) -> Entry {
        Entry { phase: 0, ..e.clone() }
    }

    /// `load_waiting` gives back what the step held at its two waits; the run goes on as from
    /// the step itself (the flows of `a_declined_argue_without_bribes_goes_to_the_ejection` and
    /// `a_failed_bribe_asks_again_while_one_is_left`).
    #[test]
    fn a_waiting_step_is_loaded_when_the_position_tells_which_question_waits() {
        // The argue question, no bribe left.
        let mut c = ctx(&[]);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut loaded = reloaded(&e);
        assert!(load_waiting(&c.pos, &mut loaded));
        assert_eq!(loaded, e);
        // The bribe question after a failed bribe, one bribe left.
        let mut c = ctx(&[1]);
        c.pos.turn[0].bribes = 2;
        let mut e = entry();
        start(&mut c, &mut e, &mut fx);
        argue(&mut c, &mut e, &mut fx, false);
        assert_eq!(bribe(&mut c, &mut e, &mut fx, true), Flow::Continue);
        let mut loaded = reloaded(&e);
        assert!(load_waiting(&c.pos, &mut loaded));
        assert_eq!(state_of(&loaded), state_of(&e));
        let mut fx = Box::new(Fx::new());
        assert_eq!(bribe(&mut c, &mut loaded, &mut fx, false), Flow::Next);
        // The bribe question of a banned coach (the argue's own 1): stored as a declined argue.
        let mut c = ctx(&[1]);
        c.pos.turn[0].bribes = 1;
        let mut e = entry();
        start(&mut c, &mut e, &mut fx);
        assert_eq!(argue(&mut c, &mut e, &mut fx, true), Flow::Continue);
        let mut loaded = reloaded(&e);
        assert!(load_waiting(&c.pos, &mut loaded));
        let s = state_of(&loaded);
        assert_eq!((s.argue_choice, s.argue_successful, s.fouler_has_ball), (Some(false), None, Some(true)));
    }

    /// With a bribe left, the option on and the coach not banned, the position does not tell
    /// the argue question from the bribe question after a declined argue: not loaded.
    #[test]
    fn an_undecidable_wait_is_not_loaded() {
        let mut c = ctx(&[]);
        c.pos.turn[0].bribes = 1;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(!load_waiting(&c.pos, &mut reloaded(&e)));
        assert_eq!(argue(&mut c, &mut e, &mut fx, false), Flow::Continue);
        assert!(!load_waiting(&c.pos, &mut reloaded(&e)));
        c.pos.turn[0].bribes_used = -1;
        assert!(!load_waiting(&c.pos, &mut reloaded(&e)));
    }

    /// The JSON state round-trips through the payload, the unsaved state through the phase.
    #[test]
    fn the_state_packs() {
        let s = State {
            argue_choice: Some(true),
            argue_successful: Some(false),
            bribes_choice: Some(false),
            bribe_successful: Some(true),
            fouler_has_ball: Some(true),
        };
        let mut e = entry();
        store(&mut e, &s);
        assert_eq!(state_of(&e), s);
        assert_eq!(e.p[STATE], 1 | 2 << 2);
        assert_eq!(state_of(&entry()), State { argue_choice: None, argue_successful: None, bribes_choice: None, bribe_successful: None, fouler_has_ball: None });
    }
}
