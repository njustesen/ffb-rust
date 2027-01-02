//! bb2025 `StepTrickster`: `ffb-engine/src/step/bb2025/block/step_trickster.rs`, in full.
//!
//! The offer: the targeted player is the TARGET_PLAYER_ID the step was built with (the gaze
//! sequences), else the game's defender. Without one, or with one without
//! tackle zones, the skill is not used. Not asked yet: a defender with the skill, the trigger
//! met (a gaze attempt for HYPNOTIC_GAZE; for BLOCK a block kind that replaces the block, or an
//! attacker without the cancelling skill) gets the eligible squares worked out (below); none:
//! the next step; else the step waits for the skill-use answer of the defender's coach.
//!
//! The eligible squares: the squares next to the acting player that are on the pitch and hold
//! no player, and are not blocked for Trickster. The engine fills its blocked-for-Trickster and
//! multiple-block target squares only in `FieldModel::add_multi_block_target`, which only the
//! GUI server's command handler calls (`ffb-server`); the headless engine and the fast core
//! play with both sets empty, and `convert::position_of` refuses a position with a square in
//! either. The step holds only whether its list has squares (`F_SQUARES`, the JSON's
//! `fieldCoordinates` non-empty): the list is a function of the board, and the board does not
//! change while the step waits (the only commands it gets are its own, which change no square),
//! so the squares are worked out again where they are read.
//!
//! Used, no square chosen yet: the step's last turn mode becomes the turn mode, the turn mode
//! TRICKSTER, the other team is playing, the move squares are the eligible squares (no dodge,
//! no rush); the step waits for the square (every run of this branch does all of it again, as
//! the engine's does). A chosen square: on the first run the defender's ball is noted and the
//! status becomes SKILL_CHOICE_YES; the chomps of the defender end in both directions
//! (`Board::release_all_chomps`) and a chomped OLD_DEFENDER_STATE is published unchomped (the
//! defender no longer chomped);
//! the defender stands on the square, DEFENDER_POSITION is published for a BLOCK trigger, the
//! ball he holds goes with him. A defender put on the moving ball without the ball: the step
//! waits for the pick-up answer of his coach (no leave yet); with the answer the pick-up
//! parameters are published (outside a block after the PickUp / CatchScatterThrowIn sequence
//! is pushed). Then the leave (below) and the next step.
//!
//! The leave: the move squares are cleared, the other team is playing again, the turn mode goes
//! back to the step's last turn mode (when it has one); after a STAR_PLAYER_RULE trigger the
//! acting player's move squares are worked out (unported where `moves::update_move_squares`
//! does not hold them). The dice decorations and the animation are not carried.
//!
//! Commands: in status SKILL_CHOICE_YES the pick-up answer; otherwise the skill-use answer, the
//! square (taken when it is eligible) and CLIENT_END_TURN (the leave and the next step, at
//! once). Every other command reruns the step.
//!
//! Payload: the action status (0 = waiting for the skill use) and the trigger (bits 0-1, 0 =
//! BLOCK, as `seqs::trickster_trigger`; bits 2-8 the TARGET_PLAYER_ID, slot + 1); word 2 the OLD_DEFENDER_STATE (`PState::to_word`, 0 = none);
//! word 3 ([`KINDS`]) bits 0-4: using stab, chainsaw, vomit, breathe fire, chomp; word 4
//! ([`FLAGS`]): `using_trickster` (bits 0-1: 0 not asked, 1 no, 2 yes), `attempt_pick_up`
//! (bits 2-3, likewise), `with_ball` (bit 4), the squares (bit 5), the last turn mode (bits
//! 8-13, discriminant + 1, 0 = none); word 5 the chosen square ([`sq_word`]).

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, StepId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, Prop};
use crate::pstate::PState;
use crate::rules::{act, Action, Ctx};
use crate::seqs::trickster_trigger;
use crate::stack::Entry;
use crate::state::{ap, MoveSq, PlayerData, Position};
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::end_turn::set_turn_mode;
use crate::steps::hit_and_run::TURN_MODE_NAMES;
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const STATUS: usize = 0;
pub const TRIGGER: usize = 1;
/// `old_defender_state` (`PState::to_word`, 0 = none).
pub const OLD_DEFENDER_STATE: usize = 2;
/// The five block kinds, one bit each ([`K_STAB`] ...).
pub const KINDS: usize = 3;
/// `using_trickster`, `attempt_pick_up`, `with_ball`, the squares, the last turn mode.
pub const FLAGS: usize = 4;
/// `to_coordinate` ([`sq_word`]).
pub const TO: usize = 5;

/// `ActionStatus::SKILL_CHOICE_YES` in [`STATUS`].
pub const SKILL_CHOICE_YES: i16 = 1;

pub const K_STAB: i16 = 1 << 0;
pub const K_CHAINSAW: i16 = 1 << 1;
pub const K_VOMIT: i16 = 1 << 2;
pub const K_BREATHE_FIRE: i16 = 1 << 3;
pub const K_CHOMP: i16 = 1 << 4;

/// A tristate boolean in two bits of [`FLAGS`]: 0 none, [`NO`], [`YES`].
pub const NO: i16 = 1;
pub const YES: i16 = 2;
pub const USING_SHIFT: u8 = 0;
pub const PICK_UP_SHIFT: u8 = 2;
pub const F_WITH_BALL: i16 = 1 << 4;
/// The eligible squares are not empty.
pub const F_SQUARES: i16 = 1 << 5;
pub const LAST_SHIFT: u8 = 8;
pub const LAST_MASK: i16 = 0x3f << 8;

/// The TARGET_PLAYER_ID given at build time: slot + 1 in bits 2-8 of [`TRIGGER`] (0 = none).
pub const TARGET_SHIFT: u8 = 2;
const TRIGGER_MASK: i16 = 3;

/// The trigger (`seqs::trickster_trigger`).
fn trigger(e: &Entry) -> i32 {
    (e.p[TRIGGER] & TRIGGER_MASK) as i32
}

/// The targeted player (`execute_step`: the TARGET_PLAYER_ID when one is given, else the game's
/// defender).
fn target(pos: &Position, e: &Entry) -> crate::board::Slot {
    match (e.p[TRIGGER] >> TARGET_SHIFT) & 0x7f {
        0 => pos.g.defender,
        t => (t - 1) as crate::board::Slot,
    }
}

pub const FIELDS: &[Field] = &[
    Field::new("status", STATUS, FieldKind::Names(&["WAITING_FOR_SKILL_USE", "SKILL_CHOICE_YES"]), 0),
    Field::new("tricksterTrigger", TRIGGER, FieldKind::Names(&["BLOCK", "HYPNOTIC_GAZE", "STAR_PLAYER_RULE"]), 0).packed(0, 2),
    Field::new("targetPlayerId", TRIGGER, FieldKind::Player, 0).plus_one().packed(TARGET_SHIFT, 7),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::bit("usingStab", KINDS, 0),
    Field::bit("usingChainsaw", KINDS, 1),
    Field::bit("usingVomit", KINDS, 2),
    Field::bit("usingBreatheFire", KINDS, 3),
    Field::bit("usingChomp", KINDS, 4),
    Field::new("usingTrickster", FLAGS, FieldKind::Bool, 0).plus_one().packed(USING_SHIFT, 2),
    Field::new("attemptPickup", FLAGS, FieldKind::Bool, 0).plus_one().packed(PICK_UP_SHIFT, 2),
    Field::bit("withBall", FLAGS, 4),
    Field::new("fieldCoordinates", FLAGS, FieldKind::NonEmpty, 0).packed(5, 1),
    Field::new("lastTurnMode", FLAGS, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one().packed(LAST_SHIFT, 6),
    Field::square("coordinateTo", TO),
];
pub const UNSET: &[&str] = &[];

fn tri(e: &Entry, shift: u8) -> i16 {
    (e.p[FLAGS] >> shift) & 3
}

/// Which of the step's three dialogs waits (read by the legal list): [`WAIT_SKILL`] the
/// skill-use question, [`WAIT_SQUARE`] the square, [`WAIT_PICK_UP`] the pick-up choice.
pub(crate) fn wait(e: &Entry) -> u8 {
    if e.p[STATUS] == SKILL_CHOICE_YES {
        WAIT_PICK_UP
    } else if tri(e, USING_SHIFT) == YES {
        WAIT_SQUARE
    } else {
        WAIT_SKILL
    }
}
pub(crate) const WAIT_SKILL: u8 = 0;
pub(crate) const WAIT_SQUARE: u8 = 1;
pub(crate) const WAIT_PICK_UP: u8 = 2;

fn set_tri(e: &mut Entry, shift: u8, v: i16) {
    e.p[FLAGS] = (e.p[FLAGS] & !(3 << shift)) | (v << shift);
}

fn set_flag(e: &mut Entry, bit: i16, v: bool) {
    e.p[FLAGS] = if v { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
}

fn last_turn_mode(e: &Entry) -> Option<TurnMode> {
    match (e.p[FLAGS] & LAST_MASK) >> LAST_SHIFT {
        0 => None,
        m => Some(TurnMode::from_u8(m as u8 - 1)),
    }
}

/// A skill of the player has the property (`skill_id_with_property(..).is_some()`,
/// `has_skill_to_cancel_property_in`): temporary property grants do not count.
fn has_skill_with_prop(p: &PlayerData, want: Prop) -> bool {
    p.has_prop(want) && SkillId::ALL.iter().any(|s| p.has_skill(*s) && skill_props(*s).has(want))
}

/// `is_gaze_attempted`.
fn is_gaze_attempted(pos: &Position) -> bool {
    if pos.acting.action != Some(PlayerAction::Gaze) {
        return false;
    }
    let (acting, defender) = (pos.acting.slot, pos.g.defender);
    if acting == NO_SLOT || defender == NO_SLOT {
        return false;
    }
    let p = &pos.players[acting as usize];
    is_home_slot(acting) != is_home_slot(defender)
        && has_skill_with_prop(p, prop::INFLICTS_CONFUSION)
        && !has_skill_with_prop(p, prop::CANCELS_INFLICTS_CONFUSION)
}

/// The eligible squares (module comment) as move squares, in the order of `Coord::neighbours`,
/// and their number; `None` when the acting player has no square. (m37 round 8: crate-visible
/// for the legal list, whose square dialog should offer only these: a square outside them runs
/// the used branch again, which flips the playing team and leaves the turn mode TRICKSTER.)
pub(crate) fn eligible(pos: &Position, out: &mut [MoveSq; 8]) -> Option<usize> {
    let slot = pos.acting.slot;
    let at = if slot == NO_SLOT { Coord::NONE } else { pos.board.coord(slot) };
    if !at.is_some() {
        return None;
    }
    let mut n = 0;
    for c in at.neighbours() {
        if c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
            out[n] = MoveSq { c, dodge: 0, gfi: 0 };
            n += 1;
        }
    }
    Some(n)
}

pub(crate) const NO_SQ: MoveSq = MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 };

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let defender = target(&ctx.pos, e);
    let defender_state = if defender == NO_SLOT { PState(0) } else { ctx.pos.board.state(defender).unwrap_or(PState(0)) };
    if defender == NO_SLOT || !defender_state.has_tacklezones() {
        set_tri(e, USING_SHIFT, NO);
    }
    match tri(e, USING_SHIFT) {
        0 => {
            let flow = offer(&ctx.pos, e);
            // `DialogSkillUseParameter(defender, Trickster, 0)`, the timer stopped.
            if D::RECORDS && flow == Flow::Continue {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
            }
            flow
        }
        YES => used(ctx, e, fx),
        _ => Flow::Next,
    }
}

/// The skill not asked yet: the conditions, the squares, the wait for the answer.
fn offer(pos: &Position, e: &mut Entry) -> Flow {
    let defender = target(pos, e);
    let defender_has_trickster = pos.players[defender as usize].has_prop(prop::CAN_MOVE_BEFORE_BEING_BLOCKED);
    let attacker = pos.acting.slot;
    let attacker_cancels =
        attacker != NO_SLOT && has_skill_with_prop(&pos.players[attacker as usize], prop::CANCELS_CAN_MOVE_BEFORE_BEING_BLOCKED);
    let replaces_block = e.p[KINDS] != 0;
    let trigger = trigger(e);
    if !(defender_has_trickster
        && (trigger != trickster_trigger::HYPNOTIC_GAZE || is_gaze_attempted(pos))
        && (trigger != trickster_trigger::BLOCK || replaces_block || !attacker_cancels))
    {
        return Flow::Next;
    }
    // The squares are worked out only for an acting player with a square (else the step keeps
    // its list).
    let mut squares = [NO_SQ; 8];
    if let Some(n) = eligible(pos, &mut squares) {
        set_flag(e, F_SQUARES, n > 0);
    }
    if e.p[FLAGS] & F_SQUARES == 0 {
        return Flow::Next;
    }
    // The skill-use dialog to the defender's coach.
    Flow::Continue
}

/// The skill used: the wait for the square, or the move.
fn used<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[TO] == 0 {
        let mut squares = [NO_SQ; 8];
        let n = if e.p[FLAGS] & F_SQUARES == 0 {
            0
        } else {
            match eligible(&ctx.pos, &mut squares) {
                Some(n) => n,
                None => {
                    // (a, m37 round 6) F_SQUARES is set only where `eligible` found the acting
                    // player's square (`start`), and nothing moves him while the step waits for
                    // the defender's coach.
                    debug_assert!(false, "a Trickster move while the acting player has no square");
                    return Flow::Unported;
                }
            }
        };
        let pos = &mut ctx.pos;
        e.p[FLAGS] = (e.p[FLAGS] & !LAST_MASK) | ((pos.g.turn_mode as i16 + 1) << LAST_SHIFT);
        set_turn_mode(pos, TurnMode::Trickster);
        pos.g.home_playing = !pos.g.home_playing;
        pos.move_squares.replace(&squares[..n]);
        return Flow::Continue;
    }
    let def = target(&ctx.pos, e);
    let (mut pos, mut entry) = (ctx.pos, *e);
    let to = word_sq(e.p[TO]);
    if entry.p[STATUS] != SKILL_CHOICE_YES {
        set_flag(&mut entry, F_WITH_BALL, crate::select::has_ball(&pos, def));
        entry.p[STATUS] = SKILL_CHOICE_YES;
    }
    // TRICKSTER_RELEASES_CHOMPS: every chomp the defender is in ends (a ReportChompRemoved per
    // chompee let go).
    let chomp_freed = if D::RECORDS { crate::report::chomp_rec::before_release(&pos.board, def) } else { ([NO_SLOT; crate::board::CHOMPS], 0) };
    pos.board.release_all_chomps(def);
    if D::RECORDS {
        if let Some(r) = crate::report::chomp_rec::released(&pos.board, def, &chomp_freed.0[..chomp_freed.1]) {
            ctx.dice.report(r);
        }
    }
    let now_chomped = pos.board.state(def).is_some_and(|s| s.is_chomped());
    let mut released = None;
    let old = word_state(entry.p[OLD_DEFENDER_STATE]);
    if entry.p[OLD_DEFENDER_STATE] != 0 && old.is_chomped() && !now_chomped {
        let changed = old.change_chomped(false);
        match state_word(changed.0 as i32) {
            Some(w) => entry.p[OLD_DEFENDER_STATE] = w,
            None => {
                // (a) A held state less its chomped bit is a held state.
                debug_assert!(false, "a released state that has no word");
                return Flow::Unported;
            }
        }
        released = Some(changed);
    }
    pos.board.set_coord(def, to);
    let with_ball = entry.p[FLAGS] & F_WITH_BALL != 0;
    if with_ball {
        pos.g.ball = to;
    }
    let pick_up = !with_ball && pos.g.ball == to && pos.g.ball_moving;
    if pick_up && tri(&entry, PICK_UP_SHIFT) == 0 {
        // The pick-up dialog to the defender's coach, before the leave (the timer stopped).
        (ctx.pos, *e) = (pos, entry);
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PICK_UP_CHOICE, true);
        }
        return Flow::Continue;
    }
    if !leave(&mut pos, &entry) {
        // (a) `update_move_squares` never errs.
        debug_assert!(false, "update_move_squares refused");
        return Flow::Unported;
    }
    (ctx.pos, *e) = (pos, entry);
    if let Some(s) = released {
        fx.publish(ParamKey::OldDefenderState, s.0 as i32);
    }
    let block = trigger(e) == trickster_trigger::BLOCK;
    if block {
        fx.publish(ParamKey::DefenderPosition, to.pack() as i32);
    }
    if pick_up {
        let attempt = tri(e, PICK_UP_SHIFT) == YES;
        let publish = |fx: &mut Fx, key: ParamKey, v: i32| if block { fx.publish(key, v) } else { fx.then_publish(key, v) };
        if !block {
            let mut seq = [Entry::new(StepId::PickUp), Entry::labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL)];
            crate::steps::init_param(&mut seq[0], &Param { key: ParamKey::GotoLabelOnFailure, v: Label::SCATTER_BALL as i32 });
            seq[0].flags &= !crate::stack::F_STALE;
            fx.then_push(&seq);
        }
        publish(fx, ParamKey::AttemptPickUp, attempt as i32);
        if !attempt {
            publish(fx, ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
        }
        publish(fx, ParamKey::PlayerOnBallId, def as i32);
        publish(fx, ParamKey::PickUpOptional, 1);
    }
    Flow::Next
}

/// `leave_outcome`, on `pos`; `false` for move squares that are not held.
fn leave(pos: &mut Position, e: &Entry) -> bool {
    pos.move_squares.clear();
    pos.g.home_playing = !pos.g.home_playing;
    if let Some(m) = last_turn_mode(e) {
        set_turn_mode(pos, m);
    }
    if trigger(e) == trickster_trigger::STAR_PLAYER_RULE {
        let jumping = pos.acting.flag(ap::JUMPING);
        return crate::moves::update_move_squares(pos, jumping).is_ok();
    }
    true
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    if e.p[STATUS] == SKILL_CHOICE_YES {
        if a.kind == act::PICK_UP_CHOICE {
            set_tri(e, PICK_UP_SHIFT, if a.a != 0 { YES } else { NO });
            if D::RECORDS {
                crate::report::hide_dialog(&mut ctx.dice);
            }
        }
    } else {
        match a.kind {
            act::USE_SKILL => {
                set_tri(e, USING_SHIFT, if a.a != 0 { YES } else { NO });
                if D::RECORDS {
                    crate::report::hide_dialog(&mut ctx.dice);
                }
            }
            act::TRICKSTER_MOVE => {
                let c = Coord::unpack(a.a);
                if e.p[FLAGS] & F_SQUARES != 0 {
                    let mut squares = [NO_SQ; 8];
                    let Some(n) = eligible(&ctx.pos, &mut squares) else { return Flow::Unported };
                    if squares[..n].iter().any(|m| m.c == c) {
                        e.p[TO] = sq_word(c);
                    }
                }
            }
            act::END_TURN => {
                let mut pos = ctx.pos;
                if !leave(&mut pos, e) {
                    return Flow::Unported;
                }
                ctx.pos = pos;
                return Flow::Next;
            }
            _ => {}
        }
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

fn set_kind(e: &mut Entry, bit: i16, v: i32) {
    if v != 0 {
        e.p[KINDS] |= bit;
    } else {
        e.p[KINDS] &= !bit;
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingStab => set_kind(e, K_STAB, p.v),
        ParamKey::UsingChainsaw => set_kind(e, K_CHAINSAW, p.v),
        ParamKey::UsingVomit => set_kind(e, K_VOMIT, p.v),
        ParamKey::UsingBreatheFire => set_kind(e, K_BREATHE_FIRE, p.v),
        ParamKey::UsingChomp => set_kind(e, K_CHOMP, p.v),
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => {
                // (a) The fast core publishes held states only.
                debug_assert!(false, "an OLD_DEFENDER_STATE that has no word");
                return Recv::Unknown;
            }
        },
        _ => {}
    }
    Recv::Pass
}

/// `init_parameter`: TRICKSTER_TRIGGER and TARGET_PLAYER_ID only, and only at build time.
pub fn init_param(e: &mut Entry, p: &Param) {
    match p.key {
        ParamKey::TricksterTrigger => e.p[TRIGGER] = (e.p[TRIGGER] & !TRIGGER_MASK) | (p.v as i16 & TRIGGER_MASK),
        ParamKey::TargetPlayerId => {
            let t = if (0..crate::board::SLOTS as i32).contains(&p.v) { p.v as i16 + 1 } else { 0 };
            e.p[TRIGGER] = (e.p[TRIGGER] & !(0x7f << TARGET_SHIFT)) | (t << TARGET_SHIFT);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{BIT_ACTIVE, BIT_CHOMPED, BIT_CONFUSED, PRONE, STANDING};
    use crate::state::SkillSet;
    use crate::steps::NO_PLAYER;

    const ATT: u8 = 1;
    const DEF: u8 = 40;

    fn player(skills: &[SkillId]) -> PlayerData {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY)
    }

    /// `make_game_with_trickster_defender`: the attacker on (5, 5), the defender on (6, 5).
    fn game(action: PlayerAction, attacker: &[SkillId], defender: &[SkillId]) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.players[ATT as usize] = player(attacker);
        pos.players[DEF as usize] = player(defender);
        pos.acting.slot = ATT;
        pos.acting.action = Some(action);
        pos.g.defender = DEF;
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_state(DEF, PState(STANDING));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn trickster() -> Ctx<SeededDice> {
        game(PlayerAction::Block, &[], &[SkillId::Trickster])
    }

    fn entry(trigger: i32) -> Entry {
        let mut e = Entry::new(StepId::Trickster);
        init_param(&mut e, &Param { key: ParamKey::TricksterTrigger, v: trigger });
        e
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        start(ctx, e, &mut Box::new(Fx::new()))
    }

    fn cmd(ctx: &mut Ctx<SeededDice>, e: &mut Entry, a: Action) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(ctx, e, &a, &mut fx);
        assert_eq!(ctx.dice.calls, 0);
        (flow, fx)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|i| fx.published(i)).map(|p| (p.key, p.v)).collect()
    }

    fn use_skill(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        cmd(ctx, e, Action::new(act::USE_SKILL, 1, SkillId::Trickster as i16)).0
    }

    /// `no_defender_skips_trickster`: no defender, or one without tackle zones: not used, next
    /// step.
    #[test]
    fn no_defender_with_tackle_zones_is_the_next_step() {
        let mut ctx = trickster();
        ctx.pos.g.defender = NO_SLOT;
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(tri(&e, USING_SHIFT), NO);
        for state in [PState(PRONE), PState(STANDING | BIT_CONFUSED)] {
            let mut ctx = trickster();
            ctx.pos.board.set_state(DEF, state);
            assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::BLOCK)), Flow::Next);
        }
    }

    /// A defender without the skill: next step, nothing decided.
    #[test]
    fn a_defender_without_the_skill_is_the_next_step() {
        let mut ctx = game(PlayerAction::Block, &[], &[]);
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(tri(&e, USING_SHIFT), 0);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
    }

    /// `hypnotic_gaze_trigger_needs_an_attempted_gaze`.
    #[test]
    fn the_gaze_trigger_needs_a_gaze_attempt() {
        let mut ctx = game(PlayerAction::Move, &[SkillId::HypnoticGaze], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
        let mut ctx = game(PlayerAction::Gaze, &[], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Next);
        let mut ctx = game(PlayerAction::Gaze, &[SkillId::HypnoticGaze], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::HYPNOTIC_GAZE)), Flow::Continue);
    }

    /// `skill_use_dialog_emits_skill_use_prompt`: the offer waits; the squares are held as
    /// "not empty"; without a free square next to the attacker, the next step.
    #[test]
    fn the_offer_waits_for_the_answer() {
        let mut ctx = trickster();
        let mut e = Entry::new(StepId::Trickster);
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        assert_ne!(e.p[FLAGS] & F_SQUARES, 0);
        assert_eq!((ctx.pos.g.home_playing, ctx.pos.g.turn_mode), (true, TurnMode::Regular));
        // Every square around the attacker taken (or off the pitch).
        let mut ctx = trickster();
        ctx.pos.board.set_coord(ATT, Coord::new(0, 0));
        ctx.pos.board.set_coord(DEF, Coord::new(1, 0));
        for (i, c) in [Coord::new(0, 1), Coord::new(1, 1)].into_iter().enumerate() {
            ctx.pos.board.set_coord(10 + i as u8, c);
            ctx.pos.board.set_state(10 + i as u8, PState(STANDING));
        }
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::BLOCK)), Flow::Next);
    }

    /// The attacker's cancelling skill stops the offer of a plain block, not of a block kind
    /// that replaces the block.
    #[test]
    fn a_cancelling_attacker_is_not_asked_on_a_plain_block() {
        let cancelling = SkillId::ALL.iter().copied().find(|s| skill_props(*s).has(prop::CANCELS_CAN_MOVE_BEFORE_BEING_BLOCKED));
        let Some(skill) = cancelling else { return };
        let mut ctx = game(PlayerAction::Block, &[skill], &[SkillId::Trickster]);
        assert_eq!(run(&mut ctx, &mut entry(trickster_trigger::BLOCK)), Flow::Next);
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Pass);
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
    }

    /// `using_trickster_false_returns_next_step`.
    #[test]
    fn the_stored_answers_decide() {
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        set_tri(&mut e, USING_SHIFT, NO);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
    }

    /// `trigger_and_target_are_init_parameters` and
    /// `star_player_rule_moves_the_target_and_restores_move_squares`: a step built
    /// with a TARGET_PLAYER_ID offers to that player, not to the game's defender, and moves him;
    /// the trigger keeps its bits; NO_PLAYER is no target.
    #[test]
    fn a_target_player_is_the_targeted_player() {
        let mut ctx = game(PlayerAction::Block, &[], &[SkillId::Trickster]);
        ctx.pos.g.defender = NO_SLOT;
        let mut e = entry(trickster_trigger::STAR_PLAYER_RULE);
        init_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: NO_PLAYER as i32 });
        assert_eq!(run(&mut ctx, &mut e.clone()), Flow::Next);
        init_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: DEF as i32 });
        assert_eq!((trigger(&e), target(&ctx.pos, &e)), (trickster_trigger::STAR_PLAYER_RULE, DEF));
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        assert_eq!(use_skill(&mut ctx, &mut e), Flow::Continue);
        let to = ctx.pos.move_squares.as_slice()[0].c;
        let (flow, _) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
        assert_ne!(flow, Flow::Unported);
        assert_eq!(ctx.pos.board.coord(DEF), to);
        // A trigger given after the target keeps it.
        init_param(&mut e, &Param { key: ParamKey::TricksterTrigger, v: trickster_trigger::HYPNOTIC_GAZE });
        assert_eq!((trigger(&e), target(&ctx.pos, &e)), (trickster_trigger::HYPNOTIC_GAZE, DEF));
    }

    /// `trickster_move_choice_emits_trickster_move_prompt`: used, the step waits for the square:
    /// turn mode TRICKSTER, the other team playing, the eligible squares as move squares.
    /// `trickster_move_to_ineligible_square_ignored`: a square not eligible is not taken (and the
    /// rerun hands the turn back, as the engine's does).
    #[test]
    fn used_the_step_waits_for_the_square() {
        let mut ctx = trickster();
        ctx.pos.g.last_turn_mode = Some(TurnMode::Kickoff);
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        assert_eq!(use_skill(&mut ctx, &mut e), Flow::Continue);
        assert_eq!((ctx.pos.g.turn_mode, ctx.pos.g.last_turn_mode), (TurnMode::Trickster, Some(TurnMode::Regular)));
        assert_eq!(last_turn_mode(&e), Some(TurnMode::Regular));
        assert!(!ctx.pos.g.home_playing);
        // Eight neighbours of (5, 5), the defender on one.
        assert_eq!(ctx.pos.move_squares.as_slice().len(), 7);
        assert!(ctx.pos.move_squares.get(Coord::new(6, 5)).is_none());
        let (flow, _) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, Coord::new(8, 8).pack(), 0));
        assert_eq!((flow, e.p[TO]), (Flow::Continue, 0));
        assert!(ctx.pos.g.home_playing);
        assert_eq!(last_turn_mode(&e), Some(TurnMode::Trickster));
    }

    /// (m37 r10) The dialog rule at the square wait: the list offers the eligible squares (the
    /// move squares) alone; a square the dialog does not offer would re-run the step as above
    /// and leave TRICKSTER behind it (self-play gnome v imperial_nobility 61042: an empty stack).
    #[test]
    fn the_square_wait_lists_the_eligible_squares_only() {
        big_stack(eligible_squares_case);
    }

    /// (12-30) A debug build's trials of the square wait's list (its END_TURN on a bare stack)
    /// need more than the test thread's stack.
    fn big_stack(f: fn()) {
        std::thread::Builder::new().stack_size(64 << 20).spawn(f).unwrap().join().unwrap();
    }

    fn eligible_squares_case() {
        use crate::legal::{decode, legal, LegalBuf, Scratch, Status};
        use crate::machine::Machine;
        use crate::stack::Stack;
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        assert_eq!(use_skill(&mut ctx, &mut e), Flow::Continue);
        assert_eq!(wait(&e), WAIT_SQUARE);
        let m = Machine::at_decision(Stack::new(), e);
        let (mut buf, mut s) = (Box::new(LegalBuf::new()), Box::new(Scratch::new()));
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        let mut moves: Vec<Coord> =
            buf.as_slice().iter().map(|&c| decode(c, &buf)).filter(|a| a.kind == act::TRICKSTER_MOVE).map(|a| Coord::unpack(a.a)).collect();
        let mut want: Vec<Coord> = ctx.pos.move_squares.as_slice().iter().map(|m| m.c).collect();
        moves.sort_by_key(|c| c.pack());
        want.sort_by_key(|c| c.pack());
        assert_eq!((moves.len(), &moves), (7, &want));
    }

    /// `chosen_trickster_square_moves_the_defender_and_hands_the_turn_back`,
    /// `trickster_move_to_eligible_square_accepted`: the defender moves, DEFENDER_POSITION is
    /// published, the turn goes back, the move squares are cleared; the ball he holds goes with
    /// him.
    #[test]
    fn the_chosen_square_moves_the_defender() {
        let mut ctx = trickster();
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.ball_in_play = true;
        let mut e = entry(trickster_trigger::BLOCK);
        run(&mut ctx, &mut e);
        use_skill(&mut ctx, &mut e);
        let to = Coord::new(4, 4);
        let (flow, fx) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!((ctx.pos.board.coord(DEF), ctx.pos.g.ball), (to, to));
        assert_eq!(published(&fx), vec![(ParamKey::DefenderPosition, to.pack() as i32)]);
        assert!(ctx.pos.g.home_playing);
        assert_eq!(ctx.pos.g.turn_mode, TurnMode::Regular);
        assert!(ctx.pos.move_squares.as_slice().is_empty());
        assert_eq!((e.p[STATUS], e.p[FLAGS] & F_WITH_BALL), (SKILL_CHOICE_YES, F_WITH_BALL));
    }

    /// `end_turn_command_calls_leave_and_returns_next_step`, `leave_clears_move_squares`.
    #[test]
    fn the_end_of_the_turn_leaves() {
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        run(&mut ctx, &mut e);
        use_skill(&mut ctx, &mut e);
        let (flow, _) = cmd(&mut ctx, &mut e, Action::new(act::END_TURN, 0, 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!((ctx.pos.g.turn_mode, ctx.pos.g.home_playing), (TurnMode::Regular, true));
        assert!(ctx.pos.move_squares.as_slice().is_empty());
    }

    /// (12-30, accepted_codes) The square wait lists the client's END_MOVE (CLIENT_END_TURN in
    /// the mode TRICKSTER, TricksterLogicModule :58-61) besides the squares, direct and oracle
    /// alike, and the trial accepts it.
    #[test]
    fn the_square_wait_lists_the_end_of_the_move() {
        big_stack(end_of_the_move_case);
    }

    fn end_of_the_move_case() {
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        run(&mut ctx, &mut e);
        use_skill(&mut ctx, &mut e);
        assert_eq!(wait(&e), WAIT_SQUARE);
        let m = crate::machine::Machine::at_decision(crate::stack::Stack::new(), e);
        let end = Action::new(act::END_TURN, 0, 0);
        for oracle in [false, true] {
            let mut buf = Box::new(crate::legal::LegalBuf::new());
            let mut s = Box::new(crate::legal::Scratch::new());
            s.oracle = oracle;
            assert_eq!(crate::legal::legal(&m, &ctx, &mut buf, &mut s), crate::legal::Status::Listed);
            let list: Vec<Action> = buf.as_slice().iter().map(|&c| crate::legal::decode(c, &buf)).collect();
            assert!(list.contains(&end), "oracle {oracle}: {list:?}");
            assert!(list.iter().any(|a| a.kind == act::TRICKSTER_MOVE), "{list:?}");
            assert_eq!(crate::legal::trial(&m, &ctx, end, &mut s), crate::legal::Trial::Accepted);
        }
    }

    /// `landing_on_the_loose_ball_asks_the_defender_to_pick_up`,
    /// `outside_a_block_the_pick_up_steps_are_pushed`.
    #[test]
    fn landing_on_the_loose_ball_asks_to_pick_up() {
        for trigger in [trickster_trigger::BLOCK, trickster_trigger::HYPNOTIC_GAZE] {
            for pick_up in [false, true] {
                let mut ctx = if trigger == trickster_trigger::BLOCK {
                    trickster()
                } else {
                    game(PlayerAction::Gaze, &[SkillId::HypnoticGaze], &[SkillId::Trickster])
                };
                let to = Coord::new(4, 4);
                ctx.pos.g.ball = to;
                ctx.pos.g.ball_moving = true;
                ctx.pos.g.ball_in_play = true;
                let mut e = entry(trigger);
                run(&mut ctx, &mut e);
                use_skill(&mut ctx, &mut e);
                let (flow, fx) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
                assert_eq!((flow, fx.ops_len()), (Flow::Continue, 0));
                assert!(!ctx.pos.g.home_playing, "the defender's coach answers");
                assert_eq!(ctx.pos.board.coord(DEF), to);
                let (flow, fx) = cmd(&mut ctx, &mut e, Action::new(act::PICK_UP_CHOICE, pick_up as i16, 0));
                assert_eq!(flow, Flow::Next);
                assert!(ctx.pos.g.home_playing);
                let mut want = vec![];
                if trigger == trickster_trigger::BLOCK {
                    want.push((ParamKey::DefenderPosition, to.pack() as i32));
                }
                want.push((ParamKey::AttemptPickUp, pick_up as i32));
                if !pick_up {
                    want.push((ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1));
                }
                want.extend([(ParamKey::PlayerOnBallId, DEF as i32), (ParamKey::PickUpOptional, 1)]);
                assert_eq!(published(&fx), want);
                let pushed: Vec<(StepId, Label)> = fx.pushed().iter().map(|e| (e.step, e.label)).collect();
                if trigger == trickster_trigger::BLOCK {
                    assert!(pushed.is_empty());
                } else {
                    assert_eq!(pushed, vec![(StepId::PickUp, Label::None), (StepId::CatchScatterThrowIn, Label::SCATTER_BALL)]);
                }
            }
        }
    }

    /// `star_player_rule_moves_the_target_and_restores_move_squares` (with the game's
    /// defender): no DEFENDER_POSITION, the acting player's move squares worked out on leaving.
    #[test]
    fn the_star_player_rule_restores_the_move_squares() {
        let mut ctx = game(PlayerAction::Move, &[], &[SkillId::Trickster]);
        let mut e = entry(trickster_trigger::STAR_PLAYER_RULE);
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        use_skill(&mut ctx, &mut e);
        let to = Coord::new(4, 4);
        let (flow, fx) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!(ctx.pos.board.coord(DEF), to);
        assert!(published(&fx).is_empty());
        assert!(!ctx.pos.move_squares.as_slice().is_empty());
    }

    /// `trickster_releases_all_chomps_from_the_switch_on`: a stored chomped OLD_DEFENDER_STATE
    /// is published unchomped; the chomps of the defender end in both directions (the chomped
    /// bit goes), other chomps stay.
    #[test]
    fn a_chomped_old_defender_state_is_released() {
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        let old = (STANDING | BIT_CHOMPED) as i32;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: old }), Recv::Pass);
        run(&mut ctx, &mut e);
        use_skill(&mut ctx, &mut e);
        let to = Coord::new(4, 4);
        let (_, fx) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
        assert_eq!(published(&fx)[0], (ParamKey::OldDefenderState, STANDING as i32));
        assert_eq!(word_state(e.p[OLD_DEFENDER_STATE]), PState(STANDING));
        let mut ctx = trickster();
        let mut e = entry(trickster_trigger::BLOCK);
        run(&mut ctx, &mut e);
        use_skill(&mut ctx, &mut e);
        ctx.pos.board.set_state(DEF, PState(STANDING));
        ctx.pos.board.set_state(50, PState(STANDING));
        ctx.pos.board.set_state(51, PState(STANDING));
        assert!(ctx.pos.board.add_chomp(ATT, DEF) && ctx.pos.board.add_chomp(DEF, 50) && ctx.pos.board.add_chomp(2, 51));
        assert!(ctx.pos.board.state(DEF).unwrap().is_chomped());
        let (flow, fx) = cmd(&mut ctx, &mut e, Action::new(act::TRICKSTER_MOVE, to.pack(), 0));
        assert_ne!(flow, Flow::Unported);
        assert_eq!(ctx.pos.board.coord(DEF), to);
        assert_eq!(ctx.pos.board.chomps(), &[2 << 8 | 51]);
        assert!(!ctx.pos.board.state(DEF).unwrap().is_chomped() && !ctx.pos.board.state(50).unwrap().is_chomped());
        // No chomped OLD_DEFENDER_STATE: nothing republished.
        assert!(!published(&fx).iter().any(|p| p.0 == ParamKey::OldDefenderState));
    }

    /// `set_parameter_using_flags_not_consumed`, `trigger_and_target_are_init_parameters`.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Trickster);
        for (key, bit) in [
            (ParamKey::UsingStab, K_STAB),
            (ParamKey::UsingChainsaw, K_CHAINSAW),
            (ParamKey::UsingVomit, K_VOMIT),
            (ParamKey::UsingBreatheFire, K_BREATHE_FIRE),
            (ParamKey::UsingChomp, K_CHOMP),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(e.p[KINDS] & bit, bit);
        }
        let before = e;
        for key in [ParamKey::TricksterTrigger, ParamKey::TargetPlayerId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[OLD_DEFENDER_STATE], state_word(0x101).unwrap());
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x8_0000 }));
        init_param(&mut e, &Param { key: ParamKey::TricksterTrigger, v: trickster_trigger::HYPNOTIC_GAZE });
        assert_eq!(e.p[TRIGGER] as i32, trickster_trigger::HYPNOTIC_GAZE);
    }
}
