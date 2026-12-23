//! `StepFoulAppearance` (mixed, bb2020 + bb2025) with the bb2025 `FoulAppearanceBehaviour`
//! hook: `ffb-engine/src/step/mixed/step_foul_appearance.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/foul_appearance_behaviour.rs` (`execute`).
//!
//! Ported: every condition that decides whether the roll is made (the defender, the action
//! gate, the defender's skill, the attacker's cancelling skill). The roll itself with its
//! re-roll and its failure is unported.
//!
//! With a target selection its selected player is the defender, whatever the action; without
//! one the game's defender behind the action gate.
//!
//! Payload: the label to go to on failure. The re-roll fields are not held.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::PlayerData;
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE)];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// A skill of the player has the property (`has_skill_to_cancel_property_in`,
/// `skill_id_with_property(..).is_some()`): temporary property grants do not count.
fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
    p.has_prop(want) && SkillId::ALL.iter().any(|s| p.has_skill(*s) && skill_props(*s).has(want))
}

/// `is_block_action() || is_blitzing() || is_kicking_downed()`.
fn action_can_block(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Block
            | PlayerAction::ViciousVines
            | PlayerAction::BreatheFire
            | PlayerAction::Chainsaw
            | PlayerAction::Stab
            | PlayerAction::ProjectileVomit
            | PlayerAction::Chomp
            | PlayerAction::Blitz
            | PlayerAction::BlitzSelect
            | PlayerAction::BlitzMove
            | PlayerAction::PutridRegurgitationMove
            | PlayerAction::KickEmBlitz
            | PlayerAction::KickEmBlock
    )
}

/// `start` (`execute_step` → `foul_appearance_behaviour::execute`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    // A target selection is the only source while it exists, even without a selected player.
    let (defender, from_target) = match pos.target {
        Some(t) => (t.selected, true),
        None => (pos.g.defender, false),
    };
    let action = pos.acting.action;
    let can_block = action.is_some_and(action_can_block);
    // An opposing defender under any other action (a shadower, a gaze victim).
    let shadower_defender =
        !can_block && action.is_some() && defender != NO_SLOT && is_home_slot(defender) != pos.g.home_playing;
    let move_defender = action == Some(PlayerAction::Move);
    if !from_target && !can_block && !shadower_defender && !move_defender {
        return Flow::Next;
    }
    let defender_has_fa = defender != NO_SLOT && pos.players[defender as usize].has_skill(SkillId::FoulAppearance);
    let attacker = pos.acting.slot;
    let attacker_cancels = attacker != NO_SLOT
        && has_skill_with_prop(&pos.players[attacker as usize], prop::CANCELS_FORCE_ROLL_BEFORE_BEING_BLOCKED);
    if !defender_has_fa || attacker_cancels {
        return Flow::Next;
    }
    // The Foul Appearance roll.
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 1;
    const MATE: u8 = 2;
    const OPP: u8 = 40;

    fn player(skills: &[SkillId]) -> PlayerData {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        PlayerData::new([6, 3, 3, 4, 8], set, SkillSet::EMPTY, PropSet::EMPTY)
    }

    fn game(action: PlayerAction, defender: u8) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.players[ATT as usize] = player(&[]);
        pos.players[MATE as usize] = player(&[SkillId::FoulAppearance]);
        pos.players[OPP as usize] = player(&[SkillId::FoulAppearance]);
        pos.acting.slot = ATT;
        pos.acting.action = Some(action);
        pos.g.defender = defender;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(ctx: &mut Ctx<SeededDice>) -> Flow {
        let before = ctx.dice.calls;
        let flow = start(ctx, &mut Entry::new(StepId::FoulAppearance), &mut Box::new(Fx::new()));
        assert_eq!(ctx.dice.calls, before, "the ported paths draw no die");
        flow
    }

    /// foul_appearance_behaviour.rs `execute`: with a target selection its selected player is
    /// the defender, whatever the action and whoever the game's defender is.
    #[test]
    fn a_target_selection_names_the_defender() {
        use crate::state::{ts, TargetSel};
        // The game's defender has the skill, the selected player has not: no roll.
        let mut c = game(PlayerAction::Blitz, OPP);
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: OPP + 1, ..TargetSel::NEW });
        assert_eq!(run(&mut c), Flow::Next);
        // No selected player: no roll.
        c.pos.target = Some(TargetSel { status: ts::SKIPPED, ..TargetSel::NEW });
        assert_eq!(run(&mut c), Flow::Next);
        // The selected player has the skill, under an action that cannot block.
        let mut c = game(PlayerAction::PassMove, NO_SLOT);
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: OPP, ..TargetSel::NEW });
        assert_eq!(run(&mut c), Flow::Unported);
    }

    /// step_foul_appearance.rs `no_defender_returns_next_step`,
    /// `defender_without_foul_appearance_returns_next`.
    #[test]
    fn no_defender_or_no_skill_is_the_next_step() {
        assert_eq!(run(&mut game(PlayerAction::Block, NO_SLOT)), Flow::Next);
        assert_eq!(run(&mut game(PlayerAction::Move, NO_SLOT)), Flow::Next);
        let mut ctx = game(PlayerAction::Block, OPP);
        ctx.pos.players[OPP as usize] = player(&[]);
        assert_eq!(run(&mut ctx), Flow::Next);
    }

    /// step_foul_appearance.rs `pass_move_does_not_roll_foul_appearance_against_its_receiver`:
    /// a team-mate under an action that cannot block is no defender.
    #[test]
    fn a_pass_move_does_not_roll_against_its_receiver() {
        assert_eq!(run(&mut game(PlayerAction::PassMove, MATE)), Flow::Next);
    }

    /// The roll is due (and unported): a block or blitz against the skill,
    /// `move_rolls_foul_appearance_against_a_lashed_out_team_mate`, and an opposing defender
    /// under any other action (a shadower).
    #[test]
    fn the_roll_is_unported() {
        assert_eq!(run(&mut game(PlayerAction::Block, OPP)), Flow::Unported);
        assert_eq!(run(&mut game(PlayerAction::BlitzMove, OPP)), Flow::Unported);
        assert_eq!(run(&mut game(PlayerAction::Move, MATE)), Flow::Unported);
        assert_eq!(run(&mut game(PlayerAction::PassMove, OPP)), Flow::Unported);
        assert_eq!(run(&mut game(PlayerAction::FoulMove, OPP)), Flow::Unported);
    }

    /// Without an action only the block gate could open, and it does not.
    #[test]
    fn no_action_is_the_next_step() {
        let mut ctx = game(PlayerAction::Move, OPP);
        ctx.pos.acting.action = None;
        assert_eq!(run(&mut ctx), Flow::Next);
    }

    /// An attacker with a skill that cancels the property rolls nothing.
    #[test]
    fn a_cancelling_attacker_is_the_next_step() {
        let cancelling = SkillId::ALL
            .iter()
            .copied()
            .find(|s| skill_props(*s).has(prop::CANCELS_FORCE_ROLL_BEFORE_BEING_BLOCKED));
        let Some(skill) = cancelling else { return };
        let mut ctx = game(PlayerAction::Block, OPP);
        ctx.pos.players[ATT as usize] = player(&[skill]);
        assert_eq!(run(&mut ctx), Flow::Next);
    }

    #[test]
    fn the_failure_label_is_stored() {
        let mut e = Entry::new(StepId::FoulAppearance);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_MOVING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_MOVING as i16);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
