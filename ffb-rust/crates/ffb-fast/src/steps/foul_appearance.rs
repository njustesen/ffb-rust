//! `StepFoulAppearance` (mixed, bb2020 + bb2025) with the bb2025 `FoulAppearanceBehaviour`
//! hook: `ffb-engine/src/step/mixed/step_foul_appearance.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/foul_appearance_behaviour.rs` (`execute`).
//!
//! Ported: every condition that decides whether the roll is made (the defender, the action
//! gate, the defender's skill, the attacker's cancelling skill), the roll (one d6, 2+; a
//! success commits the target selection) and the failed roll (`fail`).
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits ([`Flow::Continue`]) with
//! the re-rolled action FOUL_APPEARANCE and the team re-roll as source; a decline clears the
//! source and the roll stands failed; an accept uses the source (the team re-roll, with the
//! Loner roll) and, when that works, rolls again; the second roll is final.
//!
//! With a target selection its selected player is the defender, whatever the action; without
//! one the game's defender behind the action gate.
//!
//! Unported: a failed first roll whose offer `reroll::offer` does not decide, a command other
//! than the two answers.
//!
//! Payload: the label to go to on failure; the re-roll state ([`RR`]). The engine step's `roll`
//! is not in its JSON and is 0 whenever the step runs again.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, td, PlayerData, Position};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE), reroll::action_field(RR, 0), reroll::source_field(RR, 0)];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// A skill of the player has the property (`has_skill_to_cancel_property_in`,
/// `skill_id_with_property(..).is_some()`): temporary property grants do not count.
pub(crate) fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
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
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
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
    let pos = &mut ctx.pos;
    let re_rolled = match reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::FOUL_APPEARANCE) {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            return fail(pos, e, fx);
        }
        Answered::ReRoll => true,
        Answered::First => false,
    };
    // The Foul Appearance roll: one d6, `minimum_roll_resisting_foul_appearance` = 2.
    let roll = ctx.dice.d6(RollKind::Other);
    let ok = reroll::skill_roll_successful(roll, 2);
    // `ReportFoulAppearanceRoll(attacker, mayBlock, roll, 2, reRolled, null)`.
    if D::RECORDS {
        let mods = crate::report::dauntless_mod::of(0, NO_SLOT);
        ctx.dice.report(crate::report::Rep::Roll { id: crate::report::RollId::FoulAppearance, slot: attacker, ok, roll: roll as i8, minimum: 2, re_rolled, mods });
    }
    let pos = &mut ctx.pos;
    if ok {
        // `step.commitTargetSelection()`
        pos.commit_target();
        return Flow::Next;
    }
    // No skill registers a re-roll source for the action: the offer, or the failure.
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[RR], 0, action::FOUL_APPEARANCE) {
        Offer::Asked => Flow::Continue,
        o => {
            debug_assert!(o == Offer::None, "reroll::ask is total since m37");
            fail(pos, e, fx)
        }
    }
}

/// `fail_fa` of bb2025 with JUMP_UP_BEFORE_FOUL_APPEARANCE on (no stand-up is taken back): the
/// player has blocked, the turn has started, the target selection failed (a blitzer's blitz is
/// used), the game has no defender; the failure label, and END_PLAYER_ACTION for a gaze, a
/// block action or a blitz.
fn fail(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    let action = pos.acting.action;
    pos.acting.set_flag(ap::HAS_BLOCKED, true);
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    let blitzing = matches!(
        action,
        Some(
            PlayerAction::Blitz
                | PlayerAction::BlitzSelect
                | PlayerAction::BlitzMove
                | PlayerAction::PutridRegurgitationMove
                | PlayerAction::KickEmBlitz
        )
    );
    if pos.target.is_some() {
        pos.fail_target();
        if blitzing {
            pos.set_blitz_used(true);
        }
    }
    let end_action = blitzing
        || matches!(
            action,
            Some(
                PlayerAction::Gaze
                    | PlayerAction::GazeMove
                    | PlayerAction::GazeSelect
                    | PlayerAction::Block
                    | PlayerAction::ViciousVines
                    | PlayerAction::BreatheFire
                    | PlayerAction::Chainsaw
                    | PlayerAction::Stab
                    | PlayerAction::ProjectileVomit
                    | PlayerAction::Chomp
            )
        );
    pos.g.defender = NO_SLOT;
    if end_action {
        fx.publish(ParamKey::EndPlayerAction, 1);
    }
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `handle_command`: a declined offer clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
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
        PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY)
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
        let mut c = rolls(c.pos, &[4]);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        assert!(c.pos.target.is_some_and(|t| t.committed), "a passed roll commits the target");
    }

    /// The dice of a test: the listed rolls, in order.
    struct Fixed {
        rolls: &'static [i32],
        n: usize,
    }

    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            let r = self.rolls[self.n];
            self.n += 1;
            r
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.n as u64
        }
    }

    fn rolls(pos: Position, rolls: &'static [i32]) -> Ctx<Fixed> {
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::FoulAppearance);
        e.p[GOTO_ON_FAILURE] = Label::END_BLOCKING as i16;
        e
    }

    /// foul_appearance_behaviour.rs `execute`: a block or blitz against the skill, a mover
    /// against a lashed-out team-mate and against an opposing defender (a shadower) roll one
    /// d6; 2+ is the next step.
    #[test]
    fn the_roll_is_made_and_two_or_more_passes() {
        for (action, defender) in [
            (PlayerAction::Block, OPP),
            (PlayerAction::BlitzMove, OPP),
            (PlayerAction::Move, MATE),
            (PlayerAction::PassMove, OPP),
            (PlayerAction::FoulMove, OPP),
        ] {
            let mut c = rolls(game(action, defender).pos, &[2]);
            assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next, "{action:?}");
            assert_eq!(c.dice.n, 1);
            assert_eq!(c.pos.g.defender, defender);
        }
    }

    /// `fail_fa`: a failed roll with no re-roll to offer. The player has blocked, the turn has
    /// started, the defender is cleared, the failure label; END_PLAYER_ACTION for a block or a
    /// blitz, not for a mover
    /// (`a_foul_move_mover_rolls_foul_appearance_against_the_shadower_defender`).
    #[test]
    fn a_failed_roll_without_an_offer_goes_to_the_failure_label() {
        use crate::state::{ts, TargetSel};
        for (action, ends) in [(PlayerAction::Block, true), (PlayerAction::Blitz, true), (PlayerAction::FoulMove, false)] {
            let mut c = rolls(game(action, OPP).pos, &[1]);
            c.pos.target = (action == PlayerAction::Blitz).then_some(TargetSel { status: ts::SELECTED, selected: OPP, ..TargetSel::NEW });
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::END_BLOCKING), "{action:?}");
            assert!(c.pos.acting.flag(ap::HAS_BLOCKED));
            assert!(c.pos.turn[0].flag(td::TURN_STARTED));
            assert_eq!(c.pos.g.defender, NO_SLOT);
            let published = (0..8).any(|i| fx.published(i).is_some_and(|p| p.key == ParamKey::EndPlayerAction && p.v == 1));
            assert_eq!(published, ends, "{action:?}");
            if action == PlayerAction::Blitz {
                assert_eq!(c.pos.target.map(|t| t.status), Some(ts::FAILED));
                assert!(c.pos.turn[0].flag(td::BLITZ_USED));
                assert_eq!(c.pos.turn[0].blitzing, ATT);
            } else {
                assert!(!c.pos.turn[0].flag(td::BLITZ_USED));
            }
        }
    }

    /// engine: foul_appearance_behaviour.rs::a_failed_foul_appearance_reverts_the_stand_up_only_before_the_switch_in_bb2025
    /// (the bb2025 0909-on row): the stand-up is not taken back, the player stays standing.
    #[test]
    fn a_failed_foul_appearance_keeps_the_stand_up() {
        let mut c = rolls(game(PlayerAction::Block, OPP).pos, &[1]);
        c.pos.board.set_coord(ATT, crate::geom::Coord::new(5, 5));
        c.pos.board.set_state(ATT, crate::pstate::PState(crate::pstate::STANDING | crate::pstate::BIT_ACTIVE));
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Goto(Label::END_BLOCKING));
        assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(crate::pstate::STANDING));
    }

    /// A failed first roll with a team re-roll waits; a decline fails, an accept spends the
    /// re-roll and rolls again, and the second roll is final.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll_once() {
        use crate::rules::act;
        let offered = || {
            let mut pos = game(PlayerAction::Block, OPP).pos;
            pos.turn[0].rerolls = 2;
            pos
        };
        // Declined.
        let mut c = rolls(offered(), &[1]);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::FOUL_APPEARANCE);
        assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        assert!(!c.pos.acting.flag(ap::HAS_BLOCKED));
        let decline = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &decline, &mut Fx::new()), Flow::Goto(Label::END_BLOCKING));
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (1, 2));
        // Accepted, and passed.
        let mut c = rolls(offered(), &[1, 5]);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &accept, &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        // Accepted, and failed again: no second offer.
        let mut c = rolls(offered(), &[1, 1]);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &accept, &mut Fx::new()), Flow::Goto(Label::END_BLOCKING));
        assert!(c.pos.acting.flag(ap::HAS_BLOCKED));
        // Any other command is not handled.
        let mut c = rolls(offered(), &[1]);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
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
