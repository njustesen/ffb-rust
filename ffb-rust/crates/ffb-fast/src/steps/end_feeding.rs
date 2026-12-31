//! bb2025 `StepEndFeeding`: `ffb-engine/src/step/bb2025/shared/step_end_feeding.rs`, with
//! `check_touchdown`, `change_player_action_to_none` and
//! `mark_skills_tracked_outside_of_activation_and_remove_effects` of
//! `ffb-engine/src/step/util_server_steps.rs` and the inducement sequence of
//! `ffb-engine/src/step/sequences.rs`.
//!
//! Ported: the touchdown check, the defender reset, the end of the turn in every turn mode,
//! the END_PLAYER_ACTION publish of a kick-off return or pass block, and the end of the action
//! (the acting player is retired and cleared, the Select sequence is pushed).
//!
//! The removal of the acting player's tracked skill enhancement (the table's `Grant`, see
//! `remove_tracked_effects`).
//!
//! Unported, each at its branch: a Pass sequence for a thrower that moved first (no generator);
//! a tracked skill enhancement in a table a raise led to; in the retirement, what `acting.rs`
//! names for the same code: a Squig Rage player that was standing up, and the Wisdom
//! enhancement of a player that did not act.
//!
//! Not carried: the dialog.
//!
//! Payload: end player action, end turn, check forgo.

use crate::acting::{acted, reset_blocked_and_moving_players, Unported};
use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::{Coord, FIELD_WIDTH};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props};
#[cfg(test)]
use crate::props::{SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN, SKILLS_USAGE_REGULAR};
use crate::pstate::{MOVING, PRONE, STANDING};
use crate::rules::{Action, Ctx};
use crate::seq::{emit, Template};
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ap, Acting, Position};
use crate::steps::Field;

pub const END_PLAYER_ACTION: usize = 0;
pub const END_TURN: usize = 1;
pub const CHECK_FORGO: usize = 2;

/// `InducementPhase` (the engine enum's discriminants).
pub const END_OF_OPPONENT_TURN: i32 = 0;
pub const END_OF_OWN_TURN: i32 = 1;

pub const FIELDS: &[Field] = &[
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("endTurn", END_TURN),
    Field::flag("checkForgo", CHECK_FORGO),
];
pub const UNSET: &[&str] = &[];

/// `util_server_steps::check_touchdown` (BB2025: blood lust does not hold a touchdown back):
/// the ball is held by a player that is not prone or stunned, in the end zone of the other
/// team.
pub fn check_touchdown(pos: &Position) -> bool {
    if !pos.g.ball_in_play || pos.g.ball_moving || pos.g.ball.is_none() {
        return false;
    }
    let carrier = pos.board.player_at(pos.g.ball);
    if carrier == NO_SLOT {
        return false;
    }
    let Some(state) = pos.board.state(carrier) else { return false };
    if state.is_prone_or_stunned() {
        return false;
    }
    // ENDZONE_AWAY is x 25, ENDZONE_HOME x 0, both y 0..=14.
    let x = if is_home_slot(carrier) { FIELD_WIDTH - 1 } else { 0 };
    pos.g.ball.x == x && pos.g.ball.is_on_pitch()
}

/// `PlayerAction::is_passing`.
fn is_passing(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Pass
            | PlayerAction::DumpOff
            | PlayerAction::HandOver
            | PlayerAction::HailMaryPass
            | PlayerAction::ThrowBomb
            | PlayerAction::HailMaryBomb
    )
}

/// `util_server_steps::mark_skills_tracked_outside_of_activation_and_remove_effects`: each skill
/// of the acting player that is tracked outside the activation, removes its effects at the end
/// of the turn and has an active enhancement under its own name is marked used when the player
/// acted, and the enhancement is removed. The one such enhancement a position holds is its
/// table's `Grant` (`ffb-fast-bridge` `convert.rs` refuses any other). `Err`: the table does
/// not know the player without it (a raise came after the grant).
pub(crate) fn remove_tracked_effects(pos: &mut Position) -> Result<(), Unported> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Ok(());
    }
    let Some(g) = pos.players.grant() else { return Ok(()) };
    if g.slot != slot {
        return Ok(());
    }
    let has_acted = acted(pos);
    if !pos.players.ungrant() {
        // (a, m37 round 6) Every table with a grant knows the table without it: the grant's own
        // (`players::derive` Change::Tracked), a raise after it (`derive` Change::Raise derives
        // the base with the same raise, or the raise is refused), the bridge's
        // (`TableX::build_granted`, the base family with the same candidates raised).
        debug_assert!(false, "a tracked skill enhancement whose table does not know its base");
        return Err(Unported("a tracked skill enhancement in a table a raise led to"));
    }
    if has_acted {
        pos.used[slot as usize].insert(g.skill);
    }
    Ok(())
}

/// `util_server_steps::change_player_action_to_none`: the acting player leaves its MOVING
/// base (STANDING and inactive when it acted, PRONE when it was standing up or was prone,
/// else STANDING), the move squares go, BLOCKED and MOVING players are reset, and the acting
/// player is cleared. Without an acting player nothing changes.
pub fn change_player_action_to_none(pos: &mut Position) -> Result<(), Unported> {
    let old = pos.acting.slot;
    if old == NO_SLOT {
        return Ok(());
    }
    let has_acted = acted(pos);
    if let Some(state) = pos.board.state(old) {
        if state.base() == MOVING {
            let was_prone = pos.acting.old_state.is_some_and(|s| s.base() == PRONE);
            let is_bomb_action =
                matches!(pos.acting.action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb));
            let used = pos.acting.used_skills;
            let bombardier_spent = pos.players[old as usize].has_prop(prop::ENABLE_THROW_BOMB_ACTION)
                && SkillId::ALL.iter().any(|s| used.has(*s) && skill_props(*s).has(prop::ENABLE_THROW_BOMB_ACTION));
            let new_state = if has_acted && (!is_bomb_action || bombardier_spent) {
                // `squig_rage_retired_base`, as `acting.rs` `retire_old_acting_player` holds it.
                if pos.players[old as usize].has_skill(SkillId::SquigRage) && pos.acting.flag(ap::STANDING_UP) {
                    debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
                    return Err(Unported("squig rage retire"));
                }
                state.change_base(STANDING).change_active(false)
            } else if pos.acting.flag(ap::STANDING_UP) || was_prone {
                state.change_base(PRONE)
            } else {
                state.change_base(STANDING)
            };
            pos.board.set_state(old, new_state);
        } else if has_acted && pos.acting.action == Some(PlayerAction::SquigRage) {
            // `squig_rage_deactivate_undeclared`
            pos.board.set_state(old, state.change_active(false));
        }
    }
    // `cleanup_granted_skills_on_deselect` (`has_acted` is unchanged by the retirement).
    crate::acting::cleanup_granted_skills_on_deselect(pos)?;
    // `clear_activation_markers`: of the four, only the move squares are stored.
    pos.move_squares.clear();
    reset_blocked_and_moving_players(pos);
    // `ActingPlayer::clear_player_id`
    pos.acting = Acting::NONE;
    Ok(())
}

/// `sequences::inducement_sequence_with_check_forgo`.
pub(crate) fn inducement(fx: &mut Fx, phase: i32, home_team: bool, check_forgo: bool) {
    static TEMPLATE: Template = Template::new();
    emit(fx, &TEMPLATE, |seq| crate::steps::init_inducement::inducement_build(seq, phase, home_team, check_forgo));
}

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if check_touchdown(pos) {
        e.p[END_TURN] = 1;
    }
    pos.g.defender = NO_SLOT;
    if remove_tracked_effects(pos).is_err() {
        return Flow::Unported;
    }
    let mode = pos.g.turn_mode;
    let pass_block = matches!(mode, TurnMode::PassBlock | TurnMode::DumpOffPassBlock);

    if e.p[END_TURN] != 0 {
        if pass_block {
            seqs::end_turn(fx, false);
            return Flow::Next;
        }
        // Every mode but a pass block clears the acting player.
        if change_player_action_to_none(pos).is_err() {
            debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        match mode {
            TurnMode::Regular => {
                // Pushed in this order, so they run: PICK_ME_UP, the window at the end of
                // the own turn, the window at the end of the opponent's turn.
                let home = pos.g.home_playing;
                inducement(fx, END_OF_OPPONENT_TURN, !home, e.p[CHECK_FORGO] != 0);
                inducement(fx, END_OF_OWN_TURN, home, false);
                fx.push(&[super::pick_me_up::entry()]);
            }
            TurnMode::KickoffReturn => seqs::end_turn(fx, false),
            _ => {}
        }
        return Flow::Next;
    }

    // The thrower moved first and now throws.
    let thrower_passing = pos.g.thrower_action.is_some_and(is_passing)
        && pos.g.thrower != NO_SLOT
        && pos.g.thrower == pos.acting.slot;
    if e.p[END_PLAYER_ACTION] == 0 && thrower_passing {
        // `Pass::build_sequence` with the pass coordinate (m37; step_end_feeding.rs :143-155).
        // Only StepEndPassing ends an action with END_PLAYER_ACTION false while the thrower
        // acts: a Blood Lust thrower who has not fed (its branch with a Blood Lust action is
        // unported there). A Take Root failure that makes a PASS_MOVE its pass ends with
        // END_PLAYER_ACTION true (EndMoving / EndSelecting): m37 probe, 65 of 65. Reached since
        // the InitFeeding bite (m37 probe, set m37t_feed with harnessForce=feed: 7 of 1,015 bites).
        seqs::pass(fx, &seqs::PassParams { target_coordinate: pos.g.pass_coordinate });
        return Flow::Next;
    }

    if pass_block || mode == TurnMode::KickoffReturn {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Next;
    }

    pos.g.pass_coordinate = Coord::NONE;
    if change_player_action_to_none(pos).is_err() {
        debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false });
    Flow::Next
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter` / `consumes_parameter`: the three keys are stored; END_PLAYER_ACTION and
/// END_TURN are consumed, CHECK_FORGO is not.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction => {
            e.p[END_PLAYER_ACTION] = p.v as i16;
            Recv::Consumed
        }
        ParamKey::EndTurn => {
            e.p[END_TURN] = p.v as i16;
            Recv::Consumed
        }
        ParamKey::CheckForgo => {
            e.p[CHECK_FORGO] = p.v as i16;
            Recv::Pass
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::pstate::{PState, BIT_ACTIVE, BLOCKED, STUNNED};
    use crate::state::{MoveSq, PlayerData, SkillSet};

    const H1: Slot = 1;
    const H2: Slot = 2;
    const A1: Slot = 33;

    fn game() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn place(c: &mut Ctx<SeededDice>, slot: Slot, at: Coord, state: u32) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(state));
    }

    /// H1 acts (MOVE) at (5,5), shown MOVING, having stood before.
    fn acting(c: &mut Ctx<SeededDice>) {
        place(c, H1, Coord::new(5, 5), MOVING | BIT_ACTIVE);
        c.pos.acting.slot = H1;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.strength = 3;
        c.pos.acting.current_move = 4;
        c.pos.acting.old_state = Some(PState(STANDING | BIT_ACTIVE));
    }

    fn step(end_player_action: bool, end_turn: bool, check_forgo: bool) -> Entry {
        Entry::new(StepId::EndFeeding)
            .with(END_PLAYER_ACTION, end_player_action as i16)
            .with(END_TURN, end_turn as i16)
            .with(CHECK_FORGO, check_forgo as i16)
    }

    /// The flow and what was pushed, in push order.
    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx.pushed().to_vec())
    }

    fn ids(seq: &[Entry]) -> Vec<StepId> {
        seq.iter().map(|e| e.step).collect()
    }

    /// `default_pushes_select_sequence`.
    #[test]
    fn the_end_of_an_action_pushes_the_select_sequence() {
        let mut c = game();
        c.pos.g.pass_coordinate = Coord::new(3, 3);
        let mut e = step(false, false, false);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed.len(), 19);
        assert_eq!(pushed[0].step, StepId::InitSelecting);
        assert_eq!(pushed.last().unwrap().step, StepId::EndSelecting);
        assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
        assert_eq!(e, step(false, false, false));
    }

    /// `change_player_action_to_none`: a player that moved is retired STANDING and inactive,
    /// and the acting player is cleared with all of its fields.
    #[test]
    fn a_player_that_acted_is_retired_inactive() {
        for end_player_action in [false, true] {
            let mut c = game();
            acting(&mut c);
            c.pos.acting.set_flag(ap::HAS_MOVED, true);
            c.pos.move_squares.add(MoveSq { c: Coord::new(6, 5), dodge: 0, gfi: 0 });
            place(&mut c, H2, Coord::new(8, 8), BLOCKED | BIT_ACTIVE);
            place(&mut c, A1, Coord::new(9, 9), MOVING);
            let (flow, pushed) = run(&mut c, &mut step(end_player_action, false, false));
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed[0].step, StepId::InitSelecting);
            assert_eq!(c.pos.board.state(H1), Some(PState(STANDING)));
            assert!(c.pos.acting == Acting::NONE);
            assert!(c.pos.move_squares.as_slice().is_empty());
            // `reset_blocked_and_moving_players`
            assert_eq!(c.pos.board.state(H2), Some(PState(STANDING | BIT_ACTIVE)));
            assert_eq!(c.pos.board.state(A1), Some(PState(STANDING)));
            // The turn's list of players that acted is InitSelecting's, not this step's.
            assert_eq!(c.pos.turn[0].acted, 0);
        }
    }

    /// `change_player_action_to_none`: a player that did nothing stays active; one that was
    /// standing up, or was prone before, goes back PRONE.
    #[test]
    fn a_player_that_did_not_act_keeps_its_activation() {
        let mut c = game();
        acting(&mut c);
        run(&mut c, &mut step(true, false, false));
        assert_eq!(c.pos.board.state(H1), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting == Acting::NONE);

        let mut c = game();
        acting(&mut c);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        run(&mut c, &mut step(true, false, false));
        assert_eq!(c.pos.board.state(H1), Some(PState(PRONE | BIT_ACTIVE)));

        let mut c = game();
        acting(&mut c);
        c.pos.acting.old_state = Some(PState(PRONE | BIT_ACTIVE));
        run(&mut c, &mut step(true, false, false));
        assert_eq!(c.pos.board.state(H1), Some(PState(PRONE | BIT_ACTIVE)));

        // A used skill counts as having acted.
        let mut c = game();
        acting(&mut c);
        c.pos.acting.used_skills.insert(SkillId::Block);
        run(&mut c, &mut step(true, false, false));
        assert_eq!(c.pos.board.state(H1), Some(PState(STANDING)));
    }

    /// `change_player_action_to_none`: a player that is not shown MOVING (it fell) keeps its
    /// state; the thrower keeps MOVING through the reset.
    #[test]
    fn a_fallen_player_keeps_its_state() {
        let mut c = game();
        acting(&mut c);
        c.pos.board.set_state(H1, PState(STUNNED));
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        place(&mut c, H2, Coord::new(8, 8), MOVING | BIT_ACTIVE);
        c.pos.g.thrower = H2;
        let (flow, _) = run(&mut c, &mut step(false, true, false));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(H1), Some(PState(STUNNED)));
        assert_eq!(c.pos.board.state(H2), Some(PState(MOVING | BIT_ACTIVE)));
        assert!(c.pos.acting == Acting::NONE);
    }

    /// `end_turn_regular_pushes_inducement_and_pick_me_up`: the opponent window is pushed
    /// first, the own window second, PICK_ME_UP last.
    #[test]
    fn the_end_of_a_regular_turn_pushes_both_windows_and_pick_me_up() {
        let mut c = game();
        acting(&mut c);
        let (flow, pushed) = run(&mut c, &mut step(false, true, true));
        assert_eq!(flow, Flow::Next);
        let window = [
            StepId::InitInducement,
            StepId::Apothecary,
            StepId::Apothecary,
            StepId::CatchScatterThrowIn,
            StepId::EndInducement,
        ];
        let id = ids(&pushed);
        assert_eq!(id.len(), 11);
        assert_eq!(id[..5], window);
        assert_eq!(id[5..10], window);
        assert_eq!(id[10], StepId::PickMeUp);
        assert!(c.pos.acting == Acting::NONE);
        // The pass coordinate is reset only at the end of an action.
        let mut c = game();
        c.pos.g.pass_coordinate = Coord::new(3, 3);
        run(&mut c, &mut step(false, true, false));
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(3, 3));
    }

    /// The machine runs the three pushes as PICK_ME_UP, own window, opponent window.
    #[test]
    fn the_pushed_windows_run_in_the_engines_order() {
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[step(false, true, false)]));
        let mut c = PCtx { ctx: game(), seen: Vec::new(), ran: Vec::new() };
        let mut fx = Box::new(Fx::new());
        assert_eq!(m.run::<Probe>(&mut c, &mut fx), Halt::Empty);
        assert_eq!(c.ran[0], StepId::PickMeUp);
        assert_eq!(c.ran[1], StepId::InitInducement);
        assert_eq!(c.ran.len(), 11);
        assert_eq!(*c.ran.last().unwrap(), StepId::EndInducement);
    }

    /// `end_turn_outside_pass_block_clears_the_acting_player`.
    #[test]
    fn the_end_of_a_turn_clears_the_acting_player_outside_a_pass_block() {
        // The END_TURN sequence is 6 steps at head (no STEADY_FOOTING, engine 0764211c5); a
        // regular turn pushes another sequence.
        for (mode, cleared, pushed_len) in [
            (TurnMode::Blitz, true, 0),
            (TurnMode::KickoffReturn, true, 6),
            (TurnMode::Regular, true, 11),
            (TurnMode::PassBlock, false, 6),
            (TurnMode::DumpOffPassBlock, false, 6),
        ] {
            let mut c = game();
            acting(&mut c);
            c.pos.acting.action = Some(PlayerAction::BlitzMove);
            c.pos.g.turn_mode = mode;
            let (flow, pushed) = run(&mut c, &mut step(false, true, true));
            assert_eq!(flow, Flow::Next, "{mode:?}");
            assert_eq!(c.pos.acting.slot == NO_SLOT, cleared, "{mode:?}");
            assert_eq!(pushed.len(), pushed_len, "{mode:?}");
        }
    }

    /// `end_turn_pass_block_pushes_end_turn_sequence`; a kick-off return pushes the same.
    #[test]
    fn the_end_of_a_pass_block_turn_pushes_the_end_turn_sequence() {
        for mode in [TurnMode::PassBlock, TurnMode::KickoffReturn] {
            let mut c = game();
            c.pos.g.turn_mode = mode;
            let (_, pushed) = run(&mut c, &mut step(false, true, false));
            assert_eq!(pushed[0].step, StepId::ForgoneStalling);
            assert_eq!(pushed.last().unwrap().step, StepId::EndTurn);
        }
    }

    /// Runs the step over one waiting step that records every parameter it is handed.
    struct Probe;
    struct PCtx {
        ctx: Ctx<SeededDice>,
        seen: Vec<Param>,
        ran: Vec<StepId>,
    }

    impl Steps for Probe {
        type Ctx = PCtx;
        type Action = Action;
        fn ported(_step: StepId) -> bool {
            true
        }
        fn start(c: &mut PCtx, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::EndFeeding => super::start(&mut c.ctx, e, fx),
                StepId::NoOp => Flow::Continue,
                step => {
                    c.ran.push(step);
                    Flow::Next
                }
            }
        }
        fn command(_c: &mut PCtx, _e: &mut Entry, _a: &Action, _fx: &mut Fx) -> Flow {
            Flow::Continue
        }
        fn set_param(c: &mut PCtx, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::EndFeeding {
                super::set_param(e, p)
            } else {
                c.seen.push(*p);
                Recv::Pass
            }
        }
        fn on_push(_c: &mut PCtx, _seq: &[Entry]) {}
        fn finished(_c: &PCtx) -> bool {
            false
        }
    }

    /// `kickoff_return_with_end_player_action_publishes_end_player_action`: the step consumes
    /// its own parameter, so only the step on top of the stack still receives it; the acting
    /// player stays.
    #[test]
    fn a_kickoff_return_or_pass_block_action_publishes_end_player_action() {
        for mode in [TurnMode::KickoffReturn, TurnMode::PassBlock, TurnMode::DumpOffPassBlock] {
            let mut m: Machine<Action> = Machine::new();
            assert!(m.stack.push_sequence(&[step(false, false, false), Entry::new(StepId::NoOp), Entry::new(StepId::NoOp)]));
            let mut c = PCtx { ctx: game(), seen: Vec::new(), ran: Vec::new() };
            acting(&mut c.ctx);
            c.ctx.pos.g.turn_mode = mode;
            c.ctx.pos.g.pass_coordinate = Coord::new(3, 3);
            let mut fx = Box::new(Fx::new());
            assert_eq!(m.run::<Probe>(&mut c, &mut fx), Halt::Decision);
            assert_eq!(c.seen, [Param { key: ParamKey::EndPlayerAction, v: 1 }], "{mode:?}");
            assert_eq!(m.stack.len(), 1);
            assert_eq!(c.ctx.pos.acting.slot, H1);
            assert_eq!(c.ctx.pos.g.pass_coordinate, Coord::new(3, 3));
        }
    }

    /// `set_parameter_*_accepted` with `consumes_parameter`.
    #[test]
    fn the_three_parameters_are_stored_and_two_consumed() {
        let mut e = Entry::new(StepId::EndFeeding);
        for (key, at, recv) in [
            (ParamKey::EndPlayerAction, END_PLAYER_ACTION, Recv::Consumed),
            (ParamKey::EndTurn, END_TURN, Recv::Consumed),
            (ParamKey::CheckForgo, CHECK_FORGO, Recv::Pass),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), recv);
            assert_eq!(e.p[at], 1);
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), recv);
            assert_eq!(e.p[at], 0);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: 3 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::EndFeeding));
    }

    /// `clears_defender_id_on_execute`.
    #[test]
    fn the_defender_is_cleared() {
        for end_turn in [false, true] {
            let mut c = game();
            c.pos.g.defender = A1;
            run(&mut c, &mut step(false, end_turn, false));
            assert_eq!(c.pos.g.defender, NO_SLOT);
        }
    }

    /// `execute_step`: a touchdown ends the turn, and the step keeps that.
    #[test]
    fn a_touchdown_ends_the_turn() {
        let mut c = game();
        acting(&mut c);
        c.pos.board.set_coord(H1, Coord::new(25, 7));
        c.pos.g.ball = Coord::new(25, 7);
        c.pos.g.ball_in_play = true;
        let mut e = step(false, false, false);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e.p[END_TURN], 1);
        assert_eq!(pushed.len(), 11);
        assert_eq!(pushed[0].step, StepId::InitInducement);
    }

    /// `check_touchdown`.
    #[test]
    fn a_touchdown_needs_a_standing_carrier_in_the_other_end_zone() {
        let at = |slot: Slot, x: i8, state: u32| {
            let mut c = game();
            place(&mut c, slot, Coord::new(x, 7), state);
            c.pos.g.ball = Coord::new(x, 7);
            c.pos.g.ball_in_play = true;
            c
        };
        assert!(check_touchdown(&at(H1, 25, STANDING).pos));
        assert!(check_touchdown(&at(A1, 0, MOVING).pos));
        assert!(!check_touchdown(&at(H1, 0, STANDING).pos));
        assert!(!check_touchdown(&at(A1, 25, STANDING).pos));
        assert!(!check_touchdown(&at(H1, 24, STANDING).pos));
        assert!(!check_touchdown(&at(H1, 25, PRONE).pos));
        assert!(!check_touchdown(&at(H1, 25, STUNNED).pos));
        let mut c = at(H1, 25, STANDING);
        c.pos.g.ball_moving = true;
        assert!(!check_touchdown(&c.pos));
        let mut c = at(H1, 25, STANDING);
        c.pos.g.ball_in_play = false;
        assert!(!check_touchdown(&c.pos));
        let mut c = at(H1, 25, STANDING);
        c.pos.g.ball = Coord::new(25, 8);
        assert!(!check_touchdown(&c.pos));
        assert!(!check_touchdown(&game().pos));
    }

    /// `execute_step`: a thrower that moved first throws next (the Pass sequence with the pass
    /// coordinate, m37); with END_PLAYER_ACTION, or when the thrower is another player, the
    /// action ends.
    #[test]
    fn a_thrower_that_moved_first_throws() {
        let thrower = |slot: Slot| {
            let mut c = game();
            acting(&mut c);
            c.pos.g.thrower = slot;
            c.pos.g.thrower_action = Some(PlayerAction::Pass);
            c
        };
        for (action, target) in [(PlayerAction::Pass, Coord::new(9, 7)), (PlayerAction::HandOver, Coord::NONE)] {
            let mut c = thrower(H1);
            c.pos.g.thrower_action = Some(action);
            c.pos.g.pass_coordinate = target;
            let acting_before = c.pos.acting;
            let (flow, pushed) = run(&mut c, &mut step(false, false, false));
            assert_eq!(flow, Flow::Next);
            let mut fx = Box::new(Fx::new());
            seqs::pass(&mut fx, &seqs::PassParams { target_coordinate: target });
            assert_eq!(pushed, fx.pushed().to_vec());
            assert_eq!(c.pos.acting, acting_before, "the acting player stays");
        }
        let (flow, pushed) = run(&mut thrower(H1), &mut step(true, false, false));
        assert_eq!((flow, pushed[0].step), (Flow::Next, StepId::InitSelecting));
        let (flow, pushed) = run(&mut thrower(H2), &mut step(false, false, false));
        assert_eq!((flow, pushed[0].step), (Flow::Next, StepId::InitSelecting));
        let mut c = thrower(H1);
        c.pos.g.thrower_action = Some(PlayerAction::Move);
        assert_eq!(run(&mut c, &mut step(false, false, false)).0, Flow::Next);
        // The end of the turn comes first.
        assert_eq!(run(&mut thrower(H1), &mut step(false, true, false)).0, Flow::Next);
    }

    /// engine: util_server_steps.rs `mark_skills_tracked_outside_of_activation_and_remove_effects`
    /// (step_select_blitz_target.rs::blitz_end_spends_frenzied_rush_and_removes_frenzy,
    /// ::blitz_end_without_acting_keeps_frenzied_rush):
    /// the acting player's Frenzied Rush enhancement goes (the table without it) and the skill
    /// is marked used when he acted; one that did not act keeps the skill unused; another
    /// player's enhancement stays.
    #[test]
    fn the_acting_players_tracked_enhancement_is_removed() {
        use crate::players::Grant;
        let enhanced = || {
            let mut c = game();
            acting(&mut c);
            let base = c.pos.players[H1 as usize];
            let mut skills = *base.skills();
            skills.insert(SkillId::FrenziedRush);
            let base = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            skills.insert(SkillId::Frenzy);
            c.pos.players[H1 as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            c.pos.players.set_grant(Grant { slot: H1, skill: SkillId::FrenziedRush }, base);
            (c, base)
        };
        for moved in [false, true] {
            let (mut c, base) = enhanced();
            c.pos.acting.set_flag(ap::HAS_MOVED, moved);
            assert_eq!(run(&mut c, &mut step(true, false, false)).0, Flow::Next);
            assert_eq!((c.pos.players.grant(), c.pos.players[H1 as usize]), (None, base));
            assert_eq!(c.pos.used[H1 as usize].has(SkillId::FrenziedRush), moved);
        }
        // At the end of the turn too.
        let (mut c, base) = enhanced();
        assert_ne!(run(&mut c, &mut step(false, true, false)).0, Flow::Unported);
        assert_eq!(c.pos.players[H1 as usize], base);
        // Another player's enhancement is not looked at.
        let (mut c, _) = enhanced();
        c.pos.players.set_grant(Grant { slot: H2, skill: SkillId::FrenziedRush }, PlayerData::EMPTY);
        assert_eq!(run(&mut c, &mut step(true, false, false)).0, Flow::Next);
        assert!(c.pos.players.grant().is_some());
    }

    /// A skill tracked outside the activation that removes its effects at the end of the turn
    /// changes nothing without an enhancement; a regular skill never has one.
    #[test]
    fn a_skill_whose_effects_may_need_removal_is_unported() {
        let tracked = SkillId::ALL
            .iter()
            .copied()
            .find(|s| {
                let (w, b) = (*s as usize >> 6, *s as usize & 63);
                SKILLS_USAGE_REGULAR[w] >> b & 1 == 0 && SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN[w] >> b & 1 == 1
            })
            .unwrap();
        let regular = SkillId::ALL
            .iter()
            .copied()
            .find(|s| SKILLS_USAGE_REGULAR[*s as usize >> 6] >> (*s as usize & 63) & 1 == 1)
            .unwrap();
        let with = |skill: SkillId, slot: Slot| {
            let mut c = game();
            acting(&mut c);
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[slot as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            c
        };
        // Such a skill no longer stops the step: a position with its enhancement is not entered.
        assert_eq!(run(&mut with(tracked, H1), &mut step(false, false, false)).0, Flow::Next);
        assert_ne!(run(&mut with(tracked, H1), &mut step(false, true, false)).0, Flow::Unported);
        assert_eq!(run(&mut with(regular, H1), &mut step(false, false, false)).0, Flow::Next);
        // Another player's skill is not looked at.
        assert_eq!(run(&mut with(tracked, H2), &mut step(false, false, false)).0, Flow::Next);
    }

    /// H2 can grant Wisdom of the White Dwarf; H1 holds its Dauntless (the position's grants
    /// made from its own table).
    fn wise(c: &mut Ctx<SeededDice>) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::WisdomOfTheWhiteDwarf);
        c.pos.players[H2 as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
        c.pos.players[H1 as usize] = PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        c.pos.players = c.pos.players.with_own_grants();
        assert!(c.pos.players.grant_wisdom(H1, 1));
        assert!(c.pos.players[H1 as usize].has_skill(SkillId::Dauntless) && c.pos.players[H1 as usize].wisdom_granted);
    }

    /// util_server_steps.rs `cleanup_granted_skills_on_deselect` (the probe of
    /// `cleanup_granted_skills_on_deselect`'s note): a player that did not act loses his own
    /// Wisdom enhancement; one that acted keeps it.
    #[test]
    fn the_wisdom_enhancement_of_a_player_that_did_not_act_goes() {
        let mut c = game();
        acting(&mut c);
        wise(&mut c);
        assert_eq!(run(&mut c, &mut step(true, false, false)).0, Flow::Next);
        assert_eq!(c.pos.players.wisdom(), None);
        assert!(!c.pos.players[H1 as usize].has_skill(SkillId::Dauntless) && !c.pos.players[H1 as usize].wisdom_granted);
        let mut c = game();
        acting(&mut c);
        wise(&mut c);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(run(&mut c, &mut step(true, false, false)).0, Flow::Next);
        assert!(c.pos.players.wisdom().is_some() && c.pos.players[H1 as usize].has_skill(SkillId::Dauntless));
    }

    /// `cleanup_granted_skills_on_deselect` with the ledger: the granter that did not act gets
    /// his Wisdom of the White Dwarf unmarked, the target loses the grant; after an action both
    /// stay.
    #[test]
    fn the_wisdom_ledger_of_a_granter_that_did_not_act_is_undone() {
        for moved in [false, true] {
            let mut c = game();
            acting(&mut c);
            wise(&mut c);
            c.pos.acting.slot = H2;
            place(&mut c, H2, Coord::new(6, 5), MOVING | BIT_ACTIVE);
            place(&mut c, H1, Coord::new(5, 5), STANDING | BIT_ACTIVE);
            c.pos.acting.wisdom_target = H1;
            c.pos.used[H2 as usize].insert(SkillId::WisdomOfTheWhiteDwarf);
            c.pos.acting.set_flag(ap::HAS_MOVED, moved);
            assert_eq!(run(&mut c, &mut step(true, false, false)).0, Flow::Next);
            assert_eq!(c.pos.used[H2 as usize].has(SkillId::WisdomOfTheWhiteDwarf), moved);
            assert_eq!(c.pos.players.wisdom().is_some(), moved);
            assert_eq!(c.pos.players[H1 as usize].has_skill(SkillId::Dauntless), moved);
            assert_eq!(c.pos.acting, Acting::NONE);
        }
    }
}
