//! `StepGettingEven`: `ffb-engine/src/step/bb2025/shared/step_getting_even.rs`.
//!
//! Ported (`execute_step`, and `handle_command` for the answer to the re-roll offer):
//!
//! - a star, a mercenary or an infamous staff player does not roll: the next step;
//! - after an answered offer: declined (no source), or the team re-roll did not work
//!   (`reroll::use_team`, with its Loner roll): the next step without a roll;
//! - one **D6**; 4 or more: the player gains Hatred of the keyword (`Game::add_hatred`: the
//!   enhancement "Getting Even <keyword>", nothing when he has it), held in the player overlay
//!   (`ov::HATRED`); the gained hatred of the player's result is not state a rule reads;
//! - a failed first roll: the offer of `ask_for_reroll_if_available_for` for the step's
//!   player. A team re-roll (only listed for a player of the playing team), or Pro of the
//!   acting player hurt in his own activation (`reroll::pro_available`): the step records the
//!   action and the source "TRR" and waits. No offer: the next step.
//!
//! Unported (`Flow::Unported` at that branch, after the die):
//!
//! - a failed first roll of a player with an unused skill that re-rolls a single die, with a
//!   Pro `reroll::pro_available` does not decide, or in a turn mode `reroll` does not decide
//!   (an open Team Mascot raises the offer as the team re-roll does, recorded "TRR");
//! - a recorded source that is not the team re-roll, a use `reroll::use_team` does not decide;
//! - a success with the overlay full (`Overlay::CAP`);
//! - a step without a player or a keyword (the engine rolls, and its `add_hatred` fails);
//! - any command but the bare answer to the offer.
//!
//! Payload: the player (slot + 1), the keyword (`state::keyword`, + 1), 0 = none as in the
//! engine step's `new()`, and the re-roll state (`reroll` payload convention).

use crate::board::{is_home_slot, Slot, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, action, has_unused_skill_with, source, team_offer_any, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{keyword, ov};
use crate::steps::{Field, FieldKind};

/// The player: slot + 1; 0 = none.
pub const PLAYER: usize = 0;
/// The keyword (`state::keyword`) + 1; 0 = none.
pub const KEYWORD: usize = 1;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("keyword", KEYWORD, FieldKind::Keyword, 0).plus_one(),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// Java `MINIMUM_ROLL`.
const MINIMUM_ROLL: i32 = 4;

/// `getting_even_sequence(defender, keyword)`: the step with its two parameters.
pub fn entry(player: Slot, keyword: u8) -> Entry {
    Entry::new(StepId::GettingEven).with(PLAYER, player as i16 + 1).with(KEYWORD, keyword as i16 + 1)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let (player, kw) = (e.p[PLAYER] - 1, e.p[KEYWORD] - 1);
    if player < 0 || player as usize >= SLOTS || kw < 0 || kw as usize >= keyword::COUNT {
        // (a) Only `entry` pushes the step, with a player and a held keyword.
        debug_assert!(false, "a Getting Even step without its player or keyword");
        return Flow::Unported;
    }
    let slot = player as Slot;
    // GETTING_EVEN_NOT_FOR_STARS: the player types `Scalars::mvp_ineligible` marks.
    let pos = &mut ctx.pos;
    if pos.g.mvp_ineligible[!is_home_slot(slot) as usize] & (1 << (slot as usize % TEAM_SLOTS)) != 0 {
        return Flow::Next;
    }
    // `rerolled`: no source (declined), or a source that does not work, rolls nothing.
    let rerolled = reroll::action_of(e.p[RR], 0) == action::GETTING_EVEN;
    if rerolled {
        match reroll::source_of(e.p[RR], 0) {
            source::NONE => return Flow::Next,
            source::TEAM => {
                if !reroll::use_team_held(pos, &mut ctx.dice, slot) {
                    return Flow::Next;
                }
            }
            // (a) The step offers "TRR" only (a single-die skill raises no offer here: the
            // offer below refuses first), so the source field holds NONE or TEAM.
            _ => {
                debug_assert!(false, "getting even: a re-roll source the step never records");
                return Flow::Unported;
            }
        }
    }
    let roll = ctx.dice.d6(RollKind::Other);
    // `ReportGettingEvenRoll(player, successful, roll, 4, rerolled, keyword)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::GettingEvenRoll { slot, ok: roll >= MINIMUM_ROLL, roll: roll as i8, re_rolled: rerolled, keyword: kw as u8 });
    }
    let pos = &mut ctx.pos;
    if roll >= MINIMUM_ROLL {
        // (m37 r14) A hatred gained next to a temporary Hatred (Intensive Training's) is held:
        // the overlay holds the gained one apart, and the conversion strips the enhancement by
        // its source (`convert::split_overlay`), so the table keeps the other.
        if !pos.g.overlay.add(slot, ov::HATRED, kw as u8) {
            return Flow::Unported;
        }
        return Flow::Next;
    }
    if reroll::action_of(e.p[RR], 0) != action::NONE {
        return Flow::Next;
    }
    // The re-roll offer for the step's player: his unused single-die skill, then (for a player
    // of the playing team) the team re-roll, the Team Mascot and Pro.
    // `re_roll_offer`: a single-die skill always raises the bb2025 dialog; Pro (`pro_offer`, after
    // the team re-roll and the mascot) is reached only for a player of the playing team and
    // listed only for the acting player (`is_pro_re_roll_available`): the acting player who is
    // hurt in his own activation (a Blitz, a both-down) is offered it, recorded as "TRR".
    if has_unused_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
        // (m37 round 6, class c) Only stars have the single-die skills (Halfling Luck, Thinking
        // Man's Troll), and a star returned above; the entry refuses them on a non-star.
        debug_assert!(false, "a single-die re-roll skill on a non-star is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    let pro = pos.is_active_team(slot) && pos.acting.slot == slot && reroll::pro_held(pos, slot);
    let offer = team_offer_any(pos, slot);
    debug_assert!(offer != Offer::Unknown, "reroll::team_offer is total since m37");
    match offer {
        Offer::None | Offer::Unknown if !pro => Flow::Next,
        _ => {
            // With the Team Mascot too the step records "TRR": an accept that names the mascot
            // spends it in `reroll::use_team` (the command's source first).
            reroll::set_action(&mut e.p[RR], 0, action::GETTING_EVEN);
            reroll::set_source(&mut e.p[RR], 0, source::TEAM);
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
            }
            Flow::Continue
        }
    }
}

/// `handle_command`: `UseReRoll { false }` clears the source; any other command (the accept,
/// or a command the step does not read, which leaves the recorded source as it is) runs the
/// step again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // Only the step that waits for the answer to its own offer is held.
    if reroll::action_of(e.p[RR], 0) != action::GETTING_EVEN {
        return Flow::Unported;
    }
    if a.kind == crate::rules::act::DECLINE_RE_ROLL {
        reroll::set_source(&mut e.p[RR], 0, source::NONE);
    }
    start(ctx, e, fx)
}

/// `set_parameter`: PLAYER_ID and KEYWORD; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PlayerId => e.p[PLAYER] = p.v as i16 + 1,
        ParamKey::Keyword => e.p[KEYWORD] = p.v as i16 + 1,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::SkillId;
    use crate::geom::Path;
    use crate::state::{ind, Position};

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

    /// An away player (the home team plays).
    const P: Slot = 40;
    const HUMAN: u8 = 17;

    fn ctx(rolls: &'static [i32]) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.g.home_playing = true;
        c
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.pushed().is_empty());
        flow
    }

    #[test]
    fn the_keyword_names_start_and_end_as_the_engines() {
        assert_eq!((keyword::NAMES[0], keyword::NAMES[HUMAN as usize], keyword::NAMES[44]), ("Master Chef", "Human", "Unknown"));
    }

    /// `a_successful_roll_grants_the_hatred` / `successful_roll_returns_next`.
    #[test]
    fn four_or_more_gains_the_hatred_once() {
        let mut c = ctx(&[4, 6]);
        let mut e = entry(P, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.overlay.entries(), &[crate::state::OvEntry { slot: P, kind: ov::HATRED, value: HUMAN }]);
        assert_eq!(c.pos.g.overlay.hated(P), 1 << HUMAN);
        // The enhancement is active: a second success adds nothing.
        let mut e = entry(P, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.overlay.entries().len(), 1);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `a_player_of_the_other_team_gets_no_re_roll_offer`: a failed roll of a player who is
    /// not on the playing team goes on.
    #[test]
    fn a_failed_roll_without_an_offer_goes_on() {
        let mut c = ctx(&[3]);
        c.pos.turn[1].rerolls = 3;
        let mut e = entry(P, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert!(!c.pos.g.overlay.any());
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// `a_failed_roll_offers_the_team_re_roll_to_a_player_of_the_acting_team`,
    /// `declining_the_re_roll_goes_on_without_a_roll`: a failed roll of a player of the playing
    /// team with a team re-roll left is offered one; the step waits with "Getting Even" / TRR.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll() {
        let offered = |rolls| {
            let mut c = ctx(rolls);
            c.pos.turn[0].rerolls = 1;
            let mut e = entry(3, HUMAN);
            assert_eq!(run(&mut c, &mut e), Flow::Continue);
            assert_eq!(e.p[RR], action::GETTING_EVEN | source::TEAM << 5);
            assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 1));
            (c, e)
        };
        let answer = |c: &mut Ctx<Fixed>, e: &mut Entry, kind| {
            let mut fx = Box::new(Fx::new());
            command(c, e, &Action::new(kind, 0, 0), &mut fx)
        };
        // Declined: no roll, nothing spent.
        let (mut c, mut e) = offered(&[2]);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::DECLINE_RE_ROLL), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 1));
        assert!(!c.pos.g.overlay.any());
        // Accepted: the team re-roll is spent and the roll made again; a second failure stands.
        let (mut c, mut e) = offered(&[2, 5]);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_RE_ROLL), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(c.pos.g.overlay.hated(3), 1 << HUMAN);
        let (mut c, mut e) = offered(&[2, 3]);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_RE_ROLL), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        assert!(!c.pos.g.overlay.any());
        // `handle_command_returns_next`: another command leaves the source; the step runs
        // again and spends it. An answer to a step that did not ask is not held.
        let (mut c, mut e) = offered(&[2, 5]);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_APOTHECARY), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(answer(&mut c, &mut entry(3, HUMAN), crate::rules::act::USE_RE_ROLL), Flow::Unported);
        // With the Team Mascot (and no team re-roll left) the offer is raised with "TRR"; the
        // accept that names the mascot rolls it (4 or more) and makes the roll again, a bare
        // accept finds no team re-roll and goes on without a die.
        for (named, rolls, calls, hated) in [
            (reroll::named::TEAM_MASCOT, &[1, 4, 5][..], 3, true),
            (reroll::named::TEAM_MASCOT, &[1, 3][..], 2, false),
            (reroll::named::NONE, &[1][..], 1, false),
        ] {
            let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
            c.pos.g.home_playing = true;
            c.pos.turn[0].inducements = ind::MASCOT;
            let mut e = entry(3, HUMAN);
            assert_eq!(run(&mut c, &mut e), Flow::Continue);
            assert_eq!(e.p[RR], action::GETTING_EVEN | source::TEAM << 5);
            c.pos.g.named_re_roll = named;
            assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_RE_ROLL), Flow::Next);
            assert_eq!((c.dice.main_calls(), c.pos.g.overlay.any()), (calls, hated), "{named:#x}");
            assert_eq!(c.pos.turn[0].inducements & ind::MASCOT == 0, named != reroll::named::NONE);
        }
        // Without a team re-roll he is not offered one.
        let mut c = ctx(&[1]);
        let mut e = entry(3, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        // A skill that re-rolls a single die on a non-star: refused at entry (m37 round 6);
        // Pro is listed only for the acting player (util_server_re_roll.rs `re_roll_offer`,
        // `pro_offer`), which the injured player is not: no offer, the next step.
        for (skill, want) in [(SkillId::ThinkingMansTroll, Flow::Unported), (SkillId::Pro, Flow::Next)] {
            for p in [3, P] {
                let mut c = ctx(&[1]);
                c.pos.players[p as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], {
                    let mut s = crate::state::SkillSet::EMPTY;
                    s.insert(skill);
                    s
                }, crate::props::PropSet::EMPTY);
                if want == Flow::Unported {
                    crate::entry::assert_refused_at_entry(want, || run(&mut c, &mut entry(p, HUMAN)));
                } else {
                    assert_eq!(run(&mut c, &mut entry(p, HUMAN)), want, "{skill:?} {p}");
                }
            }
        }
    }

    /// util_server_re_roll.rs `pro_offer` (`is_pro_re_roll_available`, skill_mechanic.rs
    /// `eligible_for_pro`) as `StepGettingEven` reaches it: the acting player, seriously
    /// injured in his own Blitz, with an unused Pro and no team re-roll, is offered the re-roll
    /// ("Getting Even" / TRR); the bare accept finds no team re-roll and the step goes on
    /// without a die. Pro used this activation, or the player not acting: no offer.
    #[test]
    fn pro_alone_offers_the_re_roll_to_the_acting_player() {
        use crate::pstate::{PState, BIT_ACTIVE, SERIOUS_INJURY};
        let pro = |used: bool, acting: bool| {
            let mut c = ctx(&[2]);
            let mut props = crate::props::PropSet::EMPTY;
            props.0[prop::CAN_REROLL_ONCE_PER_TURN.0 as usize >> 6] |= 1 << (prop::CAN_REROLL_ONCE_PER_TURN.0 as usize & 63);
            c.pos.players[3].set_temp_props(props);
            let used_bit = if used { crate::pstate::BIT_USED_PRO } else { 0 };
            c.pos.board.set_state(3, PState(SERIOUS_INJURY | BIT_ACTIVE | used_bit));
            c.pos.g.turn_mode = crate::enums::TurnMode::Blitz;
            c.pos.acting.set_flag(crate::state::ap::HAS_BLOCKED, true);
            if acting {
                c.pos.acting.slot = 3;
            }
            c
        };
        let mut c = pro(false, true);
        let mut e = entry(3, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[RR], action::GETTING_EVEN | source::TEAM << 5);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(crate::rules::act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
        assert!(!c.pos.g.overlay.any());
        for (used, acting) in [(true, true), (false, false)] {
            let mut c = pro(used, acting);
            assert_eq!(run(&mut c, &mut entry(3, HUMAN)), Flow::Next, "{used} {acting}");
        }
    }

    /// `a_star_player_does_not_roll` (GETTING_EVEN_NOT_FOR_STARS).
    #[test]
    fn a_star_does_not_roll() {
        let mut c = ctx(&[]);
        c.pos.g.mvp_ineligible[1] = 1 << (P as usize % TEAM_SLOTS);
        let mut e = entry(P, HUMAN);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        assert!(!c.pos.g.overlay.any());
    }

    #[test]
    fn the_parameters_fill_the_payload() {
        let mut e = Entry::new(StepId::GettingEven);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerId, v: P as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::Keyword, v: HUMAN as i32 }), Recv::Pass);
        assert_eq!(e, entry(P, HUMAN));
        // A step without them is not held.
        let mut c = ctx(&[]);
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut Entry::new(StepId::GettingEven)));
    }

    #[test]
    fn a_full_overlay_refuses_and_stays_sorted() {
        let mut o = crate::state::Overlay::EMPTY;
        for i in (0..crate::state::Overlay::CAP as u8).rev() {
            assert!(o.add(i, ov::HATRED, 3));
        }
        assert!(!o.add(50, ov::SNACK, 0));
        assert!(o.add(2, ov::HATRED, 3));
        assert!(o.entries().windows(2).all(|w| w[0].slot < w[1].slot));
        let mut again = crate::state::Overlay::EMPTY;
        for i in 0..crate::state::Overlay::CAP as u8 {
            assert!(again.add(i, ov::HATRED, 3));
        }
        assert_eq!(o, again);
        assert!(o.remove_kind(ov::HATRED));
        assert_eq!(o, crate::state::Overlay::EMPTY);
    }
}
