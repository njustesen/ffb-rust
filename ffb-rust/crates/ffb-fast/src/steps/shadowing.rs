//! bb2025 `StepShadowing` (`ffb-engine/src/step/bb2025/move_/step_shadowing.rs`) with the hook
//! that is the whole step: `ffb-engine/src/skill_behaviour/bb2025/shadowing_behaviour.rs`
//! `execute_hook`.
//!
//! Ported: nobody shadows (Diving Tackle was used, a kick-off return, a mover that moves
//! randomly, no square left, a jump, no opposing Shadowing player able to move next to the
//! square left): the defender at the stored defender position is restored and the step goes on.
//!
//! Unported: an opposing Shadowing player next to the square left (how often each shadower has
//! shadowed is not carried, then the player choice, the roll and the move), and that search
//! without an acting player.
//!
//! Payload: the defender position and the square left (`Coord::pack`, 0 = none), using diving
//! tackle, and the same value again for the JSON key `usingShadowing`, which the engine writes
//! from `using_diving_tackle`. `using_shadowing` itself has no JSON key: `Entry::phase`
//! [`NOT_USED`] is `Some(false)`. Not held: shadower was the previous defender, the re-roll
//! state.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const DEFENDER_POSITION: usize = 0;
pub const FROM: usize = 1;
pub const USING_DIVING_TACKLE: usize = 2;
/// The JSON key `usingShadowing`: always equal to [`USING_DIVING_TACKLE`].
pub const USING_SHADOWING_KEY: usize = 3;

/// `Entry::phase`: `using_shadowing == Some(false)`.
pub const NOT_USED: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::new("defenderPosition", DEFENDER_POSITION, FieldKind::Coord, 0),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0),
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE),
    Field::flag("usingShadowing", USING_SHADOWING_KEY),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "shadowerWasPreviousDefender"];

/// A coordinate parameter as a payload word (0 = none); `None` for square (0, 0), which packs
/// to the same word.
fn coord_word(v: i32) -> Option<i16> {
    let c = Coord::unpack(v as i16);
    if c.is_none() {
        Some(0)
    } else if c.pack() == 0 {
        None
    } else {
        Some(c.pack())
    }
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let moves_randomly = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY);
    let do_shadowing = e.p[USING_DIVING_TACKLE] == 0 && pos.g.turn_mode != TurnMode::KickoffReturn && !moves_randomly;
    if do_shadowing && e.p[FROM] != 0 && e.phase & NOT_USED == 0 {
        if slot == NO_SLOT {
            return Flow::Unported;
        }
        // `find_adjacent_opposing_players_with_skill(.., SHADOWING, true)`, less the thrower
        // and, during a dump-off, the acting player and the defender.
        let from = Coord::unpack(e.p[FROM]);
        let dump_off = pos.g.turn_mode == TurnMode::DumpOff;
        for c in from.neighbours() {
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s == NO_SLOT || is_home_slot(s) == is_home_slot(slot) {
                continue;
            }
            let able = pos.board.state(s).is_some_and(|st| st.has_tacklezones() && st.is_able_to_move());
            if !able || !pos.players[s as usize].has_skill(SkillId::Shadowing) {
                continue;
            }
            if s == pos.g.thrower || (dump_off && s == pos.g.defender) {
                continue;
            }
            // A candidate: the once-per-MA count decides whether it is offered.
            return Flow::Unported;
        }
        e.phase |= NOT_USED;
    }
    if e.p[DEFENDER_POSITION] != 0 {
        pos.g.defender = pos.board.player_at(Coord::unpack(e.p[DEFENDER_POSITION]));
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::CoordinateFrom | ParamKey::DefenderPosition => {
            let Some(w) = coord_word(p.v) else { return Recv::Unknown };
            e.p[if p.key == ParamKey::CoordinateFrom { FROM } else { DEFENDER_POSITION }] = w;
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

    #[test]
    fn a_shadower_able_to_move_is_unported() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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
