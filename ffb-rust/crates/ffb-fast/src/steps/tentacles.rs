//! `StepTentacles` (`ffb-engine/src/step/mixed/move_/step_tentacles.rs`) with the bb2025 hook
//! that is the whole step: `ffb-engine/src/skill_behaviour/bb2025/tentacles_behaviour.rs`
//! `execute` (no `has_blocked` trigger).
//!
//! Ported: nobody to hold the mover (not dodging or jumping, no square left, no opposing
//! Tentacles player with tackle zones next to it): the step decides "not used", restores the
//! last defender and goes on.
//!
//! Unported: an opposing Tentacles player next to the square left (the player choice), a
//! decided use (the roll, the re-roll, the hold), and a dodge or jump without an acting player.
//!
//! Payload: the success label, the square left (`Coord::pack`, 0 = none), using tentacles
//! (1 = `Some(true)`). `Entry::phase` [`DECIDED`]: `using_tentacles` is `Some(..)`.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const FROM: usize = 1;
pub const USING: usize = 2;

pub const DECIDED: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0),
    Field::flag("usingTentacles", USING),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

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
            let from = Coord::unpack(e.p[FROM]);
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
                    return Flow::Unported;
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
        ParamKey::CoordinateFrom => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[FROM] = 0;
            } else if c.pack() == 0 {
                // Square (0, 0) packs to the word for "none".
                return Recv::Unknown;
            } else {
                e.p[FROM] = c.pack();
            }
        }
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

    #[test]
    fn a_tentacles_player_next_to_the_square_left_is_unported() {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::DODGING, true);
        tentacler(&mut c, 40, STANDING);
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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
