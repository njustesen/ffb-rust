//! `StepEndPassing` (bb2025): `ffb-engine/src/step/bb2025/pass/step_end_passing.rs`.
//!
//! The last step of the Pass sequence: decides whether the turn or the action ends and pushes
//! the EndPlayerAction sequence, or lets a thrower who may move after his pass or hand-off move
//! on. The range ruler is not held; the statistics (completions, catches, passing yards,
//! interceptions) are records for the host carry (F17.2 W2).
//!
//! The bomb: the end of a bomb action pushes the EndPlayerAction sequence; the bombardier's
//! move after a quick bomb is recorded; a bomb turn pushes the Bomb sequence (the interceptor
//! who caught the bomb as its catcher) and passes BOMB_OUT_OF_BOUNDS on.
//!
//! Blood lust with a blood-lust action undoes the pass and hands the player that action (a new
//! Move sequence). Unported at its branch: the animosity re-try (a new Pass sequence for the
//! same player). A ball snatcher (a player id, not "") makes the
//! stored catcher, not the player under the ball, decide the thrower's turnover. A
//! successful interception puts the ball on the interceptor and stops it.
//!
//! Payload: the interceptor and the catcher (slot + 1, 0 = none), one word of flags, the
//! passing distance (discriminant + 1, 0 = none), the blood-lust action (discriminant + 1) and
//! the ball snatcher (slot + 1).

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::injury::is_bomb_turn;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_next_move_possible, update_move_squares};
use crate::passing::QUICK_PASS;
use crate::props::prop;
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const INTERCEPTOR: usize = 0;
pub const CATCHER: usize = 1;
pub const FLAGS: usize = 2;
pub const DISTANCE: usize = 3;
pub const BLOODLUST_ACTION: usize = 4;
pub const SNATCHER: usize = 5;

pub const F_PASS_ACCURATE: i16 = 1 << 0;
pub const F_PASS_FUMBLE: i16 = 1 << 1;
pub const F_END_TURN: i16 = 1 << 2;
pub const F_END_PLAYER_ACTION: i16 = 1 << 3;
pub const F_DONT_DROP_FUMBLE: i16 = 1 << 4;
/// INTERCEPTION_SUCCESSFUL (received, not consumed; not in the step's JSON: it comes from
/// StepIntercept in the same run of steps, so a loaded step never holds it).
pub const F_INTERCEPTED: i16 = 1 << 5;
/// BOMB_OUT_OF_BOUNDS (consumed; not in the step's JSON: StepResolvePass publishes it in the
/// same run of steps).
pub const F_BOMB_OUT: i16 = 1 << 6;

/// `PassingDistance::name`, in discriminant order.
pub const DISTANCE_NAMES: &[&str] = &["Quick Pass", "Short Pass", "Long Pass", "Long Bomb", "Pass to Partner"];

pub const FIELDS: &[Field] = &[
    Field::new("interceptorId", INTERCEPTOR, FieldKind::Player, 0).plus_one(),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    Field::bit("passAccurate", FLAGS, 0),
    Field::bit("passFumble", FLAGS, 1),
    Field::bit("endTurn", FLAGS, 2),
    Field::bit("endPlayerAction", FLAGS, 3),
    Field::bit("dontDropFumble", FLAGS, 4),
    Field::new("passingDistance", DISTANCE, FieldKind::Names(DISTANCE_NAMES), 0).plus_one(),
    Field::new("playerAction", BLOODLUST_ACTION, FieldKind::PlayerAction, 0).plus_one(),
    Field::new("playerId", SNATCHER, FieldKind::Player, 0).plus_one().written(PH_SNATCHER_SET),
];

/// `Entry::phase`: the engine's `ballSnatcherId` is set, to a player or to "" (StepDropDivingTackler
/// publishes PLAYER_ID "" when there is no defender). The engine tells `Some("")` from `None`:
/// a successful interception puts the ball on the interceptor only when it is `None`.
pub const PH_SNATCHER_SET: u8 = 1 << 0;
pub const UNSET: &[&str] = &[];

fn flag(e: &Entry, f: i16) -> bool {
    e.p[FLAGS] & f != 0
}

fn set_flag(e: &mut Entry, f: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !f | if on { f } else { 0 };
}

fn end(e: &Entry, fx: &mut Fx) -> Flow {
    seqs::end_player_action(
        fx,
        &seqs::EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: flag(e, F_END_PLAYER_ACTION),
            end_turn: flag(e, F_END_TURN),
            check_forgo: false,
        },
    );
    Flow::Next
}

/// (F17.2 W2) The completions and passing statistic (step_end_passing.rs :285-349), for the
/// host carry: a catcher holding the ball catches (`Res::Catch`: the catch SPP of a prayer
/// team); held by him or snatched, on the pass square, for the thrower's team, the thrower gets
/// the completion when the pass was accurate (`Res::Completion`) and the yards towards the end
/// zone (east is forward for the home team, the other way in a dump-off).
fn record_pass_statistics<D: Dice>(pos: &crate::state::Position, e: &Entry, dice: &mut D) {
    use crate::report::{stat, Rep, Res};
    let thrower = pos.g.thrower;
    if thrower == NO_SLOT || e.p[CATCHER] == 0 {
        return;
    }
    let catcher = (e.p[CATCHER] - 1) as Slot;
    let holds = crate::select::has_ball(pos, catcher);
    if holds {
        dice.report(Rep::Res(Res::Catch { slot: catcher }));
    }
    let snatched = e.p[SNATCHER] != 0;
    let end = pos.board.coord(catcher);
    if (holds || snatched) && is_home_slot(thrower) == is_home_slot(catcher) && end != Coord::NONE && end == pos.g.pass_coordinate {
        if flag(e, F_PASS_ACCURATE) {
            dice.report(Rep::Res(Res::Completion { slot: thrower, prayer_spp: true }));
        }
        let start = pos.board.coord(thrower);
        if start != Coord::NONE {
            let east = if pos.g.turn_mode == crate::enums::TurnMode::DumpOff { !pos.g.home_playing } else { pos.g.home_playing };
            let dx = if east { end.x - start.x } else { start.x - end.x };
            dice.report(Rep::Res(Res::Add { slot: thrower, stat: stat::PASSING, n: dx as i16 }));
        }
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog` (a Blood Lust change from a Pass jumps here with the
    // BLOODLUST_ACTION dialog up).
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    pos.g.out_of_bounds = false;
    let action = pos.acting.action;
    let end_player_action = flag(e, F_END_PLAYER_ACTION);
    if end_player_action && matches!(action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)) {
        return end(e, fx);
    }
    let blood_lust = pos.acting.flag(ap::SUFFERING_BLOOD_LUST);
    if blood_lust && e.p[BLOODLUST_ACTION] != 0 {
        // step_end_passing.rs :196-210 (Java :164-170): the pass is undone (`has_passed` false,
        // no pass coordinate), `change_player_action(acting, bloodlust_action, false)` (with
        // the move squares), and the Move sequence with its defaults.
        pos.acting.set_flag(ap::HAS_PASSED, false);
        pos.g.pass_coordinate = Coord::NONE;
        let slot = pos.acting.slot;
        if slot != NO_SLOT {
            let to = PlayerAction::from_u8((e.p[BLOODLUST_ACTION] - 1) as u8);
            crate::select::change_player_action_held(pos, &mut ctx.dice, slot, to, false);
        }
        seqs::move_(fx, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        return Flow::Next;
    }
    let thrower = pos.g.thrower;
    let pass_fumble = flag(e, F_PASS_FUMBLE);
    let thrower_has = |p| thrower != NO_SLOT && pos.players[thrower as usize].has_prop(p);
    let allow_move_after_pass =
        e.p[DISTANCE] == QUICK_PASS as i16 + 1 && thrower_has(prop::CAN_MOVE_AFTER_QUICK_PASS) && !pass_fumble;
    let allow_move_after_hand_off =
        pos.g.thrower_action == Some(PlayerAction::HandOver) && thrower_has(prop::CAN_MOVE_AFTER_HAND_OFF);
    // The Running Pass bombardier keeps moving after a quick bomb (StepEndBomb reads it).
    if pos.acting.slot != NO_SLOT && pos.acting.slot == pos.g.original_bombardier {
        pos.g.allow_move_after_bomb = allow_move_after_pass && !flag(e, F_DONT_DROP_FUMBLE);
    }
    if is_bomb_turn(pos.g.turn_mode) {
        // The Bomb sequence, with the interceptor who caught the bomb as its catcher.
        let catcher = if e.p[INTERCEPTOR] != 0 && flag(e, F_INTERCEPTED) { e.p[INTERCEPTOR] } else { e.p[CATCHER] };
        seqs::bomb(
            fx,
            &seqs::BombParams {
                catcher: if catcher == 0 { NO_SLOT } else { (catcher - 1) as Slot },
                pass_fumble,
                dont_drop_fumble: flag(e, F_DONT_DROP_FUMBLE),
            },
        );
        if flag(e, F_BOMB_OUT) {
            fx.publish(ParamKey::BombOutOfBounds, 1);
        }
        return Flow::Next;
    }
    let animosity = pos.acting.flag(ap::SUFFERING_ANIMOSITY);
    // (m37 round 5) The animosity re-try (Java path 4: a failed animosity with no pass
    // coordinate, the hand-off): the Pass sequence again, without a target.
    if animosity && !end_player_action && pos.g.pass_coordinate == Coord::NONE {
        seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE });
        return Flow::Next;
    }
    if D::RECORDS {
        record_pass_statistics(pos, e, &mut ctx.dice);
    }
    let thrower_is_acting = thrower == pos.acting.slot;
    let other_team = |s: Slot| thrower != NO_SLOT && s != NO_SLOT && is_home_slot(s) != is_home_slot(thrower);
    if flag(e, F_END_TURN) || end_player_action || (thrower_is_acting && blood_lust && !pos.acting.flag(ap::HAS_FED)) {
        let catcher = if e.p[CATCHER] == 0 { NO_SLOT } else { (e.p[CATCHER] - 1) as Slot };
        let turn_over = check_touchdown(pos)
            || (catcher == NO_SLOT && !animosity && !blood_lust && pos.acting.flag(ap::HAS_PASSED))
            || (other_team(catcher) && !blood_lust)
            || pass_fumble;
        if turn_over {
            set_flag(e, F_END_TURN, true);
        }
        return end(e, fx);
    }
    // The interception: the ball with the interceptor unless a ball snatcher is set (also to "",
    // see [`PH_SNATCHER_SET`]), stopped. (The statistic is a record for the host carry.)
    if e.p[INTERCEPTOR] != 0 && action != Some(PlayerAction::ThrowBomb) && flag(e, F_INTERCEPTED) {
        if D::RECORDS {
            use crate::report::{stat, Rep, Res};
            ctx.dice.report(Rep::Res(Res::Add { slot: (e.p[INTERCEPTOR] - 1) as Slot, stat: stat::INTERCEPTIONS, n: 1 }));
        }
        let c = pos.board.coord((e.p[INTERCEPTOR] - 1) as Slot);
        if c.is_some() && e.phase & PH_SNATCHER_SET == 0 {
            pos.g.ball = c;
        }
        pos.g.ball_moving = false;
    }
    if !thrower_is_acting {
        pos.g.defender_action = None;
        return Flow::Next;
    }
    // The catcher is the player under the ball, or the stored catcher when a ball snatcher
    // (not "") is set (step_end_passing.rs :457-462).
    let catcher = if e.p[SNATCHER] != 0 {
        if e.p[CATCHER] == 0 { NO_SLOT } else { (e.p[CATCHER] - 1) as Slot }
    } else {
        pos.board.player_at(pos.g.ball)
    };
    let turn_over = check_touchdown(pos)
        || catcher == NO_SLOT
        || other_team(catcher)
        || (pass_fumble && !flag(e, F_DONT_DROP_FUMBLE));
    if turn_over {
        set_flag(e, F_END_TURN, true);
    }
    if !((allow_move_after_pass || allow_move_after_hand_off) && is_next_move_possible(pos, false)) {
        set_flag(e, F_END_PLAYER_ACTION, true);
    }
    if flag(e, F_END_TURN) || flag(e, F_END_PLAYER_ACTION) {
        return end(e, fx);
    }
    if pos.acting.slot != NO_SLOT {
        pos.acting.action = Some(PlayerAction::Move);
    }
    let jumping = pos.acting.flag(ap::JUMPING);
    if update_move_squares(pos, jumping).is_err() {
        return Flow::Unported;
    }
    seqs::move_(fx, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
    Flow::Next
}

fn put_slot(e: &mut Entry, at: usize, v: i32) -> Recv {
    e.p[at] = if v == NO_PLAYER as i32 {
        0
    } else if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        // (a) The fast core publishes a slot or none.
        debug_assert!(false, "a player parameter that is no slot");
        return Recv::Unknown;
    };
    Recv::Consumed
}

/// `set_parameter` with `consumes_parameter`: all but INTERCEPTION_SUCCESSFUL are consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let on = p.v != 0;
    match p.key {
        ParamKey::InterceptionSuccessful => {
            set_flag(e, F_INTERCEPTED, on);
            return Recv::Pass;
        }
        ParamKey::BombOutOfBounds => set_flag(e, F_BOMB_OUT, on),
        ParamKey::InterceptorId => return put_slot(e, INTERCEPTOR, p.v),
        ParamKey::CatcherId => return put_slot(e, CATCHER, p.v),
        ParamKey::PlayerId => {
            e.phase |= PH_SNATCHER_SET;
            return put_slot(e, SNATCHER, p.v);
        }
        ParamKey::PassAccurate => set_flag(e, F_PASS_ACCURATE, on),
        ParamKey::PassFumble => set_flag(e, F_PASS_FUMBLE, on),
        ParamKey::EndTurn => set_flag(e, F_END_TURN, on),
        ParamKey::EndPlayerAction => set_flag(e, F_END_PLAYER_ACTION, on),
        ParamKey::DontDropFumble => set_flag(e, F_DONT_DROP_FUMBLE, on),
        ParamKey::RevertEndTurn => set_flag(e, F_END_TURN, false),
        ParamKey::PassingDistance => {
            if p.v < 0 || p.v >= DISTANCE_NAMES.len() as i32 {
                debug_assert!(false, "a PASSING_DISTANCE off the table");
                return Recv::Unknown;
            }
            e.p[DISTANCE] = p.v as i16 + 1;
        }
        ParamKey::BloodLustAction => {
            if p.v < -1 || p.v >= i16::MAX as i32 {
                debug_assert!(false, "a BLOOD_LUST_ACTION off the action codes");
                return Recv::Unknown;
            }
            e.p[BLOODLUST_ACTION] = p.v as i16 + 1;
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId, TurnMode};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::state::{Position, SkillSet};

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const OPP: Slot = 40;

    fn game(a: PlayerAction) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(OPP, Coord::new(12, 7));
        pos.board.set_state(OPP, PState(STANDING));
        pos.players[THROWER as usize].stats[crate::state::stat::MA] = 6;
        pos.acting.slot = THROWER;
        pos.acting.action = Some(a);
        pos.acting.set_flag(ap::HAS_PASSED, true);
        pos.g.thrower = THROWER;
        pos.g.thrower_action = Some(a);
        pos.g.pass_coordinate = Coord::new(11, 7);
        pos.g.ball = Coord::new(11, 7);
        pos.g.ball_in_play = true;
        pos.g.out_of_bounds = true;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(StepId::EndPassing);
        for &(key, v) in params {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Consumed, "{key:?}");
        }
        e
    }

    /// The EndPlayerAction sequence as pushed with these parameters.
    fn ended(end_player_action: bool, end_turn: bool) -> Box<Fx> {
        let mut fx = Box::new(Fx::new());
        seqs::end_player_action(&mut fx, &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action, end_turn, check_forgo: false });
        fx
    }

    fn same_pushes(a: &Fx, b: &Fx) -> bool {
        a.pushed() == b.pushed()
    }

    /// step_end_passing.rs: a caught pass ends the action, not the turn (HandOver published
    /// END_PLAYER_ACTION; a pass gets there through path 7).
    #[test]
    fn a_caught_pass_ends_the_action() {
        for params in [&[(ParamKey::CatcherId, MATE as i32), (ParamKey::EndPlayerAction, 1)][..], &[(ParamKey::CatcherId, MATE as i32)][..]] {
            let mut c = game(PlayerAction::Pass);
            let mut e = step(params);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(same_pushes(&fx, &ended(true, false)));
            assert!(!c.pos.g.out_of_bounds);
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// A ball on the ground, a ball with an opponent, a fumble: the turn ends.
    #[test]
    fn a_lost_ball_ends_the_turn() {
        // Path 5: END_PLAYER_ACTION with no catcher after a pass.
        let mut c = game(PlayerAction::HandOver);
        let mut e = step(&[(ParamKey::EndPlayerAction, 1), (ParamKey::CatcherId, NO_PLAYER as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, true)));
        // ... with the opponent as the catcher.
        let mut e = step(&[(ParamKey::EndPlayerAction, 1), (ParamKey::CatcherId, OPP as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut game(PlayerAction::HandOver), &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, true)));
        // Path 7: the ball lies on an empty square, or under an opponent.
        for ball in [Coord::new(15, 3), Coord::new(12, 7)] {
            let mut c = game(PlayerAction::Pass);
            c.pos.g.ball = ball;
            let mut e = step(&[(ParamKey::CatcherId, MATE as i32)]);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(same_pushes(&fx, &ended(true, true)));
        }
        // A fumble with the ball back under the thrower.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(10, 7);
        let mut e = step(&[(ParamKey::PassFumble, 1), (ParamKey::DontDropFumble, 0)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, true)));
    }

    /// A thrower who may move after a quick pass moves on: the action is MOVE and the Move
    /// sequence follows.
    #[test]
    fn a_running_pass_moves_on() {
        let mut c = game(PlayerAction::Pass);
        let mut set = SkillSet::EMPTY;
        set.insert(SkillId::RunningPass);
        c.pos.players[THROWER as usize].set_skills(set);
        assert!(c.pos.players[THROWER as usize].has_prop(prop::CAN_MOVE_AFTER_QUICK_PASS));
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::PassingDistance, 0)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut moved = Box::new(Fx::new());
        seqs::move_(&mut moved, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        assert!(same_pushes(&fx, &moved));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        // A short pass ends the action.
        let mut c2 = game(PlayerAction::Pass);
        c2.pos.players[THROWER as usize].set_skills(set);
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::PassingDistance, 1)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c2, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, false)));
    }

    /// (m37 ledger) bb2025 Give and Go (`canMoveAfterQuickPass`, `canMoveAfterHandOff`): after a
    /// caught quick pass or hand-off the thrower moves on (the action MOVE, the Move sequence);
    /// a short pass ends the action. StepHandOver publishes no END_PLAYER_ACTION for a thrower
    /// with the skill, one without it.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/GiveAndGo.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/pass/StepEndPassing.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/pass/StepHandOver.java
    #[test]
    fn give_and_go_moves_on_after_a_quick_pass_or_a_hand_off() {
        use crate::steps::pass_steps::hand_over;
        let mut set = SkillSet::EMPTY;
        set.insert(SkillId::GiveAndGo);
        let mut moved = Box::new(Fx::new());
        seqs::move_(&mut moved, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        for (action, distance) in [(PlayerAction::Pass, Some(0)), (PlayerAction::HandOver, None)] {
            let mut c = game(action);
            c.pos.players[THROWER as usize].set_skills(set);
            let mut params = vec![(ParamKey::CatcherId, MATE as i32)];
            if let Some(d) = distance {
                params.push((ParamKey::PassingDistance, d));
            }
            let mut e = step(&params);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next, "{action:?}");
            assert!(same_pushes(&fx, &moved), "{action:?}");
            assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        }
        // A short pass ends the action.
        let mut c = game(PlayerAction::Pass);
        c.pos.players[THROWER as usize].set_skills(set);
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::PassingDistance, 1)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, false)));
        // Without the skill a caught hand-off ends the action too.
        let mut c = game(PlayerAction::HandOver);
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, false)));
        // StepHandOver: END_PLAYER_ACTION only without the skill.
        for skill in [false, true] {
            let mut c = game(PlayerAction::HandOver);
            if skill {
                c.pos.players[THROWER as usize].set_skills(set);
            }
            let mut e = Entry::new(StepId::HandOver);
            hand_over::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 });
            let mut fx = Box::new(Fx::new());
            assert_eq!(hand_over::start(&mut c, &mut e, &mut fx), Flow::Next);
            let ends = (0..4).filter_map(|i| fx.published(i)).any(|p| p.key == ParamKey::EndPlayerAction);
            assert_eq!(ends, !skill, "skill {skill}");
        }
    }

    /// step_end_passing.rs `interception_increments_player_result` (the second half): the
    /// acting player's intercepted pass puts the ball on the interceptor, stops it, and the
    /// ball with an opponent ends the turn. A failed interception (no success flag) leaves
    /// the ball where it lies.
    #[test]
    fn an_intercepted_pass_ends_the_turn_with_the_ball_on_the_interceptor() {
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(15, 3);
        c.pos.g.ball_moving = true;
        let mut e = step(&[(ParamKey::InterceptorId, OPP as i32)]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(12, 7), false));
        assert!(same_pushes(&fx, &ended(true, true)));
        // Without the flag the interceptor does nothing: the ball on the empty square, a turnover.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(15, 3);
        c.pos.g.ball_moving = true;
        let mut e = step(&[(ParamKey::InterceptorId, OPP as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(15, 3), true));
        assert!(same_pushes(&fx, &ended(true, true)));
    }

    /// step_end_passing.rs :430 (`if self.ball_snatcher_id.is_none()`): StepDropDivingTackler
    /// publishes PLAYER_ID "" without a defender, which sets the snatcher to nobody; a
    /// successful interception then stops the ball where it lies and does not put it on the
    /// interceptor. The mark is the field's `written` phase bit.
    #[test]
    fn a_snatcher_set_to_nobody_keeps_the_intercepted_ball_where_it_lies() {
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(15, 3);
        c.pos.g.ball_moving = true;
        let mut e = step(&[(ParamKey::InterceptorId, OPP as i32), (ParamKey::PlayerId, NO_PLAYER as i32)]);
        assert_eq!((e.p[SNATCHER], e.phase), (0, PH_SNATCHER_SET));
        assert_eq!(FIELDS[9].phase, PH_SNATCHER_SET);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(15, 3), false));
        assert!(same_pushes(&fx, &ended(true, true)));
    }

    /// step_end_passing.rs `set_parameter_player_id_is_ball_snatcher` and :457-462: with a ball
    /// snatcher (a player, here a Tentacles holder) the stored catcher decides the thrower's
    /// turnover, not the player under the ball. A team-mate catcher keeps the turn even with
    /// the ball under an opponent; an opponent catcher or no catcher ends it even with the ball
    /// under a team-mate.
    #[test]
    fn a_ball_snatcher_makes_the_stored_catcher_decide_the_turnover() {
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(12, 7);
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::PlayerId, OPP as i32)]);
        assert_eq!((e.p[SNATCHER], e.phase), (OPP as i16 + 1, PH_SNATCHER_SET));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, false)));
        for catcher in [OPP as i32, NO_PLAYER as i32] {
            let mut c = game(PlayerAction::Pass);
            let mut e = step(&[(ParamKey::CatcherId, catcher), (ParamKey::PlayerId, OPP as i32)]);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(same_pushes(&fx, &ended(true, true)));
        }
        // Without a snatcher the ball under the opponent ends the turn.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.ball = Coord::new(12, 7);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(&[(ParamKey::CatcherId, MATE as i32)]), &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &ended(true, true)));
    }

    /// engine: step_end_passing.rs::bloodlust_not_suffering_does_not_reset_has_passed: a
    /// blood-lust action with a thrower who is not suffering Blood Lust takes no blood-lust
    /// branch; `has_passed` stays set.
    #[test]
    fn a_blood_lust_action_without_blood_lust_keeps_has_passed() {
        let mut c = game(PlayerAction::Pass);
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::BloodLustAction, PlayerAction::Move as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.acting.flag(ap::HAS_PASSED));
        assert!(same_pushes(&fx, &ended(true, false)));
    }

    /// engine: step_end_passing.rs::bloodlust_action_pushes_move_sequence_and_resets_has_passed
    /// and ::bloodlust_move_restores_the_move_squares (Java :164-170): a thrower suffering Blood
    /// Lust with a blood-lust action loses the pass (`has_passed` false, no pass coordinate),
    /// takes that action through `change_player_action` (the move squares back) and the Move
    /// sequence follows; no die.
    #[test]
    fn a_blood_lust_action_undoes_the_pass_and_moves_on() {
        let mut c = game(PlayerAction::PassMove);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        c.pos.move_squares.clear();
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::BloodLustAction, PlayerAction::Move as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(!c.pos.acting.flag(ap::HAS_PASSED));
        assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(c.pos.move_squares.get(Coord::new(10, 8)).is_some(), "change_player_action refreshes the move squares");
        let mut moved = Box::new(Fx::new());
        seqs::move_(&mut moved, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        assert!(same_pushes(&fx, &moved));
        assert_eq!(c.dice.calls, 0);
    }

    /// The Bomb sequence as pushed with these parameters.
    fn bombed(catcher: Slot, pass_fumble: bool, dont_drop_fumble: bool) -> Box<Fx> {
        let mut fx = Box::new(Fx::new());
        seqs::bomb(&mut fx, &seqs::BombParams { catcher, pass_fumble, dont_drop_fumble });
        fx
    }

    /// step_end_passing.rs `end_player_action_with_throw_bomb_pushes_end_player_action`,
    /// `end_player_action_with_hail_mary_bomb_pushes_end_player_action`,
    /// `bomb_turn_pushes_bomb_sequence`, `bomb_turn_uses_interceptor_id_when_set`,
    /// `bomb_turn_publishes_bomb_out_of_bounds_when_set`.
    #[test]
    fn a_bomb_turn_pushes_the_bomb_sequence() {
        for a in [PlayerAction::ThrowBomb, PlayerAction::HailMaryBomb] {
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut game(a), &mut step(&[(ParamKey::EndPlayerAction, 1)]), &mut fx), Flow::Next);
            assert!(same_pushes(&fx, &ended(true, false)));
        }
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.turn_mode = TurnMode::BombHome;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(&[(ParamKey::CatcherId, MATE as i32)]), &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &bombed(MATE, false, false)));
        assert_eq!(fx.pushed()[0].step, StepId::InitBomb);
        assert_eq!(fx.published(0), None);
        // The interceptor who caught it, a fumble kept by Safe Pass, the bomb off the pitch.
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::InterceptorId, OPP as i32), (ParamKey::PassFumble, 1), (ParamKey::DontDropFumble, 1), (ParamKey::BombOutOfBounds, 1)]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &bombed(OPP, true, true)));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::BombOutOfBounds, v: 1 }));
        // A failed interception: the catcher.
        let mut e = step(&[(ParamKey::CatcherId, MATE as i32), (ParamKey::InterceptorId, OPP as i32)]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(same_pushes(&fx, &bombed(MATE, false, false)));
    }

    /// step_end_passing.rs (bb2025 :178-180): the original bombardier may move after a quick
    /// bomb unless the fumble was kept; another acting player changes nothing.
    #[test]
    fn the_bombardier_may_move_after_a_quick_bomb() {
        let mut set = SkillSet::EMPTY;
        set.insert(SkillId::RunningPass);
        for (dont_drop, want) in [(0, true), (1, false)] {
            let mut c = game(PlayerAction::ThrowBomb);
            c.pos.players[THROWER as usize].set_skills(set);
            c.pos.g.turn_mode = TurnMode::BombAway;
            c.pos.g.original_bombardier = THROWER;
            let mut e = step(&[(ParamKey::PassingDistance, 0), (ParamKey::DontDropFumble, dont_drop)]);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.g.allow_move_after_bomb, want);
        }
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.players[THROWER as usize].set_skills(set);
        c.pos.g.turn_mode = TurnMode::BombAway;
        c.pos.g.original_bombardier = MATE;
        assert_eq!(start(&mut c, &mut step(&[(ParamKey::PassingDistance, 0)]), &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.allow_move_after_bomb);
    }

    /// The branches that are not played here, and the parameters.
    #[test]
    fn the_unported_branches_and_the_parameters() {
        let mut c = game(PlayerAction::Pass);
        c.pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true);
        c.pos.g.pass_coordinate = Coord::NONE;
        // (m37 round 5) step_end_passing.rs path 4: the animosity re-try pushes the Pass
        // sequence again, without a target coordinate, and nothing else happens.
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(&[]), &mut fx), Flow::Next);
        assert_eq!(fx.pushed()[0].step, StepId::InitPassing);
        assert!(fx.published(0).is_none());
        // With END_PLAYER_ACTION, or with a pass coordinate, it is not the re-try.
        let mut fx = Box::new(Fx::new());
        let _ = start(&mut c, &mut step(&[(ParamKey::EndPlayerAction, 1)]), &mut fx);
        assert!(fx.pushed().iter().all(|s| s.step != StepId::InitPassing));
        // A dump-off: the thrower is not the acting player.
        let mut c = game(PlayerAction::Pass);
        c.pos.acting.slot = OPP;
        c.pos.g.defender_action = Some(PlayerAction::DumpOff);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(&[]), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.defender_action, fx.pushed().len()), (None, 0));

        let mut e = step(&[
            (ParamKey::InterceptorId, 3),
            (ParamKey::CatcherId, 4),
            (ParamKey::PassAccurate, 1),
            (ParamKey::PassFumble, 1),
            (ParamKey::EndTurn, 1),
            (ParamKey::EndPlayerAction, 1),
            (ParamKey::DontDropFumble, 1),
            (ParamKey::PassingDistance, 2),
            (ParamKey::BloodLustAction, PlayerAction::Move as i32),
            (ParamKey::PlayerId, 5),
            (ParamKey::BombOutOfBounds, 0),
        ]);
        assert_eq!(e.p, [4, 5, 0b11111, 3, PlayerAction::Move as i16 + 1, 6]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::RevertEndTurn, v: 1 }), Recv::Consumed);
        assert_eq!(e.p[FLAGS], 0b11011);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 0 }), Recv::Pass);
        assert_eq!(e.p[FLAGS], 0b11011);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Pass);
        assert_eq!(e.p[FLAGS], 0b111011);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BombOutOfBounds, v: 1 }), Recv::Consumed);
        assert_eq!(e.p[FLAGS], 0b1111011);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: 1 }), Recv::Pass);
    }
}
