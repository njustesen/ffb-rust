//! The steps of the bb2025 Bomb sequence (`generator/bb2025/bomb.rs`), one module a step:
//!
//! - [`init_bomb`]: `step/bb2025/special/step_init_bomb.rs`;
//! - [`recheck_explode_skill`]: `step/bb2025/special/step_recheck_explode_skill.rs`;
//! - [`resolve_bomb`]: `step/bb2025/special/step_resolve_bomb.rs`;
//! - [`end_bomb`]: `step/mixed/special/step_end_bomb.rs` (the bb2025 path).
//!
//! `bombBouncesOnEmptySquares` (`opt::BOMB_BOUNCES_ON_EMPTY_SQUARES`, on by default): a bomb
//! on an empty square bounces (`StepInitBomb`), and `StepRecheckExplodeSkill` asks about the
//! explode skill only with it.
//!
//! Reports, animations, blood spots and the range ruler are not held.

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

/// A player as a parameter value.
fn player_param(slot: Slot) -> i32 {
    if slot == NO_SLOT {
        NO_PLAYER as i32
    } else {
        slot as i32
    }
}

/// `StepInitBomb`.
pub mod init_bomb {
    use super::{player_param, put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey, SkillId};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::{prop, skill_props};
    use crate::reroll::{has_unused_skill_with, mark_skill_used};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{opt, td};
    use crate::steps::catch_scatter_throw_in::{mode, DIRECTIONS};
    use crate::steps::{sq_word, Field, FieldKind};

    pub const GOTO_ON_END: usize = 0;
    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 1;
    pub const FLAGS: usize = 2;
    /// `bomb_coordinate` ([`sq_word`]).
    pub const BOMB: usize = 3;

    pub const F_PASS_FUMBLE: i16 = 1 << 0;
    pub const F_DONT_DROP_FUMBLE: i16 = 1 << 1;
    /// `explode_skill_used` when [`PH_ASKED`] is set.
    pub const F_SKILL_USED: i16 = 1 << 2;
    /// `bomb_out_of_bounds` (not in the step's JSON: StepEndPassing publishes it as it pushes
    /// the sequence, and a step that has it set never waits).
    pub const F_OUT_OF_BOUNDS: i16 = 1 << 3;
    /// `explode_skill_used` is not `None`.
    pub const PH_ASKED: u8 = 1 << 0;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::bit("passFumble", FLAGS, 0),
        Field::square("bombCoordinate", BOMB),
        Field::bit("dontDropFumble", FLAGS, 1),
        Field::bit("skillUsed", FLAGS, 2).written(PH_ASKED),
    ];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    /// `handle_command`: an answer that names a skill with `canForceBombExplosion` sets the
    /// choice (a "yes" marks the skill used); then `execute_step`, whatever the command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if a.kind == act::USE_SKILL && (a.b as usize) < SkillId::COUNT {
            let skill = SkillId::ALL[a.b as usize];
            if skill_props(skill).has(prop::CAN_FORCE_BOMB_EXPLOSION) {
                let used = a.a != 0;
                e.phase |= PH_ASKED;
                e.p[FLAGS] = e.p[FLAGS] & !F_SKILL_USED | if used { F_SKILL_USED } else { 0 };
                let slot = ctx.pos.acting.slot;
                // `ReportSkillUse(acting, skill, used, FORCE_BOMB_EXPLOSION)` (a decline too).
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::SkillUse { slot, skill, used, use_: crate::report::su::FORCE_BOMB_EXPLOSION, null_skill: false });
                }
                if used && slot != NO_SLOT {
                    mark_skill_used(&mut ctx.pos, slot, skill);
                }
            }
        }
        execute(ctx, e, fx)
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        pos.active_turn().set_flag(td::BOMB_USED, true);
        if e.p[FLAGS] & (F_PASS_FUMBLE | F_OUT_OF_BOUNDS) != 0 {
            e.p[CATCHER] = 0;
        }
        let acting = pos.acting.slot;
        let has_explode_skill = acting != NO_SLOT && has_unused_skill_with(pos, acting, prop::CAN_FORCE_BOMB_EXPLOSION);
        if e.p[CATCHER] != 0 {
            if e.phase & PH_ASKED == 0 {
                if has_explode_skill {
                    // The skill-use question to the thrower (no timer stop).
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                    }
                    return Flow::Continue;
                }
                e.phase |= PH_ASKED;
                e.p[FLAGS] &= !F_SKILL_USED;
            }
            if e.p[FLAGS] & F_SKILL_USED != 0 {
                e.p[CATCHER] = 0;
            }
        }
        if e.p[CATCHER] != 0 {
            fx.publish(ParamKey::CatcherId, player_param(slot_of(e.p[CATCHER])));
            return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
        }
        let bomb = pos.g.bomb;
        e.p[BOMB] = sq_word(bomb);
        let mut bomb_out = bomb.is_none() && e.p[FLAGS] & F_DONT_DROP_FUMBLE == 0;
        let mut catch_bomb = false;
        let bounces = pos.g.options & opt::BOMB_BOUNCES_ON_EMPTY_SQUARES != 0;
        if bomb.is_some() && e.p[FLAGS] & F_PASS_FUMBLE == 0 && bounces && pos.board.player_at(bomb) == NO_SLOT {
            let roll = ctx.dice.scatter_direction();
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::ScatterBall { rolls: [roll as i8, 0, 0], n: 1, gust: false, carried: false });
            }
            let to = bomb.step(DIRECTIONS[(roll - 1) as usize], 1);
            if !to.is_on_pitch() {
                bomb_out = true;
            } else if pos.board.player_at(to) != NO_SLOT {
                pos.g.bomb = to;
                pos.g.bomb_moving = true;
                catch_bomb = true;
            } else {
                e.p[BOMB] = sq_word(to);
                pos.g.bomb = to;
                pos.g.bomb_moving = false;
            }
        }
        if bomb_out {
            pos.g.bomb = crate::geom::Coord::NONE;
            pos.g.bomb_moving = false;
            // `ReportBombOutOfBounds`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::BombOutOfBounds);
            }
        }
        fx.publish(ParamKey::CatcherId, player_param(NO_SLOT));
        if catch_bomb {
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_BOMB - 1) as i32);
            if has_explode_skill {
                fx.publish(ParamKey::Skip, 0);
            }
        }
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        let on = p.v != 0;
        let flag = |e: &mut Entry, f: i16| e.p[FLAGS] = e.p[FLAGS] & !f | if on { f } else { 0 };
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            ParamKey::PassFumble => flag(e, F_PASS_FUMBLE),
            ParamKey::DontDropFumble => flag(e, F_DONT_DROP_FUMBLE),
            ParamKey::BombOutOfBounds => flag(e, F_OUT_OF_BOUNDS),
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepRecheckExplodeSkill`.
pub mod recheck_explode_skill {
    use super::{player_param, put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{ParamKey, SkillId};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::{prop, skill_props};
    use crate::reroll::{has_unused_skill_with, mark_skill_used};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{opt, td};
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;
    pub const FLAGS: usize = 1;
    /// `explode_skill_used` when [`PH_ASKED`] is set.
    pub const F_SKILL_USED: i16 = 1 << 0;
    /// `explode_skill_used` is not `None`.
    pub const PH_ASKED: u8 = 1 << 0;
    /// `skip` is false (its default is true).
    pub const PH_NO_SKIP: u8 = 1 << 1;

    pub const FIELDS: &[Field] = &[
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::bit("skillUsed", FLAGS, 0).written(PH_ASKED),
        Field::new("skip", FLAGS, FieldKind::PhaseWhenFalse, 0).written(PH_NO_SKIP),
    ];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        execute(ctx, e, fx)
    }

    /// `handle_command`: only an answer that names a skill with `canForceBombExplosion` is
    /// handled (a "yes" marks the skill used); any other command leaves the step waiting.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if a.kind == act::USE_SKILL && (a.b as usize) < SkillId::COUNT {
            let skill = SkillId::ALL[a.b as usize];
            if skill_props(skill).has(prop::CAN_FORCE_BOMB_EXPLOSION) {
                let used = a.a != 0;
                e.phase |= PH_ASKED;
                e.p[FLAGS] = e.p[FLAGS] & !F_SKILL_USED | if used { F_SKILL_USED } else { 0 };
                let slot = ctx.pos.acting.slot;
                // `ReportSkillUse(acting, skill, used, FORCE_BOMB_EXPLOSION)` (a decline too).
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::SkillUse { slot, skill, used, use_: crate::report::su::FORCE_BOMB_EXPLOSION, null_skill: false });
                }
                if used && slot != NO_SLOT {
                    mark_skill_used(&mut ctx.pos, slot, skill);
                }
                return execute(ctx, e, fx);
            }
        }
        Flow::Continue
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        pos.active_turn().set_flag(td::BOMB_USED, true);
        let bounces = pos.g.options & opt::BOMB_BOUNCES_ON_EMPTY_SQUARES != 0;
        if e.phase & PH_NO_SKIP != 0 && bounces && e.p[CATCHER] != 0 {
            let acting = pos.acting.slot;
            if acting != NO_SLOT && has_unused_skill_with(pos, acting, prop::CAN_FORCE_BOMB_EXPLOSION) {
                if e.phase & PH_ASKED == 0 {
                    // The skill-use question to the thrower (no timer stop).
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                    }
                    return Flow::Continue;
                }
            } else if e.phase & PH_ASKED == 0 {
                e.phase |= PH_ASKED;
                e.p[FLAGS] &= !F_SKILL_USED;
            }
            if e.phase & PH_ASKED != 0 && e.p[FLAGS] & F_SKILL_USED != 0 {
                e.p[CATCHER] = 0;
            }
        }
        fx.publish(ParamKey::CatcherId, player_param(slot_of(e.p[CATCHER])));
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::Skip => {
                if p.v != 0 {
                    e.phase &= !PH_NO_SKIP;
                } else {
                    e.phase |= PH_NO_SKIP;
                }
            }
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepResolveBomb`.
pub mod resolve_bomb {
    use super::put_slot;
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::seqs;
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;

    pub const FIELDS: &[Field] = &[Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one()];
    /// The engine step's JSON always holds a null `bombCoordinate`.
    pub const UNSET: &[&str] = &["bombCoordinate"];

    /// `start` (`execute_step`): no bomb, or a caught one, goes on; else the bomb explodes:
    /// a SpecialEffect sequence for every player on its square and the eight around it, the
    /// first of `find_adjacent_coordinates` (rows from the top, squares from the left) pushed
    /// last so it runs first; the player on the bomb's square is hit without a roll.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let at = pos.g.bomb;
        if at.is_none() || e.p[CATCHER] != 0 {
            return Flow::Next;
        }
        pos.g.bomb_moving = false;
        pos.g.bomb = Coord::NONE;
        if D::RECORDS {
            // (F17.2 W2) `BloodSpot(bomb_coordinate, HIT_BY_BOMB)`.
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::BloodSpot { at, state: crate::pstate::HIT_BY_BOMB as u8 }));
        }
        let pos = &mut ctx.pos;
        let mut hit = [(NO_SLOT, false); 9];
        let mut n = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = Coord::new(at.x + dx, at.y + dy);
                if !c.is_on_pitch() {
                    continue;
                }
                let s = pos.board.player_at(c);
                if s != NO_SLOT {
                    hit[n] = (s, c != at);
                    n += 1;
                }
            }
        }
        for i in (0..n).rev() {
            seqs::special_effect(fx, &seqs::SpecialEffectParams { player: hit[i].0, roll_for_effect: hit[i].1 });
        }
        fx.publish(ParamKey::BombExploded, 1);
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::CatcherId && !put_slot(e, CATCHER, p.v) {
            // (a) CATCHER_ID is published by the fast core only: a slot or none.
            debug_assert!(false, "CATCHER_ID that is no slot");
            return Recv::Unknown;
        }
        Recv::Pass
    }
}

/// `StepEndBomb` (mixed, the bb2025 path).
pub mod end_bomb {
    use super::{put_slot, slot_of};
    use crate::board::{is_home_slot, NO_SLOT};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
    use crate::geom::Coord;
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::{prop, skill_props};
    use crate::reroll::mark_skill_used;
    use crate::rules::Ctx;
    use crate::seqs;
    use crate::stack::Entry;
    use crate::state::{ap, Position};
    use crate::steps::end_feeding::{change_player_action_to_none, check_touchdown};
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;
    pub const FLAGS: usize = 1;
    pub const F_END_TURN: i16 = 1 << 0;
    /// `bomb_exploded` (not in the step's JSON; the bridge does not enter a stack whose
    /// EndBomb may hold it).
    pub const F_EXPLODED: i16 = 1 << 1;

    pub const FIELDS: &[Field] =
        &[Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(), Field::bit("endTurn", FLAGS, 0)];
    pub const UNSET: &[&str] = &[];

    /// The pass state the pushed sequence starts from.
    fn clear_pass(pos: &mut Position) {
        pos.g.pass_coordinate = Coord::NONE;
        pos.g.thrower = NO_SLOT;
        pos.g.thrower_action = None;
    }

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if check_touchdown(pos) {
            e.p[FLAGS] |= F_END_TURN;
        }
        let end_turn = e.p[FLAGS] & F_END_TURN != 0;
        let catcher = slot_of(e.p[CATCHER]);
        if end_turn || catcher == NO_SLOT || e.p[FLAGS] & F_EXPLODED != 0 {
            if is_bomb_turn(pos.g.turn_mode) {
                pos.g.home_playing = matches!(pos.g.turn_mode, TurnMode::BombHome | TurnMode::BombHomeBlitz);
                let mode = if matches!(pos.g.turn_mode, TurnMode::BombHomeBlitz | TurnMode::BombAwayBlitz) {
                    TurnMode::Blitz
                } else {
                    TurnMode::Regular
                };
                set_turn_mode(pos, mode);
            }
            let bomber = pos.g.original_bombardier;
            let bomber_state_before = if bomber == NO_SLOT { None } else { pos.board.state(bomber) };
            if bomber != NO_SLOT && pos.acting.slot != bomber {
                // The acting player goes back to the bomber; his base from before is restored
                // (BOMB_END_RESTORES_BOMBER_BASE), and a bomber down stays inactive.
                let pre = pos.board.state(bomber);
                crate::select::change_player_action_held(pos, &mut ctx.dice, bomber, PlayerAction::ThrowBomb, false);
                if let (Some(ps), Some(cur)) = (pre, pos.board.state(bomber)) {
                    pos.board.set_state(bomber, cur.change_base(ps.base()));
                }
                if let Some(ps) = pre {
                    if ps.is_prone_or_stunned() {
                        pos.board.set_state(bomber, ps.change_active(false));
                    }
                }
            }
            // The All You Can Eat chain.
            let has = bomber != NO_SLOT && pos.players[bomber as usize].has_skill(SkillId::AllYouCanEat);
            let unused = bomber != NO_SLOT && !pos.used[bomber as usize].has(SkillId::AllYouCanEat);
            let tacklezones = bomber != NO_SLOT && pos.board.state(bomber).is_some_and(|s| s.has_tacklezones());
            let first_only = pos.g.throw_two_bombs == Some(true);
            if !end_turn && first_only && has && unused && tacklezones {
                pos.used[bomber as usize].insert(SkillId::AllYouCanEat);
                pos.acting.set_flag(ap::MUST_COMPLETE_ACTION, true);
                pos.g.throw_two_bombs = Some(false);
                seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE });
                clear_pass(pos);
                return Flow::Next;
            }
            if pos.g.throw_two_bombs.is_some() && has {
                if first_only && unused {
                    pos.used[bomber as usize].insert(SkillId::AllYouCanEat);
                }
                if pos.g.throw_two_bombs == Some(false) {
                    // The second bomb is thrown: the sent-off roll (StepAllYouCanEat) over the
                    // step itself, which runs again after it; the pass square is kept.
                    pos.g.throw_two_bombs = None;
                    pos.g.thrower = NO_SLOT;
                    pos.g.thrower_action = None;
                    fx.push_self();
                    fx.push(&[crate::stack::Entry::new(crate::enums::StepId::AllYouCanEat)]);
                    return Flow::Next;
                }
            } else if !end_turn && pos.g.allow_move_after_bomb {
                // The bombardier who may move after a quick bomb moves on.
                if bomber == NO_SLOT {
                    // (a) StepPass records the original bombardier at every bomb thrown.
                    debug_assert!(false, "a bomb ended without its bombardier");
                    return Flow::Unported;
                }
                if change_player_action_to_none(pos).is_err() {
                    debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                if let Some(ps) = bomber_state_before {
                    pos.board.set_state(bomber, ps.change_active(true));
                }
                crate::select::change_player_action_held(pos, &mut ctx.dice, bomber, PlayerAction::Move, false);
                if let Some(&skill) = SkillId::ALL
                    .iter()
                    .find(|s| pos.players[bomber as usize].has_skill(**s) && skill_props(**s).has(prop::ENABLE_THROW_BOMB_ACTION))
                {
                    mark_skill_used(pos, bomber, skill);
                }
                seqs::move_(fx, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
                clear_pass(pos);
                return Flow::Next;
            }
            seqs::end_player_action(
                fx,
                &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn, check_forgo: false },
            );
            clear_pass(pos);
            return Flow::Next;
        }
        // The catcher throws the bomb on.
        pos.g.pass_coordinate = Coord::NONE;
        pos.g.home_playing = is_home_slot(catcher);
        crate::select::change_player_action_held(pos, &mut ctx.dice, catcher, PlayerAction::ThrowBomb, false);
        seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE });
        clear_pass(pos);
        Flow::Next
    }

    /// `set_parameter` with `consumes_parameter`: all three keys are consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        let on = p.v != 0;
        match p.key {
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            ParamKey::EndTurn => e.p[FLAGS] = e.p[FLAGS] & !F_END_TURN | if on { F_END_TURN } else { 0 },
            ParamKey::BombExploded => e.p[FLAGS] = e.p[FLAGS] & !F_EXPLODED | if on { F_EXPLODED } else { 0 },
            _ => return Recv::Pass,
        }
        Recv::Consumed
    }
}

/// `StepAllYouCanEat` (`step/mixed/pass/step_all_you_can_eat.rs`): the sent-off roll after the
/// second bomb, in full.
///
/// The player is the original bombardier (the thrower is cleared before the step runs; none:
/// the next step). A re-roll answer first (`reRolledAction` ALL_YOU_CAN_EAT): declined, or a
/// source that does not work, is a failed roll without a die. The roll: one d6, 4 or more
/// passes. A failed first roll: the re-roll offer for the player (no skill re-rolls it; the
/// step waits with the team re-roll as source). Failed for good: BRIBES and EJECT_PLAYER, both
/// with GOTO_LABEL_ON_END END_BOMB, are pushed. Then the next step.
///
/// Unported: a player who is not the acting player (the offer is the acting player's here),
/// an offer `reroll::offer_with` or a source `reroll::use_source` does not decide, a command
/// other than the two re-roll answers.
///
/// Payload: the re-roll state ([`RR`], `reroll` convention, the step's own action list). The
/// engine step writes no JSON (`original_bombardier` and the re-roll state are held outside
/// it): the bridge loads a waiting step with the state of its only wait, and leaves the word
/// out of the comparison.
pub mod all_you_can_eat {
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, StepId};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::reroll::{self, Answered, Offer};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::Field;

    /// The re-roll state (`reroll` convention, shift 0; action 1 = ALL_YOU_CAN_EAT).
    pub const RR: usize = 0;
    pub const ALL_YOU_CAN_EAT: i16 = 1;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// `MINIMUM_ROLL`.
    const MINIMUM_ROLL: i32 = 4;

    /// The re-roll state of the step's only wait (the offer after a failed first roll).
    pub fn waiting(e: &mut Entry) {
        reroll::set_action(&mut e.p[RR], 0, ALL_YOU_CAN_EAT);
        reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
    }

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let player = ctx.pos.g.original_bombardier;
        if player == NO_SLOT {
            return Flow::Next;
        }
        if player != ctx.pos.acting.slot {
            // (a) StepEndBomb pushes the step after the bombardier's own second bomb, with the
            // acting player back on him.
            debug_assert!(false, "All You Can Eat for a bombardier who is not the acting player");
            return Flow::Unported;
        }
        let re_rolled = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, ALL_YOU_CAN_EAT) {
            // (a): Unknown is never produced since m37 (`use_source_of` is total).
            r @ (Answered::Failed | Answered::Unknown) => {
                debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                return sent_off(fx);
            }
            Answered::ReRoll => true,
            Answered::First => false,
        };
        let roll = ctx.dice.d6(RollKind::Other);
        if D::RECORDS {
            // (F17.1) `ReportAllYouCanEatRoll(player, success, roll, 4, reRolled)`.
            ctx.dice.report(crate::report::Rep::AllYouCanEatRoll { slot: player, roll: roll as i8, re_rolled });
        }
        if roll >= MINIMUM_ROLL {
            return Flow::Next;
        }
        if !re_rolled {
            match reroll::offer_with(&ctx.pos, false) {
                Offer::Asked => {
                    waiting(e);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                    }
                    return Flow::Continue;
                }
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
        sent_off(fx)
    }

    /// The Bribes and EjectPlayer steps, both ending at END_BOMB.
    fn sent_off(fx: &mut Fx) -> Flow {
        let mut bribes = Entry::new(StepId::Bribes);
        let mut eject = Entry::new(StepId::EjectPlayer);
        let p = Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_BOMB as i32 };
        crate::steps::init_param(&mut bribes, &p);
        crate::steps::init_param(&mut eject, &p);
        fx.push(&[bribes, eject]);
        Flow::Next
    }

    /// `handle_command`: a declined offer clears the source; the step runs again.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if !reroll::answer(&mut e.p[RR], 0, a.kind) {
            return Flow::Unported;
        }
        start(ctx, e, fx)
    }

    /// `set_parameter` is `false`.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::geom::Path;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::rules::act;
        use crate::state::Position;

        const BOMBER: u8 = 2;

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

        fn ctx(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.acting.slot = BOMBER;
            pos.g.original_bombardier = BOMBER;
            pos.board.set_coord(BOMBER, crate::geom::Coord::new(12, 5));
            pos.board.set_state(BOMBER, PState(STANDING | BIT_ACTIVE));
            pos.turn[0].rerolls = rerolls;
            Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
        }

        fn sent_off_steps(fx: &Fx) -> bool {
            let s = fx.pushed();
            s.len() == 2 && s[0].step == StepId::Bribes && s[1].step == StepId::EjectPlayer
        }

        /// engine: step_all_you_can_eat.rs::no_thrower_returns_next
        /// engine: step_all_you_can_eat.rs::high_roll_succeeds_without_reroll_offer
        /// engine: step_all_you_can_eat.rs::low_roll_pushes_bribes_and_eject_player_sequences
        #[test]
        fn the_roll_sends_the_bombardier_off_on_a_failure() {
            let mut c = ctx(&[], 0);
            c.pos.g.original_bombardier = NO_SLOT;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::AllYouCanEat), &mut fx), Flow::Next);
            assert!(fx.pushed().is_empty());
            let mut c = ctx(&[4], 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::AllYouCanEat), &mut fx), Flow::Next);
            assert!(fx.pushed().is_empty());
            let mut c = ctx(&[3], 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::AllYouCanEat), &mut fx), Flow::Next);
            assert!(sent_off_steps(&fx));
        }

        /// engine: step_all_you_can_eat.rs::an_accepted_re_roll_rolls_again_and_a_declined_one_ejects
        /// engine: step_all_you_can_eat.rs::reroll_offer_returns_continue_action_with_prompt
        #[test]
        fn a_failed_roll_offers_the_team_re_roll() {
            let mut c = ctx(&[2, 5], 1);
            let mut e = Entry::new(StepId::AllYouCanEat);
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            let mut want = Entry::new(StepId::AllYouCanEat);
            waiting(&mut want);
            assert_eq!(e, want);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
            assert!(fx.pushed().is_empty());

            let mut c = ctx(&[2], 1);
            let mut e = Entry::new(StepId::AllYouCanEat);
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 1));
            assert!(sent_off_steps(&fx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::{Dice, SeededDice};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId, StepId, TurnMode};
    use crate::geom::{Coord, Path};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};
    use crate::rules::{act, Action, Ctx};
    use crate::seqs;
    use crate::state::{ap, opt, td, Position, SkillSet};
    use crate::steps::catch_scatter_throw_in::{mode, DIRECTIONS};

    const BOMBER: Slot = 1;
    const MATE: Slot = 2;
    const OPP: Slot = 40;

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(BOMBER, Coord::new(10, 7));
        pos.board.set_state(BOMBER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(3, 3));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(OPP, Coord::new(15, 7));
        pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = BOMBER;
        pos.acting.action = Some(PlayerAction::ThrowBomb);
        pos.g.original_bombardier = BOMBER;
        pos.g.turn_mode = TurnMode::BombHome;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give_skill(c: &mut Ctx<SeededDice>, slot: Slot, skill: SkillId) {
        let mut set = SkillSet::EMPTY;
        set.insert(skill);
        c.pos.players[slot as usize].set_skills(set);
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn use_skill(skill: SkillId, used: bool) -> Action {
        Action::new(act::USE_SKILL, used as i16, skill as i16)
    }

    fn init(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(StepId::InitBomb);
        assert_eq!(init_bomb::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_BOMB as i32 }), Recv::Pass);
        for &(key, v) in params {
            assert_eq!(init_bomb::set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run_init(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = init_bomb::start(c, e, &mut fx);
        (flow, published(&fx))
    }

    const NONE: (ParamKey, i32) = (ParamKey::CatcherId, crate::steps::NO_PLAYER as i32);

    /// step_init_bomb.rs `no_catcher_returns_next_step`, `no_catcher_publishes_catcher_id_null`,
    /// `bomb_used_is_set_in_bb2020_and_bb2025_but_never_in_bb2016`,
    /// `bomb_out_clears_field_model_bomb_coordinate`, `dont_drop_fumble_prevents_bomb_out`.
    #[test]
    fn without_a_catcher_the_bomb_comes_down() {
        let mut c = game();
        let (flow, out) = run_init(&mut c, &mut init(&[]));
        assert_eq!((flow, out), (Flow::Next, vec![NONE]));
        assert!(c.pos.turn[0].flag(td::BOMB_USED));
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving), (Coord::NONE, false));
        let mut c = game();
        c.pos.g.bomb_moving = true;
        let (flow, _) = run_init(&mut c, &mut init(&[(ParamKey::DontDropFumble, 1)]));
        assert_eq!(flow, Flow::Next);
        assert!(c.pos.g.bomb_moving);
        assert_eq!(c.dice.calls, 0);
    }

    /// `pass_fumble_clears_catcher_returns_next_step`, `bomb_out_of_bounds_clears_catcher`,
    /// `catcher_without_explode_skill_auto_skips_to_label`,
    /// `catcher_present_publishes_catcher_id`: a fumbled bomb lies where it fell (no bounce).
    #[test]
    fn a_catcher_goes_to_the_label_unless_the_bomb_is_lost() {
        let mut c = game();
        let mut e = init(&[(ParamKey::CatcherId, MATE as i32)]);
        assert_eq!(run_init(&mut c, &mut e), (Flow::Goto(Label::END_BOMB), vec![(ParamKey::CatcherId, MATE as i32)]));
        assert_eq!(e.phase & init_bomb::PH_ASKED, init_bomb::PH_ASKED);
        for key in [ParamKey::PassFumble, ParamKey::BombOutOfBounds] {
            let mut c = game();
            c.pos.g.bomb = Coord::new(10, 7);
            c.pos.g.bomb_moving = true;
            let mut e = init(&[(ParamKey::CatcherId, MATE as i32), (key, 1)]);
            assert_eq!(run_init(&mut c, &mut e), (Flow::Next, vec![NONE]));
            assert_eq!(e.p[init_bomb::CATCHER], 0);
            assert_eq!(c.dice.calls, 0);
            assert_eq!(e.p[init_bomb::BOMB], crate::steps::sq_word(Coord::new(10, 7)));
        }
    }

    /// `already_used_explode_skill_skips_dialog`, `use_skill_for_unrelated_skill_does_not_set_explode_skill_used`,
    /// and the Kaboom! answer: an unused Kaboom! asks; "yes" clears the catcher (the skill is
    /// marked), "no" keeps him.
    #[test]
    fn kaboom_asks_whether_the_bomb_explodes() {
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::Kaboom);
        let mut e = init(&[(ParamKey::CatcherId, MATE as i32)]);
        assert_eq!(run_init(&mut c, &mut e).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init_bomb::command(&mut c, &mut e, &use_skill(SkillId::Block, true), &mut fx), Flow::Continue);
        assert_eq!(e.phase & init_bomb::PH_ASKED, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init_bomb::command(&mut c, &mut e, &use_skill(SkillId::Kaboom, false), &mut fx), Flow::Goto(Label::END_BOMB));
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::Kaboom);
        c.pos.g.bomb = Coord::new(3, 3);
        let mut e = init(&[(ParamKey::CatcherId, MATE as i32)]);
        assert_eq!(run_init(&mut c, &mut e).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init_bomb::command(&mut c, &mut e, &use_skill(SkillId::Kaboom, true), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![NONE]);
        assert!(c.pos.acting.used_skills.has(SkillId::Kaboom));
        // Already used: no question.
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::Kaboom);
        c.pos.used[BOMBER as usize].insert(SkillId::Kaboom);
        assert_eq!(run_init(&mut c, &mut init(&[(ParamKey::CatcherId, MATE as i32)])).0, Flow::Goto(Label::END_BOMB));
    }

    /// `a_bomb_caught_on_the_bounce_publishes_the_catch_mode_and_no_skip`,
    /// `from_the_recheck_switch_a_bounce_onto_a_player_publishes_skip_false`, and the bounce
    /// onto an empty square (the bomb rests there) and off the pitch (gone).
    #[test]
    fn a_bomb_on_an_empty_square_bounces() {
        for seed in 0..16 {
            let roll = SeededDice::new(seed).scatter_direction();
            let at = Coord::new(10, 9);
            let to = at.step(DIRECTIONS[(roll - 1) as usize], 1);
            for (kaboom, occupied) in [(false, false), (false, true), (true, true)] {
                let mut c = game();
                c.dice = SeededDice::new(seed);
                if kaboom {
                    give_skill(&mut c, BOMBER, SkillId::Kaboom);
                }
                if occupied {
                    c.pos.board.set_coord(MATE, to);
                }
                c.pos.g.bomb = at;
                let mut e = init(&[]);
                let (flow, out) = run_init(&mut c, &mut e);
                assert_eq!(flow, Flow::Next);
                assert_eq!(c.dice.calls, 1);
                assert_eq!(c.pos.g.bomb, to);
                if occupied {
                    assert!(c.pos.g.bomb_moving);
                    let mut want = vec![NONE, (ParamKey::CatchScatterThrowInMode, (mode::CATCH_BOMB - 1) as i32)];
                    if kaboom {
                        want.push((ParamKey::Skip, 0));
                    }
                    assert_eq!(out, want);
                    assert_eq!(e.p[init_bomb::BOMB], crate::steps::sq_word(at));
                } else {
                    assert!(!c.pos.g.bomb_moving);
                    assert_eq!(out, vec![NONE]);
                    assert_eq!(e.p[init_bomb::BOMB], crate::steps::sq_word(to));
                }
            }
        }
        // Off the pitch from the corner: some seed rolls north or west.
        let mut gone = 0;
        for seed in 0..16 {
            let mut c = game();
            c.dice = SeededDice::new(seed);
            c.pos.g.bomb = Coord::new(0, 0);
            run_init(&mut c, &mut init(&[]));
            if c.pos.g.bomb.is_none() {
                gone += 1;
                assert!(!c.pos.g.bomb_moving);
            }
        }
        assert!(gone > 0);
    }

    /// step_init_bomb.rs `no_catcher_reads_bomb_coordinate_from_field_model` (the bounce pinned
    /// off) and step_recheck_explode_skill.rs's option gate: with `bombBouncesOnEmptySquares`
    /// off the bomb on an empty square rests there, no die; the recheck keeps the catcher
    /// without asking about Kaboom!.
    #[test]
    fn without_the_bounce_option_the_bomb_rests_and_the_recheck_does_not_ask() {
        let mut c = game();
        c.pos.g.options &= !opt::BOMB_BOUNCES_ON_EMPTY_SQUARES;
        c.pos.g.bomb = Coord::new(10, 9);
        let mut e = init(&[]);
        assert_eq!(run_init(&mut c, &mut e), (Flow::Next, vec![NONE]));
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.g.bomb, Coord::new(10, 9));
        assert_eq!(e.p[init_bomb::BOMB], crate::steps::sq_word(Coord::new(10, 9)));
        let mut c = game();
        c.pos.g.options &= !opt::BOMB_BOUNCES_ON_EMPTY_SQUARES;
        give_skill(&mut c, BOMBER, SkillId::Kaboom);
        let mut e = Entry::new(StepId::RecheckExplodeSkill);
        assert_eq!(recheck_explode_skill::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(recheck_explode_skill::set_param(&mut e, &Param { key: ParamKey::Skip, v: 0 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(recheck_explode_skill::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::CatcherId, MATE as i32)]);
    }

    /// step_recheck_explode_skill.rs: `skip_by_default_passes_the_catcher_through`,
    /// `not_skipped_with_kaboom_asks_the_thrower`, `using_kaboom_clears_the_catcher_and_marks_the_skill`,
    /// `without_an_explode_skill_the_catcher_is_kept`, `an_unrelated_skill_command_is_unhandled`.
    #[test]
    fn the_recheck_asks_again_after_the_bounce() {
        let catcher = (ParamKey::CatcherId, MATE as i32);
        let recheck = |skip: Option<bool>| {
            let mut e = Entry::new(StepId::RecheckExplodeSkill);
            assert_eq!(recheck_explode_skill::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
            if let Some(s) = skip {
                assert_eq!(recheck_explode_skill::set_param(&mut e, &Param { key: ParamKey::Skip, v: s as i32 }), Recv::Pass);
            }
            e
        };
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::Kaboom);
        let mut fx = Box::new(Fx::new());
        assert_eq!(recheck_explode_skill::start(&mut c, &mut recheck(None), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![catcher]);
        assert!(c.pos.turn[0].flag(td::BOMB_USED));
        let mut e = recheck(Some(false));
        assert_eq!(recheck_explode_skill::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(recheck_explode_skill::command(&mut c, &mut e, &use_skill(SkillId::Block, true), &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(recheck_explode_skill::command(&mut c, &mut e, &use_skill(SkillId::Kaboom, true), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![NONE]);
        assert!(c.pos.acting.used_skills.has(SkillId::Kaboom));
        let mut c = game();
        let mut e = recheck(Some(false));
        let mut fx = Box::new(Fx::new());
        assert_eq!(recheck_explode_skill::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![catcher]);
        assert_eq!(e.phase & recheck_explode_skill::PH_ASKED, recheck_explode_skill::PH_ASKED);
        assert_eq!(e.p[recheck_explode_skill::FLAGS], 0);
    }

    /// step_resolve_bomb.rs: `no_bomb_coordinate_returns_next_step_no_push`,
    /// `bomb_with_catcher_returns_next_no_explosion`, `bomb_explodes_clears_bomb_state`,
    /// `bomb_with_no_players_publishes_bomb_exploded`,
    /// `bomb_with_adjacent_player_pushes_special_effect_sequence`: one sequence per player on
    /// the 3x3 squares, the first square's player on top; the player on the bomb's square rolls
    /// nothing.
    #[test]
    fn the_bomb_explodes() {
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_bomb::start(&mut c, &mut Entry::new(StepId::ResolveBomb), &mut fx), Flow::Next);
        assert_eq!((fx.pushed().len(), published(&fx)), (0, vec![]));
        c.pos.g.bomb = Coord::new(5, 5);
        let mut e = Entry::new(StepId::ResolveBomb);
        assert_eq!(resolve_bomb::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_bomb::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((fx.pushed().len(), c.pos.g.bomb), (0, Coord::new(5, 5)));
        c.pos.g.bomb_moving = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_bomb::start(&mut c, &mut Entry::new(StepId::ResolveBomb), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving), (Coord::NONE, false));
        assert_eq!((fx.pushed().len(), published(&fx)), (0, vec![(ParamKey::BombExploded, 1)]));
        // Players at (9,6), (10,7) (the bomb) and (11,8), one off to the side.
        let mut c = game();
        c.pos.g.bomb = Coord::new(10, 7);
        c.pos.board.set_coord(MATE, Coord::new(9, 6));
        c.pos.board.set_coord(OPP, Coord::new(11, 8));
        c.pos.board.set_coord(3, Coord::new(12, 7));
        c.pos.board.set_state(3, PState(STANDING));
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_bomb::start(&mut c, &mut Entry::new(StepId::ResolveBomb), &mut fx), Flow::Next);
        let mut want = Box::new(Fx::new());
        for (player, roll_for_effect) in [(OPP, true), (BOMBER, false), (MATE, true)] {
            seqs::special_effect(&mut want, &seqs::SpecialEffectParams { player, roll_for_effect });
        }
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(published(&fx), vec![(ParamKey::BombExploded, 1)]);
    }

    fn end(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(StepId::EndBomb);
        for &(key, v) in params {
            assert_eq!(end_bomb::set_param(&mut e, &Param { key, v }), Recv::Consumed);
        }
        e
    }

    fn retired(end_turn: bool) -> Box<Fx> {
        let mut fx = Box::new(Fx::new());
        seqs::end_player_action(&mut fx, &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn, check_forgo: false });
        fx
    }

    fn rethrown() -> Box<Fx> {
        let mut fx = Box::new(Fx::new());
        seqs::pass(&mut fx, &seqs::PassParams { target_coordinate: Coord::NONE });
        fx
    }

    /// step_end_bomb.rs: `no_catcher_pushes_end_player_action`, `end_turn_flag_pushes_end_player_action`,
    /// `bomb_exploded_pushes_end_player_action`, `bomb_home_sets_home_playing_true`,
    /// `bomb_away_sets_home_playing_false`, `bomb_home_blitz_restores_blitz_mode`,
    /// `bomb_away_non_blitz_restores_regular_mode`, `clears_pass_coordinate_and_thrower`.
    #[test]
    fn the_end_of_the_bomb_ends_the_action() {
        for (params, end_turn) in [
            (&[][..], false),
            (&[(ParamKey::EndTurn, 1), (ParamKey::CatcherId, MATE as i32)][..], true),
            (&[(ParamKey::BombExploded, 1), (ParamKey::CatcherId, MATE as i32)][..], false),
        ] {
            let mut c = game();
            c.pos.g.home_playing = false;
            c.pos.g.pass_coordinate = Coord::new(3, 4);
            c.pos.g.thrower = BOMBER;
            c.pos.g.thrower_action = Some(PlayerAction::ThrowBomb);
            let mut fx = Box::new(Fx::new());
            assert_eq!(end_bomb::start(&mut c, &mut end(params), &mut fx), Flow::Next);
            assert_eq!(fx.pushed(), retired(end_turn).pushed());
            assert!(c.pos.g.home_playing);
            assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
            assert_eq!((c.pos.g.pass_coordinate, c.pos.g.thrower, c.pos.g.thrower_action), (Coord::NONE, NO_SLOT, None));
        }
        for (from, home, to) in
            [(TurnMode::BombAway, false, TurnMode::Regular), (TurnMode::BombHomeBlitz, true, TurnMode::Blitz), (TurnMode::BombAwayBlitz, false, TurnMode::Blitz)]
        {
            let mut c = game();
            c.pos.g.turn_mode = from;
            c.pos.g.home_playing = !home;
            end_bomb::start(&mut c, &mut end(&[]), &mut Box::new(Fx::new()));
            assert_eq!((c.pos.g.home_playing, c.pos.g.turn_mode), (home, to));
        }
    }

    /// `catcher_present_pushes_pass_sequence`: the catcher (here an opponent) throws the bomb
    /// on as the acting player of his team.
    #[test]
    fn a_catcher_throws_the_bomb_on() {
        let mut c = game();
        c.pos.g.pass_coordinate = Coord::new(15, 7);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[(ParamKey::CatcherId, OPP as i32)]), &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), rethrown().pushed());
        assert!(!c.pos.g.home_playing);
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (OPP, Some(PlayerAction::ThrowBomb)));
        assert_eq!(c.pos.g.turn_mode, TurnMode::BombHome);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.thrower), (Coord::NONE, NO_SLOT));
    }

    /// `all_you_can_eat_two_bomb_chain`: the first bomb gives the second throw (the skill used,
    /// the action to be completed); after the second the sent-off roll over the step itself.
    #[test]
    fn all_you_can_eat_throws_a_second_bomb() {
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::AllYouCanEat);
        c.pos.g.throw_two_bombs = Some(true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[(ParamKey::BombExploded, 1)]), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.throw_two_bombs, Some(false));
        assert!(c.pos.acting.flag(ap::MUST_COMPLETE_ACTION));
        assert!(c.pos.used[BOMBER as usize].has(SkillId::AllYouCanEat));
        assert_eq!(fx.pushed(), rethrown().pushed());
        // After the second: the two-bomb flag cleared, the sent-off roll over the step itself
        // (which runs again), the pass square kept.
        c.pos.g.pass_coordinate = Coord::new(15, 7);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[(ParamKey::BombExploded, 1)]), &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), &[Entry::new(StepId::AllYouCanEat)]);
        assert!(fx.pushes_self());
        assert_eq!((c.pos.g.throw_two_bombs, c.pos.g.thrower, c.pos.g.pass_coordinate), (None, NO_SLOT, Coord::new(15, 7)));
        // The resumed run ends the action.
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[(ParamKey::BombExploded, 1)]), &mut fx), Flow::Next);
        assert!(!fx.pushes_self());
        assert!(fx.pushed().iter().any(|e| e.step == StepId::RemoveTargetSelectionState));
        // A bomber down: the action ends (the skill is used up).
        let mut c = game();
        give_skill(&mut c, BOMBER, SkillId::AllYouCanEat);
        c.pos.g.throw_two_bombs = Some(true);
        c.pos.board.set_state(BOMBER, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[]), &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), retired(false).pushed());
        assert!(c.pos.used[BOMBER as usize].has(SkillId::AllYouCanEat));
    }

    /// `the_intercepted_bombers_base_is_restored_from_the_switch_on` (bb2025 at 0909): the
    /// acting player goes back to the bomber, whose standing base is restored and active flag
    /// kept.
    #[test]
    fn the_acting_player_goes_back_to_the_bomber() {
        let mut c = game();
        c.pos.board.set_state(BOMBER, PState(STANDING));
        c.pos.acting.slot = OPP;
        c.pos.board.set_state(OPP, PState(MOVING | BIT_ACTIVE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(end_bomb::start(&mut c, &mut end(&[(ParamKey::BombExploded, 1)]), &mut fx), Flow::Next);
        assert_eq!(c.pos.acting.slot, BOMBER);
        let s = c.pos.board.state(BOMBER).unwrap();
        assert_eq!((s.base(), s.is_active()), (STANDING, false));
    }

    #[test]
    fn the_parameters_of_end_bomb_are_consumed() {
        let mut e = Entry::new(StepId::EndBomb);
        assert_eq!(end_bomb::set_param(&mut e, &Param { key: ParamKey::Skip, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::EndBomb));
        let e = end(&[(ParamKey::CatcherId, 4), (ParamKey::EndTurn, 1), (ParamKey::BombExploded, 1)]);
        assert_eq!(e.p[..2], [5, end_bomb::F_END_TURN | end_bomb::F_EXPLODED]);
        crate::entry::assert_impossible(Recv::Unknown, || {
            end_bomb::set_param(&mut Entry::new(StepId::EndBomb), &Param { key: ParamKey::CatcherId, v: 200 })
        });
    }
}
