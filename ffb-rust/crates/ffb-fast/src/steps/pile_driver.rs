//! `StepPileDriver` (mixed/foul, the BB2025 dispatch):
//! `ffb-engine/src/step/mixed/foul/step_pile_driver.rs`, the first step of the Pile Driver
//! sequence (`seqs::pile_driver`).
//!
//! Ported whole. No target: the end label (the sequence's SKIP_PILE_DRIVER). A target and an
//! acting player with an unused skill that blocks like a chainsaw: the chainsaw question (the
//! step waits); a `UseSkill` naming Chainsaw (by identity, as the engine compares it) answers
//! it, any other command asks again. Then the target is the game's defender and USING_CHAINSAW
//! goes out.
//!
//! Payload: the target (slot, `NO_PLAYER` for none) and the phase / chainsaw answer bits. The
//! end label is not held: the engine keeps it out of its JSON, and the one sequence that builds
//! the step gives SKIP_PILE_DRIVER.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const TARGET: usize = 0;
/// Bit 0: `stepPhase` DONE; bit 1: `usingChainsaw`.
pub const STATE: usize = 1;
pub const S_DONE: i16 = 1;
pub const S_USING_CHAINSAW: i16 = 2;

pub const FIELDS: &[Field] = &[
    Field::player("playerId", TARGET),
    Field::new("stepPhase", STATE, FieldKind::Names(&["SELECT_CHAINSAW", "DONE"]), 0).packed(0, 1),
    Field::bit("usingChainsaw", STATE, 1),
];
pub const UNSET: &[&str] = &[];

/// A fresh entry: no target (the tests'; the machine makes the entry from the sequence).
#[cfg(test)]
pub fn fresh() -> Entry {
    Entry::new(crate::enums::StepId::PileDriver).with(TARGET, NO_PLAYER)
}

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[STATE] & S_DONE != 0 {
        return leave(ctx, e, fx);
    }
    let target = e.p[TARGET];
    if target == NO_PLAYER || target < 0 {
        return Flow::Goto(Label::SKIP_PILE_DRIVER);
    }
    let acting = ctx.pos.acting.slot;
    if acting != NO_SLOT && ctx.pos.has_unused_prop(acting, prop::BLOCKS_LIKE_CHAINSAW) {
        // The chainsaw question.
        return Flow::Continue;
    }
    leave(ctx, e, fx)
}

/// `leave_step`: the target is the defender; USING_CHAINSAW.
fn leave<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let target = e.p[TARGET];
    ctx.pos.g.defender = if target == NO_PLAYER || target < 0 { NO_SLOT } else { target as u8 };
    fx.publish(ParamKey::UsingChainsaw, (e.p[STATE] & S_USING_CHAINSAW != 0) as i32);
    Flow::Next
}

/// `handle_command`: a `UseSkill` naming Chainsaw is the answer; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::USE_SKILL && a.b == SkillId::Chainsaw as i16 {
        e.p[STATE] = S_DONE | if a.a != 0 { S_USING_CHAINSAW } else { 0 };
    }
    start(ctx, e, fx)
}

/// `set_parameter`: PLAYER_ID and TARGET_PLAYER_ID set the target, GOTO_LABEL_ON_END is the
/// end label (not held, see the module text). Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PlayerId | ParamKey::TargetPlayerId => e.p[TARGET] = p.v as i16,
        ParamKey::GotoLabelOnEnd => {
            if p.v != Label::SKIP_PILE_DRIVER as i32 {
                // (m37 r8, class a) Only `seqs::pile_driver` gives it (SKIP_PILE_DRIVER); no
                // step publishes the key.
                debug_assert!(false, "PileDriver: an end label other than SKIP_PILE_DRIVER");
                return Recv::Unknown;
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
    use crate::geom::Path;
    use crate::state::{PlayerData, Position, SkillSet};

    fn ctx(chainsaw: bool) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.acting.slot = 1;
        let mut s = SkillSet::EMPTY;
        if chainsaw {
            s.insert(SkillId::Chainsaw);
        }
        c.pos.players[1] = PlayerData::new([6, 3, 3, 4, 9], s, crate::props::PropSet::EMPTY);
        c
    }

    fn targeted() -> Entry {
        let mut e = fresh();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::SKIP_PILE_DRIVER as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerId, v: 40 }), Recv::Pass);
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|n| fx.published(n)).map(|p| (p.key, p.v)).collect()
    }

    /// `no_target_player_gotos_label`.
    #[test]
    fn no_target_goes_to_the_end_label() {
        let mut c = ctx(false);
        assert_eq!(start(&mut c, &mut fresh(), &mut Fx::new()), Flow::Goto(Label::SKIP_PILE_DRIVER));
    }

    /// `no_chainsaw_skill_leaves_step_immediately`, `already_used_chainsaw_skips_dialog`.
    #[test]
    fn without_an_unused_chainsaw_the_target_is_the_defender() {
        for used in [false, true] {
            let mut c = ctx(used);
            if used {
                c.pos.used[1].insert(SkillId::Chainsaw);
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut targeted(), &mut fx), Flow::Next);
            assert_eq!(c.pos.g.defender, 40);
            assert_eq!(published(&fx), vec![(ParamKey::UsingChainsaw, 0)]);
        }
    }

    /// `chainsaw_player_prompts`, `use_chainsaw_command_sets_defender_and_publishes`.
    #[test]
    fn a_chainsaw_is_asked_for() {
        let mut c = ctx(true);
        let mut e = targeted();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // another command, another skill: asked again
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Block as i16), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        for used in [false, true] {
            let mut c = ctx(true);
            let mut e = targeted();
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, used as i16, SkillId::Chainsaw as i16), &mut fx), Flow::Next);
            assert_eq!(c.pos.g.defender, 40);
            assert_eq!(published(&fx), vec![(ParamKey::UsingChainsaw, used as i32)]);
        }
    }
}
