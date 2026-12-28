//! bb2025 `StepFallDown`: `ffb-engine/src/step/bb2025/move_/step_fall_down.rs`.
//!
//! Ported: no acting player, so nothing falls; and the fall of the acting player on the pitch:
//! the injury of a fall (`injury::handle_fall`, `injury::handle_dodge_for_spp` for a dodge
//! fall next to an arm bar player, `injury::handle_drop_jump` for a failed jump, the square
//! left being its vacated square; the armour and injury dice) published as a
//! drop-player context (mode ATTACKER, eligible for Safe Pair of Hands, `end_turn` outside a
//! pass block); the crowd push of a Ball and Chain player off the pitch
//! (`injury::handle_crowd_fall`, no turnover).
//!
//! Unported: an acting player without a square, and an injury `handle_fall` does not hold
//! (drawn first): a casualty, or a knock-out or casualty of a team with an apothecary, while a
//! zapped player may be in the game; a defender who is not plain.
//!
//! Payload: the square left (`steps::sq_word`, 0 = none) and the injury type (`injury::fall`,
//! 0 = none), which rests from INJURY_TYPE to `start` (a Shadowing question may lie between);
//! any other injury type answers `Recv::Unknown`.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::geom::Coord;
use crate::injury::{fall, handle_fall, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::is_pass_block;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const FROM: usize = 0;
/// The injury type taken (`injury::fall`, 0 = none); 0 at every decision the fast core plays.
pub const TYPE: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::square("coordinateFrom", FROM), Field::new("injuryType", TYPE, FieldKind::FallType, 0)];
pub const UNSET: &[&str] = &[];

/// `start` / `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if ctx.pos.board.coord(slot) == Coord::NONE {
        return Flow::Unported;
    }
    // No type is DropGFI; DropGFI and DropDodge roll alike, DropDodgeForSpp with the arm bar.
    let t = e.p[TYPE] as i32;
    e.p[TYPE] = 0;
    let injury = match (fall::arm_bar_of(t), fall::jump_tackler_of(t)) {
        (Some(arm_bar), _) => crate::injury::handle_dodge_for_spp(ctx, slot, arm_bar),
        (None, Some(tackler)) => {
            let vacated = crate::steps::word_sq(e.p[FROM]);
            crate::injury::handle_drop_jump(ctx, slot, vacated, tackler)
        }
        (None, None) if t == fall::CROWD_PUSH => crate::injury::handle_crowd_fall(ctx, slot),
        (None, None) => {
            let kind = if t == fall::DODGE { crate::injury::kind::DODGE } else { crate::injury::kind::GFI };
            handle_fall(ctx, slot, ApothecaryMode::Attacker, kind)
        }
    };
    // (m37 round 11, class c) The fall helpers are `None` only for the faller's unused Dwarfen
    // Grit (category 9, never gained in play; entry::player_gate) or a bb2016 card property
    // (injury::unfielded_props); their slots are the acting player's and the type's.
    let Some(injury) = injury else {
        debug_assert!(false, "FallDown: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    // Every type but the crowd push (`fallingDownCausesTurnover` false) is a turnover outside a
    // pass block.
    let context = DropCtx {
        injury,
        end_turn: t != fall::CROWD_PUSH && !is_pass_block(ctx.pos.g.turn_mode),
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::InjuryTypeName => {
            if !fall::is_known(p.v) {
                return Recv::Unknown;
            }
            e.p[TYPE] = p.v as i16;
        }
        ParamKey::CoordinateFrom => {
            e.p[FROM] = crate::steps::sq_word(Coord::unpack(p.v as i16));
        }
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

    #[test]
    fn no_acting_player_is_next_and_a_player_off_the_board_is_unported() {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FallDown);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = 3;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// `acting_player_falls_down_returns_next`, `fall_down_does_not_end_turn_in_pass_block`:
    /// the armour roll (and the injury roll), nothing of the game changed yet, the drop-player
    /// context with the turnover.
    #[test]
    fn a_fall_rolls_and_publishes_the_drop_player_context() {
        use crate::dice::RollKind;
        use crate::enums::TurnMode;
        use crate::injury::Injury;
        use crate::pstate::{PState, BIT_ACTIVE, MOVING};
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
        for mode in [TurnMode::Regular, TurnMode::PassBlock] {
            let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(&[2, 3], 0), path: Path::EMPTY });
            c.pos.g.turn_mode = mode;
            c.pos.acting.slot = 3;
            c.pos.board.set_coord(3, Coord::new(5, 5));
            c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
            c.pos.players[3].stats[crate::state::stat::AV] = 9;
            let before = c.pos.board.state(3);
            let mut fx = Box::new(Fx::new());
            let mut e = Entry::new(StepId::FallDown);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: fall::DODGE }), Recv::Pass);
            assert_eq!(e.p[TYPE], fall::DODGE as i16);
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, Entry::new(StepId::FallDown));
            assert_eq!(c.dice.main_calls(), 2);
            assert_eq!(c.pos.board.state(3), before);
            let want = DropCtx {
                injury: Injury { defender: 3, kind: crate::injury::kind::DODGE, ..Injury::FALL },
                end_turn: mode == TurnMode::Regular,
                eligible_for_safe_pair_of_hands: true,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            };
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::DropPlayerContext, v: want.pack() }));
        }
    }

    /// (m37 r12) The class-c site behind the fall helpers: a faller with an unused Dwarfen Grit
    /// is refused at entry (`entry::class_c`), asserted at the site.
    #[test]
    fn a_fall_on_dwarfen_grit_is_refused_at_entry() {
        use crate::pstate::{PState, BIT_ACTIVE, MOVING};
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        c.pos.players[3].stats[crate::state::stat::AV] = 2;
        let mut s = *c.pos.players[3].skills();
        s.insert(crate::enums::SkillId::DwarfenGrit);
        c.pos.players[3].set_skills(s);
        assert_eq!(crate::entry::class_c(&c.pos), Some("Dwarfen Grit"));
        let mut e = Entry::new(StepId::FallDown);
        set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: fall::DODGE });
        crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut e, &mut Box::new(Fx::new())));
    }

    /// `InjuryTypeDropDodgeForSpp#<arm bar player>`: the arm bar player is the result's
    /// attacker and adds one to the armour roll.
    #[test]
    fn a_dodge_fall_with_an_arm_bar_player() {
        use crate::enums::SkillId;
        use crate::injury::{kind, Injury};
        use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE};
        use crate::state::SkillSet;
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        // Any two dice break an armour of 2; the injury of any two dice is held.
        c.pos.players[3].stats[crate::state::stat::AV] = 2;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ArmBar);
        c.pos.players[40].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FallDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: fall::dodge_for_spp(40) }), Recv::Pass);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e, Entry::new(StepId::FallDown));
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        let d = DropCtx::unpack(v).unwrap();
        assert!(d.end_turn && d.eligible_for_safe_pair_of_hands);
        let Injury { defender, attacker, kind: k, mode, armor_broken, base, .. } = d.injury;
        assert_eq!((defender, attacker, k, mode, armor_broken), (3, 40, kind::DODGE_FOR_SPP, ApothecaryMode::Attacker, true));
        assert_ne!(base, PRONE);
    }

    /// engine: step_fall_down.rs::falling_carrier_is_eligible_for_safe_pair_of_hands: the
    /// acting ball carrier's fall is published eligible for Safe Pair of Hands (the engine's
    /// `dropPlayer(.., true)`; fast carries the flag in the drop-player context, which
    /// HandleDropPlayerContext turns into DROPPED_BALL_CARRIER).
    #[test]
    fn a_falling_carrier_is_eligible_for_safe_pair_of_hands() {
        use crate::pstate::{PState, BIT_ACTIVE, MOVING};
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        c.pos.players[3].stats[crate::state::stat::AV] = 12;
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = false;
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FallDown);
        set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: fall::GFI });
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        let d = DropCtx::unpack(v).unwrap();
        assert!(d.eligible_for_safe_pair_of_hands);
        assert_eq!(d.injury.defender, 3);
    }

    /// `seed27_ball_and_chain_crowd_push_no_turnover_and_rolls_bc_injury` (the context half; the
    /// chain injury is HandleDropPlayerContext's drop): the crowd push of a Ball and Chain player
    /// rolls the injury dice only, short of a knock-out is RESERVE, his knock-out gets no
    /// apothecary, and the context ends no turn.
    #[test]
    fn a_ball_and_chain_crowd_push_rolls_the_injury_and_ends_no_turn() {
        use crate::dice::RollKind;
        use crate::enums::SkillId;
        use crate::injury::{kind, Injury};
        use crate::pstate::{PState, BIT_ACTIVE, KNOCKED_OUT, MOVING, RESERVE};
        use crate::state::SkillSet;
        struct Fixed(&'static [i32], usize);
        impl Dice for Fixed {
            fn die(&mut self, _sides: u32, kind: RollKind) -> i32 {
                assert_eq!(kind, RollKind::Injury);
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
        for (dice, base) in [(&[3, 3][..], RESERVE), (&[4, 4][..], KNOCKED_OUT)] {
            let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(dice, 0), path: Path::EMPTY });
            c.pos.acting.slot = 3;
            c.pos.board.set_coord(3, Coord::new(0, 5));
            c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
            c.pos.players[3].stats[crate::state::stat::AV] = 9;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::BallAndChain);
            c.pos.players[3].set_skills(skills);
            c.pos.turn[0].apothecaries = 1;
            let mut fx = Box::new(Fx::new());
            let mut e = Entry::new(StepId::FallDown);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: fall::CROWD_PUSH }), Recv::Pass);
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.dice.main_calls(), 2);
            let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
            let d = DropCtx::unpack(v).unwrap();
            let want = Injury { defender: 3, mode: ApothecaryMode::Attacker, base, armor_broken: true, attacker: NO_SLOT, request: false, kind: kind::CROWD_PUSH };
            assert_eq!(d.injury, want);
            assert!(!d.end_turn && d.eligible_for_safe_pair_of_hands);
        }
    }

    #[test]
    fn set_parameter_coordinate_from_accepted() {
        let mut e = Entry::new(StepId::FallDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[FROM], crate::steps::sq_word(Coord::new(5, 5)));
        // Square (0, 0) is held too, and "none" is the word of a fresh entry.
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(0, 0).pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[FROM], 1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[FROM], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: 0 }), Recv::Unknown);
    }
}
