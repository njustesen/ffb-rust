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
//! A failed roll (`offer_rescue`, see `crate::reroll`), in the engine's order:
//!
//! 1. the re-rolled action becomes "Pick Up";
//! 2. Secure the Ball: nothing after a re-roll; else the plain re-roll offer with Sure Hands
//!    left out (team re-roll, mascot, a single-die skill);
//! 3. any other action, no re-roll used yet, an unused Sure Hands: it is used at once (no die,
//!    no prompt, no stalling check) and the pick-up rolled again;
//! 4. else, no re-roll used yet: the re-roll dialog (`reroll::choice`);
//! 5. a prompt: the step waits with the roll kept, awaiting set and the source "Team ReRoll";
//!    no prompt: the failure.
//!
//! The answer (`handle_command_1121`): declined, the failure; accepted, the team re-roll is
//! used (with its Loner roll) and the pick-up rolled again, or the failure when it did not
//! work. The failure (`fail_pick_up`) publishes FEEDING_ALLOWED false, END_TURN (not for an
//! optional pick-up) and the failed-pick-up mode, and goes to the failure label (the next step
//! for an optional pick-up); the steps that take those parameters decide whether they are
//! ported.
//!
//! A picker without tackle zones: no roll, FAILED_PICK_UP, END_TURN for a player of the acting
//! team without `preventPickup`, the failure label (also for an optional pick-up). A picker
//! with `preventHoldBall` or `preventPickup`: no roll, the failure, which with `preventPickup`
//! goes on to the next step without END_TURN. An accept that names the Drive Bonus source
//! (`steps::command`).
//!
//! Unported: a failed roll of a picker with Consummate Professional (the modifier options of
//! the dialog); an offer `crate::reroll` does not decide; an accepted re-roll that is not the
//! team re-roll (a single-die skill, Pro, the mascot); a re-roll answer while the step does
//! not wait (any other command runs the step again); a failed Secure the Ball roll of a
//! picker who is not the acting player. His other failed roll (the player on the ball after
//! Trickster): `rescue_other`, which with no re-roll of any kind for him is the failure.
//!
//! The picker is the player on the ball (PLAYER_ON_BALL_ID, which Trickster publishes), else
//! the thrown player (THROWN_PLAYER_ID: the team-mate Raiding Party moved, whose PickUp
//! `raiding_party::pick_up` pushes), else the acting player.
//!
//! Payload: the failure label, ignore with the player on the ball, secure the ball with the
//! thrown player, optional, attempt, and one word for the roll (3 bits), re-roll used, awaiting
//! rescue and the re-roll state. Not held: the selected modifier skills.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, Weather};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::find_tacklezones;
use crate::props::prop;
use crate::reroll::{self, action, skill_roll_successful, source, Bare, Choice, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
/// Bit 0 `ignore`; bits 1-7 `playerOnBallId` (slot + 1, 0 = none) from [`ON_BALL_SHIFT`].
pub const IGNORE: usize = 1;
pub const ON_BALL_SHIFT: u8 = 1;
const IGNORE_BIT: i16 = 1;
/// Bit 0 `secureTheBallUsed`; bits 1-7 `thrownPlayerId` (slot + 1, 0 = none) from
/// [`THROWN_SHIFT`].
pub const SECURE_THE_BALL: usize = 2;
pub const THROWN_SHIFT: u8 = 1;
const SECURE_BIT: i16 = 1;
pub const OPTIONAL: usize = 3;
pub const ATTEMPT: usize = 4;
/// Bits 0-2 the kept roll (0 = none), bit 3 re-roll used, bit 4 awaiting rescue, the re-roll
/// state from [`RR_SHIFT`].
pub const STATE: usize = 5;
const ROLL_MASK: i16 = 7;
const USED: i16 = 1 << 3;
const AWAITING: i16 = 1 << 4;
pub const RR_SHIFT: u8 = 5;

/// `CatchScatterThrowInMode::FailedPickUp` (the engine enum's discriminant).
pub const FAILED_PICK_UP: i32 = 15;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::bit("ignore", IGNORE, 0),
    Field::new("playerOnBallId", IGNORE, FieldKind::Player, 0).plus_one().packed(ON_BALL_SHIFT, 7),
    Field::bit("secureTheBallUsed", SECURE_THE_BALL, 0),
    Field::new("thrownPlayerId", SECURE_THE_BALL, FieldKind::Player, 0).plus_one().packed(THROWN_SHIFT, 7),
    Field::flag("pickUpOptional", OPTIONAL),
    Field::flag("attemptPickup", ATTEMPT),
    Field::new("pickupRoll", STATE, FieldKind::Int, 0).packed(0, 3),
    Field::bit("reRollUsed", STATE, 3),
    Field::bit("awaitingRescue", STATE, 4),
    reroll::action_field(STATE, RR_SHIFT),
    reroll::source_field(STATE, RR_SHIFT),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

/// The player of `playerOnBallId`, `NO_SLOT` for none.
fn on_ball(e: &Entry) -> u8 {
    let w = (e.p[IGNORE] >> ON_BALL_SHIFT) & 0x7f;
    if w == 0 {
        NO_SLOT
    } else {
        (w - 1) as u8
    }
}

/// The player of `thrownPlayerId`, `NO_SLOT` for none.
fn thrown(e: &Entry) -> u8 {
    let w = (e.p[SECURE_THE_BALL] >> THROWN_SHIFT) & 0x7f;
    if w == 0 {
        NO_SLOT
    } else {
        (w - 1) as u8
    }
}

/// `pickup_player_id` (ffb-engine/src/step/bb2025/move_/step_pick_up.rs:184-188): the player on
/// the ball, else the thrown player, else the acting player.
fn picker(pos: &Position, e: &Entry) -> u8 {
    let s = on_ball(e);
    if s != NO_SLOT {
        return s;
    }
    let t = thrown(e);
    if t != NO_SLOT {
        t
    } else {
        pos.acting.slot
    }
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

/// (F17.1) The modifiers of [`modifier_sum`] as `report::pickup_mod` bits, with the Big Hand
/// marker (the report's list).
pub fn modifier_bits(pos: &Position, slot: u8) -> u64 {
    use crate::report::pickup_mod;
    let p = &pos.players[slot as usize];
    let mut bits = 0;
    if pos.g.weather == Weather::PouringRain && !p.has_prop(prop::IGNORE_WEATHER_WHEN_PICKING_UP) {
        bits |= pickup_mod::RAIN;
    }
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_PICKING_UP) {
        bits |= ((find_tacklezones(pos, slot) as u64) << pickup_mod::TZ_SHIFT) & pickup_mod::TZ_MASK;
    }
    if p.has_skill(SkillId::ExtraArms) {
        bits |= pickup_mod::EXTRA_ARMS;
    }
    if p.has_skill(SkillId::BigHand) {
        bits |= pickup_mod::BIG_HAND;
    }
    bits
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
    e.p[SECURE_THE_BALL] = e.p[SECURE_THE_BALL] & !SECURE_BIT | secure as i16;
    if e.p[OPTIONAL] != 0 && e.p[ATTEMPT] == 0 {
        return Flow::Next;
    }
    let slot = picker(pos, e);
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let coord = pos.board.coord(slot);
    let is_pick_up = e.p[IGNORE] & IGNORE_BIT == 0 && pos.g.ball_in_play && pos.g.ball_moving && coord.is_some() && coord == pos.g.ball;
    if !is_pick_up {
        return Flow::Next;
    }
    // No tackle zones: the pick-up fails without a roll, to the failure label (even for an
    // optional pick-up), the turn ending for a player of the acting team who may pick up.
    if !pos.board.state(slot).map_or(true, |s| s.has_tacklezones()) {
        fx.publish(ParamKey::CatchScatterThrowInMode, FAILED_PICK_UP);
        if is_home_slot(slot) == pos.g.home_playing && !pos.players[slot as usize].has_prop(prop::PREVENT_PICKUP) {
            fx.publish(ParamKey::EndTurn, 1);
        }
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
    }
    if e.p[STATE] & AWAITING != 0 {
        e.p[STATE] &= !AWAITING;
        let src = reroll::source_of(e.p[STATE], RR_SHIFT);
        let used = e.p[STATE] & USED == 0
            && src != source::NONE
            && match use_source_for(&mut ctx.pos, &mut ctx.dice, src, slot) {
                Some(used) => used,
                None => {
                    // (m37 r8, class a) reroll::use_source / use_team / use_skill are total since
                    // m37, and a picker who is not the acting player waits with the team source
                    // only (`rescue_other`).
                    debug_assert!(false, "PickUp: a recorded re-roll source undecided");
                    return Flow::Unported;
                }
            };
        if !used {
            return fail_pick_up(e, fx, false);
        }
        e.p[STATE] = (e.p[STATE] | USED) & !ROLL_MASK;
    }
    pick_up(ctx, e, fx, slot, secure)
}

/// `pick_up_1121` with `offer_rescue`.
fn pick_up<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, slot: u8, secure: bool) -> Flow {
    loop {
        let pos = &ctx.pos;
        let p = &pos.players[slot as usize];
        if p.has_prop(prop::PREVENT_HOLD_BALL) || p.has_prop(prop::PREVENT_PICKUP) {
            // No roll: the failure, which for a player who may not pick up the ball neither
            // goes to the failure label nor ends the turn.
            return fail_pick_up(e, fx, p.has_prop(prop::PREVENT_PICKUP));
        }
        // `minimum_roll`: 2 for Secure the Ball, else `Player.agility` (without modifiers).
        let agility = if secure { 2 } else { p.base_agility as i32 };
        let minimum = minimum_roll(agility, modifier_sum(pos, slot));
        let do_roll = e.p[STATE] & ROLL_MASK == 0;
        if do_roll {
            e.p[STATE] |= ctx.dice.d6(RollKind::PickUp) as i16 & ROLL_MASK;
        }
        let ok = skill_roll_successful((e.p[STATE] & ROLL_MASK) as i32, minimum);
        // `ReportPickupRoll` (bb2025 `pick_up_1121`: only for a die rolled here).
        if D::RECORDS && do_roll {
            let mods = modifier_bits(&ctx.pos, slot) | if secure { crate::report::pickup_mod::SECURE } else { 0 };
            ctx.dice.report(crate::report::Rep::Roll {
                id: crate::report::RollId::PickUp,
                slot,
                ok,
                roll: (e.p[STATE] & ROLL_MASK) as i8,
                minimum: minimum as i8,
                re_rolled: e.p[STATE] & USED != 0,
                mods,
            });
        }
        if ok {
            ctx.pos.g.ball_moving = false;
            if secure {
                fx.publish(ParamKey::EndPlayerAction, 1);
            }
            return Flow::Next;
        }
        // `offer_rescue`. For a picker who is not the acting player (the player on the ball
        // after Trickster) the re-roll skill and the dialog are his: `rescue_other`.
        if slot != ctx.pos.acting.slot {
            return rescue_other(ctx, e, fx, slot, secure);
        }
        reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::PICK_UP);
        let used = e.p[STATE] & USED != 0;
        let pos = &mut ctx.pos;
        let asked = if secure {
            if used {
                false
            } else {
                match reroll::offer(pos, action::PICK_UP, true) {
                    Offer::Asked => true,
                    Offer::None => false,
                    // (m37 r6, class a) `reroll::offer` decides every offer since m37.
                    Offer::Unknown => {
                        debug_assert!(false, "reroll::offer undecided");
                        false
                    }
                }
            }
        } else {
            // `find_options`: Consummate Professional's optional modifier.
            if pos.players[slot as usize].has_skill(SkillId::ConsummateProfessional) {
                debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
            if used {
                false
            } else if let Some(skill) = reroll::unused_action_skill(pos, action::PICK_UP) {
                reroll::set_source(&mut e.p[STATE], RR_SHIFT, reroll::source_of_skill(skill));
                if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, skill)) {
                    return fail_pick_up(e, fx, false);
                }
                e.p[STATE] = (e.p[STATE] | USED) & !ROLL_MASK;
                continue;
            } else {
                match reroll::choice(pos, action::PICK_UP, false) {
                    Choice::Asked(_) => true,
                    Choice::None => false,
                    Choice::Unknown => {
                        // (m37 r6, class a) `reroll::choice` is Unknown only for an acting
                        // player off the playing team, which play never makes.
                        #[cfg(not(test))]
                        debug_assert!(false, "PickUp: a picker off the playing team");
                        return Flow::Unported;
                    }
                }
            }
        };
        if !asked {
            return fail_pick_up(e, fx, false);
        }
        e.p[STATE] |= AWAITING;
        reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM);
        // Secure the Ball: the re-roll dialog; else the modifier choice.
        if D::RECORDS {
            if secure {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
            } else {
                crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
            }
        }
        return Flow::Continue;
    }
}

/// `offer_rescue` for a picker who is not the acting player (the player on the ball after
/// Trickster), other than Secure the Ball: his re-roll skill is `find_player_reroll_source`
/// (Sure Hands, of REGULAR usage: used or not), used at once (no die, no prompt) and the
/// pick-up rolled again; else `ask_for_re_roll_modifier_choice_for` him: his unused single-die
/// skill, the team re-roll and the mascot of the re-roll team (`reroll::other_choice`; Pro is
/// the acting player's only). The rolled-again pick-up comes back through [`pick_up`].
fn rescue_other<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, slot: u8, secure: bool) -> Flow {
    if secure {
        return secure_rescue_other(ctx, e, fx, slot);
    }
    reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::PICK_UP);
    let pos = &mut ctx.pos;
    // `find_options`: Consummate Professional's optional modifier.
    if pos.players[slot as usize].has_skill(SkillId::ConsummateProfessional) {
        debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    if e.p[STATE] & USED != 0 {
        return fail_pick_up(e, fx, false);
    }
    if pos.players[slot as usize].has_skill(SkillId::SureHands) {
        reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::SURE_HANDS);
        if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, SkillId::SureHands)) {
            return fail_pick_up(e, fx, false);
        }
        e.p[STATE] = (e.p[STATE] | USED) & !ROLL_MASK;
        return pick_up(ctx, e, fx, slot, secure);
    }
    let asked = match reroll::other_choice(pos, slot) {
        Choice::Asked(_) => true,
        Choice::None => false,
        // (m37 r6, class a) `reroll::other_choice` never answers Unknown.
        Choice::Unknown => {
            debug_assert!(false, "reroll::other_choice undecided");
            return Flow::Unported;
        }
    };
    if !asked {
        return fail_pick_up(e, fx, false);
    }
    e.p[STATE] |= AWAITING;
    reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM);
    if D::RECORDS {
        crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
    }
    Flow::Continue
}

/// (m37 r10) `offer_rescue` under Secure the Ball for a picker who is not the acting player
/// (the player on the ball after Trickster): 1121 :320-328 `ask_for_reroll_if_available_request`
/// for him, which resolves the re-roll skill with `find_player_reroll_source` (his Sure Hands,
/// used or not: the request's ignore set is read for the acting player only), then
/// `re_roll_offer`: no automatic use, no modifier choice. The dialog is raised
/// ([`secure_offer_other`]) and the step records "TRR"; else the failure. The answer comes back
/// through `use_source_for` as the other rescue's does.
fn secure_rescue_other<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, slot: u8) -> Flow {
    reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::PICK_UP);
    if e.p[STATE] & USED != 0 || secure_offer_other(&ctx.pos, slot) != Offer::Asked {
        return fail_pick_up(e, fx, false);
    }
    e.p[STATE] |= AWAITING;
    reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM);
    if D::RECORDS {
        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
    }
    Flow::Continue
}

/// `re_roll_offer(game, picker, "PICKUP", .., find_player_reroll_source(picker))` for a picker
/// who is not the acting player: his skill that re-rolls a pick-up (Sure Hands, no used check)
/// raises the dialog whatever the team re-roll (bb2025: `team_re_roll_option` true, recorded
/// "TRR"); without it the mechanic's own terms, [`reroll::other_offer`] (his unused single-die
/// skill, the team re-roll or the mascot of the re-roll team, never Pro).
pub fn secure_offer_other(pos: &Position, slot: u8) -> Offer {
    if pos.players[slot as usize].has_skill(SkillId::SureHands) {
        return Offer::Asked;
    }
    reroll::other_offer(pos, slot)
}

/// `use_reroll(source, picker)` for the recorded source: the team re-roll (or the source the
/// command named, which `use_team` takes first) or a skill, for `slot`.
fn use_source_for<D: Dice>(pos: &mut Position, dice: &mut D, src: i16, slot: u8) -> Option<bool> {
    if slot == pos.acting.slot {
        return reroll::use_source(pos, dice, src);
    }
    if src == source::TEAM {
        reroll::use_team(pos, dice, slot)
    } else if src == source::SURE_HANDS {
        reroll::use_skill(pos, dice, slot, SkillId::SureHands)
    } else {
        None
    }
}

/// `fail_pick_up`: `prevent_pickup` is `consider_prevent_pickup` and the picker's
/// `preventPickup` (only the failure of `pick_up_1121` considers it).
fn fail_pick_up(e: &Entry, fx: &mut Fx, prevent_pickup: bool) -> Flow {
    let goto = e.p[OPTIONAL] == 0 && !prevent_pickup;
    fx.publish(ParamKey::FeedingAllowed, 0);
    if goto {
        fx.publish(ParamKey::EndTurn, 1);
    }
    fx.publish(ParamKey::CatchScatterThrowInMode, FAILED_PICK_UP);
    if goto {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
    } else {
        Flow::Next
    }
}

/// Whether the step waits at the re-roll offer of a failed pick-up (not at the pick-up choice).
/// Read by the legal list.
pub(crate) fn re_roll_wait(e: &Entry) -> bool {
    e.p[STATE] & AWAITING != 0 && reroll::action_of(e.p[STATE], RR_SHIFT) == action::PICK_UP
}

/// `handle_command_1121`: the answer to the re-roll prompt.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // CLIENT_PICK_UP_CHOICE sets `attemptPickUp`; the step runs again (a recorded source stays).
    if a.kind == act::PICK_UP_CHOICE {
        e.p[ATTEMPT] = (a.a != 0) as i16;
        return start(ctx, e, fx);
    }
    // Any other command runs the step again (`_ => execute_step`): while it waits, with the
    // recorded team re-roll.
    if a.kind != act::USE_RE_ROLL && a.kind != act::DECLINE_RE_ROLL {
        return start(ctx, e, fx);
    }
    if e.p[STATE] & AWAITING == 0 || reroll::action_of(e.p[STATE], RR_SHIFT) != action::PICK_UP {
        return Flow::Unported;
    }
    let pos = &ctx.pos;
    let src = match a.kind {
        act::DECLINE_RE_ROLL => source::NONE,
        act::USE_RE_ROLL => {
            // A bare accept is the team re-roll when the prompt lists one, else the offered
            // skill, which here is a single-die skill.
            let secure = pos.acting.action == Some(PlayerAction::SecureTheBall);
            let slot = pos.acting.slot;
            let other = picker(pos, e);
            if other != slot && other != NO_SLOT && !secure && pos.g.named_re_roll == reroll::named::NONE {
                // The dialog of a picker who is not the acting player (`rescue_other`): the team
                // re-roll when listed, else his single-die skill, named here for `use_team`.
                match reroll::other_choice(pos, other) {
                    Choice::Asked(Bare::Team) => {}
                    Choice::Asked(Bare::Skill(s)) => ctx.pos.g.named_re_roll = reroll::named::skill(s),
                    _ => return Flow::Unported,
                }
                reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM);
                return start(ctx, e, fx);
            }
            // A named source (a skill, the mascot, Pro) is recorded instead, and `use_reroll`
            // spends it first whatever the step hands it: the payload records the team re-roll
            // in its place (the step does not wait again after a re-roll).
            let team = if slot == NO_SLOT {
                false
            } else if pos.g.named_re_roll != reroll::named::NONE {
                true
            } else if secure {
                !reroll::has_unused_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)
                    && reroll::offer(pos, action::PICK_UP, true) == Offer::Asked
            } else {
                reroll::choice(pos, action::PICK_UP, false) == Choice::Asked(Bare::Team)
            };
            if !team {
                return Flow::Unported;
            }
            source::TEAM
        }
        _ => return Flow::Unported,
    };
    reroll::set_source(&mut e.p[STATE], RR_SHIFT, src);
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let on = (p.v != 0) as i16;
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::Skip => e.p[IGNORE] = e.p[IGNORE] & !IGNORE_BIT | on,
        ParamKey::FollowupChoice => e.p[IGNORE] = e.p[IGNORE] & !IGNORE_BIT | (1 - on),
        ParamKey::PickUpOptional => {
            e.p[OPTIONAL] = on;
            e.p[IGNORE] &= !IGNORE_BIT;
        }
        ParamKey::AttemptPickUp => {
            e.p[ATTEMPT] = on;
            e.p[IGNORE] &= !IGNORE_BIT;
        }
        // The engine stores `Some(id)` whatever the id; an id that is no player is not held.
        ParamKey::PlayerOnBallId => {
            if p.v < 0 || p.v >= crate::board::SLOTS as i32 {
                return Recv::Unknown;
            }
            e.p[IGNORE] = e.p[IGNORE] & IGNORE_BIT | ((p.v as i16 + 1) << ON_BALL_SHIFT);
        }
        // step_pick_up.rs:170 stores the id, and `pickup_player_id` (:184-188) makes him the
        // picker ahead of the acting player. Raiding Party's own PickUp carries the moved
        // team-mate (step_raiding_party.rs:233-235, `raiding_party::pick_up`): he picks up the
        // loose ball he was moved onto. `NO_PLAYER` is `None`.
        ParamKey::ThrownPlayerId => {
            let w = if p.v as i16 == NO_PLAYER {
                0
            } else if p.v < 0 || p.v >= crate::board::SLOTS as i32 {
                return Recv::Unknown;
            } else {
                p.v as i16 + 1
            };
            e.p[SECURE_THE_BALL] = e.p[SECURE_THE_BALL] & SECURE_BIT | (w << THROWN_SHIFT);
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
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
            assert_eq!(flow, if ok { Flow::Next } else { FAILED }, "{action:?} {base} {roll}");
            assert_eq!(c.dice.main_calls(), 1);
            assert_eq!(c.pos.g.ball_moving, !ok);
            assert_eq!(e.p[SECURE_THE_BALL], 0);
            assert_eq!(fx.published(0).is_none(), ok);
        }
    }

    const FAILED: Flow = Flow::Goto(Label::SCATTER_BALL);

    fn picker(rolls: &'static [i32], action: PlayerAction, skill: Option<SkillId>, rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = ctx(rolls, action);
        c.pos.players[3].base_agility = 3;
        c.pos.turn[0].rerolls = rerolls;
        if let Some(skill) = skill {
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[3].set_skills(skills);
        }
        c
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, kind: u8) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(kind, 0, 0), &mut fx);
        (flow, fx)
    }

    /// (roll, re-roll used, awaiting, action, source)
    fn state(e: &Entry) -> (i16, bool, bool, i16, i16) {
        let w = e.p[STATE];
        (w & ROLL_MASK, w & USED != 0, w & AWAITING != 0, reroll::action_of(w, RR_SHIFT), reroll::source_of(w, RR_SHIFT))
    }

    /// step_pick_up.rs `failure_without_reroll_goes_to_label`, `failure_publishes_end_turn_and_
    /// catch_mode`, `optional_pick_up_failure_returns_next_step_not_goto_label`.
    #[test]
    fn a_failure_without_a_re_roll_publishes_the_failed_pick_up() {
        let mut c = picker(&[2], PlayerAction::Move, None, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), FAILED);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::FeedingAllowed, v: 0 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP }));
        assert!(fx.published(3).is_none());
        assert_eq!(
            crate::steps::catch_scatter_throw_in::MODE_NAMES[FAILED_PICK_UP as usize + 1],
            "failedPickUp"
        );
        assert!(c.pos.g.ball_moving);
        // An optional pick-up: the next step, no END_TURN.
        let mut c = picker(&[2], PlayerAction::Move, None, 0);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::PickUpOptional, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::AttemptPickUp, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::FeedingAllowed, v: 0 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP }));
        assert!(fx.published(2).is_none());
    }

    /// step_pick_up.rs `failure_with_trr_offers_reroll_prompt`, `accept_reroll_then_success_
    /// returns_next_step`, `decline_reroll_goes_to_failure_label`.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let mut c = picker(&[2, 4], PlayerAction::Move, None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(state(&e), (2, false, true, action::PICK_UP, source::TEAM));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!(state(&e), (4, true, false, action::PICK_UP, source::TEAM));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, c.pos.g.ball_moving), (2, 1, false));
        // The second roll fails: no further offer.
        let mut c = picker(&[2, 2], PlayerAction::Move, None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let (flow, fx) = answer(&mut c, &mut e, act::USE_RE_ROLL);
        assert_eq!(flow, FAILED);
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        // Declined.
        let mut c = picker(&[2], PlayerAction::Move, None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let (flow, fx) = answer(&mut c, &mut e, act::DECLINE_RE_ROLL);
        assert_eq!(flow, FAILED);
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        // A Loner whose roll fails: the re-roll is spent, the pick-up is not rolled again.
        let mut c = picker(&[2, 3], PlayerAction::Move, Some(SkillId::Loner), 2);
        c.pos.players[3].loner = 4;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        // Another command runs the step again with the recorded team re-roll (`_ =>
        // execute_step`); an answer at a step that does not wait is not held.
        let mut c = picker(&[2, 4], PlayerAction::Move, None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::END_TURN).0, Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert_eq!(answer(&mut c, &mut entry(), act::USE_RE_ROLL).0, Flow::Unported);
    }

    /// step_pick_up.rs `sure_hands_re_rolls_by_itself_without_a_modifier_option`: no prompt,
    /// no team re-roll spent; a second failure is final.
    #[test]
    fn sure_hands_re_rolls_by_itself() {
        let mut c = picker(&[2, 3], PlayerAction::Move, Some(SkillId::SureHands), 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(state(&e), (3, true, false, action::PICK_UP, source::SURE_HANDS));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, c.pos.g.ball_moving), (2, 2, false));
        let mut c = picker(&[2, 2], PlayerAction::Move, Some(SkillId::SureHands), 2);
        assert_eq!(run(&mut c, &mut entry()), FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 2));
    }

    /// step_pick_up.rs `secure_the_ball_with_sure_hands_and_no_team_re_roll_asks_nothing`:
    /// Secure the Ball leaves Sure Hands out; the team re-roll is offered as ever.
    #[test]
    fn secure_the_ball_ignores_sure_hands() {
        let mut c = picker(&[1], PlayerAction::SecureTheBall, Some(SkillId::SureHands), 0);
        assert_eq!(run(&mut c, &mut entry()), FAILED);
        assert_eq!(c.dice.main_calls(), 1);
        let mut c = picker(&[1, 2], PlayerAction::SecureTheBall, Some(SkillId::SureHands), 1);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(state(&e), (1, false, true, action::PICK_UP, source::TEAM));
        let (flow, fx) = answer(&mut c, &mut e, act::USE_RE_ROLL);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
    }

    #[test]
    fn a_failed_roll_with_a_modifier_option_or_an_undecided_offer_is_unported() {
        let mut c = picker(&[2], PlayerAction::Move, Some(SkillId::ConsummateProfessional), 2);
        // (m37) Refused at entry (`entry::class_c`), asserted at the site.
        crate::entry::assert_refused_at_entry(Flow::Unported, || run(&mut c, &mut entry()));
        let mut c = picker(&[2], PlayerAction::Move, None, 2);
        c.pos.g.home_playing = false;
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 1);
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
            assert_eq!(run(&mut c, &mut entry()), if ok { Flow::Next } else { FAILED });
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
        assert_eq!(run(&mut c, &mut entry()), FAILED);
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

    /// `execute_step_1121`'s `!has_tacklezones` branch (the 1121 form of
    /// `failure_publishes_end_turn_and_catch_mode`): no die, FAILED_PICK_UP, END_TURN for a player
    /// of the acting team without `preventPickup`, the failure label even for an optional
    /// pick-up; FEEDING_ALLOWED is not published.
    #[test]
    fn a_picker_without_tackle_zones_fails_without_a_roll() {
        let mode = Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP };
        let end_turn = Param { key: ParamKey::EndTurn, v: 1 };
        // (home playing, preventPickup) -> END_TURN
        for (home_playing, prevent, ends) in [(true, false, true), (false, false, false), (true, true, false)] {
            let mut c = ctx(&[], PlayerAction::Move);
            c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE | BIT_HYPNOTIZED));
            c.pos.g.home_playing = home_playing;
            if prevent {
                crate::steps::catch_scatter_throw_in::tests::grant(&mut c.pos, 3, prop::PREVENT_PICKUP);
            }
            let mut e = entry();
            set_param(&mut e, &Param { key: ParamKey::PickUpOptional, v: 1 });
            set_param(&mut e, &Param { key: ParamKey::AttemptPickUp, v: 1 });
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), FAILED);
            assert_eq!(c.dice.main_calls(), 0);
            assert_eq!(fx.published(0), Some(mode));
            assert_eq!(fx.published(1), if ends { Some(end_turn) } else { None });
            assert!(fx.published(2).is_none());
            assert!(c.pos.g.ball_moving);
        }
    }

    /// `pick_up_1121`'s `prevent` branch with `fail_pick_up(.., true)`: no die; `preventHoldBall`
    /// is the plain failure (FEEDING_ALLOWED false, END_TURN, the mode, the label);
    /// `preventPickup` goes on to the next step without END_TURN.
    #[test]
    fn a_picker_who_may_not_hold_the_ball_fails_without_a_roll() {
        let feeding = Param { key: ParamKey::FeedingAllowed, v: 0 };
        let mode = Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP };
        let end_turn = Param { key: ParamKey::EndTurn, v: 1 };
        let mut c = ctx(&[], PlayerAction::Move);
        crate::steps::catch_scatter_throw_in::tests::grant(&mut c.pos, 3, prop::PREVENT_HOLD_BALL);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), FAILED);
        assert_eq!((fx.published(0), fx.published(1), fx.published(2)), (Some(feeding), Some(end_turn), Some(mode)));
        let mut c = ctx(&[], PlayerAction::Move);
        crate::steps::catch_scatter_throw_in::tests::grant(&mut c.pos, 3, prop::PREVENT_PICKUP);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!((fx.published(0), fx.published(1), fx.published(2)), (Some(feeding), Some(mode), None));
        assert_eq!(c.dice.main_calls(), 0);
        assert!(c.pos.g.ball_moving);
    }

    #[test]
    fn the_parameters_set_ignore_as_the_engine_does() {
        let mut e = entry();
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::FollowupChoice, 0), Recv::Pass);
        assert_eq!(give(ParamKey::PlayerOnBallId, NO_PLAYER as i32), Recv::Unknown);
        assert_eq!(give(ParamKey::ThrownPlayerId, NO_PLAYER as i32), Recv::Pass);
        // (class a) A thrown player, which cannot come, is ignored.
        assert_eq!(give(ParamKey::ThrownPlayerId, 3), Recv::Pass);
        assert_eq!(e.p[IGNORE], 1);
        set_param(&mut e, &Param { key: ParamKey::FollowupChoice, v: 1 });
        assert_eq!(e.p[IGNORE], 0);
        set_param(&mut e, &Param { key: ParamKey::Skip, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::AttemptPickUp, v: 1 });
        assert_eq!((e.p[IGNORE], e.p[ATTEMPT]), (0, 1));
        // PLAYER_ON_BALL_ID shares the word with `ignore` and leaves it.
        set_param(&mut e, &Param { key: ParamKey::Skip, v: 1 });
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerOnBallId, v: 63 }), Recv::Pass);
        assert_eq!((e.p[IGNORE] & IGNORE_BIT, on_ball(&e)), (1, 63));
        set_param(&mut e, &Param { key: ParamKey::FollowupChoice, v: 1 });
        assert_eq!((e.p[IGNORE] & IGNORE_BIT, on_ball(&e)), (0, 63));
    }

    /// (m37 r10) 1121 offerRescue :320-328 under Secure the Ball for the player on the ball
    /// after Trickster (not the acting player): `ask_for_reroll_if_available_request` resolves
    /// his Sure Hands (the ignore set is the acting player's only), which raises the "TRR"
    /// dialog with no automatic use; without a re-roll of any kind the failure. The roll is
    /// against 2+ (Secure the Ball's agility) for him too.
    #[test]
    fn secure_the_ball_by_the_player_on_the_ball_asks_with_his_sure_hands() {
        let rig = |rolls, skill: Option<SkillId>| {
            let mut c = ctx(rolls, PlayerAction::SecureTheBall);
            c.pos.board.set_coord(3, Coord::new(9, 9));
            c.pos.board.set_coord(40, Coord::new(5, 5));
            c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
            c.pos.players[40].base_agility = 5;
            if let Some(s) = skill {
                let mut skills = SkillSet::EMPTY;
                skills.insert(s);
                c.pos.players[40].set_skills(skills);
            }
            let mut e = entry();
            set_param(&mut e, &Param { key: ParamKey::PlayerOnBallId, v: 40 });
            set_param(&mut e, &Param { key: ParamKey::PickUpOptional, v: 1 });
            (c, e)
        };
        // A 2 passes Secure the Ball's 2+ whatever his agility.
        let (mut c, mut e) = rig(&[2], None);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.ball_moving);
        // A 1 with his Sure Hands: the dialog, no die more, "TRR" recorded.
        let (mut c, mut e) = rig(&[1], Some(SkillId::SureHands));
        assert_eq!(secure_offer_other(&c.pos, 40), Offer::Asked);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(state(&e), (1, false, true, action::PICK_UP, source::TEAM));
        assert_eq!(c.dice.main_calls(), 1);
        assert!(re_roll_wait(&e));
        // Declined: the failure of the optional pick-up.
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Next);
        assert!(c.pos.g.ball_moving);
        // Nothing to re-roll with (his team's re-rolls are not the re-roll team's): the failure.
        let (mut c, mut e) = rig(&[1], None);
        c.pos.turn[1].rerolls = 2;
        assert_eq!(secure_offer_other(&c.pos, 40), Offer::None);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[1].rerolls), (1, 2));
    }

    /// step_pick_up.rs `pickup_player_id` (the override first) and the Trickster's optional
    /// pick-up: the player on the ball picks up; CLIENT_PICK_UP_CHOICE sets `attemptPickUp`.
    /// His failed roll: `rescue_other`.
    #[test]
    fn the_player_on_the_ball_picks_up() {
        let on_ball_entry = || {
            let mut e = entry();
            set_param(&mut e, &Param { key: ParamKey::PlayerOnBallId, v: 40 });
            set_param(&mut e, &Param { key: ParamKey::PickUpOptional, v: 1 });
            e
        };
        let rig = |rolls| {
            let mut c = ctx(rolls, PlayerAction::Move);
            c.pos.board.set_coord(3, Coord::new(9, 9));
            c.pos.board.set_coord(40, Coord::new(5, 5));
            c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
            c.pos.players[40].base_agility = 3;
            c
        };
        // Not attempted: the next step without a die.
        let mut c = rig(&[]);
        assert_eq!(run(&mut c, &mut on_ball_entry()), Flow::Next);
        // Attempted, a 3: picked up.
        let mut c = rig(&[3]);
        let mut e = on_ball_entry();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving), (1, false));
        // A 2 by a player of the other team without a re-roll skill: `offer_rescue` raises no
        // dialog (no team re-roll, no mascot, no Pro for him), the failure of the optional
        // pick-up: the next step, FEEDING_ALLOWED false and the mode, no END_TURN.
        let mut c = rig(&[2]);
        c.pos.turn[1].rerolls = 2;
        let mut e = on_ball_entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving, c.pos.turn[1].rerolls), (1, true, 2));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::FeedingAllowed, v: 0 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: FAILED_PICK_UP }));
        assert!(fx.published(2).is_none());
        // Consummate Professional (`find_options`): not held.
        let mut c = rig(&[2]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ConsummateProfessional);
        c.pos.players[40].set_skills(skills);
        let mut e = on_ball_entry();
        // (m37) Refused at entry (`entry::class_c`), asserted at the site.
        crate::entry::assert_refused_at_entry(Flow::Unported, || command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()));
        // His Sure Hands (find_player_reroll_source) re-rolls at once.
        let mut c = rig(&[2, 3]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SureHands);
        c.pos.players[40].set_skills(skills);
        let mut e = on_ball_entry();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving), (2, false));
        // His single-die skill raises the dialog; a bare accept uses it.
        let mut c = rig(&[2, 3]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::HalflingLuck);
        c.pos.players[40].set_skills(skills);
        let mut e = on_ball_entry();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving), (2, false));
        assert!(c.pos.used[40].has(SkillId::HalflingLuck));
        // Declined: the failure.
        let mut c = rig(&[2]);
        c.pos.players[40].set_skills(skills);
        let mut e = on_ball_entry();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PICK_UP_CHOICE, 1, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// step_pick_up.rs :170 (THROWN_PLAYER_ID stored) and `pickup_player_id` :184-188 (the
    /// override, then the thrown player, then the acting player): the team-mate Raiding Party
    /// moved onto a loose ball (step_raiding_party.rs :233-235) picks it up, though the acting
    /// player stands elsewhere (seed 1134 of old_world_alliance v dwarf, coverage bias 1).
    #[test]
    fn the_thrown_player_picks_up() {
        const MATE: i32 = 4;
        let thrown_entry = |v: i32| {
            let mut e = entry();
            set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v });
            e
        };
        let rig = |rolls| {
            let mut c = ctx(rolls, PlayerAction::Move);
            c.pos.board.set_coord(3, Coord::new(9, 9));
            c.pos.board.set_coord(MATE as u8, Coord::new(5, 5));
            c.pos.board.set_state(MATE as u8, PState(STANDING | BIT_ACTIVE));
            c.pos.players[MATE as usize].base_agility = 3;
            c
        };
        // No thrown player: the acting player is not on the ball, the next step without a die.
        let mut c = rig(&[]);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        assert!(c.pos.g.ball_moving);
        // NO_PLAYER is `None`.
        let mut c = rig(&[]);
        assert_eq!(run(&mut c, &mut thrown_entry(NO_PLAYER as i32)), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        // The thrown player, a 3: picked up, the ball stops moving.
        let mut c = rig(&[3]);
        let mut e = thrown_entry(MATE);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving), (1, false));
        // secureTheBallUsed shares the word and leaves the thrown player alone.
        assert_eq!(thrown(&e), MATE as u8);
        assert_eq!(e.p[SECURE_THE_BALL] & SECURE_BIT, 0);
        // A 2 without any re-roll: the failure, END_TURN, to the failure label.
        let mut c = rig(&[2]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut thrown_entry(MATE), &mut fx), Flow::Goto(Label::SCATTER_BALL));
        assert_eq!((c.dice.main_calls(), c.pos.g.ball_moving), (1, true));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        // The player on the ball comes first: here the acting player, who is not on it.
        let mut c = rig(&[]);
        let mut e = thrown_entry(MATE);
        set_param(&mut e, &Param { key: ParamKey::PlayerOnBallId, v: 3 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        // Cleared again with NO_PLAYER.
        let mut e = thrown_entry(MATE);
        set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: NO_PLAYER as i32 });
        assert_eq!(thrown(&e), NO_SLOT);
    }

    /// (m37 ledger) bb2025 Big Hand (`ignoreTacklezonesWhenPickingUp`,
    /// `ignoreWeatherWhenPickingUp`, a pick-up modifier of 0): the pick-up ignores the opposing
    /// tackle zones and the pouring rain; a helping modifier (Extra Arms) still counts.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/BigHand.java
    #[test]
    fn big_hand_ignores_the_negative_pick_up_modifiers() {
        let rig = |skills: &[SkillId]| {
            let mut pos = Position::blank();
            pos.g.weather = Weather::PouringRain;
            pos.board.set_coord(1, Coord::new(10, 7));
            pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
            for (s, at) in [(40, Coord::new(11, 7)), (41, Coord::new(9, 8))] {
                pos.board.set_coord(s, at);
                pos.board.set_state(s, PState(STANDING));
            }
            let mut set = SkillSet::EMPTY;
            for s in skills {
                set.insert(*s);
            }
            pos.players[1].set_skills(set);
            pos
        };
        // Rain 1 and two tackle zones.
        assert_eq!(modifier_sum(&rig(&[]), 1), 3);
        assert_eq!(minimum_roll(3, modifier_sum(&rig(&[]), 1)), 6);
        let big = rig(&[SkillId::BigHand]);
        assert!(big.players[1].has_prop(prop::IGNORE_TACKLEZONES_WHEN_PICKING_UP));
        assert!(big.players[1].has_prop(prop::IGNORE_WEATHER_WHEN_PICKING_UP));
        assert_eq!(modifier_sum(&big, 1), 0);
        assert_eq!(minimum_roll(3, modifier_sum(&big, 1)), 3);
        assert_eq!(modifier_sum(&rig(&[SkillId::BigHand, SkillId::ExtraArms]), 1), -1);
    }
}
