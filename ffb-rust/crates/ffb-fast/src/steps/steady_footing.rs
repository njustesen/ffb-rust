//! `StepSteadyFooting`: `ffb-engine/src/step/bb2025/shared/step_steady_footing.rs`.
//!
//! Ported: the step without a steady-footing context, which goes on and changes nothing;
//! every parameter it stores while it waits on the stack; and the failure (`fail`) with a
//! context the fast core made (`injury::Sfc`), for a player who cannot avoid falling: a
//! deferred drop is made first (`injury::drop_player`), then DROP_PLAYER_CONTEXT or
//! INJURY_TYPE is published, ATTACKER_ALREADY_DOWN for the mode ATTACKER, and the step goes
//! to its failure label (or on).
//!
//! Unported: a player who can avoid falling down while the step is not skipped (the Steady
//! Footing roll), a context without a player, and a context of another kind
//! (`Recv::Unknown`).
//!
//! The context is taken (consumed) when the step has no mode or the context's mode, and rests
//! in word 5 and above the `skip` bit of word 4 until the step's `start`. That is mostly the
//! same run; the ATTACKER step of a block in which both players fall waits with its context
//! below the defender's apothecary prompt, so the bridge loads `steadyFootingContext`
//! (`FieldKind::SteadyFooting`).
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the old defender
//! state (the `PlayerState` id, 0 = none), the apothecary mode (discriminant + 1, 0 = none),
//! the two labels, `skip`. Two fields whose engine default is not zero are kept in
//! `Entry::phase`, as "differs from the default" bits: `removeCatchMode` (default true) and
//! `revertEndTurn` (default true, not in the engine's JSON).
//!
//! Not held: `playerId`. The engine overwrites it when a context arrives, and reads it only
//! with a context, so without one it is dead state.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, Label, ParamKey};
use crate::injury::{drop_player, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 1;
pub const GOTO_ON_FAILURE: usize = 2;
pub const GOTO_ON_SUCCESS: usize = 3;
/// Bit 0: `skip`. Bits 1 to 15: bits 16 to 30 of the context taken (0 at every decision).
pub const SKIP: usize = 4;
/// The low 16 bits of the context taken (`Sfc::pack`); 0 at every decision the fast core
/// plays (see `crate::injury`).
pub const CONTEXT: usize = 5;

/// `Entry::phase`: `removeCatchMode` is false.
pub const PH_KEEP_CATCH_MODE: u8 = 1 << 0;
/// `Entry::phase`: `revertEndTurn` is false.
pub const PH_KEEP_END_TURN: u8 = 1 << 1;

/// `ApothecaryMode::get_name` by discriminant + 1; the first entry stands for "none".
pub const APOTHECARY_MODE_NAMES: &[&str] = &[
    "",
    "attacker",
    "away",
    "crowdPush",
    "defender",
    "feeding",
    "home",
    "specialEffect",
    "thrownPlayer",
    "kickedPlayer",
    "hitPlayer",
    "catcher",
    "trapDoor",
    "animalSavagery",
    "droppedByOwnPlayer",
    "quickBite",
    "squigRage",
];

/// `playerId` and `removeCatchMode` are known keys whose value no payload word takes: they are
/// listed first on a word the next field overwrites (`FieldKind::NonEmpty` loads 0 for them).
pub const FIELDS: &[Field] = &[
    Field::new("playerId", OLD_DEFENDER_STATE, FieldKind::NonEmpty, 0),
    Field::new("removeCatchMode", OLD_DEFENDER_STATE, FieldKind::NonEmpty, 0),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::new("apothecaryMode", APOTHECARY_MODE, FieldKind::Names(APOTHECARY_MODE_NAMES), 0),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::bit("skip", SKIP, 0),
    Field::new("steadyFootingContext", CONTEXT, FieldKind::SteadyFooting, 0),
];
/// `AbstractStepWithReRoll`'s keys and the skill-use answer.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "skillUsed"];

fn mode_is(e: &Entry, mode: ApothecaryMode) -> bool {
    e.p[APOTHECARY_MODE] == mode as i16 + 1
}

/// The context taken and not yet handled (`Sfc::pack`, 31 bits): 16 in its word, 15 above
/// the `skip` bit.
fn context(e: &Entry) -> Option<Sfc> {
    Sfc::unpack(e.p[CONTEXT] as u16 as i32 | ((e.p[SKIP] as u16 >> 1) as i32) << 16)
}

/// Stores a packed context (`Sfc::pack`; 0 = none) in the entry.
pub fn set_context(e: &mut Entry, v: i32) {
    e.p[CONTEXT] = v as u16 as i16;
    e.p[SKIP] = (e.p[SKIP] as u16 & 1 | ((v >> 16 & 0x7fff) as u16) << 1) as i16;
}

fn skip(e: &Entry) -> bool {
    e.p[SKIP] & 1 != 0
}

/// `start` (`execute_step`): no context, the next step; with one, the fall (`fail`) of a
/// player who cannot avoid it.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(c) = context(e) else { return Flow::Next };
    // `player_id = context.get_player_id()`, else the acting player.
    let slot = match c {
        Sfc::Type(_) => ctx.pos.acting.slot,
        Sfc::Drop(d) | Sfc::DropDeferred(d) | Sfc::DropTurnOver(d) => d.injury.defender,
    };
    if slot == NO_SLOT {
        return Flow::Unported;
    }
    // The Steady Footing roll (its skill-use prompt and re-roll) is not held. `skip` and the
    // other reasons not to ask only ever lead to `fail`.
    if !skip(e) && ctx.pos.players[slot as usize].has_prop(prop::CAN_AVOID_FALLING_DOWN) {
        return Flow::Unported;
    }
    // `fail`: the deferred drop first, its parameters before the context's.
    set_context(e, 0);
    match c {
        Sfc::DropDeferred(d) => {
            if drop_player(&mut ctx.pos, fx, d.injury.defender, true, d.injury.mode).is_err() {
                return Flow::Unported;
            }
            fx.publish(ParamKey::DropPlayerContext, d.pack());
        }
        // `HitPlayerTurnOverCommand`: END_TURN true, before the context.
        Sfc::DropTurnOver(d) => {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::DropPlayerContext, d.pack());
        }
        Sfc::Drop(d) => fx.publish(ParamKey::DropPlayerContext, d.pack()),
        Sfc::Type(t) => fx.publish(ParamKey::InjuryTypeName, t),
    }
    if mode_is(e, ApothecaryMode::Attacker) {
        fx.publish(ParamKey::AttackerAlreadyDown, 1);
    }
    if e.p[GOTO_ON_FAILURE] != 0 {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
    } else {
        Flow::Next
    }
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // Taken and consumed when the step has no mode or the context's
        // (`SteadyFootingContext::get_apothecary_mode`).
        ParamKey::SteadyFootingContext => {
            let Some(c) = Sfc::unpack(p.v) else { return Recv::Unknown };
            if e.p[APOTHECARY_MODE] == 0 || mode_is(e, c.mode()) {
                set_context(e, p.v);
                return Recv::Consumed;
            }
        }
        ParamKey::OldDefenderState => {
            if mode_is(e, ApothecaryMode::Defender) {
                // 0 is "none" in the payload, and a state with high flag bits does not fit.
                if p.v <= 0 || p.v > i16::MAX as i32 {
                    return Recv::Unknown;
                }
                e.p[OLD_DEFENDER_STATE] = p.v as i16;
            }
        }
        ParamKey::AttackerAlreadyDown => {
            if mode_is(e, ApothecaryMode::Attacker) {
                e.p[SKIP] = e.p[SKIP] & !1 | (p.v != 0) as i16;
            }
        }
        ParamKey::PushedOnBall | ParamKey::BallKnockedLoose => {
            // `remove_catch_mode = !v`
            if p.v != 0 {
                e.phase |= PH_KEEP_CATCH_MODE;
            } else {
                e.phase &= !PH_KEEP_CATCH_MODE;
            }
            return Recv::Consumed;
        }
        // Stored by the engine, dead without a context (see the module text).
        ParamKey::PlayerId => {}
        ParamKey::ApothecaryMode => e.p[APOTHECARY_MODE] = p.v as i16 + 1,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::RevertEndTurn => {
            if p.v != 0 {
                e.phase &= !PH_KEEP_END_TURN;
            } else {
                e.phase |= PH_KEEP_END_TURN;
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
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::injury::{fall, DropCtx, Injury};
    use crate::state::Position;

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn with_mode(mode: ApothecaryMode) -> Entry {
        let mut e = Entry::new(StepId::SteadyFooting);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, mode as i32), Recv::Pass);
        e
    }

    /// `start_with_no_context_returns_next`: nothing changes, no die.
    #[test]
    fn without_a_context_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        for mut e in [Entry::new(StepId::SteadyFooting), with_mode(ApothecaryMode::HitPlayer)] {
            let before = e;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, before);
            assert!(fx.pushed().is_empty());
        }
        assert_eq!(c.dice.calls, 0);
    }

    /// The names follow the enum's order.
    #[test]
    fn the_mode_names_follow_the_discriminants() {
        assert_eq!(APOTHECARY_MODE_NAMES.len(), ApothecaryMode::COUNT + 1);
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::Attacker as usize + 1], "attacker");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::Defender as usize + 1], "defender");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::HitPlayer as usize + 1], "hitPlayer");
        assert_eq!(APOTHECARY_MODE_NAMES[ApothecaryMode::SquigRage as usize + 1], "squigRage");
    }

    /// A context the fast core did not make cannot be held.
    #[test]
    fn an_unknown_context_stops_native_play() {
        assert_eq!(give(&mut Entry::new(StepId::SteadyFooting), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::SteadyFootingContext, 0), Recv::Unknown);
    }

    fn drop_ctx(mode: ApothecaryMode) -> DropCtx {
        DropCtx {
            injury: Injury { defender: 40, mode, base: crate::pstate::STUNNED, armor_broken: true, ..Injury::FALL },
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: true,
            already_dropped: true,
            end_turn_without_knockdown: true,
        }
    }

    /// `set_parameter_steady_footing_context_*`: taken and consumed without a mode or with the
    /// context's mode (ATTACKER for an injury type), passed on otherwise.
    #[test]
    fn a_context_is_taken_by_the_step_of_its_mode() {
        let t = Sfc::Type(fall::DODGE).pack();
        let d = Sfc::Drop(drop_ctx(ApothecaryMode::Defender)).pack();
        for (mut e, v, want) in [
            (Entry::new(StepId::SteadyFooting), t, Recv::Consumed),
            (Entry::new(StepId::SteadyFooting), d, Recv::Consumed),
            (with_mode(ApothecaryMode::Attacker), t, Recv::Consumed),
            (with_mode(ApothecaryMode::Defender), t, Recv::Pass),
            (with_mode(ApothecaryMode::Defender), d, Recv::Consumed),
            (with_mode(ApothecaryMode::Attacker), d, Recv::Pass),
        ] {
            let before = e;
            assert_eq!(give(&mut e, ParamKey::SteadyFootingContext, v), want);
            if want == Recv::Consumed {
                assert_eq!(context(&e), Sfc::unpack(v));
                assert_eq!(e.phase & (PH_KEEP_CATCH_MODE | PH_KEEP_END_TURN), 0);
            } else {
                assert_eq!(e, before);
            }
        }
    }

    /// `fail`: the failure label or the next step; the type or the drop-player context goes
    /// out, and ATTACKER_ALREADY_DOWN from the attacker's step. The entry is clean again.
    #[test]
    fn a_player_who_cannot_stay_up_falls() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 3;
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::GotoLabelOnFailure, Label::FALL_DOWN as i32);
        give(&mut e, ParamKey::PushedOnBall, 1);
        let clean = e;
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::FALL_DOWN));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::InjuryTypeName, v: fall::GFI }));
        assert!(fx.published(1).is_none());
        assert_eq!(e, clean);

        let d = drop_ctx(ApothecaryMode::Attacker);
        let mut e = with_mode(ApothecaryMode::Attacker);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DropPlayerContext, v: d.pack() }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::AttackerAlreadyDown, v: 1 }));
        assert_eq!(e, with_mode(ApothecaryMode::Attacker));
        assert_eq!(c.dice.calls, 0);
    }

    /// The Steady Footing roll is not held; `skip` falls without it.
    #[test]
    fn steady_footing_itself_is_unported() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 3;
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::SteadyFooting);
        c.pos.players[3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(prop::CAN_AVOID_FALLING_DOWN));
        let mut e = with_mode(ApothecaryMode::Attacker);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        give(&mut e, ParamKey::AttackerAlreadyDown, 1);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        // No acting player to fall.
        c.pos.acting.slot = NO_SLOT;
        let mut e = Entry::new(StepId::SteadyFooting);
        give(&mut e, ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
    }

    /// `set_parameter_old_defender_state_requires_defender_mode`, `..._rejected_without_mode`.
    #[test]
    fn the_old_defender_state_needs_the_defender_mode() {
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
        assert_eq!(e.p[OLD_DEFENDER_STATE], 0x101);
        for mut e in [Entry::new(StepId::SteadyFooting), with_mode(ApothecaryMode::Attacker)] {
            let before = e;
            assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0x101), Recv::Pass);
            assert_eq!(e, before);
        }
        // A state the word cannot hold.
        for v in [0, 0x40001] {
            assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::OldDefenderState, v), Recv::Unknown);
        }
    }

    /// ATTACKER_ALREADY_DOWN sets `skip` only in the attacker mode, and is not consumed.
    #[test]
    fn attacker_already_down_needs_the_attacker_mode() {
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 1), Recv::Pass);
        assert_eq!(e.p[SKIP], 1);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 0), Recv::Pass);
        assert_eq!(e.p[SKIP], 0);
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::AttackerAlreadyDown, 1), Recv::Pass);
        assert_eq!(e.p[SKIP], 0);
    }

    /// PUSHED_ON_BALL and BALL_KNOCKED_LOSE: `remove_catch_mode = !v`, consumed.
    #[test]
    fn a_loose_ball_keeps_the_catch_mode_and_is_consumed() {
        for key in [ParamKey::PushedOnBall, ParamKey::BallKnockedLoose] {
            let mut e = Entry::new(StepId::SteadyFooting);
            assert_eq!(give(&mut e, key, 1), Recv::Consumed);
            assert_eq!(e.phase, PH_KEEP_CATCH_MODE);
            assert_eq!(e.p, Entry::new(StepId::SteadyFooting).p);
            assert_eq!(give(&mut e, key, 0), Recv::Consumed);
            assert_eq!(e.phase, 0);
        }
    }

    /// The labels, the mode and REVERT_END_TURN are stored; PLAYER_ID and foreign keys leave the
    /// entry alone. None is consumed.
    #[test]
    fn the_rest_is_stored_and_passed_on() {
        let mut e = Entry::new(StepId::SteadyFooting);
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::GotoLabelOnSuccess, Label::END_SELECTING as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, ApothecaryMode::HitPlayer as i32), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_SELECTING as i16);
        assert_eq!(e.p[GOTO_ON_SUCCESS], Label::END_SELECTING as i16);
        assert_eq!(e.p[APOTHECARY_MODE], ApothecaryMode::HitPlayer as i16 + 1);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 0), Recv::Pass);
        assert_eq!(e.phase, PH_KEEP_END_TURN);
        assert_eq!(give(&mut e, ParamKey::RevertEndTurn, 1), Recv::Pass);
        assert_eq!(e.phase, 0);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::PlayerId, 3), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
    }
}
