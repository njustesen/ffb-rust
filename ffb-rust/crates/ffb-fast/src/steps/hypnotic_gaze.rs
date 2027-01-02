//! bb2025 `StepHypnoticGaze`: `ffb-engine/src/step/bb2025/move_/step_hypnotic_gaze.rs`, in full.
//!
//! 1. No gaze (the action is not GAZE, no defender, or the defender is not an opponent): the
//!    defender is cleared and the next step runs.
//! 2. The re-roll answer (`reroll::answered`, the re-rolled action HYPNOTIC_GAZE): declined, or a
//!    source that does not work, is no gaze; a source that works is a gaze. On the first pass:
//!    a gaze when the player has a skill with `inflictsConfusion` and none that cancels it.
//! 3. The gaze: the skill with `inflictsConfusion` (Hypnotic Gaze) is marked used; one d6,
//!    3 or more (`is_skill_roll_successful`). A success confuses the defender (unless he is
//!    already). A failed first roll raises the re-roll offer (`reroll::ask`: Mesmerising Dance
//!    unused, a single-die skill, the team re-roll or the mascot); the step waits with the
//!    team re-roll as its source.
//! 4. The end: the defender is cleared, END_PLAYER_ACTION is published, the end label.
//!
//! `handle_command`: a declined offer clears the source; `UseSkill` sets the re-rolled action
//! and, when the skill is used, the source the skill registers for HYPNOTIC_GAZE (Mesmerising
//! Dance), else none; every command then runs the step again.
//!
//! Unported: an offer `reroll::offer` does not decide, a source `reroll::use_source` does not
//! decide, and `UseSkill` with the bb2020 Mesmerizing Dance (its source has no code).
//!
//! Payload: the label to go to at the end, the re-roll state ([`RR`], `reroll` convention,
//! shift 0).

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::reroll::{self, action, source, Answered, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::PlayerData;
use crate::steps::Field;

pub const GOTO_ON_END: usize = 0;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::label("gotoLabelOnEnd", GOTO_ON_END), reroll::action_field(RR, 0), reroll::source_field(RR, 0)];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `AgilityMechanic::minimum_roll_hypnotic_gaze` (bb2025): a flat 3, no modifiers.
const MINIMUM_ROLL: i32 = 3;

/// A skill of the player has the property (`skill_id_with_property(..).is_some()`,
/// `has_skill_to_cancel_property_in`): temporary property grants do not count.
fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
    p.has_prop(want) && SkillId::ALL.iter().any(|s| p.has_skill(*s) && skill_props(*s).has(want))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let defender = ctx.pos.g.defender;
    let do_gaze = ctx.pos.acting.action == Some(PlayerAction::Gaze)
        && defender != NO_SLOT
        && is_home_slot(defender) != ctx.pos.g.home_playing;
    if !do_gaze {
        ctx.pos.g.defender = NO_SLOT;
        return Flow::Next;
    }
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        // (a) The action GAZE is the acting player's.
        debug_assert!(false, "a gaze without an acting player");
        return Flow::Unported;
    }
    let mut re_rolled = false;
    let gaze = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::HYPNOTIC_GAZE) {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            false
        }
        Answered::ReRoll => {
            re_rolled = true;
            true
        }
        Answered::First => {
            let p = &ctx.pos.players[slot as usize];
            has_skill_with_prop(p, prop::INFLICTS_CONFUSION) && !has_skill_with_prop(p, prop::CANCELS_INFLICTS_CONFUSION)
        }
    };
    if gaze {
        // The skill with `inflictsConfusion`: Hypnotic Gaze is the only one.
        if ctx.pos.players[slot as usize].has_skill(SkillId::HypnoticGaze) {
            reroll::mark_skill_used(&mut ctx.pos, slot, SkillId::HypnoticGaze);
        }
        let roll = ctx.dice.d6(RollKind::Other);
        // `ReportHypnoticGazeRoll(acting, successful, roll, 3, reRolled, defender)`, no
        // modifiers in bb2025.
        if D::RECORDS {
            use crate::report::{Rep, SkillRollId};
            let ok = reroll::skill_roll_successful(roll, MINIMUM_ROLL);
            ctx.dice.report(Rep::SkillRoll { id: SkillRollId::HypnoticGaze, slot, ok, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: defender });
        }
        if reroll::skill_roll_successful(roll, MINIMUM_ROLL) {
            if let Some(state) = ctx.pos.board.state(defender) {
                if !state.is_confused() {
                    ctx.pos.board.set_state(defender, state.change_confused(true));
                }
            }
        } else {
            match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::HYPNOTIC_GAZE) {
                Offer::Asked => return Flow::Continue,
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
    }
    ctx.pos.g.defender = NO_SLOT;
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
}

/// `handle_command`: a declined offer clears the source, a skill answer sets the re-rolled action
/// and its source; then `execute_step`, whatever the command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        act::USE_SKILL => {
            let src = if a.a == 0 || a.b < 0 || a.b as usize >= SkillId::COUNT {
                source::NONE
            } else {
                match SkillId::ALL[a.b as usize] {
                    SkillId::MesmerisingDance => source::MESMERISING_DANCE,
                    SkillId::MesmerizingDance => return Flow::Unported,
                    _ => source::NONE,
                }
            };
            reroll::set_action(&mut e.p[RR], 0, action::HYPNOTIC_GAZE);
            reroll::set_source(&mut e.p[RR], 0, src);
        }
        _ => {}
    }
    start(ctx, e, fx)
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
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 1;
    const MATE: u8 = 2;
    const OPP: u8 = 40;

    fn position(action: PlayerAction, defender: u8, skills: &[SkillId]) -> Position {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[ATT as usize] = PlayerData::new([6, 4, 2, 3, 9], set, PropSet::EMPTY);
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(OPP, Coord::new(6, 5));
        pos.board.set_state(OPP, PState(STANDING));
        pos.acting.slot = ATT;
        pos.acting.action = Some(action);
        pos.g.defender = defender;
        pos
    }

    fn game(action: PlayerAction, defender: u8, skills: &[SkillId]) -> Ctx<SeededDice> {
        Ctx { pos: position(action, defender, skills), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        Entry::new(StepId::HypnoticGaze).with(GOTO_ON_END, Label::END_MOVING as i16)
    }

    fn run(ctx: &mut Ctx<SeededDice>) -> Flow {
        let before = ctx.dice.calls;
        let flow = start(ctx, &mut entry(), &mut Box::new(Fx::new()));
        assert_eq!(ctx.dice.calls, before, "these paths draw no die");
        flow
    }

    /// Dice in the order they are asked for.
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

    fn fixed(rolls: &'static [i32], skills: &[SkillId], rerolls: i8) -> Ctx<Fixed> {
        let mut pos = position(PlayerAction::Gaze, OPP, skills);
        pos.g.home_playing = true;
        pos.turn[0].rerolls = rerolls;
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn ended(fx: &Fx) -> bool {
        fx.published(0) == Some(Param { key: ParamKey::EndPlayerAction, v: 1 }) && fx.published(1).is_none()
    }

    /// step_hypnotic_gaze.rs `non_gaze_action_returns_next_step`, `no_action_returns_next_step`,
    /// `gaze_no_defender_returns_next_step`: the defender is cleared.
    #[test]
    fn no_gaze_clears_the_defender_and_goes_on() {
        let mut ctx = game(PlayerAction::Move, OPP, &[SkillId::HypnoticGaze]);
        assert_eq!(run(&mut ctx), Flow::Next);
        assert_eq!(ctx.pos.g.defender, NO_SLOT);
        let mut ctx = game(PlayerAction::Move, OPP, &[SkillId::HypnoticGaze]);
        ctx.pos.acting.action = None;
        assert_eq!(run(&mut ctx), Flow::Next);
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

    /// `gaze_with_defender_clears_defender_and_goes_to_end_label` (a player without the skill)
    /// and `a_cancelled_gaze_rolls_nothing` (Ball and Chain cancels `inflictsConfusion`): no
    /// roll, the defender is cleared, END_PLAYER_ACTION, the end label.
    #[test]
    fn a_gaze_without_a_usable_skill_ends_the_action() {
        for skills in [&[][..], &[SkillId::HypnoticGaze, SkillId::BallAndChain][..]] {
            let mut ctx = game(PlayerAction::Gaze, OPP, skills);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut ctx, &mut entry(), &mut fx), Flow::Goto(Label::END_MOVING));
            assert_eq!((ctx.pos.g.defender, ctx.dice.calls), (NO_SLOT, 0));
            assert!(ended(&fx));
        }
    }

    /// `successful_gaze_sets_defender_confused`, `gaze_marks_hypnotic_gaze_skill_used`: a roll of
    /// 3 confuses the defender and marks the skill in the activation's set.
    #[test]
    fn a_successful_gaze_confuses_the_defender() {
        let mut c = fixed(&[3], &[SkillId::HypnoticGaze], 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::END_MOVING));
        assert!(c.pos.board.state(OPP).unwrap().is_confused());
        assert!(c.pos.acting.used_skills.has(SkillId::HypnoticGaze));
        assert_eq!((c.dice.1, c.pos.g.defender, c.pos.turn[0].rerolls), (1, NO_SLOT, 1));
        assert!(ended(&fx));
    }

    /// A failed roll with nothing to offer ends the action; with a team re-roll the step waits
    /// with the re-roll state recorded; the accept spends it and rolls again; the decline rolls
    /// nothing and ends the action.
    #[test]
    fn a_failed_gaze_and_its_re_roll() {
        let mut c = fixed(&[2], &[SkillId::HypnoticGaze], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::END_MOVING));
        assert!(!c.pos.board.state(OPP).unwrap().is_confused());
        assert!(ended(&fx));

        let mut c = fixed(&[1, 4], &[SkillId::HypnoticGaze], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::HYPNOTIC_GAZE, source::TEAM));
        assert_eq!(c.pos.g.defender, OPP);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
        assert!(c.pos.board.state(OPP).unwrap().is_confused());

        let mut c = fixed(&[1], &[SkillId::HypnoticGaze], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1, c.pos.g.defender), (1, 1, NO_SLOT));
        assert!(ended(&fx));
    }

    /// `mesmerising_dance_re_rolls_the_gaze_without_a_team_re_roll`: the offer answered with
    /// Mesmerising Dance re-rolls with the skill (marked used), no team re-roll spent; the skill
    /// alone raises the offer with an empty bank; declined through the skill answer, no gaze.
    #[test]
    fn mesmerising_dance_re_rolls_the_gaze() {
        let skills = &[SkillId::HypnoticGaze, SkillId::MesmerisingDance][..];
        let mut c = fixed(&[1, 5], skills, 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let use_dance = Action::new(act::USE_SKILL, 1, SkillId::MesmerisingDance as i16);
        assert_eq!(command(&mut c, &mut e, &use_dance, &mut Box::new(Fx::new())), Flow::Goto(Label::END_MOVING));
        assert_eq!(c.pos.turn[0].rerolls, 1, "no team re-roll spent");
        assert!(c.pos.used[ATT as usize].has(SkillId::MesmerisingDance));
        assert!(c.pos.board.state(OPP).unwrap().is_confused());

        let mut c = fixed(&[1], skills, 0);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let decline = Action::new(act::USE_SKILL, 0, SkillId::MesmerisingDance as i16);
        assert_eq!(command(&mut c, &mut e, &decline, &mut Box::new(Fx::new())), Flow::Goto(Label::END_MOVING));
        assert_eq!(c.dice.1, 1);
        assert!(!c.pos.used[ATT as usize].has(SkillId::MesmerisingDance));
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
