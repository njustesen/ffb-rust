//! bb2025 `StepShadowing` (`ffb-engine/src/step/bb2025/move_/step_shadowing.rs`) with the hook
//! that is the whole step: `ffb-engine/src/skill_behaviour/bb2025/shadowing_behaviour.rs`
//! `execute_hook`.
//!
//! Ported: nobody shadows (Diving Tackle was used, a kick-off return, a mover that moves
//! randomly, no square left, a jump, no opposing Shadowing player able to move next to the
//! square left who has movement left to shadow with, `Position::shadowing_count`): the defender
//! at the stored defender position is restored and the step goes on. With such a player the
//! step waits for the other coach's answer (`act::SHADOW_CHOICE`): no player, the same end; a
//! player becomes the game's defender (or was it already), is counted as a shadower and rolls
//! one d6, 4 or more (a 6 always, a 1 never); on a success he moves to the square left with the
//! ball he holds, PLAYER_ENTERING_SQUARE is published and the move squares are updated.
//!
//! Unported: the search without an acting player; a fifth shadower in one turn; a failed roll
//! of a shadower the engine may offer a re-roll (`failed_roll_stands`; since 12-29 refused
//! before the die, whatever it shows); any
//! other command (`SelectPlayer`, which the engine also takes as an answer, among them).
//!
//! Payload: the defender position and the square left (`Coord::pack`, 0 = none), using diving
//! tackle, and the same value again for the JSON key `usingShadowing`, which the engine writes
//! from `using_diving_tackle`. `using_shadowing` itself has no JSON key: it is `None` while the
//! step waits for the answer, and `Entry::phase` [`NOT_USED`] is `Some(false)`. Not held (the
//! step never waits with them set): shadower was the previous defender, the re-roll state.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::reroll::{has_unused_skill_with, skill_roll_successful, team_offer_any, Offer};
use crate::rules::{act, Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
#[cfg(test)]
use crate::state::stat;
use crate::state::{ap, Position};
use crate::steps::{sq_word, word_sq, Field, NO_PLAYER};

pub const DEFENDER_POSITION: usize = 0;
pub const FROM: usize = 1;
pub const USING_DIVING_TACKLE: usize = 2;
/// The JSON key `usingShadowing`: always equal to [`USING_DIVING_TACKLE`].
pub const USING_SHADOWING_KEY: usize = 3;

/// `Entry::phase`: `using_shadowing == Some(false)`.
pub const NOT_USED: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::square("defenderPosition", DEFENDER_POSITION),
    Field::square("coordinateFrom", FROM),
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE),
    Field::flag("usingShadowing", USING_SHADOWING_KEY),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "shadowerWasPreviousDefender"];

/// `do_shadowing` and a square left: the hook looks for shadowers at all.
fn shadowing_is_on(pos: &Position, e: &Entry) -> bool {
    let slot = pos.acting.slot;
    let moves_randomly = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY);
    e.p[USING_DIVING_TACKLE] == 0 && pos.g.turn_mode != TurnMode::KickoffReturn && !moves_randomly && e.p[FROM] != 0
}

/// After a failed Shadowing roll nothing is put to a coach:
/// `ask_for_reroll_if_available_for(shadower, "SHADOWING")` raises no prompt. No skill re-rolls
/// that action, so its terms are: an unused skill of the shadower that re-rolls a single die
/// once per period; then, for a player of the re-roll team only (a shadower is on the other
/// team), the team re-roll, the Team Mascot and Pro (`pro_offer`: the acting player's only,
/// `reroll::pro_available`). `false`: one of them could be offered, or it is not decided here
/// (`reroll::team_offer_any`, `reroll::pro_available`).
pub(crate) fn failed_roll_stands(pos: &Position, shadower: Slot) -> bool {
    !has_unused_skill_with(pos, shadower, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)
        && crate::reroll::pro_available(pos, shadower) == Some(false)
        && team_offer_any(pos, shadower) == Offer::None
}

/// Whether `s`, a player next to the square left, is one the Shadowing question offers for the
/// mover `slot`: an opposing player with tackle zones able to move, with Shadowing, not the
/// thrower (nor, during a dump-off, the defender), with movement left to shadow with. The
/// eligible players of the engine's `PlayerChoice` (also read by the legal list).
pub(crate) fn is_shadower(pos: &Position, slot: Slot, s: Slot) -> bool {
    if s == NO_SLOT || slot == NO_SLOT || is_home_slot(s) == is_home_slot(slot) {
        return false;
    }
    let able = pos.board.state(s).is_some_and(|st| st.has_tacklezones() && st.is_able_to_move());
    if !able || !pos.players[s as usize].has_skill(SkillId::Shadowing) {
        return false;
    }
    if s == pos.g.thrower || (pos.g.turn_mode == TurnMode::DumpOff && s == pos.g.defender) {
        return false;
    }
    // Once per point of movement: `movement_with_modifiers() > shadowing_count`.
    pos.ma(s) as i32 > pos.shadowing_count(s) as i32
}

/// `handle_command`: the answer to the Shadowing question (`PlayerChoice` of mode SHADOWING),
/// then the hook again with `using_shadowing` answered.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::SHADOW_CHOICE || a.b != 0 {
        return Flow::Unported;
    }
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let mut using = a.a != NO_PLAYER;
    let mut was_previous_defender = false;
    if using {
        if pos.g.defender == a.a as Slot {
            was_previous_defender = true;
        } else {
            pos.g.defender = a.a as Slot;
        }
    }
    let shadower = pos.g.defender;
    if shadowing_is_on(pos, e) && using && shadower != NO_SLOT {
        // (12-29) A failure that could be offered a re-roll is not held: refused before the
        // die, not after it (`failed_roll_stands` reads the position only; the roll fails on
        // a 1 always).
        if !failed_roll_stands(pos, shadower) {
            return Flow::Unported;
        }
        // `add_shadower`, then the roll: one d6, 4 or more (a 6 always, a 1 never).
        if !pos.add_shadower(shadower) {
            return Flow::Unported;
        }
        let roll = ctx.dice.d6(RollKind::Other);
        // `ReportTentaclesShadowingRoll(Shadowing, shadower, roll, successful, 4, false)` (a
        // re-roll is refused above).
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::TentaclesShadowingRoll { tentacles: false, defender: shadower, roll: roll as i8, ok: skill_roll_successful(roll, 4), minimum: 4, re_rolled: false });
        }
        if !skill_roll_successful(roll, 4) {
            using = false;
        }
        if using {
            // The shadower moves to the square left, with the ball he holds.
            let from = word_sq(e.p[FROM]);
            if was_previous_defender {
                e.p[DEFENDER_POSITION] = e.p[FROM];
            }
            let has_ball = has_ball(pos, shadower);
            pos.board.set_coord(shadower, from);
            if has_ball {
                pos.g.ball = from;
            }
            fx.publish(ParamKey::PlayerEnteringSquare, shadower as i32);
            if update_move_squares(pos, pos.acting.flag(ap::JUMPING)).is_err() {
                return Flow::Unported;
            }
        }
    }
    e.phase |= NOT_USED;
    if e.p[DEFENDER_POSITION] != 0 {
        pos.g.defender = pos.board.player_at(word_sq(e.p[DEFENDER_POSITION]));
    }
    Flow::Next
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if shadowing_is_on(pos, e) && e.phase & NOT_USED == 0 {
        if slot == NO_SLOT {
            return Flow::Unported;
        }
        // `find_adjacent_opposing_players_with_skill(.., SHADOWING, true)`, less the thrower
        // and, during a dump-off, the acting player and the defender.
        let from = word_sq(e.p[FROM]);
        for c in from.neighbours() {
            if c.is_on_pitch() && is_shadower(pos, slot, pos.board.player_at(c)) {
                // A shadower: the question to the other coach (the timer stopped).
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, true);
                }
                return Flow::Continue;
            }
        }
        e.phase |= NOT_USED;
    }
    if e.p[DEFENDER_POSITION] != 0 {
        pos.g.defender = pos.board.player_at(word_sq(e.p[DEFENDER_POSITION]));
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::CoordinateFrom | ParamKey::DefenderPosition => {
            e.p[if p.key == ParamKey::CoordinateFrom { FROM } else { DEFENDER_POSITION }] = sq_word(Coord::unpack(p.v as i16));
        }
        ParamKey::UsingDivingTackle => {
            e.p[USING_DIVING_TACKLE] = (p.v != 0) as i16;
            e.p[USING_SHADOWING_KEY] = e.p[USING_DIVING_TACKLE];
        }
        ParamKey::Jumped => e.phase |= NOT_USED,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    /// A mover that stepped from (5,5) to (6,5), a Shadowing opponent at (4,5).
    fn ctx(shadower_state: u32) -> Box<Ctx<SeededDice>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(6, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.board.set_coord(40, Coord::new(4, 5));
        c.pos.board.set_state(40, PState(shadower_state));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Shadowing);
        c.pos.players[40].set_skills(skills);
        c
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::Shadowing);
        set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 });
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn no_coordinate_from_returns_next() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Shadowing)), Flow::Next);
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

    /// [`ctx`] with the shadower's MA 6 and a die that always shows `roll`.
    fn rolling(roll: i32) -> Box<Ctx<Always>> {
        let mut pos = ctx(STANDING | BIT_ACTIVE).pos;
        pos.players[40].stats[stat::MA] = 6;
        Box::new(Ctx { pos, dice: Always(roll, 0), path: Path::EMPTY })
    }

    fn answer(c: &mut Ctx<Always>, e: &mut Entry, chosen: i16) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::SHADOW_CHOICE, chosen, 0), &mut fx);
        (flow, fx)
    }

    /// shadowing_behaviour.rs `execute_hook`: a shadower with movement left is put to the
    /// other coach; one that has shadowed as often as he has movement is not
    /// (step_shadowing.rs, the tests with four `active_shadowers` entries of an MA 4 player).
    #[test]
    fn a_shadower_with_movement_left_is_asked_for() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        c.pos.players[40].stats[stat::MA] = 4;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.phase, 0);
        for _ in 0..3 {
            assert!(c.pos.add_shadower(40));
        }
        assert_eq!(run(&mut c, &mut entry()), Flow::Continue);
        assert!(c.pos.add_shadower(40));
        assert_eq!(c.pos.shadowing_count(40), 4);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.phase, NOT_USED);
        // The end of a turn clears the counts.
        c.pos.clear_shadowers();
        assert_eq!(c.pos.shadowing_count(40), 0);
        assert_eq!(run(&mut c, &mut entry()), Flow::Continue);
    }

    /// `handle_command` with no player: nobody shadows, no die.
    #[test]
    fn the_answer_nobody_goes_on_without_a_roll() {
        let mut c = rolling(6);
        let mut e = entry();
        let (flow, _) = answer(&mut c, &mut e, NO_PLAYER);
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.dice.1, c.pos.shadowing_count(40)), (0, 0));
        assert_eq!(c.pos.board.coord(40), Coord::new(4, 5));
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// A chosen shadower becomes the defender, is counted and rolls: 4 or more moves him to the
    /// square left (with the ball he holds) and publishes PLAYER_ENTERING_SQUARE.
    #[test]
    fn a_successful_roll_moves_the_shadower_to_the_square_left() {
        let mut c = rolling(4);
        c.pos.g.ball = Coord::new(4, 5);
        c.pos.g.ball_in_play = true;
        let mut e = entry();
        let (flow, fx) = answer(&mut c, &mut e, 40);
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.dice.1, c.pos.shadowing_count(40)), (1, 1));
        assert_eq!(c.pos.board.coord(40), Coord::new(5, 5));
        assert_eq!(c.pos.g.ball, Coord::new(5, 5));
        assert_eq!(c.pos.g.defender, 40);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerEnteringSquare, v: 40 }));
        assert_eq!(e.p[DEFENDER_POSITION], 0);
    }

    /// A failed roll (3 or less) leaves the shadower where he is; he stays the game's defender
    /// unless a defender position is stored, and he is counted all the same.
    #[test]
    fn a_failed_roll_leaves_the_shadower() {
        let mut c = rolling(3);
        let mut e = entry();
        let (flow, fx) = answer(&mut c, &mut e, 40);
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.dice.1, c.pos.shadowing_count(40)), (1, 1));
        assert_eq!(c.pos.board.coord(40), Coord::new(4, 5));
        assert_eq!(c.pos.g.defender, 40);
        assert_eq!(fx.published(0), None);
        // A stored defender position names the defender again.
        let mut c = rolling(3);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(9, 9).pack() as i32 });
        assert_eq!(answer(&mut c, &mut e, 40).0, Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `shadower_was_previous_defender`: the shadower who was the defender already is the
    /// defender at the square he moves to.
    #[test]
    fn a_shadower_who_was_the_defender_stays_the_defender() {
        let mut c = rolling(6);
        c.pos.g.defender = 40;
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(4, 5).pack() as i32 });
        assert_eq!(answer(&mut c, &mut e, 40).0, Flow::Next);
        assert_eq!(e.p[DEFENDER_POSITION], sq_word(Coord::new(5, 5)));
        assert_eq!(c.pos.g.defender, 40);
    }

    /// A failed roll of a shadower the engine may offer a re-roll, a fifth shadower and any
    /// other command are not held.
    #[test]
    fn what_is_unported() {
        let mut c = rolling(1);
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::HalflingLuck);
        c.pos.players[40].set_skills(skills);
        // (12-29) Refused before the die, whatever it would show.
        assert_eq!((answer(&mut c, &mut entry(), 40).0, c.dice.1), (Flow::Unported, 0));
        let mut c = rolling(6);
        c.pos.players[40].set_skills(skills);
        assert_eq!((answer(&mut c, &mut entry(), 40).0, c.dice.1), (Flow::Unported, 0));
        // Pro is the acting player's only: the failed roll of a shadower with Pro stands.
        let mut c = rolling(1);
        let mut skills = *c.pos.players[40].skills();
        skills.insert(SkillId::Pro);
        c.pos.players[40].set_skills(skills);
        assert_ne!(answer(&mut c, &mut entry(), 40).0, Flow::Unported);
        let mut c = rolling(6);
        for s in 41..45 {
            assert!(c.pos.add_shadower(s));
        }
        assert_eq!((answer(&mut c, &mut entry(), 40).0, c.dice.1), (Flow::Unported, 0));
        let mut c = rolling(6);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut entry(), &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    #[test]
    fn a_shadower_that_cannot_move_does_not_count() {
        // not active: `is_able_to_move` is false
        let mut c = ctx(STANDING);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.phase, NOT_USED);
    }

    #[test]
    fn diving_tackle_a_kickoff_return_a_jump_and_the_thrower_skip_the_search() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 });
        assert_eq!((e.p[USING_DIVING_TACKLE], e.p[USING_SHADOWING_KEY]), (1, 1));
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.g.turn_mode = TurnMode::KickoffReturn;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        c.pos.g.turn_mode = TurnMode::Regular;
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::Jumped, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.g.thrower = 40;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
    }

    #[test]
    fn the_defender_at_the_stored_position_is_restored() {
        let mut c = ctx(STANDING);
        c.pos.g.defender = NO_SLOT;
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(4, 5).pack() as i32 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 40);
        // an empty square clears it
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(9, 9).pack() as i32 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }
}
