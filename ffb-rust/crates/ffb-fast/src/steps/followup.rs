//! bb2025 `StepFollowup`: `ffb-engine/src/step/bb2025/block/step_followup.rs`.
//!
//! Ported: the follow-up without Fend or Taunt on the defender. A choice given by a parameter
//! is carried out at once; an attacker who must follow up (`forceFollowup`, Frenzy) follows;
//! else the step waits for the coach. Following up moves the attacker to the defender's old
//! square (a ball at rest on his square goes along) and publishes COORDINATE_FROM and
//! PLAYER_ENTERING_SQUARE; staying publishes COORDINATE_FROM (none); both publish the
//! defender's square as DEFENDER_POSITION.
//!
//! Unported, each before the step changes anything:
//! - no acting player; a pinned attacker; the Vicious Vines and Multiple Block actions (each
//!   forces "no");
//! - a defender with Fend (`preventOpponentFollowingUp`) or Taunt (`forceOpponentToFollowUp`)
//!   while no choice is held: tackle zones, Juggernaut and two dialogs decide;
//! - an attacker who moves randomly while no choice is held (the Squig Rage rule of the forced
//!   follow-up);
//! - any command but the follow-up choice.
//!
//! Left out (no state a rule reads): the track number of a blitz, the sound, the reports.
//!
//! Payload: the two squares (0 while none, with a bit of `Entry::phase` for "set"), the old
//! defender state, and the three answers (unset 0, false 1, true 2).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const COORDINATE_FROM: usize = 0;
pub const DEFENDER_POSITION: usize = 1;
/// `using_skill_preventing_follow_up`: unset 0, false 1, true 2.
pub const USING_FEND: usize = 2;
/// `followup_choice`: unset 0, false 1, true 2.
pub const FOLLOWUP_CHOICE: usize = 3;
pub const OLD_DEFENDER_STATE: usize = 4;
/// `using_skill_forcing_follow_up`: unset 0, false 1, true 2.
pub const USING_TAUNT: usize = 5;

/// `Entry::phase`: `coordinate_from` / `defender_position` hold a square.
pub const PH_FROM: u8 = 1 << 0;
pub const PH_DEFENDER_POSITION: u8 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::new("coordinateFrom", COORDINATE_FROM, FieldKind::Coord, 0).written(PH_FROM),
    Field::new("defenderPosition", DEFENDER_POSITION, FieldKind::Coord, 0).written(PH_DEFENDER_POSITION),
    Field::flag("usingFend", USING_FEND).plus_one(),
    Field::flag("followupChoice", FOLLOWUP_CHOICE).plus_one(),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::flag("usingTaunt", USING_TAUNT).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `execute_step`; `answered` is the choice a command just gave (published first).
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, answered: Option<bool>) -> Flow {
    let pos = &mut ctx.pos;
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return Flow::Unported;
    }
    let action = pos.acting.action;
    let pinned = pos.board.state(attacker).is_some_and(|s| s.is_pinned());
    if pinned || matches!(action, Some(PlayerAction::ViciousVines) | Some(PlayerAction::MultipleBlock)) {
        return Flow::Unported;
    }
    let defender = pos.g.defender;
    let mut forced = false;
    if e.p[FOLLOWUP_CHOICE] == 0 {
        let a = &pos.players[attacker as usize];
        if defender != NO_SLOT {
            let d = &pos.players[defender as usize];
            if d.has_prop(prop::PREVENT_OPPONENT_FOLLOWING_UP) || d.has_prop(prop::FORCE_OPPONENT_TO_FOLLOW_UP) {
                return Flow::Unported;
            }
        }
        if a.has_prop(prop::MOVES_RANDOMLY) {
            return Flow::Unported;
        }
        e.p[USING_FEND] = 1;
        if a.has_prop(prop::FORCE_FOLLOWUP) {
            e.p[FOLLOWUP_CHOICE] = 2;
            forced = true;
        }
        if e.p[USING_TAUNT] == 0 {
            e.p[USING_TAUNT] = 1;
        }
        if e.p[FOLLOWUP_CHOICE] == 0 {
            // The follow-up dialog.
            return Flow::Continue;
        }
    }
    let follow = e.p[FOLLOWUP_CHOICE] == 2;
    if let Some(choice) = answered {
        fx.publish(ParamKey::FollowupChoice, choice as i32);
    }
    if forced {
        fx.publish(ParamKey::FollowupChoice, 1);
    }
    if follow {
        if e.phase & PH_DEFENDER_POSITION != 0 {
            let from = pos.board.coord(attacker);
            let to = Coord::unpack(e.p[DEFENDER_POSITION]);
            fx.publish(ParamKey::CoordinateFrom, from.pack() as i32);
            if from.is_some() {
                e.p[COORDINATE_FROM] = from.pack();
                e.phase |= PH_FROM;
            } else {
                e.p[COORDINATE_FROM] = 0;
                e.phase &= !PH_FROM;
            }
            if !pos.g.ball_moving && from.is_some() && from == pos.g.ball {
                pos.g.ball = to;
            }
            pos.board.set_coord(attacker, to);
            if update_move_squares(pos, false).is_err() {
                return Flow::Unported;
            }
            fx.publish(ParamKey::PlayerEnteringSquare, attacker as i32);
        }
    } else {
        fx.publish(ParamKey::CoordinateFrom, Coord::NONE.pack() as i32);
    }
    if defender != NO_SLOT {
        let square = pos.board.coord(defender);
        if square.is_some() {
            fx.publish(ParamKey::DefenderPosition, square.pack() as i32);
        }
    }
    Flow::Next
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx, None)
}

/// `handle_command`: CLIENT_FOLLOWUP_CHOICE.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::FOLLOWUP {
        return Flow::Unported;
    }
    let choice = a.a != 0;
    let before = e.p[FOLLOWUP_CHOICE];
    e.p[FOLLOWUP_CHOICE] = choice as i16 + 1;
    let flow = execute(ctx, e, fx, Some(choice));
    if flow == Flow::Unported {
        e.p[FOLLOWUP_CHOICE] = before;
    }
    flow
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let square = |e: &mut Entry, at: usize, bit: u8| {
        let c = Coord::unpack(p.v as i16);
        if c.is_some() {
            e.p[at] = p.v as i16;
            e.phase |= bit;
        } else {
            e.p[at] = 0;
            e.phase &= !bit;
        }
    };
    match p.key {
        ParamKey::CoordinateFrom => square(e, COORDINATE_FROM, PH_FROM),
        ParamKey::DefenderPosition => square(e, DEFENDER_POSITION, PH_DEFENDER_POSITION),
        ParamKey::FollowupChoice => e.p[FOLLOWUP_CHOICE] = (p.v != 0) as i16 + 1,
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: Slot = 1;
    const DEF: Slot = 40;
    const FROM: Coord = Coord::new(5, 5);
    const OLD_SQUARE: Coord = Coord::new(6, 5);
    const PUSHED_TO: Coord = Coord::new(7, 5);

    /// The defender was pushed from (6, 5) to (7, 5); the attacker stands on (5, 5).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, FROM);
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, PUSHED_TO);
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::Followup);
        assert_eq!(give(&mut e, ParamKey::DefenderPosition, OLD_SQUARE.pack() as i32), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32), Recv::Pass);
        e
    }

    fn skilled(slot: Slot, id: SkillId) -> Ctx<SeededDice> {
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[slot as usize].set_skills(skills);
        c
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, follow: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::FOLLOWUP, follow as i16, 0), &mut fx);
        (flow, published(&fx))
    }

    /// `no_choice_set_stays_cont`: the dialog; Fend and Taunt are answered "no".
    #[test]
    fn without_a_choice_the_step_waits() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Continue);
        assert!(out.is_empty());
        assert_eq!(e.p, [0, OLD_SQUARE.pack(), 1, 0, (STANDING | BIT_ACTIVE) as i16, 1]);
        assert_eq!(c.pos.board.coord(ATT), FROM);
    }

    /// `followup_choice_true_moves_attacker_to_defender_position`,
    /// `follow_up_command_true_moves_attacker`.
    #[test]
    fn following_up_moves_the_attacker() {
        let mut c = game();
        c.pos.g.ball = FROM;
        let mut e = step();
        run(&mut c, &mut e);
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
        assert_eq!(c.pos.g.ball, OLD_SQUARE);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 1),
                (ParamKey::CoordinateFrom, FROM.pack() as i32),
                (ParamKey::PlayerEnteringSquare, ATT as i32),
                (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
            ]
        );
        assert_eq!((e.p[COORDINATE_FROM], e.phase & PH_FROM), (FROM.pack(), PH_FROM));
        // A choice given as a parameter needs no command.
        let mut c = game();
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::FollowupChoice, 1), Recv::Pass);
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::CoordinateFrom, FROM.pack() as i32));
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
    }

    /// `followup_choice_false_does_not_move_attacker`, `follow_up_command_false_stays`.
    #[test]
    fn staying_publishes_no_square() {
        let mut c = game();
        let mut e = step();
        run(&mut c, &mut e);
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(ATT), FROM);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32),
                (ParamKey::DefenderPosition, PUSHED_TO.pack() as i32),
            ]
        );
    }

    /// `frenzy_forces_followup`: the choice is published and carried out.
    #[test]
    fn frenzy_follows_up_without_a_question() {
        let mut c = skilled(ATT, SkillId::Frenzy);
        let mut e = step();
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::FollowupChoice, 1));
        assert_eq!(out[1], (ParamKey::CoordinateFrom, FROM.pack() as i32));
        assert_eq!(c.pos.board.coord(ATT), OLD_SQUARE);
    }

    /// The Fend and Taunt tests, the pinned attacker and the two actions: unported.
    #[test]
    fn the_unported_branches_change_nothing() {
        let mut cases = vec![skilled(DEF, SkillId::Fend), skilled(DEF, SkillId::Taunt), skilled(ATT, SkillId::BallAndChain)];
        for a in [PlayerAction::ViciousVines, PlayerAction::MultipleBlock] {
            let mut c = game();
            c.pos.acting.action = Some(a);
            cases.push(c);
        }
        let mut c = game();
        c.pos.acting.slot = NO_SLOT;
        cases.push(c);
        for mut c in cases {
            let mut e = step();
            assert_eq!(run(&mut c, &mut e), (Flow::Unported, vec![]));
            assert_eq!(e, step());
            assert_eq!(c.pos.board.coord(ATT), FROM);
        }
        // Another command.
        let mut c = game();
        let mut e = step();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
        assert_eq!(e, step());
    }

    /// `set_parameter`: the four keys, none consumed.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Followup);
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, FROM.pack() as i32), Recv::Pass);
        assert_eq!((e.p[COORDINATE_FROM], e.phase), (FROM.pack(), PH_FROM));
        assert_eq!(give(&mut e, ParamKey::CoordinateFrom, Coord::NONE.pack() as i32), Recv::Pass);
        assert_eq!((e.p[COORDINATE_FROM], e.phase), (0, 0));
        assert_eq!(give(&mut e, ParamKey::FollowupChoice, 0), Recv::Pass);
        assert_eq!(e.p[FOLLOWUP_CHOICE], 1);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e.p, [0, 0, 0, 1, 0, 0]);
    }
}
