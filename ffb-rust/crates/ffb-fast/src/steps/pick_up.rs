//! bb2025 `StepPickUp`: `ffb-engine/src/step/bb2025/move_/step_pick_up.rs`, the flow of the
//! newest revision (`execute_step_1121`, `pick_up_1121`), with the modifiers of
//! `ffb-engine/src/util/pickup_modifier_selection_service.rs` for no selected skill.
//!
//! Ported: an optional pick-up that is not attempted, no ball to pick up (ignored, not in
//! play, not moving, not on the player's square, no acting player), and a roll that succeeds:
//! against 2 for Secure the Ball (which then publishes END_PLAYER_ACTION), else against the
//! player's agility without temporary modifiers (`PlayerData::base_agility`), plus the
//! modifiers; the ball stops moving.
//!
//! Unported: a picker without tackle zones and a picker that cannot pick up or hold the ball
//! (the failure publishes a catch-scatter-throw-in mode, which has no value here yet); a failed
//! roll (drawn first: re-roll, modifier choice, the bounce).
//!
//! Payload: the failure label, ignore, secure the ball, optional, attempt. Not held: the
//! thrown player and the player on the ball (the picker is the acting player), the roll and
//! the rescue state the engine step's JSON shows once it ran.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, PlayerAction, SkillId, Weather};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::find_tacklezones;
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
pub const IGNORE: usize = 1;
pub const SECURE_THE_BALL: usize = 2;
pub const OPTIONAL: usize = 3;
pub const ATTEMPT: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("ignore", IGNORE),
    Field::flag("secureTheBallUsed", SECURE_THE_BALL),
    Field::flag("pickUpOptional", OPTIONAL),
    Field::flag("attemptPickup", ATTEMPT),
];
pub const UNSET: &[&str] = &[
    "reRolledAction",
    "reRollSource",
    "playerIdSingleUseReRoll",
    "thrownPlayerId",
    "playerOnBallId",
    "pickupRoll",
    "reRollUsed",
    "awaitingRescue",
    "selectedAgilityModifierSkills",
];

/// `DiceInterpreter::is_skill_roll_successful`.
fn skill_roll_successful(roll: i32, minimum: i32) -> bool {
    roll == 6 || (roll != 1 && roll >= minimum)
}

/// `pickup_modifier_selection_service::find_modifiers` summed, no skill selected: pouring rain
/// 1 (unless the player ignores the weather), one per opposing tackle zone (unless the player
/// ignores them), Extra Arms -1.
pub fn modifier_sum(pos: &Position, slot: u8) -> i32 {
    let p = &pos.players[slot as usize];
    let mut sum = 0;
    if pos.g.weather == Weather::PouringRain && !p.has_prop(prop::IGNORE_WEATHER_WHEN_PICKING_UP) {
        sum += 1;
    }
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_PICKING_UP) {
        sum += find_tacklezones(pos, slot) as i32;
    }
    if p.has_skill(SkillId::ExtraArms) {
        sum -= 1;
    }
    sum
}

/// `pickup_modifier_selection_service::minimum_roll`: `agility` is 2 for Secure the Ball, else
/// the player's base agility.
pub fn minimum_roll(agility: i32, modifier_sum: i32) -> i32 {
    (agility + modifier_sum).max(2)
}

/// `start` / `execute_step_1121`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let secure = pos.acting.action == Some(PlayerAction::SecureTheBall);
    e.p[SECURE_THE_BALL] = secure as i16;
    if e.p[OPTIONAL] != 0 && e.p[ATTEMPT] == 0 {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let coord = pos.board.coord(slot);
    let is_pick_up = e.p[IGNORE] == 0 && pos.g.ball_in_play && pos.g.ball_moving && coord.is_some() && coord == pos.g.ball;
    if !is_pick_up {
        return Flow::Next;
    }
    // No tackle zones: the pick-up fails without a roll.
    if !pos.board.state(slot).map_or(true, |s| s.has_tacklezones()) {
        return Flow::Unported;
    }
    // `pick_up_1121`
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::PREVENT_HOLD_BALL) || p.has_prop(prop::PREVENT_PICKUP) {
        return Flow::Unported;
    }
    // `minimum_roll`: 2 for Secure the Ball, else `Player.agility` (without modifiers).
    let agility = if secure { 2 } else { p.base_agility as i32 };
    let minimum = minimum_roll(agility, modifier_sum(pos, slot));
    let roll = ctx.dice.d6(RollKind::PickUp);
    if !skill_roll_successful(roll, minimum) {
        // `offer_rescue`: the modifier choice, the re-roll, the failed pick-up.
        return Flow::Unported;
    }
    ctx.pos.g.ball_moving = false;
    if secure {
        fx.publish(ParamKey::EndPlayerAction, 1);
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let on = (p.v != 0) as i16;
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::Skip => e.p[IGNORE] = on,
        ParamKey::FollowupChoice => e.p[IGNORE] = 1 - on,
        ParamKey::PickUpOptional => {
            e.p[OPTIONAL] = on;
            e.p[IGNORE] = 0;
        }
        ParamKey::AttemptPickUp => {
            e.p[ATTEMPT] = on;
            e.p[IGNORE] = 0;
        }
        // The engine stores `Some(id)` whatever the id.
        ParamKey::PlayerOnBallId => return Recv::Unknown,
        ParamKey::ThrownPlayerId => {
            if p.v as i16 != NO_PLAYER {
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
    use crate::enums::{Label, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_HYPNOTIZED, STANDING};
    use crate::state::SkillSet;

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

    /// The acting player stands on a loose ball.
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(action);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        c
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::PickUp);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::SCATTER_BALL as i32 });
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn no_ball_on_the_square_is_next_without_a_die() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.g.ball = Coord::new(6, 5);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_moving = false;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        c.pos.g.ball_moving = true;
        c.pos.g.ball_in_play = false;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        c.pos.g.ball_in_play = true;
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn ignore_and_an_optional_pick_up_not_attempted_skip_the_roll() {
        let mut c = ctx(&[], PlayerAction::Move);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::Skip, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::PickUpOptional, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert!(c.pos.g.ball_moving);
        assert_eq!(c.dice.main_calls(), 0);
        // attempted (step_pick_up.rs `pick_up_choice_command_sets_attempt_pick_up`): rolled
        let mut c = ctx(&[6], PlayerAction::Move);
        set_param(&mut e, &Param { key: ParamKey::AttemptPickUp, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
        assert!(!c.pos.g.ball_moving);
    }

    /// step_pick_up.rs `success_sets_ball_not_moving`, `secure_the_ball_not_set_without_secure_
    /// action`; `pickup_modifier_selection_service::minimum_roll`: the roll of any other action
    /// is made against `Player.agility`, not the agility with modifiers, and publishes nothing.
    #[test]
    fn another_action_rolls_against_the_base_agility() {
        for (action, base, with_mods, roll, ok) in [
            (PlayerAction::Move, 3, 3, 3, true),
            (PlayerAction::Move, 3, 3, 2, false),
            // a temporary modifier does not count
            (PlayerAction::Blitz, 4, 2, 3, false),
            (PlayerAction::Blitz, 4, 2, 4, true),
            (PlayerAction::Move, 2, 5, 2, true),
            // 6 always succeeds, 1 never
            (PlayerAction::Move, 6, 6, 6, true),
            (PlayerAction::Move, 1, 1, 1, false),
        ] {
            let rolls: &'static [i32] = Box::leak(Box::new([roll]));
            let mut c = ctx(rolls, action);
            c.pos.players[3].base_agility = base;
            c.pos.players[3].stats[crate::state::stat::AG] = with_mods;
            let mut e = entry();
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut e, &mut fx);
            assert_eq!(flow, if ok { Flow::Next } else { Flow::Unported }, "{action:?} {base} {roll}");
            assert_eq!(c.dice.main_calls(), 1);
            assert_eq!(c.pos.g.ball_moving, !ok);
            assert_eq!(e.p[SECURE_THE_BALL], 0);
            assert!(fx.published(0).is_none());
        }
    }

    /// The modifiers join the base agility: a tackle zone and rain make a 3 a 5+.
    #[test]
    fn the_modifiers_join_the_base_agility() {
        for (roll, ok) in [(4, false), (5, true)] {
            let rolls: &'static [i32] = Box::leak(Box::new([roll]));
            let mut c = ctx(rolls, PlayerAction::Move);
            c.pos.players[3].base_agility = 3;
            c.pos.board.set_coord(40, Coord::new(6, 5));
            c.pos.board.set_state(40, PState(STANDING));
            c.pos.g.weather = Weather::PouringRain;
            assert_eq!(run(&mut c, &mut entry()), if ok { Flow::Next } else { Flow::Unported });
            assert_eq!(c.pos.g.ball_moving, !ok);
        }
    }

    /// step_pick_up.rs `secure_the_ball_success_publishes_end_player_action`.
    #[test]
    fn secure_the_ball_publishes_the_end_of_the_action() {
        let mut c = ctx(&[2], PlayerAction::SecureTheBall);
        c.pos.players[3].base_agility = 5;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        let p = fx.published(0).unwrap();
        assert_eq!((p.key, p.v), (ParamKey::EndPlayerAction, 1));
        assert!(fx.published(1).is_none());
    }

    #[test]
    fn secure_the_ball_rolls_against_two_plus_the_modifiers() {
        let mut c = ctx(&[2], PlayerAction::SecureTheBall);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[SECURE_THE_BALL], 1);
        assert!(!c.pos.g.ball_moving);
        // one tackle zone and rain: 4+
        let mut c = ctx(&[3], PlayerAction::SecureTheBall);
        c.pos.board.set_coord(40, Coord::new(6, 5));
        c.pos.board.set_state(40, PState(STANDING));
        c.pos.g.weather = Weather::PouringRain;
        assert_eq!(modifier_sum(&c.pos, 3), 2);
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 1);
        assert!(c.pos.g.ball_moving);
    }

    #[test]
    fn extra_arms_takes_one_off_and_the_minimum_stays_two() {
        let mut c = ctx(&[], PlayerAction::SecureTheBall);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ExtraArms);
        c.pos.players[3].set_skills(skills);
        assert_eq!(modifier_sum(&c.pos, 3), -1);
        assert_eq!(minimum_roll(2, -1), 2);
        assert_eq!(minimum_roll(3, 2), 5);
    }

    #[test]
    fn a_picker_without_tackle_zones_is_unported() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE | BIT_HYPNOTIZED));
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn the_parameters_set_ignore_as_the_engine_does() {
        let mut e = entry();
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::FollowupChoice, 0), Recv::Pass);
        assert_eq!(give(ParamKey::PlayerOnBallId, 3), Recv::Unknown);
        assert_eq!(give(ParamKey::ThrownPlayerId, NO_PLAYER as i32), Recv::Pass);
        assert_eq!(give(ParamKey::ThrownPlayerId, 3), Recv::Unknown);
        assert_eq!(e.p[IGNORE], 1);
        set_param(&mut e, &Param { key: ParamKey::FollowupChoice, v: 1 });
        assert_eq!(e.p[IGNORE], 0);
        set_param(&mut e, &Param { key: ParamKey::Skip, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::AttemptPickUp, v: 1 });
        assert_eq!((e.p[IGNORE], e.p[ATTEMPT]), (0, 1));
    }
}
