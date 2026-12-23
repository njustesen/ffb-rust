//! `StepSetDefender`: `ffb-engine/src/step/mixed/shared/step_set_defender.rs` (the class
//! `make_step_for` builds for BB2025).
//!
//! Ported whole: the game's defender becomes the step's player, unless the step has none and
//! was told to ignore that.
//!
//! Payload: the player as slot + 1 (0 = none, the engine's default for a new step) and the
//! ignore flag.

use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// The player as slot + 1; 0 = none.
pub const DEFENDER: usize = 0;
pub const IGNORE_NULL: usize = 1;

/// `defenderId` is held as slot + 1, so the loader must add 1 to the slot (0 when absent).
pub const FIELDS: &[Field] =
    &[Field::new("defenderId", DEFENDER, FieldKind::Player, 0).plus_one(), Field::flag("ignoreNullValue", IGNORE_NULL)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let word = e.p[DEFENDER];
    if word != 0 || e.p[IGNORE_NULL] == 0 {
        ctx.pos.g.defender = if word == 0 { NO_SLOT } else { (word - 1) as Slot };
    }
    Flow::Next
}

/// `set_parameter`: BLOCK_DEFENDER_ID, GAZE_VICTIM_ID (which may be none) and IGNORE_NULL_VALUE
/// are stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::BlockDefenderId | ParamKey::GazeVictimId => {
            e.p[DEFENDER] = if p.v == NO_PLAYER as i32 { 0 } else { p.v as i16 + 1 };
        }
        ParamKey::IgnoreNullValue => e.p[IGNORE_NULL] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(StepId::SetDefender);
        for &(key, v) in params {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Fx::new();
        start(c, e, &mut fx)
    }

    /// step_set_defender.rs `start_sets_defender_from_block_defender_id`.
    #[test]
    fn the_block_defender_becomes_the_defender() {
        let mut c = ctx();
        let mut e = entry(&[(ParamKey::BlockDefenderId, 40)]);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 40);
        assert_eq!(c.dice.calls, 0);
    }

    /// Slot 0 is a player like any other.
    #[test]
    fn slot_zero_is_a_player() {
        let mut c = ctx();
        c.pos.g.defender = 40;
        let mut e = entry(&[(ParamKey::BlockDefenderId, 0), (ParamKey::IgnoreNullValue, 1)]);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 0);
    }

    /// A new step has no player and does not ignore that: the defender is cleared.
    #[test]
    fn a_new_step_clears_the_defender() {
        let mut c = ctx();
        c.pos.g.defender = 40;
        let mut e = Entry::new(StepId::SetDefender);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `start_clears_defender_when_none_and_not_ignoring`: a gaze victim of none clears the
    /// defender.
    #[test]
    fn no_player_clears_the_defender_unless_ignored() {
        let mut c = ctx();
        c.pos.g.defender = 40;
        let mut e = entry(&[(ParamKey::BlockDefenderId, 41), (ParamKey::GazeVictimId, NO_PLAYER as i32)]);
        assert_eq!(e.p[DEFENDER], 0);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `start_keeps_defender_when_none_and_ignoring`.
    #[test]
    fn no_player_keeps_the_defender_when_ignored() {
        let mut c = ctx();
        c.pos.g.defender = 40;
        let mut e = entry(&[(ParamKey::GazeVictimId, NO_PLAYER as i32), (ParamKey::IgnoreNullValue, 1)]);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 40);
    }

    /// A later parameter replaces the earlier one (the engine keeps the last value).
    #[test]
    fn the_last_player_parameter_wins() {
        let mut c = ctx();
        let mut e = entry(&[(ParamKey::BlockDefenderId, 40), (ParamKey::GazeVictimId, 41)]);
        assert_eq!(e.p[DEFENDER], 42);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 41);
    }

    /// `set_parameter` accepts the three keys only.
    #[test]
    fn other_parameters_are_ignored() {
        let mut e = entry(&[(ParamKey::BlockDefenderId, 40)]);
        let before = e;
        for key in [ParamKey::GotoLabelOnFailure, ParamKey::EndTurn, ParamKey::ThrownPlayerId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 7 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
