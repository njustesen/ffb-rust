//! `StepTentacles` (`ffb-engine/src/step/mixed/move_/step_tentacles.rs`) with the bb2025 hook
//! that is the whole step: `ffb-engine/src/skill_behaviour/bb2025/tentacles_behaviour.rs`
//! `execute` (no `has_blocked` trigger).
//!
//! Ported: nobody to hold the mover (not dodging or jumping, no square left, no opposing
//! Tentacles player with tackle zones next to it): the step decides "not used", restores the
//! last defender and goes on.
//!
//! With such a player the step waits for the other coach's answer (`act::SHADOW_CHOICE` with
//! `b` = 1): no player, the same end; a player becomes the game's defender (the old one is the
//! last defender) and rolls one d6 against `max(6 - (his ST - the mover's ST), 2)` (a 6 always,
//! a 1 never). A success holds the mover: not dodging, not jumping, held in place, the move
//! squares updated, back on the square left with the ball he holds; COORDINATE_FROM none, SKIP
//! and END_PLAYER_ACTION are published. Either way the last defender is restored.
//!
//! After a failed first roll the Tentacles player is offered a re-roll
//! (`ask_for_reroll_if_available_for(defender, "TENTACLES")`): a team re-roll, listed for him
//! only on the re-roll team (in PASS_BLOCK the thrower's team, the one that does not play), or
//! that team's Team Mascot, or his unused single-die re-roll skill, which always raises the
//! offer ([`reroll::other_offer`]; an accept naming the skill spends it). The
//! step records TENTACLES and the source "TRR", keeps `usingTentacles` true and waits. The
//! answers (`act::USE_RE_ROLL`, `act::DECLINE_RE_ROLL`) run the hook again: a declined offer or
//! a team re-roll that does not work (`reroll::use_source_of` for the Tentacles player, with
//! its Loner roll; an accept that names the mascot rolls it there) lets the mover go; else one
//! new d6, whose failure stands.
//!
//! Unported: a failed roll whose offer `reroll` does not decide (a turn mode `reroll` does
//! not decide), a recorded source that is not the team
//! re-roll or a use `reroll::use_source_of` does not decide, an entry that holds
//! `usingTentacles` true without the re-roll state, any other command (`SelectPlayer`, which
//! the engine also takes as an answer, among them), and a dodge or jump without an acting
//! player.
//!
//! Payload: the success label, the square left (`Coord::pack`, 0 = none), using tentacles
//! (1 = `Some(true)`), the re-roll state ([`RR`], the `reroll` convention with the step's own
//! action list [`ACTION_NAMES`]). `Entry::phase` [`DECIDED`]: `using_tentacles` is `Some(..)`.

use crate::acting::set_jumping;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::reroll::{self, skill_roll_successful, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const FROM: usize = 1;
pub const USING: usize = 2;
/// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
pub const RR: usize = 3;

pub const DECIDED: u8 = 1;

/// The step's re-rolled actions (`re_rolled_actions::java_name`): TENTACLES = 1.
pub const ACTION_NAMES: &[&str] = &["Tentacles"];
const TENTACLES: i16 = 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::square("coordinateFrom", FROM),
    Field::flag("usingTentacles", USING),
    Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
    reroll::source_field(RR, 0),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// Whether the step waits for the answer to the Tentacles player's re-roll offer (TENTACLES
/// recorded, `usingTentacles` kept), not for the Tentacles question: for the legal lists and the
/// decider (the Tentacles player's coach answers; he is the game's defender then).
pub fn offer_waiting(e: &Entry) -> bool {
    reroll::action_of(e.p[RR], 0) == TENTACLES && e.p[USING] != 0
}

/// The offer of `ask_for_reroll_if_available_for(holder, "TENTACLES")` after a failed first
/// roll ([`reroll::other_offer`]: no skill re-rolls the action; the holder is never the acting
/// player, so Pro is not listed).
fn holder_offer(pos: &Position, holder: Slot) -> Offer {
    reroll::other_offer(pos, holder)
}

/// Whether `s`, a player next to the square left, is one the Tentacles question offers for the
/// mover `slot`: an opposing player with tackle zones and Tentacles. The eligible players of
/// the engine's `PlayerChoice` (also read by the legal list).
pub(crate) fn is_holder(pos: &crate::state::Position, slot: Slot, s: Slot) -> bool {
    s != NO_SLOT
        && slot != NO_SLOT
        && is_home_slot(s) != is_home_slot(slot)
        && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
        && pos.players[s as usize].has_skill(SkillId::Tentacles)
}

/// `handle_command`: the answer to the Tentacles question (`PlayerChoice` of mode TENTACLES) or
/// to the re-roll offer, then the hook with `using_tentacles` answered.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let offered = reroll::action_of(e.p[RR], 0) == TENTACLES;
    if offered && e.p[USING] != 0 && reroll::answer(&mut e.p[RR], 0, a.kind) {
        return hook(ctx, e, fx, true);
    }
    // Only the question `start` raised is answered here: nothing decided yet.
    if a.kind != act::SHADOW_CHOICE || a.b != 1 || e.p[USING] != 0 || offered || e.phase & DECIDED != 0 {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    let held = a.a != NO_PLAYER;
    if held {
        pos.g.last_defender = pos.g.defender;
        pos.g.defender = a.a as Slot;
    }
    hook(ctx, e, fx, held)
}

/// The hook with `using_tentacles` decided (`held`: `Some(true)`).
fn hook<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, mut held: bool) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let (holder, mover) = (pos.g.defender, pos.acting.slot);
    if held && holder != NO_SLOT {
        if mover == NO_SLOT {
            return Flow::Unported;
        }
        let re_rolled = reroll::action_of(e.p[RR], 0) == TENTACLES;
        let mut roll_it = true;
        if re_rolled {
            // The re-roll is the Tentacles player's (his team's).
            match reroll::source_of(e.p[RR], 0) {
                source::NONE => roll_it = false,
                source::TEAM => {
                    if !super::re_rolled(reroll::use_source_of(pos, &mut ctx.dice, holder, source::TEAM)) {
                        roll_it = false;
                    }
                }
                _ => {
                    // (m37 r16, class a) The step records NONE or TEAM only.
                    debug_assert!(false, "Tentacles: a recorded re-roll source other than NONE or TEAM");
                    return Flow::Unported;
                }
            }
            if !roll_it {
                held = false;
            }
        }
        if roll_it {
            // One d6 against `max(6 - (holder's ST - mover's ST), 2)`; a 6 always, a 1 never.
            let roll = ctx.dice.d6(RollKind::Other);
            let st = |s: Slot| pos.players[s as usize].stats[stat::ST] as i32;
            let minimum = (6 - (st(holder) - st(mover))).max(2);
            let ok = skill_roll_successful(roll, minimum);
            // `ReportTentaclesShadowingRoll(Tentacles, defender, roll, successful, minimum,
            // reRolled)`: a re-roll that rolls has its source.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::TentaclesShadowingRoll { tentacles: true, defender: holder, roll: roll as i8, ok, minimum: minimum as i8, re_rolled });
            }
            if !ok {
                if !re_rolled {
                    match holder_offer(pos, holder) {
                        // (m37 r6, class a) `reroll::other_offer` decides every offer since m37.
                        Offer::Unknown => debug_assert!(false, "reroll::other_offer undecided"),
                        Offer::Asked => {
                            e.p[USING] = 1;
                            reroll::set_action(&mut e.p[RR], 0, TENTACLES);
                            reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                            if D::RECORDS {
                                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, holder);
                            }
                            return Flow::Continue;
                        }
                        Offer::None => {}
                    }
                }
                held = false;
            }
        }
    }
    e.phase |= DECIDED;
    e.p[USING] = held as i16;
    if held {
        // The mover is held: back on the square left, with the ball he holds.
        pos.acting.set_flag(ap::DODGING, false);
        set_jumping(pos, false);
        pos.acting.set_flag(ap::HELD_IN_PLACE, true);
        // (m37) `update_move_squares` refuses nothing.
        let _ = update_move_squares(pos, false);
        if e.p[FROM] != 0 && mover != NO_SLOT {
            let from = crate::steps::word_sq(e.p[FROM]);
            let has_ball = has_ball(pos, mover);
            pos.board.set_coord(mover, from);
            if has_ball {
                pos.g.ball = from;
            }
        }
    }
    if pos.g.last_defender != NO_SLOT {
        pos.g.defender = pos.g.last_defender;
        pos.g.last_defender = NO_SLOT;
    }
    if held {
        // No square was left; the pick-up behind is skipped; the activation ends (the newest
        // revision: TENTACLES_HOLD_SKIPS_PICK_UP, TENTACLES_HOLD_ENDS_ACTION).
        fx.publish(ParamKey::CoordinateFrom, Coord::NONE.pack() as i32);
        fx.publish(ParamKey::Skip, 1);
        fx.publish(ParamKey::EndPlayerAction, 1);
    }
    Flow::Next
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    if e.p[USING] != 0 {
        return Flow::Unported;
    }
    if e.phase & DECIDED == 0 {
        let moving_out = pos.acting.flag(ap::DODGING) || pos.acting.flag(ap::JUMPING);
        if moving_out && e.p[FROM] != 0 {
            let slot = pos.acting.slot;
            if slot == NO_SLOT {
                return Flow::Unported;
            }
            // `find_adjacent_opposing_players_with_skill(.., TENTACLES, false)`
            let from = crate::steps::word_sq(e.p[FROM]);
            for c in from.neighbours() {
                if c.is_on_pitch() && is_holder(pos, slot, pos.board.player_at(c)) {
                    // The question to the other coach (the timer stopped).
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, true);
                    }
                    return Flow::Continue;
                }
            }
        }
        e.phase |= DECIDED;
    }
    // Not used: the defender a choice replaced comes back.
    if pos.g.last_defender != NO_SLOT {
        pos.g.defender = pos.g.last_defender;
        pos.g.last_defender = NO_SLOT;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::CoordinateFrom => e.p[FROM] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{Position, SkillSet};

    fn ctx() -> Box<Ctx<SeededDice>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(6, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::Tentacles);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::END_MOVING as i32 });
        set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 });
        e
    }

    fn tentacler(c: &mut Ctx<SeededDice>, slot: u8, state: u32) {
        tentacler_at(c, slot, state, Coord::new(5, 4));
    }

    fn tentacler_at(c: &mut Ctx<SeededDice>, slot: u8, state: u32, at: Coord) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(state));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Tentacles);
        c.pos.players[slot as usize].set_skills(skills);
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn start_without_dodging_or_jumping_returns_next() {
        let mut c = ctx();
        tentacler(&mut c, 40, STANDING);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!((e.p[USING], e.phase), (0, DECIDED));
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn dodging_with_no_tentacles_players_sets_false() {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::DODGING, true);
        // a prone Tentacles player and one of the mover's own team do not count
        tentacler(&mut c, 40, PRONE);
        tentacler_at(&mut c, 4, STANDING, Coord::new(4, 5));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.phase, DECIDED);
    }

    /// A die that always shows `self.0`, counting the rolls.
    struct Always(i32, u64);

    impl Dice for Always {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    /// The mover (ST `mover_st`) has dodged from (5, 5) to (6, 5) with the ball; the Tentacles
    /// player 40 (ST `holder_st`) stands next to the square left; the die always shows `roll`.
    fn asked(roll: i32, holder_st: i8, mover_st: i8) -> Box<Ctx<Always>> {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::DODGING, true);
        tentacler(&mut c, 40, STANDING);
        let mut pos = c.pos;
        pos.players[40].stats[stat::ST] = holder_st as _;
        pos.players[3].stats[stat::ST] = mover_st as _;
        pos.g.ball = Coord::new(6, 5);
        pos.g.ball_in_play = true;
        pos.g.defender = 41;
        Box::new(Ctx { pos, dice: Always(roll, 0), path: Path::EMPTY })
    }

    fn answer(c: &mut Ctx<Always>, chosen: i16) -> (Flow, Box<Fx>, Entry) {
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        let flow = command(c, &mut e, &Action::new(act::SHADOW_CHOICE, chosen, 1), &mut fx);
        (flow, fx, e)
    }

    /// tentacles_behaviour.rs `execute`: a successful roll (`max(6 - stDifference, 2)`) holds
    /// the mover on the square left.
    #[test]
    fn a_successful_roll_holds_the_mover() {
        // Equal ST: 6 is needed.
        let mut c = asked(6, 3, 3);
        let (flow, fx, e) = answer(&mut c, 40);
        assert_eq!((flow, c.dice.1, e.phase), (Flow::Next, 1, DECIDED));
        assert_eq!((c.pos.board.coord(3), c.pos.g.ball), (Coord::new(5, 5), Coord::new(5, 5)));
        assert!(!c.pos.acting.flag(ap::DODGING) && c.pos.acting.flag(ap::HELD_IN_PLACE));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (41, NO_SLOT));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::CoordinateFrom, v: Coord::NONE.pack() as i32 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::Skip, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        // Two ST more: 4 is enough, 3 is not.
        let mut c = asked(4, 5, 3);
        answer(&mut c, 40);
        assert_eq!(c.pos.board.coord(3), Coord::new(5, 5));
        let mut c = asked(3, 5, 3);
        answer(&mut c, 40);
        assert_eq!(c.pos.board.coord(3), Coord::new(6, 5));
        // The minimum is never below 2: a 1 fails whatever the ST.
        let mut c = asked(1, 9, 1);
        answer(&mut c, 40);
        assert_eq!(c.pos.board.coord(3), Coord::new(6, 5));
    }

    /// A failed roll and the answer "nobody" let the mover go; the last defender comes back.
    #[test]
    fn a_failed_roll_and_no_player_let_the_mover_go() {
        let mut c = asked(5, 3, 3);
        let (flow, fx, e) = answer(&mut c, 40);
        assert_eq!((flow, c.dice.1, e.phase), (Flow::Next, 1, DECIDED));
        assert_eq!((c.pos.board.coord(3), c.pos.g.ball), (Coord::new(6, 5), Coord::new(6, 5)));
        assert!(c.pos.acting.flag(ap::DODGING) && !c.pos.acting.flag(ap::HELD_IN_PLACE));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (41, NO_SLOT));
        assert_eq!(fx.published(0), None);
        let mut c = asked(6, 3, 3);
        let (flow, fx, _) = answer(&mut c, NO_PLAYER);
        assert_eq!((flow, c.dice.1), (Flow::Next, 0));
        assert_eq!(c.pos.board.coord(3), Coord::new(6, 5));
        assert_eq!((c.pos.g.defender, fx.published(0)), (41, None));
    }

    /// The Shadowing answer and a decided entry are not held. A failed roll of a Tentacles
    /// player with a single-die re-roll skill raises the offer (m33; the skill term of
    /// `util_server_re_roll.rs::re_roll_offer` comes before the team terms). Pro is the acting
    /// player's only (a player off the re-roll team gets no offer past the skill term): the
    /// failed roll of a Tentacles player with Pro stands.
    #[test]
    fn what_is_unported() {
        let mut c = asked(1, 3, 3);
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::ThinkingMansTroll);
        c.pos.players[40].set_skills(skills);
        assert_eq!((answer(&mut c, 40).0, c.dice.1), (Flow::Continue, 1));
        let mut c = asked(1, 3, 3);
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::Pro);
        c.pos.players[40].set_skills(skills);
        assert_eq!((answer(&mut c, 40).0, c.dice.1), (Flow::Next, 1));
        assert!(!c.pos.acting.flag(ap::HELD_IN_PLACE));
        let mut c = asked(6, 3, 3);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut entry(), &Action::new(act::SHADOW_CHOICE, 40, 0), &mut fx), Flow::Unported);
        let mut e = entry();
        e.phase = DECIDED;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SHADOW_CHOICE, 40, 1), &mut fx), Flow::Unported);
        assert_eq!(c.dice.1, 0);
    }

    /// Dice that show the given rolls in turn.
    struct Seq(&'static [i32], usize);

    impl Dice for Seq {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// [`asked`] inside a pass-block window: the home team blocks (it plays), the mover is its
    /// pass blocker, and the Tentacles player is on the thrower's team, the re-roll team, with
    /// one team re-roll.
    fn in_pass_block(rolls: &'static [i32]) -> Box<Ctx<Seq>> {
        let c = asked(1, 3, 3);
        let mut pos = c.pos;
        pos.g.home_playing = true;
        pos.g.turn_mode = crate::enums::TurnMode::PassBlock;
        pos.turn[1].rerolls = 1;
        Box::new(Ctx { pos, dice: Seq(rolls, 0), path: Path::EMPTY })
    }

    /// tentacles_behaviour.rs `execute` (:204-224): a failed first roll asks for a re-roll for
    /// the Tentacles player (`ask_for_reroll_if_available_for(defender, "TENTACLES")`); the step
    /// records TENTACLES and the team re-roll, keeps `usingTentacles` and waits. Accepted, the
    /// thrower's team re-roll is spent and the new roll decides; declined
    /// (step_tentacles.rs `decline_reroll_clears_source`), the mover goes.
    #[test]
    fn a_failed_roll_offers_the_tentacles_players_team_re_roll() {
        const CASES: [(bool, &[i32], bool); 3] = [(true, &[1, 6], true), (true, &[1, 2], false), (false, &[1], false)];
        for (accept, rolls, held) in CASES {
            let mut c = in_pass_block(rolls);
            let mut fx = Box::new(Fx::new());
            let mut e = entry();
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SHADOW_CHOICE, 40, 1), &mut fx), Flow::Continue);
            assert_eq!((e.p[USING], reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (1, TENTACLES, source::TEAM));
            assert_eq!((c.pos.g.defender, c.pos.g.last_defender, c.dice.1), (40, 41, 1));
            assert_eq!(fx.published(0), None);
            let kind = if accept { act::USE_RE_ROLL } else { act::DECLINE_RE_ROLL };
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(kind, 0, 0), &mut fx), Flow::Next);
            assert_eq!(c.dice.1, rolls.len());
            assert_eq!((c.pos.turn[0].rerolls, c.pos.turn[1].rerolls), (0, if accept { 0 } else { 1 }));
            assert_eq!(c.pos.board.coord(3), if held { Coord::new(5, 5) } else { Coord::new(6, 5) });
            assert_eq!(c.pos.acting.flag(ap::HELD_IN_PLACE), held);
            assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (41, NO_SLOT));
            assert_eq!(fx.published(2), if held { Some(Param { key: ParamKey::EndPlayerAction, v: 1 }) } else { None });
        }
        // Outside the window the Tentacles player is not on the re-roll team: no offer.
        let mut c = in_pass_block(&[1]);
        c.pos.g.turn_mode = crate::enums::TurnMode::Regular;
        assert_eq!(command(&mut c, &mut entry(), &Action::new(act::SHADOW_CHOICE, 40, 1), &mut Fx::new()), Flow::Next);
        // The Team Mascot of the re-roll team, no team re-roll left (util_server_re_roll.rs
        // `re_roll_offer` :1004-1016): the offer is raised, recorded "TRR". An accept that names
        // the mascot rolls it (4 or more) and the Tentacles roll is made again; a failed mascot
        // roll or a bare accept (no team re-roll to spend) lets the mover go. The use is spent.
        use crate::reroll::named;
        use crate::state::ind;
        const MASCOT_CASES: [(u16, &[i32], bool, bool); 3] =
            [(named::TEAM_MASCOT, &[1, 4, 6], true, true), (named::TEAM_MASCOT, &[1, 3], false, true), (named::NONE, &[1], false, false)];
        for (n, rolls, held, spent) in MASCOT_CASES {
            let mut c = in_pass_block(rolls);
            c.pos.turn[1].rerolls = 0;
            c.pos.turn[1].inducements |= ind::MASCOT;
            let mut e = entry();
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SHADOW_CHOICE, 40, 1), &mut Fx::new()), Flow::Continue);
            assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
            c.pos.g.named_re_roll = n;
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Next);
            assert_eq!((c.dice.1, c.pos.acting.flag(ap::HELD_IN_PLACE)), (rolls.len(), held), "{n:#x}");
            assert_eq!(c.pos.turn[1].inducements & ind::MASCOT == 0, spent);
        }
        // An unused single-die re-roll skill of the Tentacles player raises the offer outside
        // the window too (no team re-roll for him there); the accept that names it spends it
        // and the roll is made again.
        let mut c = in_pass_block(&[1, 6]);
        c.pos.g.turn_mode = crate::enums::TurnMode::Regular;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Tentacles);
        skills.insert(SkillId::ThinkingMansTroll);
        c.pos.players[40].set_skills(skills);
        let mut e = entry();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SHADOW_CHOICE, 40, 1), &mut Fx::new()), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (TENTACLES, source::TEAM));
        c.pos.g.named_re_roll = named::skill(SkillId::ThinkingMansTroll);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, c.pos.acting.flag(ap::HELD_IN_PLACE)), (2, true));
        assert!(c.pos.used[40].has(SkillId::ThinkingMansTroll));
    }

    #[test]
    fn a_tentacles_player_next_to_the_square_left_is_asked_for() {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::DODGING, true);
        tentacler(&mut c, 40, STANDING);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.phase, 0);
        // without a square left nobody is looked for
        let mut e = Entry::new(StepId::Tentacles);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
    }

    #[test]
    fn the_last_defender_is_restored() {
        let mut c = ctx();
        c.pos.g.defender = 41;
        c.pos.g.last_defender = 40;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (40, NO_SLOT));
    }

    #[test]
    fn a_decided_use_is_unported() {
        let mut c = ctx();
        let mut e = entry();
        e.p[USING] = 1;
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
    }
}
