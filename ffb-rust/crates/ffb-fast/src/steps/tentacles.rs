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
//! Unported: a failed roll of a Tentacles player the engine may offer a re-roll
//! (`shadowing::failed_roll_stands`, after the die), an entry that waits for that re-roll
//! (`usingTentacles` true), any other command (`SelectPlayer`, which the engine also takes as
//! an answer, among them), and a dodge or jump without an acting player.
//!
//! Payload: the success label, the square left (`Coord::pack`, 0 = none), using tentacles
//! (1 = `Some(true)`). `Entry::phase` [`DECIDED`]: `using_tentacles` is `Some(..)`.

use crate::acting::set_jumping;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::reroll::skill_roll_successful;
use crate::rules::{act, Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::{ap, stat};
use crate::steps::shadowing::failed_roll_stands;
use crate::steps::{Field, NO_PLAYER};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const FROM: usize = 1;
pub const USING: usize = 2;

pub const DECIDED: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::square("coordinateFrom", FROM),
    Field::flag("usingTentacles", USING),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `handle_command`: the answer to the Tentacles question (`PlayerChoice` of mode TENTACLES),
/// then the hook with `using_tentacles` answered.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // Only the question `start` raised is answered here: nothing decided yet.
    if a.kind != act::SHADOW_CHOICE || a.b != 1 || e.p[USING] != 0 || e.phase & DECIDED != 0 {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    let mut held = a.a != NO_PLAYER;
    if held {
        pos.g.last_defender = pos.g.defender;
        pos.g.defender = a.a as Slot;
    }
    let (holder, mover) = (pos.g.defender, pos.acting.slot);
    if held && holder != NO_SLOT {
        if mover == NO_SLOT {
            return Flow::Unported;
        }
        // One d6 against `max(6 - (holder's ST - mover's ST), 2)`; a 6 always, a 1 never.
        let roll = ctx.dice.d6(RollKind::Other);
        let st = |s: Slot| pos.players[s as usize].stats[stat::ST] as i32;
        let minimum = (6 - (st(holder) - st(mover))).max(2);
        if !skill_roll_successful(roll, minimum) {
            // The re-roll offer is for the Tentacles player, as for a shadower.
            if !failed_roll_stands(pos, holder) {
                return Flow::Unported;
            }
            held = false;
        }
    }
    e.phase |= DECIDED;
    if held {
        // The mover is held: back on the square left, with the ball he holds.
        pos.acting.set_flag(ap::DODGING, false);
        set_jumping(pos, false);
        pos.acting.set_flag(ap::HELD_IN_PLACE, true);
        if update_move_squares(pos, false).is_err() {
            return Flow::Unported;
        }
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
                if !c.is_on_pitch() {
                    continue;
                }
                let s = pos.board.player_at(c);
                if s != NO_SLOT
                    && is_home_slot(s) != is_home_slot(slot)
                    && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
                    && pos.players[s as usize].has_skill(SkillId::Tentacles)
                {
                    // The question to the other coach.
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

    /// A failed roll of a Tentacles player with a single-die re-roll skill, the Shadowing
    /// answer and a decided entry are not held. Pro is the acting player's only
    /// (`util_server_re_roll.rs::re_roll_offer`: a player off the re-roll team gets no offer
    /// past the skill term): the failed roll of a Tentacles player with Pro stands.
    #[test]
    fn what_is_unported() {
        let mut c = asked(1, 3, 3);
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::ThinkingMansTroll);
        c.pos.players[40].set_skills(skills);
        assert_eq!((answer(&mut c, 40).0, c.dice.1), (Flow::Unported, 1));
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
