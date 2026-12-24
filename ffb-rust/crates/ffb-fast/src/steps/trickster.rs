//! bb2025 `StepTrickster`: `ffb-engine/src/step/bb2025/block/step_trickster.rs`.
//!
//! Ported: every condition that decides whether Trickster is offered (the targeted player and
//! his tackle zones, his skill, the trigger, the gaze attempt, the attacker's cancelling skill,
//! the block kinds). The offer and everything after it are unported, and so is a step that was
//! built with a TARGET_PLAYER_ID.
//!
//! Payload: the action status (0 = waiting for the skill use) and the trigger (0 = BLOCK, as
//! `seqs::trickster_trigger`); word 3 ([`KINDS`]) bits 0-4: using stab, chainsaw, vomit,
//! breathe fire, chomp. `phase` bits 0-1: `using_trickster` (0 not asked, 1 no, 2 yes); bit 7:
//! a TARGET_PLAYER_ID was given. OLD_DEFENDER_STATE is read only after the skill was used; it
//! is held (word 2) because the engine step shows it in its JSON.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::pstate::PState;
use crate::rules::Ctx;
use crate::seqs::trickster_trigger;
use crate::stack::Entry;
use crate::state::{PlayerData, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const STATUS: usize = 0;
pub const TRIGGER: usize = 1;
/// `old_defender_state` (the `PlayerState` id, 0 = none): stored as the engine step stores it.
/// The step waits below a re-roll offer of the activation (Bone Head in a block) with it.
pub const OLD_DEFENDER_STATE: usize = 2;

/// The five block kinds, one bit each ([`K_STAB`] ...): the step's JSON shows them, and the
/// step can lie unexecuted below a waiting step of its sequence (the vomit re-roll offer).
pub const KINDS: usize = 3;

pub const PH_USING_MASK: u8 = 0b11;
pub const PH_NOT_ASKED: u8 = 0;
pub const PH_NOT_USING: u8 = 1;
pub const PH_USING: u8 = 2;
pub const K_STAB: i16 = 1 << 0;
pub const K_CHAINSAW: i16 = 1 << 1;
pub const K_VOMIT: i16 = 1 << 2;
pub const K_BREATHE_FIRE: i16 = 1 << 3;
pub const K_CHOMP: i16 = 1 << 4;
/// A TARGET_PLAYER_ID was given at build time (the player himself is not held).
pub const PH_TARGET_GIVEN: u8 = 1 << 7;

pub const FIELDS: &[Field] = &[
    Field::new("status", STATUS, FieldKind::Names(&["WAITING_FOR_SKILL_USE", "SKILL_CHOICE_YES"]), 0),
    Field::new("tricksterTrigger", TRIGGER, FieldKind::Names(&["BLOCK", "HYPNOTIC_GAZE", "STAR_PLAYER_RULE"]), 0),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::bit("usingStab", KINDS, 0),
    Field::bit("usingChainsaw", KINDS, 1),
    Field::bit("usingVomit", KINDS, 2),
    Field::bit("usingBreatheFire", KINDS, 3),
    Field::bit("usingChomp", KINDS, 4),
];
/// `usingTrickster: false` loads as "not asked": the engine step never stays on the stack
/// with it (it is set on the way to the next step).
pub const UNSET: &[&str] = &[
    "lastTurnMode",
    "fieldCoordinates",
    "usingTrickster",
    "coordinateTo",
    "withBall",
    "attemptPickup",
    "targetPlayerId",
];

/// A skill of the player has the property (`skill_id_with_property(..).is_some()`,
/// `has_skill_to_cancel_property_in`): temporary property grants do not count.
fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
    p.has_prop(want) && SkillId::ALL.iter().any(|s| p.has_skill(*s) && skill_props(*s).has(want))
}

/// `is_gaze_attempted`.
fn is_gaze_attempted(pos: &Position) -> bool {
    if pos.acting.action != Some(PlayerAction::Gaze) {
        return false;
    }
    let (acting, defender) = (pos.acting.slot, pos.g.defender);
    if acting == NO_SLOT || defender == NO_SLOT {
        return false;
    }
    let p = &pos.players[acting as usize];
    is_home_slot(acting) != is_home_slot(defender)
        && has_skill_with_prop(p, prop::INFLICTS_CONFUSION)
        && !has_skill_with_prop(p, prop::CANCELS_INFLICTS_CONFUSION)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if e.phase & PH_TARGET_GIVEN != 0 {
        return Flow::Unported;
    }
    let pos = &ctx.pos;
    let defender = pos.g.defender;
    let defender_state = if defender == NO_SLOT { PState(0) } else { pos.board.state(defender).unwrap_or(PState(0)) };
    if defender == NO_SLOT || !defender_state.has_tacklezones() {
        e.phase = (e.phase & !PH_USING_MASK) | PH_NOT_USING;
    }
    match e.phase & PH_USING_MASK {
        PH_NOT_ASKED => {
            let defender_has_trickster = pos.players[defender as usize].has_prop(prop::CAN_MOVE_BEFORE_BEING_BLOCKED);
            let attacker = pos.acting.slot;
            let attacker_cancels = attacker != NO_SLOT
                && has_skill_with_prop(&pos.players[attacker as usize], prop::CANCELS_CAN_MOVE_BEFORE_BEING_BLOCKED);
            let replaces_block = e.p[KINDS] != 0;
            let trigger = e.p[TRIGGER] as i32;
            if defender_has_trickster
                && (trigger != trickster_trigger::HYPNOTIC_GAZE || is_gaze_attempted(pos))
                && (trigger != trickster_trigger::BLOCK || replaces_block || !attacker_cancels)
            {
                // The eligible squares and the offer to the defender's coach.
                return Flow::Unported;
            }
            Flow::Next
        }
        PH_NOT_USING => Flow::Next,
        _ => Flow::Unported,
    }
}

fn set_bit(e: &mut Entry, bit: u8, v: i32) {
    if v != 0 {
        e.phase |= bit;
    } else {
        e.phase &= !bit;
    }
}

fn set_kind(e: &mut Entry, bit: i16, v: i32) {
    if v != 0 {
        e.p[KINDS] |= bit;
    } else {
        e.p[KINDS] &= !bit;
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingStab => set_kind(e, K_STAB, p.v),
        ParamKey::UsingChainsaw => set_kind(e, K_CHAINSAW, p.v),
        ParamKey::UsingVomit => set_kind(e, K_VOMIT, p.v),
        ParamKey::UsingBreatheFire => set_kind(e, K_BREATHE_FIRE, p.v),
        ParamKey::UsingChomp => set_kind(e, K_CHOMP, p.v),
        // OLD_DEFENDER_STATE: stored; read only after the skill was used, which is unported.
        ParamKey::OldDefenderState => match crate::steps::block_ball_and_chain::state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        _ => {}
    }
    Recv::Pass
}

/// `init_parameter`: TRICKSTER_TRIGGER and TARGET_PLAYER_ID only, and only at build time.
pub fn init_param(e: &mut Entry, p: &Param) {
    match p.key {
        ParamKey::TricksterTrigger => e.p[TRIGGER] = p.v as i16,
        ParamKey::TargetPlayerId => set_bit(e, PH_TARGET_GIVEN, (p.v != NO_PLAYER as i32) as i32),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{BIT_ACTIVE, BIT_CONFUSED, PRONE, STANDING};
    use crate::state::SkillSet;

    const ATT: u8 = 1;
    const DEF: u8 = 40;

    fn player(skills: &[SkillId]) -> PlayerData {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY)
    }

    fn game(action: PlayerAction, attacker: &[SkillId], defender: &[SkillId]) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.players[ATT as usize] = player(attacker);
        pos.players[DEF as usize] = player(defender);
        pos.acting.slot = ATT;
        pos.acting.action = Some(action);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_state(DEF, PState(STANDING));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry(trigger: i32) -> Entry {
        let mut e = Entry::new(StepId::Trickster);
        init_param(&mut e, &Param { key: ParamKey::TricksterTrigger, v: trigger });
        e
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        start(ctx, e, &mut Box::new(Fx::new()))
    }

    /// No defender, or one without tackle zones: not used, next step.
    #[test]
    fn no_defender_with_tackle_zones_is_the_next_step() {
        let mut ctx = game(PlayerAction::Block, &[], &[SkillId::Trickster]);
        ctx.pos.g.defender = NO_SLOT;
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_USING);
        for state in [PState(PRONE), PState(STANDING | BIT_CONFUSED)] {
            let mut ctx = game(PlayerAction::Block, &[], &[SkillId::Trickster]);
            ctx.pos.board.set_state(DEF, state);
            assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::BLOCK)), Flow::Next);
        }
    }

    /// A defender without the skill: next step, nothing decided.
    #[test]
    fn a_defender_without_the_skill_is_the_next_step() {
        let mut ctx = game(PlayerAction::Block, &[], &[]);
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.phase & PH_USING_MASK, PH_NOT_ASKED);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
    }

    /// The Move sequence's trigger: a Trickster defender is asked only when a gaze is
    /// attempted.
    #[test]
    fn the_gaze_trigger_needs_a_gaze_attempt() {
        let mut ctx = game(PlayerAction::Move, &[SkillId::HypnoticGaze], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
        // A GAZE by a player without the gaze skill is no attempt.
        let mut ctx = game(PlayerAction::Gaze, &[], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
        let mut ctx = game(PlayerAction::Gaze, &[SkillId::HypnoticGaze], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Unported);
    }

    /// A block against a Trickster defender is the offer (unported); a new entry's trigger is
    /// BLOCK.
    #[test]
    fn the_offer_is_unported() {
        let mut ctx = game(PlayerAction::Block, &[], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::Trickster)), Flow::Unported);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::STAR_PLAYER_RULE)), Flow::Unported);
    }

    /// The attacker's cancelling skill stops the offer of a plain block, not of a block kind
    /// that replaces the block.
    #[test]
    fn a_cancelling_attacker_is_not_asked_on_a_plain_block() {
        let cancelling = SkillId::ALL
            .iter()
            .copied()
            .find(|s| skill_props(*s).has(prop::CANCELS_CAN_MOVE_BEFORE_BEING_BLOCKED));
        let Some(skill) = cancelling else { return };
        let mut ctx = game(PlayerAction::Block, &[skill], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::BLOCK)), Flow::Next);
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Pass);
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 0 }), Recv::Pass);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
    }

    /// The answers a waiting step would hold, and a step built for a target player.
    #[test]
    fn the_stored_answers_decide() {
        let mut ctx = game(PlayerAction::Block, &[], &[SkillId::Trickster]);
        let mut e = entry(trickster_trigger::BLOCK);
        e.phase = PH_NOT_USING;
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        e.phase = PH_USING;
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
        let mut ctx = game(PlayerAction::Block, &[], &[]);
        let mut e = entry(trickster_trigger::BLOCK);
        init_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: NO_PLAYER as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        init_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: DEF as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Unported);
    }

    /// `set_parameter` takes the five block kinds; `init_parameter` the trigger and the
    /// target, which a later publish cannot change.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Trickster);
        for (key, bit) in [
            (ParamKey::UsingStab, K_STAB),
            (ParamKey::UsingChainsaw, K_CHAINSAW),
            (ParamKey::UsingVomit, K_VOMIT),
            (ParamKey::UsingBreatheFire, K_BREATHE_FIRE),
            (ParamKey::UsingChomp, K_CHOMP),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(e.p[KINDS] & bit, bit);
        }
        let before = e;
        for key in [ParamKey::TricksterTrigger, ParamKey::TargetPlayerId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
        // OLD_DEFENDER_STATE is stored as the engine step stores it (`set_parameter`, :192).
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[OLD_DEFENDER_STATE], crate::steps::block_ball_and_chain::state_word(0x101).unwrap());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x8_0000 }), Recv::Unknown);
        e.p[OLD_DEFENDER_STATE] = 0;
        init_param(&mut e, &Param { key: ParamKey::UsingStab, v: 0 });
        assert_eq!(e, before);
        init_param(&mut e, &Param { key: ParamKey::TricksterTrigger, v: trickster_trigger::HYPNOTIC_GAZE });
        assert_eq!(e.p[TRIGGER] as i32, trickster_trigger::HYPNOTIC_GAZE);
    }
}
