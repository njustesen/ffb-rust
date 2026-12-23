//! bb2025 `StepHypnoticGaze`: `ffb-engine/src/step/bb2025/move_/step_hypnotic_gaze.rs`.
//!
//! Ported: no gaze (the action is not GAZE, no defender, or the defender is not an opponent):
//! the defender is cleared and the next step runs; a GAZE by a player without a usable gaze
//! skill: the defender is cleared and the action ends at the end label. The gaze roll with its
//! re-roll is unported.
//!
//! Payload: the label to go to at the end. The re-roll fields are not held, so the step is
//! always on its first roll.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::PlayerData;
use crate::steps::Field;

pub const GOTO_ON_END: usize = 0;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnEnd", GOTO_ON_END)];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// A skill of the player has the property (`skill_id_with_property(..).is_some()`,
/// `has_skill_to_cancel_property_in`): temporary property grants do not count.
fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
    p.has_prop(want) && SkillId::ALL.iter().any(|s| p.has_skill(*s) && skill_props(*s).has(want))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let defender = pos.g.defender;
    let do_gaze = pos.acting.action == Some(PlayerAction::Gaze)
        && defender != NO_SLOT
        && is_home_slot(defender) != pos.g.home_playing;
    if !do_gaze {
        pos.g.defender = NO_SLOT;
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    let can_gaze = slot != NO_SLOT && {
        let p = &pos.players[slot as usize];
        has_skill_with_prop(p, prop::INFLICTS_CONFUSION) && !has_skill_with_prop(p, prop::CANCELS_INFLICTS_CONFUSION)
    };
    if can_gaze {
        // The gaze roll.
        return Flow::Unported;
    }
    pos.g.defender = NO_SLOT;
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnEnd {
        e.p[GOTO_ON_END] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 1;
    const MATE: u8 = 2;
    const OPP: u8 = 40;

    fn game(action: PlayerAction, defender: u8, skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[ATT as usize] = PlayerData::new([6, 4, 2, 3, 9], set, SkillSet::EMPTY, PropSet::EMPTY);
        pos.acting.slot = ATT;
        pos.acting.action = Some(action);
        pos.g.defender = defender;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(ctx: &mut Ctx<SeededDice>) -> Flow {
        let before = ctx.dice.calls;
        let mut e = Entry::new(StepId::HypnoticGaze).with(GOTO_ON_END, Label::END_MOVING as i16);
        let flow = start(ctx, &mut e, &mut Box::new(Fx::new()));
        assert_eq!(ctx.dice.calls, before, "the ported paths draw no die");
        flow
    }

    /// step_hypnotic_gaze.rs `non_gaze_action_returns_next_step`: the defender is cleared.
    #[test]
    fn no_gaze_clears_the_defender_and_goes_on() {
        let mut ctx = game(PlayerAction::Move, OPP, &[SkillId::HypnoticGaze]);
        assert_eq!(run(&mut ctx), Flow::Next);
        assert_eq!(ctx.pos.g.defender, NO_SLOT);
        // A GAZE without a defender, or at a team-mate.
        assert_eq!(run(&mut game(PlayerAction::Gaze, NO_SLOT, &[SkillId::HypnoticGaze])), Flow::Next);
        let mut ctx = game(PlayerAction::Gaze, MATE, &[SkillId::HypnoticGaze]);
        assert_eq!(run(&mut ctx), Flow::Next);
        assert_eq!(ctx.pos.g.defender, NO_SLOT);
        // The away team playing: a home player is the opponent, slot 40's team-mate is not.
        let mut ctx = game(PlayerAction::Gaze, OPP, &[SkillId::HypnoticGaze]);
        ctx.pos.g.home_playing = false;
        assert_eq!(run(&mut ctx), Flow::Next);
    }

    /// A GAZE by a player without the skill ends the action at the end label.
    #[test]
    fn a_gaze_without_the_skill_ends_the_action() {
        let mut ctx = game(PlayerAction::Gaze, OPP, &[]);
        assert_eq!(run(&mut ctx), Flow::Goto(Label::END_MOVING));
        assert_eq!(ctx.pos.g.defender, NO_SLOT);
    }

    /// The gaze roll is unported; the defender stays.
    #[test]
    fn the_gaze_roll_is_unported() {
        let mut ctx = game(PlayerAction::Gaze, OPP, &[SkillId::HypnoticGaze]);
        assert_eq!(run(&mut ctx), Flow::Unported);
        assert_eq!(ctx.pos.g.defender, OPP);
    }

    #[test]
    fn the_end_label_is_stored() {
        let mut e = Entry::new(StepId::HypnoticGaze);
        let p = Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_MOVING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_END], Label::END_MOVING as i16);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
