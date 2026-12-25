//! bb2025 `StepDropFallingPlayers`: `ffb-engine/src/step/bb2025/shared/step_drop_falling_
//! players.rs`, with the condition of its Saboteur hook
//! (`skill_behaviour/bb2025/saboteur_behaviour.rs`).
//!
//! Ported: nobody falls (neither the acting player nor the game's defender is FALLING, the
//! defender not HIT_ON_GROUND either): the next step. A FALLING defender on the pitch: the
//! block injury (`injury::handle_block`, the armour and injury dice) with the acting player as
//! its attacker, published as a steady-footing context that holds the drop-player context
//! (`end_turn` for a team-mate knocked down, no Safe Pair of Hands after a ball knocked
//! loose); a team-mate without a square: END_TURN. A FALLING attacker on the pitch: END_TURN,
//! then the block injury with the defender as its attacker, published as a context whose drop
//! the Steady Footing step makes (`Sfc::DropDeferred`). The players' states do not change
//! here.
//!
//! A defender HIT_ON_GROUND falls as a FALLING one does (the field keeps the state); one who
//! was prone or stunned before the block has the BlockProne / BlockStunned injury
//! (`injury::handle_block_prone`) and no turnover for a team-mate.
//!
//! Unported:
//! - the BlockProne / BlockStunned "for SPP" types (a Ball and Chain with
//!   `grantsSppFromSpecialActionsCas` against an opponent);
//! - an attacker or a defender with Saboteur (its hook asks before anything is rolled);
//! - a fall from a rush (Ball and Chain: a DropGFI with an attacker);
//! - an injury `handle_block` does not hold (drawn first): a casualty, or a knock-out or
//!   casualty of a team with an apothecary, while a zapped player may be in the game; the
//!   skills listed there.
//!
//! Payload: the old defender state (`PlayerState` id) and `ball_knocked_loose`. The defender's
//! injury result is not kept (the entry leaves the stack in the same run; only the Saboteur
//! answer would read it), and the four Saboteur fields are only set on the unported path.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::geom::Coord;
use crate::injury::{handle_block, handle_block_prone, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{FALLING, HIT_ON_GROUND};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
pub const BALL_KNOCKED_LOOSE: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0), Field::flag("ballKnockedLoose", BALL_KNOCKED_LOOSE)];
pub const UNSET: &[&str] =
    &["injuryResultDefender", "saboteurTriggeredDefender", "usingSaboteurDefender", "saboteurTriggeredAttacker", "usingSaboteurAttacker"];

fn base(pos: &Position, slot: Slot) -> Option<u32> {
    if slot == NO_SLOT {
        return None;
    }
    pos.board.state(slot).map(|s| s.base())
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let (attacker, defender) = (pos.acting.slot, pos.g.defender);
    let attacker_falls = base(pos, attacker) == Some(FALLING);
    let defender_base = base(pos, defender);
    if !attacker_falls && !matches!(defender_base, Some(FALLING) | Some(HIT_ON_GROUND)) {
        return Flow::Next;
    }
    if attacker == NO_SLOT || defender == NO_SLOT {
        return Flow::Unported;
    }
    let old = crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]);
    let old_down = e.p[OLD_DEFENDER_STATE] != 0 && old.is_prone_or_stunned();
    // The Saboteur hook asks its player before anything is rolled.
    let saboteur = prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN;
    if pos.players[attacker as usize].has_prop(saboteur) || pos.players[defender as usize].has_prop(saboteur) {
        return Flow::Unported;
    }
    // The defender's fall: the block injury, then the steady-footing context with the
    // drop-player context. A defender pushed into the crowd has no square and no injury here.
    // A defender hit on the ground (a Ball and Chain's block of a prone player) falls as well
    // (the engine's local state; the field keeps HIT_ON_GROUND).
    let defender_falls = matches!(defender_base, Some(FALLING) | Some(HIT_ON_GROUND));
    let dropped_own_team =
        defender_falls && is_home_slot(attacker) == is_home_slot(defender) && e.p[OLD_DEFENDER_STATE] != 0 && !old_down;
    if defender_falls && pos.board.coord(defender) != Coord::NONE {
        let injury = if old_down {
            // A Ball and Chain with `grantsSppFromSpecialActionsCas` against an opponent has the
            // "for SPP" types, which are not made.
            let a = &pos.players[attacker as usize];
            if a.has_prop(prop::MOVES_RANDOMLY)
                && a.has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
                && is_home_slot(attacker) != is_home_slot(defender)
            {
                return Flow::Unported;
            }
            handle_block_prone(ctx, attacker, defender, old.is_stunned())
        } else {
            handle_block(ctx, attacker, defender, ApothecaryMode::Defender)
        };
        let Some(injury) = injury else { return Flow::Unported };
        let context = DropCtx {
            injury,
            end_turn: dropped_own_team,
            eligible_for_safe_pair_of_hands: e.p[BALL_KNOCKED_LOOSE] == 0,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
    } else if dropped_own_team {
        fx.publish(ParamKey::EndTurn, 1);
    }
    // The attacker's fall: END_TURN, the injury with the defender as its attacker, and a
    // context whose drop is deferred to the Steady Footing step.
    if attacker_falls && ctx.pos.board.coord(attacker) != Coord::NONE {
        fx.publish(ParamKey::EndTurn, 1);
        // A fall from a rush (Ball and Chain) is a DropGFI with an attacker.
        if ctx.pos.acting.flag(ap::FELL_FROM_RUSH) {
            return Flow::Unported;
        }
        let Some(injury) = handle_block(ctx, defender, attacker, ApothecaryMode::Attacker) else { return Flow::Unported };
        let context = DropCtx {
            injury,
            end_turn: false,
            eligible_for_safe_pair_of_hands: false,
            requires_armour_break: false,
            already_dropped: true,
            end_turn_without_knockdown: false,
        };
        fx.publish(ParamKey::SteadyFootingContext, Sfc::DropDeferred(context).pack());
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::BallKnockedLoose => e.p[BALL_KNOCKED_LOOSE] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    fn game(attacker: u32, defender: u32) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(attacker | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(7, 5));
        pos.board.set_state(DEF, PState(defender | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        flow
    }

    /// `no_falling_players_goes_next`.
    #[test]
    fn a_block_without_a_fall_goes_on() {
        assert_eq!(run(&mut game(MOVING, STANDING)), Flow::Next);
        assert_eq!(run(&mut game(MOVING, PRONE)), Flow::Next);
        let mut c = game(MOVING, STANDING);
        c.pos.acting.slot = NO_SLOT;
        c.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
    }

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: crate::dice::RollKind) -> i32 {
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

    fn fall(attacker: u32, defender: u32, rolls: &'static [i32], e: &mut Entry) -> (Flow, Box<Fx>, u64) {
        let mut c = Ctx { pos: game(attacker, defender).pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.players[ATT as usize].stats[crate::state::stat::AV] = 9;
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
        let mut fx = Box::new(Fx::new());
        let flow = start(&mut c, e, &mut fx);
        // Nothing of the board changes here.
        assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(attacker));
        assert_eq!(c.pos.board.state(DEF).map(|s| s.base()), Some(defender));
        (flow, fx, c.dice.main_calls())
    }

    fn drop_ctx(defender: Slot, mode: ApothecaryMode, base: u32, armor_broken: bool) -> DropCtx {
        DropCtx {
            injury: crate::injury::Injury {
                defender,
                mode,
                base,
                armor_broken,
                attacker: if defender == DEF { ATT } else { DEF },
                kind: crate::injury::kind::BLOCK,
                ..crate::injury::Injury::FALL
            },
            end_turn: false,
            eligible_for_safe_pair_of_hands: mode == ApothecaryMode::Defender,
            requires_armour_break: false,
            already_dropped: mode == ApothecaryMode::Attacker,
            end_turn_without_knockdown: false,
        }
    }

    /// `defender_falling_rolls_injury`: the block injury of the defender in a steady-footing
    /// context; no turnover.
    /// engine: step_drop_falling_players.rs::a_stripped_ball_leaves_no_safe_pair_of_hands_from_the_switch_on
    /// (the 1121 rows: loose, not eligible; not loose, eligible).
    #[test]
    fn a_falling_defender_gets_the_block_injury() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let (flow, fx, calls) = fall(MOVING, FALLING, &[6, 5, 2, 2], &mut e);
        assert_eq!((flow, calls), (Flow::Next, 4));
        let want = Sfc::Drop(drop_ctx(DEF, ApothecaryMode::Defender, crate::pstate::STUNNED, true));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        assert!(fx.published(1).is_none());
        // A ball knocked loose in the pushback: no Safe Pair of Hands.
        set_param(&mut e, &Param { key: ParamKey::BallKnockedLoose, v: 1 });
        let (_, fx, _) = fall(MOVING, FALLING, &[1, 1], &mut e);
        let mut want = drop_ctx(DEF, ApothecaryMode::Defender, PRONE, false);
        want.eligible_for_safe_pair_of_hands = false;
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(want).pack() }));
    }

    /// `attacker_falling_publishes_end_turn`: END_TURN, then the attacker's injury with the
    /// deferred drop. Both down: the defender's dice first.
    #[test]
    fn a_falling_attacker_ends_the_turn() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        let (flow, fx, calls) = fall(FALLING, STANDING, &[1, 2], &mut e);
        assert_eq!((flow, calls), (Flow::Next, 2));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        let want = Sfc::DropDeferred(drop_ctx(ATT, ApothecaryMode::Attacker, PRONE, false));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));

        let (flow, fx, calls) = fall(FALLING, FALLING, &[6, 6, 1, 1, 1, 2], &mut e);
        assert_eq!((flow, calls), (Flow::Next, 6));
        let defender = Sfc::Drop(drop_ctx(DEF, ApothecaryMode::Defender, crate::pstate::STUNNED, true));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: defender.pack() }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
    }

    /// A casualty rolls the casualty dice after the injury; Saboteur asks before the rolls.
    #[test]
    fn a_casualty_is_rolled_and_saboteur_is_unported() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let (flow, fx, calls) = fall(MOVING, FALLING, &[6, 6, 6, 6, 9, 3], &mut e);
        assert_eq!((flow, calls), (Flow::Next, 6));
        let want = Sfc::Drop(drop_ctx(DEF, ApothecaryMode::Defender, crate::pstate::SERIOUS_INJURY, true));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        let mut c = game(MOVING, FALLING);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Saboteur);
        c.pos.players[DEF as usize].set_skills(skills);
        assert!(c.pos.players[DEF as usize].has_prop(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN));
        assert_eq!(run(&mut c), Flow::Unported);
    }

    /// engine: step_drop_falling_players.rs::defender_hit_on_ground_upgraded_to_falling (the
    /// field keeps HIT_ON_GROUND, the injury is rolled), injury_type_block_prone.rs
    /// `armor_save_results_in_prone` / `armor_break_results_in_injury_roll`,
    /// injury_type_block_stunned.rs `armor_save_results_in_stunned`: a defender prone or stunned
    /// before the block has the BlockProne / BlockStunned injury, a team-mate no turnover.
    #[test]
    fn a_defender_hit_on_the_ground_gets_the_block_prone_injury() {
        use crate::injury::{kind, Injury};
        let prone_before = |base: u32| {
            let mut e = Entry::new(StepId::DropFallingPlayers);
            set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: base as i32 });
            e
        };
        let ctx = |base: u32, armor_broken: bool, k: u8| {
            Sfc::Drop(DropCtx {
                injury: Injury { defender: DEF, mode: ApothecaryMode::Defender, base, armor_broken, attacker: ATT, kind: k, ..Injury::FALL },
                end_turn: false,
                eligible_for_safe_pair_of_hands: true,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            })
        };
        // Prone before, the armour holds: PRONE.
        let (flow, fx, calls) = fall(MOVING, HIT_ON_GROUND, &[2, 3], &mut prone_before(PRONE));
        assert_eq!((flow, calls), (Flow::Next, 2));
        let want = ctx(PRONE, false, kind::BLOCK_PRONE);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        assert_eq!(Sfc::unpack(want.pack()), Some(want));
        assert!(fx.published(1).is_none());
        // Stunned before, the armour holds: STUNNED.
        let stunned = crate::pstate::STUNNED;
        let (_, fx, _) = fall(MOVING, HIT_ON_GROUND, &[2, 3], &mut prone_before(stunned));
        let want = ctx(stunned, false, kind::BLOCK_STUNNED);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        assert_eq!(Sfc::unpack(want.pack()), Some(want));
        // Broken (5 + 4 >= 9), injury 4 + 4: KNOCKED_OUT.
        let (_, fx, calls) = fall(MOVING, HIT_ON_GROUND, &[5, 4, 4, 4], &mut prone_before(PRONE));
        assert_eq!(calls, 4);
        let want = ctx(crate::pstate::KNOCKED_OUT, true, kind::BLOCK_PRONE);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        // A team-mate prone before the block: no turnover.
        let mut c = Ctx { pos: game(MOVING, HIT_ON_GROUND).pos, dice: Fixed(&[1, 1], 0), path: Path::EMPTY };
        c.pos.g.defender = 3;
        c.pos.board.set_coord(3, Coord::new(7, 5));
        c.pos.board.set_state(3, PState(HIT_ON_GROUND));
        c.pos.players[3].stats[crate::state::stat::AV] = 9;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut prone_before(PRONE), &mut fx), Flow::Next);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::SteadyFootingContext));
        assert!(fx.published(1).is_none());
        // The "for SPP" types (`ball_and_chain_violent_innovator_hits_for_spp`) are not made.
        let mut c = game(MOVING, HIT_ON_GROUND);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::BallAndChain);
        skills.insert(crate::enums::SkillId::ViolentInnovator);
        c.pos.players[ATT as usize].set_skills(skills);
        if c.pos.players[ATT as usize].has_prop(prop::MOVES_RANDOMLY)
            && c.pos.players[ATT as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
        {
            assert_eq!(start(&mut c, &mut prone_before(PRONE), &mut Box::new(Fx::new())), Flow::Unported);
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// The packing of the BlockProne / BlockStunned results and of their contexts.
    #[test]
    fn the_block_prone_kinds_pack() {
        use crate::injury::{kind, Injury};
        for k in [kind::BLOCK_PRONE, kind::BLOCK_STUNNED] {
            for base in [PRONE, crate::pstate::STUNNED, crate::pstate::KNOCKED_OUT, crate::pstate::RIP, crate::pstate::RESERVE] {
                for (attacker, defender, request) in [(0, 63, true), (63, 0, false), (ATT, DEF, true)] {
                    let i = Injury { defender, mode: ApothecaryMode::Defender, base, armor_broken: base != PRONE, attacker, request, kind: k };
                    assert_eq!(Injury::unpack(i.pack()), Some(i));
                    let [lo, hi] = i.words();
                    assert_eq!(Injury::of_words(lo, hi), Some(i));
                    for flags in 0..32u8 {
                        let d = DropCtx {
                            injury: i,
                            end_turn: flags & 1 != 0,
                            eligible_for_safe_pair_of_hands: flags & 2 != 0,
                            requires_armour_break: flags & 4 != 0,
                            already_dropped: flags & 8 != 0,
                            end_turn_without_knockdown: flags & 16 != 0,
                        };
                        assert!(d.pack() > 0);
                        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                        let s = Sfc::Drop(d);
                        if flags & !2 == 0 {
                            assert_eq!(Sfc::unpack(s.pack()), Some(s));
                        } else {
                            assert_eq!(Sfc::unpack(s.pack()), None);
                        }
                    }
                }
                // Only the mode DEFENDER.
                let other = Injury { defender: DEF, mode: ApothecaryMode::Attacker, base, armor_broken: true, attacker: ATT, request: false, kind: k };
                assert_eq!(Injury::unpack(other.pack()), None);
            }
        }
    }

    /// engine: step_drop_falling_players.rs::a_falling_players_rooted_bit_stays_on_the_field
    #[test]
    fn a_falling_players_rooted_bit_stays_on_the_field() {
        let mut c = Ctx { pos: game(FALLING, FALLING).pos, dice: Fixed(&[1, 1, 1, 1], 0), path: Path::EMPTY };
        for s in [ATT, DEF] {
            c.pos.players[s as usize].stats[crate::state::stat::AV] = 9;
            let st = c.pos.board.state(s).unwrap().change_rooted(true);
            c.pos.board.set_state(s, st);
        }
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx), Flow::Next);
        assert!(c.pos.board.state(ATT).unwrap().is_rooted());
        assert!(c.pos.board.state(DEF).unwrap().is_rooted());
    }

    /// engine: step_drop_falling_players.rs::a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier_from_the_switch_on
    /// (the 1121 side): the defender's Chainsaw adds nothing to the falling attacker's armour
    /// roll (4 + 4 against 9 holds; with the 3 it would break).
    #[test]
    fn a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier() {
        let mut c = Ctx { pos: game(FALLING, STANDING).pos, dice: Fixed(&[4, 4], 0), path: Path::EMPTY };
        c.pos.players[ATT as usize].stats[crate::state::stat::AV] = 9;
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Chainsaw);
        c.pos.players[DEF as usize].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx), Flow::Next);
        let want = Sfc::DropDeferred(drop_ctx(ATT, ApothecaryMode::Attacker, PRONE, false));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// engine: step_drop_falling_players.rs::a_falling_player_off_the_field_gets_no_block_injury
    #[test]
    fn a_falling_player_off_the_field_gets_no_block_injury() {
        let mut c = game(FALLING, FALLING);
        c.pos.board.remove_coord(ATT);
        c.pos.board.remove_coord(DEF);
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// `set_parameter_old_defender_state`, `set_parameter_ball_knocked_loose`.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallKnockedLoose, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e.p, [state_word(0x101).unwrap(), 1, 0, 0, 0, 0]);
    }
}
