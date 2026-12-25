//! `StepHandleDropPlayerContext`:
//! `ffb-engine/src/step/bb2025/shared/step_handle_drop_player_context.rs`.
//!
//! Ported: the step without a drop-player context, which goes on and changes nothing; and
//! with one the fast core made (`injury::DropCtx`): the player is dropped unless he already
//! was or the armour break the context requires did not happen (`injury::drop_player`),
//! END_TURN (when the context ends the turn) and INJURY_RESULT are published, the move squares
//! are redone, and the step goes to the context's label (the one its result's kind and mode
//! name, `injury::kind::context_label`: DEFENDER_DROPPED for a stab and a vomit on the
//! defender, ATTACKER_DROPPED for a vomit on the vomiter), else on.
//!
//! A Ball and Chain player is not placed prone: `drop_player` publishes his own injury
//! (`injury::handle_ball_and_chain`) ahead of everything else.
//!
//! Unported: a context of another kind (`Recv::Unknown`: a label of its own, a victim state
//! key), a Ball and Chain player whose injury `handle_ball_and_chain` does not hold, and the
//! Pro answer.
//!
//! The context is taken (consumed) and rests in two words the engine's JSON has no field for,
//! from DROP_PLAYER_CONTEXT to `start` in the same run. SUCCESSFUL_PRO is consumed as in the
//! engine; the value it carries is not used here.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::injury::kind::context_label;
use crate::injury::{drop_player, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
/// `AbstractStepWithReRoll`'s keys, the context, and the Pro player and skill.
pub const UNSET: &[&str] =
    &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "dropPlayerContext", "playerId", "skill"];

/// The context taken (`DropCtx::pack`, 31 bits): the low 16 bits and the rest. Both 0 at
/// every decision the fast core plays (see `crate::injury`).
pub const CONTEXT_LOW: usize = 0;
pub const CONTEXT_HIGH: usize = 1;

fn context(e: &Entry) -> Option<DropCtx> {
    DropCtx::unpack(e.p[CONTEXT_LOW] as u16 as i32 | (e.p[CONTEXT_HIGH] as i32) << 16)
}

/// `start` (`execute_step`): no context, the next step. With one (it never has a modified
/// injury context, a label or a victim state key): the player is dropped, END_TURN and
/// INJURY_RESULT go out.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(c) = context(e) else { return Flow::Next };
    e.p[CONTEXT_LOW] = 0;
    e.p[CONTEXT_HIGH] = 0;
    if !c.already_dropped && (!c.requires_armour_break || c.injury.armor_broken) {
        if drop_player(ctx, fx, c.injury.defender, c.eligible_for_safe_pair_of_hands, c.injury.mode).is_err() {
            return Flow::Unported;
        }
        if c.end_turn {
            fx.publish(ParamKey::EndTurn, 1);
        }
    } else if !c.already_dropped && c.end_turn_without_knockdown && c.end_turn {
        fx.publish(ParamKey::EndTurn, 1);
    }
    fx.publish(ParamKey::InjuryResult, c.injury.pack());
    let pos = &mut ctx.pos;
    let jumping = pos.acting.flag(ap::JUMPING);
    if update_move_squares(pos, jumping).is_err() {
        return Flow::Unported;
    }
    // The context's label (the one its kind names).
    match context_label(c.injury.kind, c.injury.mode) {
        Some(label) => Flow::Goto(label),
        None => Flow::Next,
    }
}

/// `set_parameter` with `consumes_parameter`: both keys are consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::DropPlayerContext => {
            // Only a context the fast core made is held.
            if DropCtx::unpack(p.v).is_none() {
                return Recv::Unknown;
            }
            e.p[CONTEXT_LOW] = p.v as u16 as i16;
            e.p[CONTEXT_HIGH] = (p.v >> 16) as i16;
            Recv::Consumed
        }
        ParamKey::SuccessfulPro => Recv::Consumed,
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::injury::Injury;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STUNNED};
    use crate::state::Position;

    /// `start_without_context_returns_next`.
    #[test]
    fn without_a_context_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
    }

    fn fallen(base: u32, armor_broken: bool) -> DropCtx {
        DropCtx {
            injury: Injury { defender: 3, base, armor_broken, ..Injury::FALL },
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        }
    }

    fn on_the_pitch() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        c
    }

    fn handle(c: &mut Ctx<SeededDice>, d: DropCtx) -> (Flow, Box<Fx>) {
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() }), Recv::Consumed);
        assert_eq!(context(&e), Some(d));
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        (flow, fx)
    }

    /// `drops_player_when_should_drop`, `end_turn_published_when_ctx_end_turn_true`,
    /// `injury_result_always_published`.
    #[test]
    fn the_player_is_dropped_and_the_turn_ends() {
        let mut c = on_the_pitch();
        let d = fallen(STUNNED, true);
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: d.injury.pack() }));
        assert!(fx.published(2).is_none());
        assert_eq!(c.dice.calls, 0);
    }

    /// The ball carrier: the drop's own parameters come first.
    #[test]
    fn a_carrier_drops_the_ball_first() {
        let mut c = on_the_pitch();
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let (_, fx) = handle(&mut c, fallen(PRONE, false));
        let keys = [
            ParamKey::DroppedBallCarrier,
            ParamKey::CatchScatterThrowInMode,
            ParamKey::EndTurn,
            ParamKey::EndTurn,
            ParamKey::InjuryResult,
        ];
        for (i, key) in keys.into_iter().enumerate() {
            assert_eq!(fx.published(i).map(|p| p.key), Some(key));
        }
        assert!(c.pos.g.ball_moving);
    }

    /// `does_not_drop_when_requires_armour_break_and_armor_not_broken`,
    /// `already_dropped_skips_drop`, `end_turn_without_knockdown_publishes_when_not_dropping`.
    #[test]
    fn no_drop_without_the_armour_break_it_requires() {
        let mut c = on_the_pitch();
        let mut d = fallen(PRONE, false);
        d.requires_armour_break = true;
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | BIT_ACTIVE)));
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::InjuryResult));
        d.end_turn_without_knockdown = true;
        let (_, fx) = handle(&mut c, d);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1).map(|p| p.key), Some(ParamKey::InjuryResult));
        d.already_dropped = true;
        let (_, fx) = handle(&mut c, d);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::InjuryResult));
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | BIT_ACTIVE)));
    }

    #[test]
    fn an_unknown_context_stops_native_play_and_a_pro_answer_is_consumed() {
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: 0 }), Recv::Unknown);
        for v in [0, 1] {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v }), Recv::Consumed);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
    }
}
