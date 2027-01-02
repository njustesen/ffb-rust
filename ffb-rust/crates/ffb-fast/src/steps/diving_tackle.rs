//! `StepDivingTackle` (`ffb-engine/src/step/action/move_/step_diving_tackle.rs`) with the
//! bb2025 hook that is the whole step:
//! `ffb-engine/src/skill_behaviour/bb2025/diving_tackle_behaviour.rs`
//! (`execute_step_optional_dodge_modifiers`, then `finish`).
//!
//! Ported: the decision when nobody can dive (the defender is cleared, "not used" is
//! published); with an eligible diving tackler after a dodge roll the player choice (the step
//! waits) and its answer (`command`); and the tail for a decision made: not used goes on, used
//! goes to the success label.
//!
//! Unported: a command other than the agents' answer.
//!
//! Payload: the success label, from, to (`Coord::pack`, 0 = none), the dodge roll, using
//! diving tackle (1 = `Some(true)`). `Entry::phase`: [`BUILT`] when a sequence gave the success
//! label (nothing reads it), [`DECIDED`] when `using_diving_tackle` is `Some(..)` (the engine
//! writes the JSON key only then, so it loads from JSON too). Not held: break tackle, the
//! modifying skill and the selected modifier skills (this flow reads none of them).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::has_eligible_diving_tackler;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const FROM: usize = 1;
pub const TO: usize = 2;
pub const ROLL: usize = 3;
pub const USING: usize = 4;

pub const BUILT: u8 = 1;
pub const DECIDED: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::square("coordinateFrom", FROM),
    Field::square("coordinateTo", TO),
    Field::new("dodgeRoll", ROLL, FieldKind::Int, 0),
    // The engine writes the key only while it holds a value: `DECIDED` loads with it.
    Field::flag("usingDivingTackle", USING).written(DECIDED),
];
pub const UNSET: &[&str] = &["usingBreakTackle", "usingModifyingSkill", "selectedDodgeModifierSkills"];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let mut using = e.p[USING] != 0;
    if !using && e.phase & DECIDED == 0 {
        // `execute_step_optional_dodge_modifiers`
        pos.g.defender = NO_SLOT;
        if e.p[FROM] != 0 {
            let from = word_sq(e.p[FROM]);
            if pos.board.player_at(from) == NO_SLOT {
                let to = if e.p[TO] == 0 { from } else { word_sq(e.p[TO]) };
                if has_eligible_diving_tackler(pos, from, to) && e.p[ROLL] > 0 {
                    // The player choice: the step waits, still undecided.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, true);
                    }
                    return Flow::Continue;
                }
            }
        }
        e.phase |= DECIDED;
        using = false;
    }
    // `finish`
    fx.publish(ParamKey::UsingDivingTackle, using as i32);
    if using {
        // `ReportSkillUse(defender (the tackler), Diving Tackle, true, STOP_OPPONENT)`.
        if D::RECORDS {
            let slot = ctx.pos.g.defender;
            ctx.dice.report(crate::report::Rep::SkillUse { slot, skill: crate::enums::SkillId::DivingTackle, used: true, use_: crate::report::su::STOP_OPPONENT, null_skill: false });
        }
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8))
    } else {
        Flow::Next
    }
}

/// `handle_command`: the answer to the player choice. The step waits only while
/// `using_diving_tackle` is `None` (also an entry loaded from JSON: a waiting step is at its
/// question). The agents answer with `SelectPlayer`: a player dives and becomes the defender,
/// or nobody does (the empty id) and the defender is cleared; then `finish`. Any other command
/// (the engine would ask again) is unported.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if e.p[USING] != 0 || e.phase & DECIDED != 0 {
        return Flow::Unported;
    }
    match a.kind {
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
                return Flow::Unported;
            }
            e.p[USING] = 1;
            ctx.pos.g.defender = a.a as crate::board::Slot;
        }
        act::SELECT_NONE => ctx.pos.g.defender = NO_SLOT,
        _ => return Flow::Unported,
    }
    e.phase |= DECIDED;
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => {
            e.p[GOTO_ON_SUCCESS] = p.v as i16;
            e.phase |= BUILT;
        }
        ParamKey::CoordinateFrom | ParamKey::CoordinateTo => {
            e.p[if p.key == ParamKey::CoordinateFrom { FROM } else { TO }] = sq_word(Coord::unpack(p.v as i16));
        }
        ParamKey::DodgeRoll => e.p[ROLL] = p.v as i16,
        ParamKey::UsingDivingTackle => {
            e.p[USING] = (p.v != 0) as i16;
            e.phase |= DECIDED;
        }
        // (m37 round 4, class a) Never true in the fast core, as at MoveDodge
        // (`move_dodge::set_param`): only the modifier-skill answer no agent sends makes the
        // engine's MoveDodge publish them true. A debug assertion (off in the unit tests); the
        // value is ignored.
        ParamKey::UsingBreakTackle | ParamKey::UsingModifyingSkill | ParamKey::SelectedDodgeModifierSkills => {
            #[cfg(not(test))]
            debug_assert!(p.v == 0, "DivingTackle: {:?} true", p.key);
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, SkillId, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{opt, Position, SkillSet};

    /// A mover that stepped from (5,5) to (6,5), a Diving Tackle opponent at (4,5).
    fn ctx() -> Box<Ctx<SeededDice>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(6, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.board.set_coord(40, Coord::new(4, 5));
        c.pos.board.set_state(40, PState(STANDING));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::DivingTackle);
        c.pos.players[40].set_skills(skills);
        c
    }

    fn entry(roll: i32) -> Entry {
        let mut e = Entry::new(StepId::DivingTackle);
        let mut give = |key, v| assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        give(ParamKey::GotoLabelOnSuccess, Label::RETRY_DODGE as i32);
        give(ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32);
        give(ParamKey::CoordinateTo, Coord::new(6, 5).pack() as i32);
        give(ParamKey::DodgeRoll, roll);
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn no_dodge_roll_means_no_offer_and_the_defender_is_cleared() {
        let mut c = ctx();
        c.pos.g.defender = 41;
        let mut e = entry(0);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!((e.p[USING], e.phase), (0, BUILT | DECIDED));
    }

    #[test]
    fn an_eligible_tackler_after_a_roll_is_asked_for() {
        let mut c = ctx();
        c.pos.g.defender = 41;
        let mut e = entry(4);
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        // The defender is cleared before the question; the step stays undecided.
        assert_eq!((c.pos.g.defender, e.p[USING], e.phase), (NO_SLOT, 0, BUILT));
        // not eligible under the leaving-tackle-zone-only option when next to the target square
        let mut c = ctx();
        c.pos.board.set_coord(40, Coord::new(6, 4));
        assert_eq!(run(&mut c, &mut entry(4)), Flow::Continue);
        c.pos.g.options |= opt::DIVING_TACKLE_LEAVING_TZ_ONLY;
        assert_eq!(run(&mut c, &mut entry(4)), Flow::Next);
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, kind: u8, slot: i16) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(kind, slot, 0), &mut fx);
        (flow, fx)
    }

    /// `handle_command`: a player dives (he is the defender, USING_DIVING_TACKLE true once, the
    /// success label), or nobody does (no defender, "not used", the next step). Also for an
    /// entry loaded from JSON, which waits at its question. No die is rolled.
    #[test]
    fn the_answer_names_the_diving_tackler_or_nobody() {
        for loaded in [false, true] {
            let waiting = |c: &mut Ctx<SeededDice>| {
                let mut e = entry(4);
                if loaded {
                    e.phase = 0;
                } else {
                    assert_eq!(run(c, &mut e), Flow::Continue);
                }
                e
            };
            let mut c = ctx();
            let mut e = waiting(&mut c);
            let (flow, fx) = answer(&mut c, &mut e, act::SELECT_PLAYER, 40);
            assert_eq!(flow, Flow::Goto(Label::RETRY_DODGE));
            assert_eq!((c.pos.g.defender, e.p[USING]), (40, 1));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::UsingDivingTackle, v: 1 }));
            assert_eq!(fx.published(1), None);
            let mut c = ctx();
            c.pos.g.defender = 41;
            let mut e = waiting(&mut c);
            let (flow, fx) = answer(&mut c, &mut e, act::SELECT_NONE, 0);
            assert_eq!(flow, Flow::Next);
            assert_eq!((c.pos.g.defender, e.p[USING]), (NO_SLOT, 0));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::UsingDivingTackle, v: 0 }));
            assert_eq!(fx.published(1), None);
            assert_eq!(c.dice.calls, 0);
            // Another command, and an answer to a step that has decided: unported.
            let mut c = ctx();
            let mut e = waiting(&mut c);
            assert_eq!(answer(&mut c, &mut e, act::END_TURN, 0).0, Flow::Unported);
            let mut e = entry(4);
            set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 0 });
            assert_eq!(answer(&mut c, &mut e, act::SELECT_NONE, 0).0, Flow::Unported);
        }
    }

    #[test]
    fn a_player_on_the_square_left_blocks_the_offer() {
        let mut c = ctx();
        c.pos.board.set_coord(41, Coord::new(5, 5));
        c.pos.board.set_state(41, PState(STANDING));
        assert_eq!(run(&mut c, &mut entry(4)), Flow::Next);
    }

    #[test]
    fn a_decision_made_is_only_published() {
        let mut c = ctx();
        c.pos.g.defender = 40;
        let mut e = entry(4);
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Goto(Label::RETRY_DODGE));
        assert_eq!(c.pos.g.defender, 40);
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 0 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.pos.g.defender, 40);
    }

    #[test]
    fn a_loaded_undecided_entry_decides_like_a_built_one() {
        // No coordinates, no roll: nobody dives.
        let mut c = ctx();
        let mut e = Entry::new(StepId::DivingTackle);
        e.p[GOTO_ON_SUCCESS] = Label::RETRY_DODGE as i16;
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.phase, DECIDED);
        // The field says that the key in the JSON decides.
        assert!(FIELDS.iter().any(|f| f.json == "usingDivingTackle" && f.phase == DECIDED));
    }
}
