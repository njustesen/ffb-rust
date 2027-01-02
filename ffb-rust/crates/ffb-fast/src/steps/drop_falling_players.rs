//! bb2025 `StepDropFallingPlayers`: `ffb-engine/src/step/bb2025/shared/step_drop_falling_
//! players.rs`, with the condition of its Saboteur hook
//! (`skill_behaviour/bb2025/saboteur_behaviour.rs`).
//!
//! Ported: nobody falls (neither the acting player nor the game's defender is FALLING, the
//! defender not HIT_ON_GROUND either): the next step. A FALLING defender on the pitch: the
//! block injury (`injury::handle_block_modified`, the armour and injury dice) with the acting player as
//! its attacker, published as a steady-footing context that holds the drop-player context
//! (`end_turn` for a team-mate knocked down, no Safe Pair of Hands after a ball knocked
//! loose); a team-mate without a square: END_TURN. A FALLING attacker on the pitch: END_TURN,
//! then the block injury with the defender as its attacker, published as a context whose drop
//! the Steady Footing step makes (`Sfc::DropDeferred`). The players' states do not change
//! here.
//!
//! The block injury with the attacker's modification (`injury::handle_block_modified`): its
//! alternate result (`InjuryContext::modified_injury_context`) is held in
//! `Scalars::modified` (index 0 for the defender's context, 1 for the attacker's), which
//! `StepHandleDropPlayerContext` reads and offers; one still held there is unported.
//!
//! A defender HIT_ON_GROUND falls as a FALLING one does (the field keeps the state); one who
//! was prone or stunned before the block has the BlockProne / BlockStunned injury
//! (`injury::handle_block_prone`) and no turnover for a team-mate.
//!
//! Saboteur (the hook, `SaboteurStepModifier::handle_execute_step`, runs first, before
//! anything else of the step): in a BLOCK, BLITZ or MULTIPLE_BLOCK, a FALLING attacker with
//! `canSabotageBlockerOnKnockdown` not yet triggered is asked (the step waits); used, a **D6**,
//! 4 or more triggers it and makes a defender who is not FALLING fall. Then a FALLING defender
//! (as the hook read him first) with the property, standing and not distracted before the
//! block, not yet triggered, is asked the same and on success makes the attacker (as read
//! first) fall. The answer (`handle_command`): a `UseSkill` naming a skill with the property
//! fills the side that was asked; any other command runs the step again (which asks again).
//! Each run repeats the roll of a side that said yes and has not triggered. Triggered: the
//! Saboteur player's injury is `InjuryTypeSaboteur` (`injury::saboteur`), the other one's
//! `InjuryTypeSabotaged` (`injury::handle_sabotaged`); a triggered defender's context goes
//! out as DROP_PLAYER_CONTEXT and INJURY_RESULT (no Steady Footing), so does a triggering
//! attacker's; no END_TURN for the attacker's fall or for a team-mate knocked down.
//!
//! The side the engine's outstanding dialog asked (`saboteur_dialog_defender`, not in its
//! JSON) is the one the hook asks first in the state the step waits in: the attacker when he
//! is eligible and unanswered, else the defender ([`asked_side`]).
//!
//! Unported:
//! - the BlockProne / BlockStunned "for SPP" types (a Ball and Chain with
//!   `grantsSppFromSpecialActionsCas` against an opponent);
//! - a fall from a rush (Ball and Chain: a DropGFI with an attacker);
//! - an injury `handle_block_modified` / `handle_sabotaged` does not hold (drawn first): the skills
//!   listed there.
//!
//! Payload: the old defender state (`PlayerState` id), `ball_knocked_loose`, and the Saboteur
//! word ([`SABOTEUR`]: the two triggered bits, the two answers as value + 1). The defender's
//! injury result is not kept (the entry leaves the stack in the run that rolls it).

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, ParamKey, PlayerAction, SkillId};
use crate::geom::Coord;
use crate::injury::{handle_block_modified, handle_block_prone, handle_sabotaged, saboteur, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{FALLING, HIT_ON_GROUND};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
pub const BALL_KNOCKED_LOOSE: usize = 1;
/// The Saboteur hook state: [`S_TRIGGERED_ATTACKER`], [`S_TRIGGERED_DEFENDER`], and the
/// answers `usingSaboteurAttacker` / `usingSaboteurDefender` (value + 1, 0 = not asked) in two
/// bits each at [`S_USING_ATTACKER`] / [`S_USING_DEFENDER`].
pub const SABOTEUR: usize = 2;
pub const S_TRIGGERED_ATTACKER: i16 = 1;
pub const S_TRIGGERED_DEFENDER: i16 = 2;
pub const S_USING_ATTACKER: u8 = 2;
pub const S_USING_DEFENDER: u8 = 4;

pub const FIELDS: &[Field] = &[
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::flag("ballKnockedLoose", BALL_KNOCKED_LOOSE),
    Field::bit("saboteurTriggeredAttacker", SABOTEUR, 0),
    Field::bit("saboteurTriggeredDefender", SABOTEUR, 1),
    Field::flag("usingSaboteurAttacker", SABOTEUR).plus_one().packed(S_USING_ATTACKER, 2),
    Field::flag("usingSaboteurDefender", SABOTEUR).plus_one().packed(S_USING_DEFENDER, 2),
];
pub const UNSET: &[&str] = &["injuryResultDefender"];

fn base(pos: &Position, slot: Slot) -> Option<u32> {
    if slot == NO_SLOT {
        return None;
    }
    pos.board.state(slot).map(|s| s.base())
}

/// An answer of the Saboteur word: `None` not asked, else used or not.
fn using(w: i16, shift: u8) -> Option<bool> {
    match w >> shift & 3 {
        0 => None,
        v => Some(v == 2),
    }
}

fn set_using(e: &mut Entry, shift: u8, used: bool) {
    let w = e.p[SABOTEUR] & !(3 << shift);
    e.p[SABOTEUR] = w | ((used as i16 + 1) << shift);
}

/// The hook's `blockAction`.
fn block_action(pos: &Position) -> bool {
    matches!(pos.acting.action, Some(PlayerAction::Block | PlayerAction::Blitz | PlayerAction::MultipleBlock))
}

/// The hook's `attackerEligible` in the current state.
fn attacker_eligible(pos: &Position, e: &Entry) -> bool {
    let attacker = pos.acting.slot;
    block_action(pos)
        && e.p[SABOTEUR] & S_TRIGGERED_ATTACKER == 0
        && pos.players[attacker as usize].has_prop(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN)
        && base(pos, attacker) == Some(FALLING)
}

/// The hook's `defenderEligible`, the defender's base as `defender_base` (the hook reads it
/// once, before the attacker's roll).
fn defender_eligible(pos: &Position, e: &Entry, defender_base: Option<u32>) -> bool {
    let old = crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]);
    block_action(pos)
        && e.p[SABOTEUR] & S_TRIGGERED_DEFENDER == 0
        && pos.players[pos.g.defender as usize].has_prop(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN)
        && e.p[OLD_DEFENDER_STATE] != 0
        && old.is_standing()
        && !old.is_distracted()
        && defender_base == Some(FALLING)
}

/// (m37 r17) Whether running the step again rolls: the attacker said yes and his roll failed
/// (not triggered), so the hook rolls his Saboteur again on every pass, as the engine's does
/// (`SaboteurBehaviour::handle_execute_step`). Any command then changes the state (the dice),
/// not only the dialog's answers (m37s_r17e_skill_dir, the first state the skill echo reached).
pub fn rerun_rolls(pos: &Position, e: &Entry) -> bool {
    pos.acting.slot != NO_SLOT && pos.g.defender != NO_SLOT && attacker_eligible(pos, e) && using(e.p[SABOTEUR], S_USING_ATTACKER) == Some(true)
}

/// The side the outstanding Saboteur dialog asked (`true` the defender), as the hook asks it in
/// the state the step waits in; `None` when the hook would ask nobody.
pub fn asked_side(pos: &Position, e: &Entry) -> Option<bool> {
    if pos.acting.slot == NO_SLOT || pos.g.defender == NO_SLOT {
        return None;
    }
    if attacker_eligible(pos, e) && using(e.p[SABOTEUR], S_USING_ATTACKER).is_none() {
        return Some(false);
    }
    if defender_eligible(pos, e, base(pos, pos.g.defender)) && using(e.p[SABOTEUR], S_USING_DEFENDER).is_none() {
        return Some(true);
    }
    None
}

/// `executeStepHooks`: the Saboteur hook. `true`: the step waits for an answer.
fn saboteur_hook<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry) -> bool {
    let pos = &ctx.pos;
    let (attacker, defender) = (pos.acting.slot, pos.g.defender);
    if attacker == NO_SLOT || defender == NO_SLOT {
        return false;
    }
    let attacker_state = pos.board.state(attacker);
    let defender_state = pos.board.state(defender);
    let defender_base = defender_state.map(|s| s.base());
    if attacker_eligible(pos, e) {
        match using(e.p[SABOTEUR], S_USING_ATTACKER) {
            None => {
                // `DialogSkillUseParameter(attacker, Saboteur, 0)`, no timer stop.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                }
                return true;
            }
            Some(true) => {
                let roll = ctx.dice.d6(RollKind::Other);
                // `ReportSaboteurRoll(attacker, success, roll, 4, false)`.
                if D::RECORDS {
                    use crate::report::{Rep, SkillRollId};
                    ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Saboteur, slot: attacker, ok: roll >= 4, roll: roll as i8, minimum: 4, re_rolled: false, other: NO_SLOT });
                }
                if roll >= 4 {
                    e.p[SABOTEUR] |= S_TRIGGERED_ATTACKER;
                    if let Some(s) = defender_state {
                        if s.base() != FALLING {
                            ctx.pos.board.set_state(defender, s.change_base(FALLING));
                        }
                    }
                }
            }
            Some(false) => {}
        }
    }
    if defender_eligible(&ctx.pos, e, defender_base) {
        match using(e.p[SABOTEUR], S_USING_DEFENDER) {
            None => {
                // `DialogSkillUseParameter(defender, Saboteur, 0)`, the timer stopped.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                }
                return true;
            }
            Some(true) => {
                let roll = ctx.dice.d6(RollKind::Other);
                // `ReportSaboteurRoll(defender, success, roll, 4, false)`.
                if D::RECORDS {
                    use crate::report::{Rep, SkillRollId};
                    ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Saboteur, slot: defender, ok: roll >= 4, roll: roll as i8, minimum: 4, re_rolled: false, other: NO_SLOT });
                }
                if roll >= 4 {
                    e.p[SABOTEUR] |= S_TRIGGERED_DEFENDER;
                    if let Some(s) = attacker_state {
                        if s.base() != FALLING {
                            ctx.pos.board.set_state(attacker, s.change_base(FALLING));
                        }
                    }
                }
            }
            Some(false) => {}
        }
    }
    false
}

/// `handle_command`: a `UseSkill` naming a skill with `canSabotageBlockerOnKnockdown` fills the
/// side that was asked; then `execute_step`, also after any other command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let sabotage = a.kind == act::USE_SKILL
        && a.b >= 0
        && (a.b as usize) < SkillId::COUNT
        && crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN);
    if sabotage {
        match asked_side(&ctx.pos, e) {
            Some(true) => set_using(e, S_USING_DEFENDER, a.a != 0),
            Some(false) => set_using(e, S_USING_ATTACKER, a.a != 0),
            // The engine waits on without a dialog: not a state the fast core plays.
            None => return Flow::Unported,
        }
    }
    start(ctx, e, fx)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if saboteur_hook(ctx, e) {
        return Flow::Continue;
    }
    let triggered_attacker = e.p[SABOTEUR] & S_TRIGGERED_ATTACKER != 0;
    let triggered_defender = e.p[SABOTEUR] & S_TRIGGERED_DEFENDER != 0;
    let triggered = triggered_attacker || triggered_defender;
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
    // The defender's fall: the block injury, then the steady-footing context with the
    // drop-player context. A defender pushed into the crowd has no square and no injury here.
    // A defender hit on the ground (a Ball and Chain's block of a prone player) falls as well
    // (the engine's local state; the field keeps HIT_ON_GROUND).
    let defender_falls = matches!(defender_base, Some(FALLING) | Some(HIT_ON_GROUND));
    let dropped_own_team =
        defender_falls && is_home_slot(attacker) == is_home_slot(defender) && e.p[OLD_DEFENDER_STATE] != 0 && !old_down;
    if defender_falls && pos.board.coord(defender) != Coord::NONE {
        let injury = if triggered_defender {
            Some(crate::injury::saboteur_recorded(ctx, attacker, defender, ApothecaryMode::Defender))
        } else if triggered_attacker {
            let Some(injury) = handle_sabotaged(ctx, attacker, defender, ApothecaryMode::Defender) else {
                // handle_sabotaged refuses only an unused Dwarfen Grit (or a bb2016 card property).
                debug_assert!(false, "DropFallingPlayers: Dwarfen Grit at a sabotage is refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            Some(injury)
        } else if old_down {
            // (m37 round 11) A Ball and Chain with `grantsSppFromSpecialActionsCas` against an
            // opponent has the "for SPP" types (`InjuryTypeBlockProneForSpp` /
            // `BlockStunnedForSpp`): the same armour and injury rolls (`do_armor_roll`,
            // `do_injury_roll_for_player`), worth SPP, which the fast core does not keep; held as
            // the plain kinds, told apart by that property alone (as the fire's). No modification
            // lists them but Dwarfen Grit (refused at entry), and the Ball and Chain player's Old
            // Pro and Savage Mauling are refused at entry, so the plain type's lookup gives none
            // either.
            handle_block_prone(ctx, attacker, defender, old.is_stunned())
        } else {
            // With the attacker's modification the alternate result rides along with the
            // context (`InjuryContext::modified_injury_context`) to the step that offers it.
            match handle_block_modified(ctx, attacker, defender, ApothecaryMode::Defender) {
                Some((injury, alternate)) => {
                    if !keep_alternate(ctx, 0, alternate) {
                        return Flow::Unported;
                    }
                    Some(injury)
                }
                None => None,
            }
        };
        // (m37 round 11, class c) handle_block_modified / handle_block_prone are `None` only for
        // the defender's unused Dwarfen Grit (category 9, never gained in play; entry::player_gate)
        // or a bb2016 card property; their modification cases are asserted in the helpers.
        let Some(injury) = injury else {
            debug_assert!(false, "DropFallingPlayers: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
            return Flow::Unported;
        };
        let context = DropCtx {
            injury,
            end_turn: dropped_own_team,
            eligible_for_safe_pair_of_hands: e.p[BALL_KNOCKED_LOOSE] == 0,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        if triggered_defender {
            // No Steady Footing: the context and the result go out as they are.
            fx.publish(ParamKey::DropPlayerContext, context.pack());
            fx.publish(ParamKey::InjuryResult, injury.pack());
        } else {
            fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
        }
    } else if dropped_own_team && !triggered {
        fx.publish(ParamKey::EndTurn, 1);
    }
    // The attacker's fall: END_TURN, the injury with the defender as its attacker, and a
    // context whose drop is deferred to the Steady Footing step.
    if attacker_falls && ctx.pos.board.coord(attacker) != Coord::NONE {
        if !triggered {
            fx.publish(ParamKey::EndTurn, 1);
        }
        // (m37 r13) A fall from a rush (a Ball and Chain player's failed rush into a block,
        // `StepGoForIt::fail_gfi`): `InjuryTypeDropGFI` with the block's defender as the injury's
        // attacker, whatever the Saboteur did (the engine's :188-190); the Saboteur's own drop
        // goes out as it is, else the context is already dropped with no deferred command
        // (DWARFEN_GRIT: `deferredCommands` is empty after a fall from rush, :191-194).
        if ctx.pos.acting.flag(ap::FELL_FROM_RUSH) {
            let Some(fallen) = crate::injury::handle_fall(ctx, attacker, ApothecaryMode::Attacker, crate::injury::kind::GFI) else {
                debug_assert!(false, "DropFallingPlayers: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            let injury = crate::injury::Injury { attacker: defender, ..fallen };
            let context = DropCtx {
                injury,
                end_turn: false,
                eligible_for_safe_pair_of_hands: false,
                requires_armour_break: false,
                already_dropped: !triggered_attacker,
                end_turn_without_knockdown: false,
            };
            if triggered_attacker {
                fx.publish(ParamKey::DropPlayerContext, context.pack());
                fx.publish(ParamKey::InjuryResult, injury.pack());
            } else {
                fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
            }
            return Flow::Next;
        }
        let injury = if triggered_attacker {
            Some(crate::injury::saboteur_recorded(ctx, defender, attacker, ApothecaryMode::Attacker))
        } else if triggered_defender {
            let Some(injury) = handle_sabotaged(ctx, defender, attacker, ApothecaryMode::Attacker) else {
                // As the defender's sabotage above.
                debug_assert!(false, "DropFallingPlayers: Dwarfen Grit at a sabotage is refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            Some(injury)
        } else {
            match handle_block_modified(ctx, defender, attacker, ApothecaryMode::Attacker) {
                Some((injury, alternate)) => {
                    if !keep_alternate(ctx, 1, alternate) {
                        return Flow::Unported;
                    }
                    Some(injury)
                }
                None => None,
            }
        };
        // (m37 round 11, class c) As the defender's above.
        let Some(injury) = injury else {
            debug_assert!(false, "DropFallingPlayers: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
            return Flow::Unported;
        };
        if triggered_attacker {
            // The Saboteur's own drop: no Steady Footing, the context and the result as they are.
            let context = DropCtx {
                injury,
                end_turn: false,
                eligible_for_safe_pair_of_hands: false,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            };
            fx.publish(ParamKey::DropPlayerContext, context.pack());
            fx.publish(ParamKey::InjuryResult, injury.pack());
            return Flow::Next;
        }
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

/// Holds the alternate result of the context of mode DEFENDER (`index` 0) or ATTACKER (1) in
/// `Scalars::modified` until `StepHandleDropPlayerContext` takes it. False: an alternate of an
/// earlier context of that mode is still held (not a state the fast core plays).
fn keep_alternate<D: Dice>(ctx: &mut Ctx<D>, index: usize, alternate: Option<crate::injury::Injury>) -> bool {
    if let Some(alt) = alternate {
        if ctx.pos.g.modified[index] != 0 {
            return false;
        }
        ctx.pos.g.modified[index] = alt.pack();
    }
    true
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

    /// The attacker's injury modification that fires (`modification_aware_handle_injury`, Ram's
    /// +1 breaks 4 + 4 against 9; the alternate's injury roll 3 + 3): the context goes out with
    /// the original result and the alternate waits in `Scalars::modified` (index 0, the
    /// defender's context) for StepHandleDropPlayerContext; one already there is unported.
    /// (No engine test of the step covers it: read off `handle_injury`, which keeps the
    /// modified context on the result.)
    #[test]
    fn the_alternate_result_of_a_modification_is_held() {
        let mut c = Ctx { pos: game(MOVING, FALLING).pos, dice: Fixed(&[4, 4, 3, 3], 0), path: Path::EMPTY };
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Ram);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx), Flow::Next);
        let d = drop_ctx(DEF, ApothecaryMode::Defender, PRONE, false);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(d).pack() }));
        let alt = crate::injury::Injury { base: crate::pstate::STUNNED, armor_broken: true, ..d.injury };
        assert_eq!(c.pos.g.modified, [alt.pack(), 0]);
        assert_eq!(c.dice.main_calls(), 4);
        let mut c = Ctx { pos: c.pos, dice: Fixed(&[4, 4, 3, 3], 0), path: Path::EMPTY };
        assert_eq!(start(&mut c, &mut Entry::new(StepId::DropFallingPlayers), &mut Box::new(Fx::new())), Flow::Unported);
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

    /// (m37 r12) The class-c sites behind the block-injury helpers: a falling defender or a
    /// falling attacker with an unused Dwarfen Grit is refused at entry (`entry::class_c`),
    /// asserted at the site.
    #[test]
    fn a_fall_on_dwarfen_grit_is_refused_at_entry() {
        for (attacker, defender, grit) in [(MOVING, FALLING, DEF), (FALLING, STANDING, ATT)] {
            let mut c = Ctx { pos: game(attacker, defender).pos, dice: Fixed(&[6, 6, 4, 4, 4, 4], 0), path: Path::EMPTY };
            c.pos.players[ATT as usize].stats[crate::state::stat::AV] = 9;
            c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
            let mut s = *c.pos.players[grit as usize].skills();
            s.insert(SkillId::DwarfenGrit);
            c.pos.players[grit as usize].set_skills(s);
            assert_eq!(crate::entry::class_c(&c.pos), Some("Dwarfen Grit"));
            let mut e = Entry::new(StepId::DropFallingPlayers);
            set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
            crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut e, &mut Box::new(Fx::new())));
        }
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

    /// (m37 r13) A fall from a rush (`fell_from_rush`, the engine's :188-190 and :191-194): END_TURN,
    /// then `InjuryTypeDropGFI` with the block's defender as its attacker, already dropped, no
    /// deferred drop (`Sfc::Drop`). A Ball and Chain player rolls no armour, and his stun is a
    /// knock-out (`convertStunToKO`).
    #[test]
    fn a_fall_from_a_rush_is_a_gfi_drop_with_the_defender_as_attacker() {
        for (bnc, rolls, base, broken, calls) in [(false, &[1, 2][..], PRONE, false, 2), (true, &[1, 2][..], crate::pstate::KNOCKED_OUT, true, 2)] {
            let rolls: &'static [i32] = Box::leak(rolls.to_vec().into_boxed_slice());
            let mut c = Ctx { pos: game(FALLING, STANDING).pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
            c.pos.players[ATT as usize].stats[crate::state::stat::AV] = 9;
            if bnc {
                let mut s = *c.pos.players[ATT as usize].skills();
                s.insert(SkillId::BallAndChain);
                c.pos.players[ATT as usize].set_skills(s);
            }
            c.pos.acting.set_flag(ap::FELL_FROM_RUSH, true);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx), Flow::Next);
            assert_eq!(c.dice.main_calls(), calls);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
            let Some(Param { key: ParamKey::SteadyFootingContext, v }) = fx.published(1) else { panic!("no context") };
            let Some(Sfc::Drop(d)) = Sfc::unpack(v) else { panic!("not a drop context") };
            assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind, d.injury.mode), (ATT, DEF, crate::injury::kind::GFI, ApothecaryMode::Attacker));
            assert_eq!((d.injury.base, d.injury.armor_broken, d.already_dropped, d.eligible_for_safe_pair_of_hands), (base, broken, true, false));
        }
    }

    /// A casualty rolls the casualty dice after the injury. A defender with Saboteur outside a
    /// block action is not asked (the hook's `blockAction`): the plain block injury.
    /// saboteur_behaviour.rs `returns_false_when_no_acting_player` (no acting action), and
    /// `attacker_without_saboteur_skill_returns_false` (the attacker has no Saboteur).
    #[test]
    fn a_casualty_is_rolled() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let (flow, fx, calls) = fall(MOVING, FALLING, &[6, 6, 6, 6, 9, 3], &mut e);
        assert_eq!((flow, calls), (Flow::Next, 6));
        let want = Sfc::Drop(drop_ctx(DEF, ApothecaryMode::Defender, crate::pstate::SERIOUS_INJURY, true));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
        let mut c = Ctx { pos: game(MOVING, FALLING).pos, dice: Fixed(&[1, 1], 0), path: Path::EMPTY };
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
        saboteur_on(&mut c.pos, DEF);
        assert!(c.pos.players[DEF as usize].has_prop(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN));
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
    }

    fn saboteur_on(pos: &mut Position, slot: Slot) {
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Saboteur);
        pos.players[slot as usize].set_skills(skills);
    }

    /// A block (`action`) of ATT on DEF, both of AV 9, `saboteurs` with Saboteur, the defender
    /// standing before the block.
    fn sabotage(attacker: u32, defender: u32, saboteurs: &[Slot], action: PlayerAction, rolls: &'static [i32]) -> Ctx<Fixed> {
        let mut c = Ctx { pos: game(attacker, defender).pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.acting.action = Some(action);
        for s in [ATT, DEF] {
            c.pos.players[s as usize].stats[crate::state::stat::AV] = 9;
        }
        for s in saboteurs {
            saboteur_on(&mut c.pos, *s);
        }
        c
    }

    fn standing_before() -> Entry {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        e
    }

    fn use_saboteur(yes: bool) -> Action {
        Action::new(act::USE_SKILL, yes as i16, crate::enums::SkillId::Saboteur as i16)
    }

    /// saboteur_behaviour.rs `attacker_saboteur_unanswered_raises_the_dialog`,
    /// `attacker_saboteur_not_block_action_returns_false`, `blitz_action_is_block_eligible`,
    /// `multiple_block_action_is_block_eligible`: a falling attacker with Saboteur in a block
    /// action is asked before anything is rolled (the step waits); in a foul he is not.
    #[test]
    fn a_falling_saboteur_is_asked_in_a_block_action() {
        for action in [PlayerAction::Block, PlayerAction::Blitz, PlayerAction::MultipleBlock] {
            let mut c = sabotage(FALLING, STANDING, &[ATT], action, &[]);
            let mut e = standing_before();
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!((c.dice.main_calls(), fx.published(0)), (0, None));
            assert_eq!(asked_side(&c.pos, &e), Some(false));
        }
        let mut c = sabotage(FALLING, STANDING, &[ATT], PlayerAction::Foul, &[1, 1]);
        assert_eq!(start(&mut c, &mut standing_before(), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// saboteur_behaviour.rs `attacker_saboteur_declined_no_roll`: declined, the block falls as
    /// without the skill (END_TURN, the attacker's block injury).
    #[test]
    fn a_declined_saboteur_falls_as_usual() {
        let mut c = sabotage(FALLING, STANDING, &[ATT], PlayerAction::Block, &[1, 2]);
        let mut e = standing_before();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &use_saboteur(false), &mut fx), Flow::Next);
        assert_eq!(using(e.p[SABOTEUR], S_USING_ATTACKER), Some(false));
        assert_eq!(c.dice.main_calls(), 2);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        let want = Sfc::DropDeferred(drop_ctx(ATT, ApothecaryMode::Attacker, PRONE, false));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
    }

    /// saboteur_behaviour.rs `attacker_saboteur_success_triggers_defender_falling`,
    /// `attacker_saboteur_accepted_roll_report_added` (the roll; the report is not carried),
    /// `a_defender_the_attacker_sabotaged_is_not_asked_in_the_same_pass`; step
    /// `saboteur_hook_actually_runs_and_flips_defender_falling`: the attacker's 4 makes the
    /// standing defender fall; the defender (with Saboteur too) is not asked in that pass; the
    /// defender's injury is Sabotaged (armour 5 + 4 broken, injury 4 + 3 STUNNED: no Stunty), his
    /// context to Steady Footing; the attacker's is the Saboteur's knock-out without dice, out as
    /// DROP_PLAYER_CONTEXT and INJURY_RESULT; no END_TURN.
    #[test]
    fn a_successful_attacker_sabotages_the_defender() {
        let mut c = sabotage(FALLING, STANDING, &[ATT, DEF], PlayerAction::Block, &[4, 5, 4, 4, 3]);
        let mut skills = *c.pos.players[DEF as usize].skills();
        skills.insert(crate::enums::SkillId::Stunty);
        c.pos.players[DEF as usize].set_skills(skills);
        let mut e = standing_before();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &use_saboteur(true), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 5);
        assert_eq!(e.p[SABOTEUR] & (S_TRIGGERED_ATTACKER | S_TRIGGERED_DEFENDER), S_TRIGGERED_ATTACKER);
        assert_eq!(c.pos.board.state(DEF).map(|s| s.base()), Some(FALLING));
        let sabotaged = crate::injury::Injury {
            defender: DEF,
            mode: ApothecaryMode::Defender,
            base: crate::pstate::STUNNED,
            armor_broken: true,
            attacker: ATT,
            request: false,
            kind: crate::injury::kind::SABOTAGED,
        };
        let d = DropCtx { injury: sabotaged, ..drop_ctx(DEF, ApothecaryMode::Defender, PRONE, false) };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(d).pack() }));
        assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), Some(Sfc::Drop(d)));
        let ko = saboteur(DEF, ATT, ApothecaryMode::Attacker);
        let context = DropCtx {
            injury: ko,
            end_turn: false,
            eligible_for_safe_pair_of_hands: false,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::DropPlayerContext, v: context.pack() }));
        assert_eq!(DropCtx::unpack(context.pack()), Some(context));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::InjuryResult, v: ko.pack() }));
        assert!(fx.published(3).is_none());
    }

    /// saboteur_behaviour.rs `knocked_down_standing_defender_is_asked_and_a_prone_one_is_not`,
    /// `defender_saboteur_success_triggers_attacker_falling`, `defender_saboteur_accepted_roll_report_added`
    /// (the roll); step
    /// `saboteur_defender_bypasses_steady_footing`: a defender with Saboteur knocked down from
    /// standing is asked, a prone one is not; used and 4: the attacker falls, the defender's
    /// knock-out goes out as DROP_PLAYER_CONTEXT and INJURY_RESULT, the attacker's Sabotaged
    /// injury (armour 2 + 3 held: PRONE) in the deferred context; no END_TURN.
    #[test]
    fn a_successful_defender_sabotages_the_attacker() {
        let mut c = sabotage(MOVING, FALLING, &[DEF], PlayerAction::Blitz, &[]);
        let mut e = Entry::new(StepId::DropFallingPlayers);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (PRONE | BIT_ACTIVE) as i32 });
        assert_eq!(asked_side(&c.pos, &e), None);
        let mut e = standing_before();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(asked_side(&c.pos, &e), Some(true));
        let mut c = sabotage(MOVING, FALLING, &[DEF], PlayerAction::Blitz, &[6, 2, 3]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &use_saboteur(true), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 3);
        assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(FALLING));
        let ko = saboteur(ATT, DEF, ApothecaryMode::Defender);
        let context = DropCtx { injury: ko, ..drop_ctx(DEF, ApothecaryMode::Defender, PRONE, false) };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DropPlayerContext, v: context.pack() }));
        assert_eq!(DropCtx::unpack(context.pack()), Some(context));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: ko.pack() }));
        let sabotaged = crate::injury::Injury { kind: crate::injury::kind::SABOTAGED, ..drop_ctx(ATT, ApothecaryMode::Attacker, PRONE, false).injury };
        let d = DropCtx { injury: sabotaged, ..drop_ctx(ATT, ApothecaryMode::Attacker, PRONE, false) };
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::DropDeferred(d).pack() }));
        assert_eq!(Sfc::unpack(Sfc::DropDeferred(d).pack()), Some(Sfc::DropDeferred(d)));
        assert!(fx.published(3).is_none());
    }

    /// saboteur_behaviour.rs `attacker_already_triggered_skips_second_attempt`; the step's
    /// `handle_command`: a yes that fails is rolled again in the next run (the defender's answer
    /// runs the step again); an answer naming another skill stores nothing and asks again.
    #[test]
    fn a_failed_yes_is_rolled_again_and_another_skill_asks_again() {
        // Both fall, both have Saboteur. The attacker says yes and rolls 3: the defender is
        // asked. The defender says no: the attacker's yes is rolled again (2), then the
        // injuries (defender block 1 + 1, attacker block 1 + 1).
        let mut c = sabotage(FALLING, FALLING, &[ATT, DEF], PlayerAction::Block, &[3, 2, 1, 1, 1, 1]);
        let mut e = standing_before();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &use_saboteur(true), &mut fx), Flow::Continue);
        assert_eq!((c.dice.main_calls(), asked_side(&c.pos, &e)), (1, Some(true)));
        let block = Action::new(act::USE_SKILL, 1, crate::enums::SkillId::Block as i16);
        assert_eq!(command(&mut c, &mut e, &block, &mut fx), Flow::Continue);
        assert_eq!((c.dice.main_calls(), asked_side(&c.pos, &e)), (2, Some(true)));
        let mut c = sabotage(FALLING, FALLING, &[ATT, DEF], PlayerAction::Block, &[2, 1, 1, 1, 1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &use_saboteur(false), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 5);
        assert_eq!(e.p[SABOTEUR] & (S_TRIGGERED_ATTACKER | S_TRIGGERED_DEFENDER), 0);
        // A triggered side is not asked again.
        let mut c = sabotage(FALLING, STANDING, &[ATT], PlayerAction::Block, &[1, 1]);
        let mut e = standing_before();
        e.p[SABOTEUR] = S_TRIGGERED_ATTACKER | 2 << S_USING_ATTACKER;
        assert_eq!(asked_side(&c.pos, &e), None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::DropPlayerContext));
        // Not asked: a Saboteur answer is not a state the fast core plays.
        assert_eq!(command(&mut c, &mut e, &use_saboteur(true), &mut fx), Flow::Unported);
    }

    /// The Saboteur word holds the engine's four fields: the triggered bits and the answers
    /// (absent = not asked).
    #[test]
    fn the_saboteur_word_holds_the_hook_state() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        assert_eq!((using(e.p[SABOTEUR], S_USING_ATTACKER), using(e.p[SABOTEUR], S_USING_DEFENDER)), (None, None));
        for (a, d) in [(false, true), (true, false), (true, true)] {
            set_using(&mut e, S_USING_ATTACKER, a);
            set_using(&mut e, S_USING_DEFENDER, d);
            assert_eq!((using(e.p[SABOTEUR], S_USING_ATTACKER), using(e.p[SABOTEUR], S_USING_DEFENDER)), (Some(a), Some(d)));
        }
        e.p[SABOTEUR] |= S_TRIGGERED_ATTACKER | S_TRIGGERED_DEFENDER;
        assert_eq!((using(e.p[SABOTEUR], S_USING_ATTACKER), using(e.p[SABOTEUR], S_USING_DEFENDER)), (Some(true), Some(true)));
        let fields: Vec<_> = FIELDS.iter().filter(|f| f.at == SABOTEUR).map(|f| (f.json, f.shift, f.bits, f.bias)).collect();
        assert_eq!(
            fields,
            vec![
                ("saboteurTriggeredAttacker", 0, 1, 0),
                ("saboteurTriggeredDefender", 1, 1, 0),
                ("usingSaboteurAttacker", S_USING_ATTACKER, 2, 1),
                ("usingSaboteurDefender", S_USING_DEFENDER, 2, 1),
            ]
        );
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
        // (m37 round 11) The "for SPP" types (`ball_and_chain_violent_innovator_hits_for_spp`):
        // the same rolls, held as the plain kinds. Broken (5 + 4 >= 9), injury 4 + 4: KNOCKED_OUT.
        let mut c = Ctx { pos: game(MOVING, HIT_ON_GROUND).pos, dice: Fixed(&[5, 4, 4, 4], 0), path: Path::EMPTY };
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::BallAndChain);
        skills.insert(crate::enums::SkillId::ViolentInnovator);
        c.pos.players[ATT as usize].set_skills(skills);
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
        assert!(c.pos.players[ATT as usize].has_prop(prop::MOVES_RANDOMLY));
        assert!(c.pos.players[ATT as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut prone_before(PRONE), &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 4);
        let want = ctx(crate::pstate::KNOCKED_OUT, true, kind::BLOCK_PRONE);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
    }

    /// injury_type_block_prone.rs `armour_roll` (`do_armor_roll`: no modifier): a prone Looney
    /// (`blocksLikeChainsaw`) hit on the ground has the plain BlockProne injury, his chainsaw
    /// adds nothing (goblin v snotling seeds 61113 and 61115 of the engine self-play).
    #[test]
    fn a_prone_chainsaw_defender_gets_the_plain_block_prone_injury() {
        use crate::injury::{kind, Injury};
        for (dice, base, broken, calls) in [(&[4, 4][..], PRONE, false, 2), (&[5, 4, 4, 4][..], crate::pstate::KNOCKED_OUT, true, 4)] {
            let mut c = Ctx { pos: game(MOVING, HIT_ON_GROUND).pos, dice: Fixed(dice, 0), path: Path::EMPTY };
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(crate::enums::SkillId::Chainsaw);
            c.pos.players[DEF as usize].set_skills(skills);
            assert!(c.pos.players[DEF as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW));
            c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 9;
            let mut e = Entry::new(StepId::DropFallingPlayers);
            set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: PRONE as i32 });
            let mut fx = Box::new(Fx::new());
            assert_eq!((start(&mut c, &mut e, &mut fx), c.dice.main_calls()), (Flow::Next, calls));
            let want = Sfc::Drop(DropCtx {
                injury: Injury { defender: DEF, mode: ApothecaryMode::Defender, base, armor_broken: broken, attacker: ATT, kind: kind::BLOCK_PRONE, ..Injury::FALL },
                end_turn: false,
                eligible_for_safe_pair_of_hands: true,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            });
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: want.pack() }));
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
