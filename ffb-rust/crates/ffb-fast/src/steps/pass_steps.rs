//! The steps of the bb2025 Pass sequence between INIT_PASSING and END_PASSING
//! (`generator/bb2025/pass.rs`), one module a step:
//!
//! - [`bombardier`]: `step/action/pass/step_bombardier.rs` with the bb2025 Bombardier hook;
//! - [`animosity`]: `step/action/pass/step_animosity.rs` with the bb2025 Animosity hook;
//! - [`pass_block`]: `step/mixed/pass/step_pass_block.rs`;
//! - [`dispatch_passing`]: `step/action/pass/step_dispatch_passing.rs`;
//! - [`pass`]: `step/bb2025/pass/step_pass.rs`;
//! - [`missed_pass`]: `step/bb2025/pass/step_missed_pass.rs`;
//! - [`intercept`]: `step/bb2025/pass/step_intercept.rs`;
//! - [`resolve_pass`]: `step/bb2025/pass/step_resolve_pass.rs`;
//! - [`hand_over`]: `step/bb2025/pass/step_hand_over.rs`.
//!
//! The pass state the engine keeps on the game (`pass_result`, `pass_catcher_id`, the
//! interception fields) is not in `Position`: here the result travels as PASS_ACCURATE and the
//! catcher as CATCHER_ID, which every pass sequence sets anew. Reports, events, statistics and
//! the range ruler are not held.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::stack::Entry;
use crate::steps::NO_PLAYER;

/// The slot of a payload word that holds slot + 1 (0 = none).
fn slot_of(word: i16) -> Slot {
    if word == 0 {
        NO_SLOT
    } else {
        (word - 1) as Slot
    }
}

/// Stores a player parameter as slot + 1; `false` for a value that is no slot.
fn put_slot(e: &mut Entry, at: usize, v: i32) -> bool {
    e.p[at] = if v == NO_PLAYER as i32 {
        0
    } else if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        return false;
    };
    true
}

/// `StepBombardier`: nothing but the Bombardier hook, which makes a bomb throw a bomb turn.
pub mod bombardier {
    use crate::dice::Dice;
    use crate::enums::PlayerAction;
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// Unported: a bomb action outside a bomb turn (the bomb turn mode).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let bomb = matches!(pos.acting.action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb));
        if bomb && !is_bomb_turn(pos.g.turn_mode) {
            return Flow::Unported;
        }
        Flow::Next
    }

    /// `set_parameter`: nothing is taken.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepAnimosity` with `AnimosityBehaviour` (bb2025).
pub mod animosity {
    use super::{put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey};
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::state::ap;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_FAILURE: usize = 0;
    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 1;

    /// The re-roll state is written only by the animosity roll, which is not played here: a
    /// step that holds one is not loaded (no name is known).
    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::new("reRolledAction", 2, FieldKind::Names(&[]), 0),
        Field::new("reRollSource", 3, FieldKind::Names(&[]), 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// A bomb turn goes on. With a thrower who has to roll to pass the ball on and a catcher,
    /// the keywords decide whether the roll is made: unported. Else the acting player's
    /// animosity flag decides.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        if is_bomb_turn(pos.g.turn_mode) {
            return Flow::Next;
        }
        let thrower = pos.g.thrower;
        if thrower != NO_SLOT
            && slot_of(e.p[CATCHER]) != NO_SLOT
            && pos.players[thrower as usize].has_prop(prop::HAS_TO_ROLL_TO_PASS_BALL_ON)
        {
            return Flow::Unported;
        }
        if pos.acting.flag(ap::SUFFERING_ANIMOSITY) {
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
        } else {
            Flow::Next
        }
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    return Recv::Unknown;
                }
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepPassBlock` (bb2020 + bb2025) with the mixed On the Ball mechanic.
pub mod pass_block {
    use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, PlayerAction};
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_END: usize = 0;
    pub const FLAGS: usize = 1;
    pub const F_END_TURN: i16 = 1 << 0;
    pub const F_END_PLAYER_ACTION: i16 = 1 << 1;

    /// `oldTurnMode` is written while the pass-block turn runs, which is not played here: a
    /// step that holds one is not loaded (no name is known).
    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::bit("endTurn", FLAGS, 0),
        Field::bit("endPlayerAction", FLAGS, 1),
        Field::bit("goingForIt", FLAGS, 2),
        Field::new("currentMove", 2, FieldKind::Int, 0),
        Field::new("oldTurnMode", 3, FieldKind::Names(&[]), 0),
    ];
    pub const UNSET: &[&str] = &["oldPlayerStates"];

    /// No thrower, a bomb turn, a hand-over: the next step. A pass with nobody of the other
    /// team who may move when the opponent passes (and has tackle zones): the next step.
    /// Unported: a dump-off, and the pass-block turn itself.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let thrower = pos.g.thrower;
        if thrower == NO_SLOT || is_bomb_turn(pos.g.turn_mode) {
            return Flow::Next;
        }
        match pos.g.thrower_action {
            Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove) => return Flow::Next,
            Some(PlayerAction::DumpOff) => return Flow::Unported,
            _ => {}
        }
        let mut s = 0;
        while s < SLOTS {
            if is_home_slot(s as Slot) != is_home_slot(thrower)
                && pos.players[s].has_prop(prop::CAN_MOVE_WHEN_OPPONENT_PASSES)
                && pos.board.state(s as Slot).is_some_and(|st| st.has_tacklezones())
            {
                return Flow::Unported;
            }
            s += 1;
        }
        Flow::Next
    }

    /// `set_parameter`. END_TURN and END_PLAYER_ACTION are consumed only by the step that
    /// resumes a pass-block turn, which is never this one.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::EndTurn => e.p[FLAGS] = e.p[FLAGS] & !F_END_TURN | if p.v != 0 { F_END_TURN } else { 0 },
            ParamKey::EndPlayerAction => {
                e.p[FLAGS] = e.p[FLAGS] & !F_END_PLAYER_ACTION | if p.v != 0 { F_END_PLAYER_ACTION } else { 0 }
            }
            ParamKey::PassBlockResume => return Recv::Unknown,
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepDispatchPassing`.
pub mod dispatch_passing {
    use super::put_slot;
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey, PlayerAction};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_END: usize = 0;
    pub const GOTO_ON_HAIL_MARY_PASS: usize = 1;
    pub const GOTO_ON_HAND_OVER: usize = 2;
    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 3;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::label("gotoLabelOnHailMaryPass", GOTO_ON_HAIL_MARY_PASS),
        Field::label("gotoLabelOnHandOver", GOTO_ON_HAND_OVER),
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    /// Unported: no thrower or no thrower action (the engine step waits).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let Some(action) = pos.g.thrower_action else {
            return Flow::Unported;
        };
        if pos.g.thrower == NO_SLOT {
            return Flow::Unported;
        }
        let label = |at: usize| Flow::Goto(Label::from_u8(e.p[at] as u8));
        match action {
            PlayerAction::Pass | PlayerAction::ThrowBomb | PlayerAction::DumpOff => Flow::Next,
            PlayerAction::HailMaryPass | PlayerAction::HailMaryBomb => label(GOTO_ON_HAIL_MARY_PASS),
            PlayerAction::HandOver => label(GOTO_ON_HAND_OVER),
            _ => label(GOTO_ON_END),
        }
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::GotoLabelOnHailMaryPass => e.p[GOTO_ON_HAIL_MARY_PASS] = p.v as i16,
            ParamKey::GotoLabelOnHandOver => e.p[GOTO_ON_HAND_OVER] = p.v as i16,
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    return Recv::Unknown;
                }
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepPass` (bb2025): the pass roll of the acting player's PASS.
///
/// Ported: the range and the modifiers (`crate::passing`), the roll (none without a passing
/// ability or out of range), accurate, inaccurate and fumble, the pass out of range (the ball
/// stays with the thrower), and the re-roll offer of a failed pass with its answer (the team
/// re-roll as `crate::reroll` decides it; declined or not usable, the first result stands).
///
/// Unported, each at its branch: no thrower or thrower action (the step waits); a thrower who
/// is not the acting player or does not PASS (bombs, the dump-off); a thrower who passes to a
/// partner without modifiers; a natural 1 of a thrower who does not drop fumbles (Safe Pass);
/// a failed pass of a thrower with Pass or The Ballista (the skill is offered) or who can add
/// his strength to the pass (the result is asked about); an offer `reroll::offer` does not
/// decide; USING_MODIFYING_SKILL.
pub mod pass {
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::passing::{evaluate_pass, pass_distance, pass_minimum_roll, pass_modifiers, PassOutcome};
    use crate::props::prop;
    use crate::reroll::{self, action, source, Answered, Offer};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::state::stat;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    pub const GOTO_ON_END: usize = 0;
    pub const GOTO_ON_MISSED_PASS: usize = 1;
    pub const GOTO_ON_SAVED_FUMBLE: usize = 2;
    pub const ROLL: usize = 3;
    pub const MINIMUM_ROLL: usize = 4;
    /// The re-roll state (`crate::reroll`), from bit 0.
    pub const RR: usize = 5;

    /// `PassOutcome` as PASS_RESULT carries it.
    pub const RESULT_COMPLETE: i32 = 0;
    pub const RESULT_INACCURATE: i32 = 1;
    pub const RESULT_FUMBLE: i32 = 2;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::label("gotoLabelOnMissedPass", GOTO_ON_MISSED_PASS),
        Field::label("gotoLabelOnSavedFumble", GOTO_ON_SAVED_FUMBLE),
        Field::new("roll", ROLL, FieldKind::Int, 0),
        Field::new("minimumRoll", MINIMUM_ROLL, FieldKind::Int, 0),
        reroll::action_field(RR, 0),
        reroll::source_field(RR, 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "usingModifyingSkill", "usingSafePass"];

    /// `start` (`execute_step` with `with_passing_distance`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let thrower = pos.g.thrower;
        let Some(thrower_action) = pos.g.thrower_action else {
            return Flow::Unported;
        };
        if thrower == NO_SLOT || thrower != pos.acting.slot || thrower_action != PlayerAction::Pass {
            return Flow::Unported;
        }
        if pos.players[thrower as usize].has_prop(prop::CAN_PASS_TO_PARTNER_WITH_NO_MODIFIERS) {
            return Flow::Unported;
        }
        // The answer to the re-roll offer.
        let stands = match reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::PASS) {
            Answered::Unknown => return Flow::Unported,
            Answered::First => false,
            Answered::ReRoll => {
                e.p[ROLL] = 0;
                reroll::set_source(&mut e.p[RR], 0, source::NONE);
                false
            }
            Answered::Failed => true,
        };
        pos.g.ball_moving = true;
        let p = &pos.players[thrower as usize];
        let from = pos.board.coord(thrower);
        let distance = pass_distance(pos, from, pos.g.pass_coordinate);
        let modifiers = match distance {
            Some(d) => pass_modifiers(pos, thrower, d),
            None => 0,
        };
        let pa = p.stats[stat::PA] as i32;
        if e.p[ROLL] == 0 {
            let minimum = match distance {
                Some(d) => pass_minimum_roll(pa, d, modifiers),
                None => 0,
            };
            e.p[MINIMUM_ROLL] = minimum as i16;
            e.p[ROLL] = if minimum > 0 { ctx.dice.d6(RollKind::Pass) as i16 } else { 0 };
        }
        let Some(d) = distance else {
            // Out of range: never thrown. The ball stays with the thrower, the drive turns over.
            if from.is_some() {
                pos.g.ball = from;
                pos.g.ball_moving = false;
            }
            fx.publish(ParamKey::PassFumble, 1);
            fx.publish(ParamKey::DontDropFumble, 0);
            fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
            fx.publish(ParamKey::PassResultParam, RESULT_FUMBLE);
            return Flow::Next;
        };
        let result = evaluate_pass(pa, p.has_prop(prop::DONT_DROP_FUMBLES), e.p[ROLL] as i32, d, modifiers);
        let flow = match result {
            PassOutcome::Accurate => {
                if pos.g.pass_coordinate.is_some() {
                    pos.g.ball = pos.g.pass_coordinate;
                }
                fx.publish(ParamKey::PassResultParam, RESULT_COMPLETE);
                fx.publish(ParamKey::PassAccurate, 1);
                Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
            }
            // The Safe Pass dialog (after the re-roll offers).
            PassOutcome::SavedFumble => return Flow::Unported,
            PassOutcome::Fumble | PassOutcome::Inaccurate => {
                let adds_strength = p.has_prop(prop::CAN_ADD_STRENGTH_TO_PASS);
                if !stands && reroll::action_of(e.p[RR], 0) == action::NONE && pa > 0 {
                    if adds_strength || p.has_skill(SkillId::Pass) || p.has_skill(SkillId::TheBallista) {
                        return Flow::Unported;
                    }
                    match reroll::ask(pos, &mut e.p[RR], 0, action::PASS) {
                        Offer::Unknown => return Flow::Unported,
                        Offer::Asked => {
                            fx.publish(ParamKey::PassingDistance, d);
                            return Flow::Continue;
                        }
                        Offer::None => {}
                    }
                } else if adds_strength {
                    return Flow::Unported;
                }
                if result == PassOutcome::Fumble {
                    if from.is_some() {
                        pos.g.ball = from;
                        pos.g.ball_moving = false;
                    }
                    fx.publish(ParamKey::PassFumble, 1);
                    fx.publish(ParamKey::DontDropFumble, 0);
                    fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
                    fx.publish(ParamKey::PassResultParam, RESULT_FUMBLE);
                    fx.publish(ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32);
                    Flow::Next
                } else {
                    if pos.g.pass_coordinate.is_some() {
                        pos.g.ball = pos.g.pass_coordinate;
                    }
                    fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
                    fx.publish(ParamKey::PassResultParam, RESULT_INACCURATE);
                    Flow::Goto(Label::from_u8(e.p[GOTO_ON_MISSED_PASS] as u8))
                }
            }
        };
        fx.publish(ParamKey::PassingDistance, d);
        flow
    }

    /// `handle_command`: the answer to the re-roll offer.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if reroll::action_of(e.p[RR], 0) != action::PASS || !reroll::answer(&mut e.p[RR], 0, a.kind) {
            return Flow::Unported;
        }
        start(ctx, e, fx)
    }

    /// `set_parameter`; nothing is consumed. CATCHER_ID goes to the game's pass state, which is
    /// not held.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::GotoLabelOnFailure | ParamKey::GotoLabelOnMissedPass => e.p[GOTO_ON_MISSED_PASS] = p.v as i16,
            ParamKey::GotoLabelOnSuccess | ParamKey::GotoLabelOnSavedFumble => e.p[GOTO_ON_SAVED_FUMBLE] = p.v as i16,
            ParamKey::UsingModifyingSkill => return Recv::Unknown,
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepMissedPass` (bb2025): the inaccurate pass scatters up to three squares from the target.
pub mod missed_pass {
    use crate::dice::Dice;
    use crate::enums::PlayerAction;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::DIRECTIONS;
    use crate::steps::{Field, FieldKind};

    /// What the step writes while it runs is gone with it (it never waits here): a step that
    /// holds a direction is not loaded.
    pub const FIELDS: &[Field] = &[
        Field::new("rolls", 0, FieldKind::Count, 0),
        Field::new("coordinateFrom", 1, FieldKind::Coord, 0).plus_one(),
        Field::new("coordinateTo", 2, FieldKind::Coord, 0).plus_one(),
        Field::new("coordinate", 3, FieldKind::Coord, 0).plus_one(),
        Field::new("direction", 4, FieldKind::Names(&[]), 0),
        Field::new("roll", 5, FieldKind::Int, 0),
    ];
    pub const UNSET: &[&str] = &["doRoll", "reRolling", "directionArray"];

    /// Unported: a bomb, a Hail Mary pass (the Blast It dialog), a step that has rolled before,
    /// no pass coordinate.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if matches!(pos.g.thrower_action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb))
            || pos.acting.action == Some(PlayerAction::HailMaryPass)
            || e.p != [0; 6]
            || pos.g.pass_coordinate.is_none()
        {
            return Flow::Unported;
        }
        let mut start = pos.g.pass_coordinate;
        let mut end = start;
        let mut last_valid = start;
        let mut rolls = 0;
        while start.is_on_pitch() && rolls < 3 {
            let roll = ctx.dice.scatter_direction();
            end = start.step(DIRECTIONS[(roll - 1) as usize], 1);
            last_valid = if end.is_on_pitch() { end } else { start };
            rolls += 1;
            start = end;
        }
        pos.g.pass_coordinate = last_valid;
        pos.g.out_of_bounds = last_valid != end;
        pos.g.ball = last_valid;
        pos.g.ball_moving = true;
        pos.move_squares.clear();
        Flow::Next
    }

    /// `set_parameter`: PASS_RESULT (the game's pass state says the same), not consumed.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepIntercept` (bb2025): only the pass nobody can intercept.
pub mod intercept {
    use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey, PlayerAction};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::passing::can_intercept;
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    pub const GOTO_ON_FAILURE: usize = 0;

    /// Everything but the label is written by an interception, which is not played here: a
    /// step that holds a skill or a re-roll state is not loaded (no name is known).
    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
        Field::new("skill", 1, FieldKind::Names(&[]), 0),
        Field::new("interceptionRoll", 2, FieldKind::Int, 0),
        Field::bit("reRollUsed", 3, 0),
        Field::bit("awaitingRescue", 3, 1),
        Field::new("reRolledAction", 4, FieldKind::Names(&[]), 0),
        Field::new("reRollSource", 5, FieldKind::Names(&[]), 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

    /// `find_interceptors` has somebody: a player of the thrower's opponents on a square, with
    /// tackle zones, who may catch, under the ruler. (A thrower whose passes are not intercepted
    /// leaves only those who cancel that; they are not told apart here, so such a thrower is
    /// treated as any other.)
    fn has_interceptor(pos: &crate::state::Position, thrower: Slot) -> bool {
        let from = pos.board.coord(thrower);
        let to = pos.g.pass_coordinate;
        if from.is_none() || to.is_none() {
            return false;
        }
        let mut s = 0;
        while s < SLOTS {
            let c = pos.board.coord(s as Slot);
            if is_home_slot(s as Slot) != is_home_slot(thrower)
                && c.is_some()
                && pos.board.state(s as Slot).is_some_and(|st| st.has_tacklezones())
                && !pos.players[s].has_prop(prop::PREVENT_CATCH)
                && can_intercept(from, to, c)
            {
                return true;
            }
            s += 1;
        }
        false
    }

    /// No thrower, a Hail Mary: the failure label. Nobody to intercept: INTERCEPTOR_ID none and
    /// the failure label. Unported: a possible interceptor (the choice and the roll).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let label = Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
        let thrower = pos.g.thrower;
        if thrower == NO_SLOT {
            return label;
        }
        if matches!(pos.g.thrower_action, Some(PlayerAction::HailMaryBomb) | Some(PlayerAction::HailMaryPass)) {
            return label;
        }
        if e.p[1..] != [0; 5] || has_interceptor(pos, thrower) {
            return Flow::Unported;
        }
        fx.publish(ParamKey::InterceptorId, NO_PLAYER as i32);
        label
    }

    /// `set_parameter`; nothing is consumed. An interceptor is not held.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
            ParamKey::InterceptorId if p.v != NO_PLAYER as i32 => return Recv::Unknown,
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepResolvePass` (bb2025): where the ball comes down and how it is caught.
///
/// The engine step has no JSON field; what it receives (PASS_ACCURATE, CATCHER_ID) is kept in
/// `Entry::phase`: bit 7 the accurate pass, the bits below the catcher as slot + 1.
///
/// Unported: a bomb; a pass that left the pitch (the throw-in); an interception (the
/// parameters of one are `Recv::Unknown`).
pub mod resolve_pass {
    use crate::board::{Slot, NO_SLOT, SLOTS};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, PlayerAction};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, NO_PLAYER};

    pub const PH_ACCURATE: u8 = 1 << 7;
    pub const PH_CATCHER: u8 = 0x7f;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if matches!(pos.g.thrower_action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)) {
            return Flow::Unported;
        }
        let target = pos.g.pass_coordinate;
        if e.phase & PH_ACCURATE != 0 {
            let held = e.phase & PH_CATCHER;
            let catcher = if held != 0 {
                (held - 1) as Slot
            } else if target.is_some() {
                pos.board.player_at(target)
            } else {
                NO_SLOT
            };
            if catcher == NO_SLOT {
                if target.is_some() {
                    pos.g.ball = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE - 1) as i32);
            } else if !pos.board.state(catcher).is_some_and(|s| s.can_be_blocked()) {
                if target.is_some() {
                    pos.g.ball = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
            } else {
                fx.publish(ParamKey::PassAccurate, 1);
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS - 1) as i32);
                return Flow::Next;
            }
        } else {
            if pos.g.out_of_bounds {
                return Flow::Unported;
            }
            if target.is_some() {
                pos.g.ball = target;
                pos.g.ball_moving = true;
            }
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
        }
        // Every way out but the accurate pass to a catcher with tackle zones takes it back.
        fx.publish(ParamKey::PassAccurate, 0);
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::PassAccurate => e.phase = e.phase & !PH_ACCURATE | if p.v != 0 { PH_ACCURATE } else { 0 },
            ParamKey::CatcherId => {
                let w = if p.v == NO_PLAYER as i32 {
                    0
                } else if p.v >= 0 && p.v < SLOTS as i32 {
                    p.v as u8 + 1
                } else {
                    return Recv::Unknown;
                };
                e.phase = e.phase & !PH_CATCHER | w;
            }
            ParamKey::InterceptorId if p.v != NO_PLAYER as i32 => return Recv::Unknown,
            ParamKey::InterceptionSuccessful if p.v != 0 => return Recv::Unknown,
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepHandOver` (bb2025).
pub mod hand_over {
    use super::{put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;

    /// The step never re-rolls: a step that holds a re-roll state is not loaded.
    pub const FIELDS: &[Field] = &[
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::new("reRolledAction", 1, FieldKind::Names(&[]), 0),
        Field::new("reRollSource", 2, FieldKind::Names(&[]), 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// The ball moves; the pass coordinate goes. A catcher next to the thrower gets the ball
    /// on his square and catches it as a hand-off. The action ends unless the acting player
    /// may move after a hand-off.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        pos.g.ball_moving = true;
        pos.g.pass_coordinate = Coord::NONE;
        let thrower = pos.g.thrower;
        let catcher = slot_of(e.p[CATCHER]);
        if thrower != NO_SLOT && catcher != NO_SLOT {
            let (from, to) = (pos.board.coord(thrower), pos.board.coord(catcher));
            if from.is_some() && to.is_some() && from.is_adjacent(to) {
                pos.g.ball = to;
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_HAND_OFF - 1) as i32);
            }
        }
        let acting = pos.acting.slot;
        if acting == NO_SLOT || !pos.players[acting as usize].has_prop(prop::CAN_MOVE_AFTER_HAND_OFF) {
            fx.publish(ParamKey::EndPlayerAction, 1);
        }
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::CatcherId && !put_slot(e, CATCHER, p.v) {
            return Recv::Unknown;
        }
        Recv::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::{Dice, RollKind, SeededDice};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId, StepId, TurnMode};
    use crate::geom::{Coord, Path};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};
    use crate::reroll::{self, action, source};
    use crate::rules::{act, Action, Ctx};
    use crate::state::{ap, stat, Position, SkillSet};
    use crate::steps::catch_scatter_throw_in::mode;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const OPP: Slot = 40;

    /// The dice a test names, in order.
    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    fn position(a: PlayerAction) -> Position {
        let mut pos = Position::blank();
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.players[THROWER as usize].stats[stat::PA] = 3;
        pos.acting.slot = THROWER;
        pos.acting.action = Some(a);
        pos.g.thrower = THROWER;
        pos.g.thrower_action = Some(a);
        pos.g.pass_coordinate = Coord::new(11, 7);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        pos
    }

    fn game(a: PlayerAction) -> Ctx<SeededDice> {
        Ctx { pos: position(a), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn fixed(a: PlayerAction, dice: &'static [i32]) -> Ctx<Fixed> {
        Ctx { pos: position(a), dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn skills(of: &[SkillId]) -> SkillSet {
        let mut set = SkillSet::EMPTY;
        for s in of {
            set.insert(*s);
        }
        set
    }

    /// step_bombardier.rs `throw_bomb_action_sets_bomb_home_turn_mode` (not played),
    /// `bomb_turn_mode_is_not_changed`, and every other action: the next step.
    #[test]
    fn the_bombardier_step_only_passes_what_is_no_new_bomb() {
        let mut e = Entry::new(StepId::Bombardier);
        let mut fx = Box::new(Fx::new());
        assert_eq!(bombardier::start(&mut game(PlayerAction::Pass), &mut e, &mut fx), Flow::Next);
        assert_eq!(bombardier::start(&mut game(PlayerAction::ThrowBomb), &mut e, &mut fx), Flow::Unported);
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(bombardier::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(bombardier::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: 2 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::Bombardier));
    }

    /// step_animosity.rs `already_suffering_animosity_goes_to_failure_label_bb2020_2025`, the
    /// bomb turn, and the thrower whose keywords would be read.
    #[test]
    fn animosity_follows_the_flag_and_leaves_the_roll() {
        let mut e = Entry::new(StepId::Animosity);
        assert_eq!(animosity::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_PASSING as i32 }), Recv::Pass);
        assert_eq!(animosity::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(e.p, [Label::END_PASSING as i16, MATE as i16 + 1, 0, 0, 0, 0]);
        let mut fx = Box::new(Fx::new());
        let mut c = game(PlayerAction::Pass);
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true);
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_PASSING));
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Next);

        let mut c = game(PlayerAction::Pass);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::Animosity]));
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Unported);
        // Without a catcher no roll is made.
        assert_eq!(animosity::start(&mut c, &mut Entry::new(StepId::Animosity), &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }

    /// step_pass_block.rs `no_thrower_returns_next`, `bomb_turn_mode_skips_pass_block`, the
    /// hand-over, and a pass with and without a player who is on the ball.
    #[test]
    fn the_pass_block_step_passes_when_nobody_is_on_the_ball() {
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_coord(OPP, Coord::new(15, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::OnTheBall]));
        assert!(c.pos.players[OPP as usize].has_prop(prop::CAN_MOVE_WHEN_OPPONENT_PASSES));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Unported);
        // Prone, he has no tackle zones.
        c.pos.board.set_state(OPP, PState(PRONE));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.g.thrower_action = Some(PlayerAction::HandOver);
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.g.thrower_action = Some(PlayerAction::Pass);
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.g.turn_mode = TurnMode::Regular;
        c.pos.g.thrower = NO_SLOT;
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        // A player of the thrower's own team does not count.
        let mut c = game(PlayerAction::Pass);
        c.pos.players[MATE as usize].set_skills(skills(&[SkillId::OnTheBall]));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);

        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_PASSING as i32 }), Recv::Pass);
        assert_eq!(e.p, [Label::END_PASSING as i16, 3, 0, 0, 0, 0]);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::PassBlockResume, v: 1 }), Recv::Unknown);
    }

    /// step_dispatch_passing.rs: PASS goes on, HAND_OVER and the Hail Mary go to their labels,
    /// anything else to the end; no thrower waits.
    #[test]
    fn the_dispatch_follows_the_thrower_action() {
        let mut e = Entry::new(StepId::DispatchPassing);
        for (key, label) in [
            (ParamKey::GotoLabelOnEnd, Label::END_PASSING),
            (ParamKey::GotoLabelOnHailMaryPass, Label::HAIL_MARY_PASS),
            (ParamKey::GotoLabelOnHandOver, Label::HAND_OVER),
        ] {
            assert_eq!(dispatch_passing::set_param(&mut e, &Param { key, v: label as i32 }), Recv::Pass);
        }
        assert_eq!(dispatch_passing::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(e.p[dispatch_passing::CATCHER], MATE as i16 + 1);
        let mut fx = Box::new(Fx::new());
        for (a, flow) in [
            (PlayerAction::Pass, Flow::Next),
            (PlayerAction::ThrowBomb, Flow::Next),
            (PlayerAction::DumpOff, Flow::Next),
            (PlayerAction::HailMaryPass, Flow::Goto(Label::HAIL_MARY_PASS)),
            (PlayerAction::HailMaryBomb, Flow::Goto(Label::HAIL_MARY_PASS)),
            (PlayerAction::HandOver, Flow::Goto(Label::HAND_OVER)),
            (PlayerAction::Move, Flow::Goto(Label::END_PASSING)),
        ] {
            assert_eq!(dispatch_passing::start(&mut game(a), &mut e, &mut fx), flow, "{a:?}");
        }
        let mut c = game(PlayerAction::Pass);
        c.pos.g.thrower = NO_SLOT;
        assert_eq!(dispatch_passing::start(&mut c, &mut e, &mut fx), Flow::Unported);
        let mut c = game(PlayerAction::Pass);
        c.pos.g.thrower_action = None;
        assert_eq!(dispatch_passing::start(&mut c, &mut e, &mut fx), Flow::Unported);
    }

    /// step_hand_over.rs `no_catcher_still_returns_next_step` and the adjacent catcher: the
    /// ball on his square, CATCH_HAND_OFF, END_PLAYER_ACTION.
    #[test]
    fn a_hand_over_puts_the_ball_on_the_adjacent_catcher() {
        let mut c = game(PlayerAction::HandOver);
        let mut e = Entry::new(StepId::HandOver);
        assert_eq!(hand_over::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(hand_over::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![(ParamKey::CatchScatterThrowInMode, (mode::CATCH_HAND_OFF - 1) as i32), (ParamKey::EndPlayerAction, 1)]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.pos.g.pass_coordinate), (Coord::new(11, 7), true, Coord::NONE));

        // No catcher, or one who is not adjacent: the ball stays, the action ends.
        for far in [false, true] {
            let mut c = game(PlayerAction::HandOver);
            let mut e = Entry::new(StepId::HandOver);
            if far {
                c.pos.board.set_coord(MATE, Coord::new(13, 7));
                hand_over::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 });
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(hand_over::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), true));
        }
        assert_eq!(c.dice.calls, 0);
    }

    fn pass_step() -> Entry {
        let mut e = Entry::new(StepId::Pass);
        for (key, label) in [
            (ParamKey::GotoLabelOnEnd, Label::INTERCEPT),
            (ParamKey::GotoLabelOnMissedPass, Label::MISSED_PASS),
            (ParamKey::GotoLabelOnSavedFumble, Label::END_PASSING),
        ] {
            assert_eq!(pass::set_param(&mut e, &Param { key, v: label as i32 }), Recv::Pass);
        }
        e
    }

    /// step_pass.rs: an accurate pass puts the ball on the target and goes to the end label
    /// with PASS_RESULT, PASS_ACCURATE and the distance.
    #[test]
    fn an_accurate_pass_goes_to_the_interception() {
        let mut c = fixed(PlayerAction::Pass, &[3]);
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::INTERCEPT));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::PassResultParam, pass::RESULT_COMPLETE), (ParamKey::PassAccurate, 1), (ParamKey::PassingDistance, 0)]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));
        assert_eq!((e.p[pass::ROLL], e.p[pass::MINIMUM_ROLL], c.dice.1), (3, 3, 1));
    }

    /// An inaccurate pass with no re-roll to offer: the ball over the target, CATCHER_ID none,
    /// the missed-pass label. A fumble: the ball back on the thrower, at rest, SCATTER_BALL.
    #[test]
    fn a_failed_pass_without_a_re_roll_stands() {
        let mut c = fixed(PlayerAction::Pass, &[2]);
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_INACCURATE),
                (ParamKey::PassingDistance, 0)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));

        let mut c = fixed(PlayerAction::Pass, &[1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::PassFumble, 1),
                (ParamKey::DontDropFumble, 0),
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_FUMBLE),
                (ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32),
                (ParamKey::PassingDistance, 0)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
    }

    /// A failed pass is offered the team re-roll once: declined, the first result stands with
    /// no other die; accepted, the second roll stands and the re-roll is spent.
    #[test]
    fn a_failed_pass_is_offered_the_team_re_roll_once() {
        let mut c = fixed(PlayerAction::Pass, &[2]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(published(&fx), vec![(ParamKey::PassingDistance, 0)]);
        assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::TEAM));
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));
        assert_eq!(published(&fx).len(), 3);

        let mut c = fixed(PlayerAction::Pass, &[2, 1]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(published(&fx)[0], (ParamKey::PassFumble, 1));
        // Another command is not an answer.
        assert_eq!(pass::command(&mut c, &mut pass_step(), &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
    }

    /// The pass out of range is never thrown; a thrower without a passing ability fumbles
    /// without a die; the skills that are asked about are unported after the die.
    #[test]
    fn the_pass_without_a_roll_and_the_unported_throwers() {
        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.g.pass_coordinate = Coord::new(25, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::PassFumble, 1),
                (ParamKey::DontDropFumble, 0),
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_FUMBLE)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.dice.1), (Coord::new(10, 7), false, 0));

        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.players[THROWER as usize].stats[stat::PA] = 0;
        c.pos.turn[0].rerolls = 1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(published(&fx)[4], (ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32));
        assert_eq!(c.dice.1, 0);

        for skill in [SkillId::Pass, SkillId::SafePass] {
            let mut c = fixed(PlayerAction::Pass, &[1]);
            c.pos.players[THROWER as usize].set_skills(skills(&[skill]));
            assert_eq!(pass::start(&mut c, &mut pass_step(), &mut Fx::new()), Flow::Unported, "{skill:?}");
            assert_eq!(c.dice.1, 1);
        }
        assert_eq!(pass::start(&mut fixed(PlayerAction::ThrowBomb, &[]), &mut pass_step(), &mut Fx::new()), Flow::Unported);
        assert_eq!(pass::set_param(&mut pass_step(), &Param { key: ParamKey::UsingModifyingSkill, v: 1 }), Recv::Unknown);
    }

    /// step_missed_pass.rs: three scatter rolls from the target; a roll that leaves the pitch
    /// ends the scatter on the last square and marks the ball out of bounds.
    #[test]
    fn a_missed_pass_scatters_three_squares() {
        // 3 = east, three times.
        let mut c = fixed(PlayerAction::Pass, &[3, 3, 3]);
        let mut e = Entry::new(StepId::MissedPass);
        assert_eq!(missed_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(14, 7), Coord::new(14, 7), true));
        assert!(!c.pos.g.out_of_bounds);
        assert_eq!(c.dice.1, 3);

        let mut c = fixed(PlayerAction::Pass, &[3, 3]);
        c.pos.g.pass_coordinate = Coord::new(24, 7);
        assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.ball), (Coord::new(25, 7), Coord::new(25, 7)));
        assert!(c.pos.g.out_of_bounds);
        assert_eq!(c.dice.1, 2);

        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.acting.action = Some(PlayerAction::HailMaryPass);
        assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Unported);
    }

    /// step_intercept.rs: no thrower and no interceptor go to the failure label (the second
    /// with INTERCEPTOR_ID none); a player under the ruler is unported.
    #[test]
    fn a_pass_nobody_can_intercept_goes_to_the_failure_label() {
        let mut e = Entry::new(StepId::Intercept);
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::RESOLVE_PASS as i32 }), Recv::Pass);
        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(16, 7);
        c.pos.board.set_coord(OPP, Coord::new(13, 12));
        c.pos.board.set_state(OPP, PState(STANDING));
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, NO_PLAYER as i32)]);

        c.pos.board.set_coord(OPP, Coord::new(13, 7));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Unported);
        // Prone, he cannot intercept; nor behind the thrower.
        c.pos.board.set_state(OPP, PState(PRONE));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.board.set_coord(OPP, Coord::new(8, 7));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));

        c.pos.g.thrower = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert!(published(&fx).is_empty());
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: 4 }), Recv::Unknown);
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: NO_PLAYER as i32 }), Recv::Pass);
        assert_eq!(c.dice.calls, 0);
    }

    fn resolve(c: &mut Ctx<SeededDice>, accurate: bool, catcher: Slot) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut e = Entry::new(StepId::ResolvePass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::PassAccurate, v: accurate as i32 }), Recv::Pass);
        let v = if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 };
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::CatcherId, v }), Recv::Pass);
        assert_eq!(e.p, [0; 6]);
        let mut fx = Box::new(Fx::new());
        let flow = resolve_pass::start(c, &mut e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    /// step_resolve_pass.rs: the accurate pass to a catcher with tackle zones, to one without,
    /// to an empty square; the missed pass in bounds; the pass out of bounds.
    #[test]
    fn the_pass_is_resolved_into_a_catch_mode() {
        let accurate = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS - 1) as i32);
        let missed = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
        let empty = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE - 1) as i32);
        // The catcher the step was given, and the player on the target when it was given none.
        for held in [MATE, NO_SLOT] {
            let mut c = game(PlayerAction::Pass);
            assert_eq!(resolve(&mut c, true, held), (Flow::Next, vec![(ParamKey::PassAccurate, 1), accurate]));
        }
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_state(MATE, PState(PRONE));
        assert_eq!(resolve(&mut c, true, MATE), (Flow::Next, vec![missed, (ParamKey::PassAccurate, 0)]));
        assert_eq!(c.pos.g.ball, Coord::new(11, 7));

        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, true, NO_SLOT), (Flow::Next, vec![empty, (ParamKey::PassAccurate, 0)]));
        assert_eq!(c.pos.g.ball, Coord::new(12, 9));

        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, false, NO_SLOT), (Flow::Next, vec![missed, (ParamKey::PassAccurate, 0)]));
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(12, 9), true));

        let mut c = game(PlayerAction::Pass);
        c.pos.g.out_of_bounds = true;
        assert_eq!(resolve(&mut c, false, NO_SLOT).0, Flow::Unported);
        assert_eq!(resolve(&mut game(PlayerAction::ThrowBomb), true, MATE).0, Flow::Unported);
        let mut e = Entry::new(StepId::ResolvePass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Unknown);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: 3 }), Recv::Unknown);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 0 }), Recv::Pass);
    }
}
