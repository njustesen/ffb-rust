//! `StepInitFuriousOutburst` (mixed, 12-26): `ffb-engine/src/step/mixed/step_init_furious_outburst.rs`,
//! the first step of the FuriousOutburst sequence (`seqs::furious_outburst`; the helpers of the
//! four steps are in `steps/furious_outburst.rs`).
//!
//! `execute_step`: no acting player: the end label. A player not prone or stunned: with
//! END_TURN the end label publishing END_TURN and CHECK_FORGO; with END_PLAYER_ACTION a
//! cancelled target selection and the end label publishing END_PLAYER_ACTION; with an unused
//! skill of the property and a target, the target selection of the target and the next step;
//! with the skill and no target, the eligible players (`furious_outburst::eligible_players`):
//! any, the step waits for the coach's choice. Else the end label.
//!
//! Commands: a player (`act::SELECT_PLAYER`) among the eligible becomes the target; the empty
//! choice (`act::SELECT_NONE`) ends the action; CLIENT_END_TURN ends the turn; then
//! `execute_step`. Unported: the empty choice of a Squig Rage player (the action change).
//!
//! Payload: END_TURN, END_PLAYER_ACTION, the end label, whether the eligible players are not
//! empty (the set itself is worked out again from the board, which does not change while the
//! step waits), the target (slot + 1, 0 = none).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ts, TargetSel};
use crate::steps::furious_outburst::eligible_players;
use crate::steps::{Field, FieldKind};

pub const END_TURN: usize = 0;
pub const END_PLAYER_ACTION: usize = 1;
pub const GOTO_ON_END: usize = 2;
/// The eligible players are not empty.
pub const PLAYERS: usize = 3;
/// `target_id`: slot + 1, 0 = none.
pub const TARGET: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::flag("endTurn", END_TURN),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("playerIds", PLAYERS, FieldKind::NonEmpty, 0),
    Field::new("targetPlayerId", TARGET, FieldKind::Player, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let end = Label::from_u8(e.p[GOTO_ON_END] as u8);
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Goto(end);
    }
    let down = pos.board.state(slot).is_some_and(|s| s.is_prone_or_stunned());
    if !down {
        let skill = reroll::has_unused_skill_with(pos, slot, prop::CAN_TELEPORT_BEFORE_AND_AFTER_AV_ROLL_ATTACK);
        if e.p[END_TURN] != 0 {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::CheckForgo, 1);
            return Flow::Goto(end);
        }
        if e.p[END_PLAYER_ACTION] != 0 {
            pos.target = Some(TargetSel { status: ts::CANCELED, ..TargetSel::NEW });
            fx.publish(ParamKey::EndPlayerAction, 1);
            return Flow::Goto(end);
        }
        if skill {
            if e.p[TARGET] != 0 {
                pos.target = Some(TargetSel { selected: (e.p[TARGET] - 1) as u8, ..TargetSel::NEW });
                return Flow::Next;
            }
            let mut any = false;
            eligible_players(pos, |_| any = true);
            if any {
                e.p[PLAYERS] = 1;
                // `DialogPlayerChoiceParameter(acting team, FURIOUS_OUTBURST, ..)`, no timer stop.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                }
                return Flow::Continue;
            }
        }
    }
    Flow::Goto(end)
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::SELECT_NONE => {
            // The action change of a Squig Rage player (`DeclaredActionChange`).
            let slot = ctx.pos.acting.slot;
            if slot != NO_SLOT && ctx.pos.players[slot as usize].has_skill(SkillId::SquigRage) {
                return Flow::Unported;
            }
            e.p[END_PLAYER_ACTION] = 1;
        }
        act::SELECT_PLAYER => {
            if e.p[PLAYERS] != 0 {
                let mut found = false;
                eligible_players(&ctx.pos, |s| found |= s as i16 == a.a);
                if found {
                    e.p[TARGET] = a.a + 1;
                }
            }
        }
        act::END_TURN => e.p[END_TURN] = 1,
        _ => {}
    }
    start(ctx, e, fx)
}

/// `set_parameter`: END_PLAYER_ACTION and GOTO_LABEL_ON_END; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}
