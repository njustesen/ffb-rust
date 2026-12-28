//! Furious Outburst (`canTeleportBeforeAndAfterAvRollAttack`, 12-26): what the four steps of the
//! FuriousOutburst sequence (`seqs::furious_outburst`) share. The steps:
//! `init_furious_outburst.rs`, `first_move_furious_outburst.rs`,
//! `second_move_furious_outburst.rs`, `end_furious_outburst.rs`.
//!
//! The steps' sets of eligible players and squares are not held: each is a function of the board
//! (and of the target selection), and the board does not change while a step waits, so the set
//! is worked out again where a command reads it. The payload holds only whether the engine's
//! set has elements (the JSON's list non-empty).
//!
//! The move squares the first move adds go into `Position::move_squares` as the engine's map
//! insert does (a square already there gets no dodge and no rush); more squares than
//! `MoveSquares::CAP` are unported.
//!
//! The second move's squares (up to 48, above `MoveSquares::CAP`) are held in derived form: one
//! marker entry ([`marker`]: the acting player's square when they were added, dodge
//! [`FO_MARK`], rush 1 when only the end zone counted) stands for the squares
//! [`radius_squares`] gives from it, each with no dodge and no rush; the entries they replace
//! (the map insert) are taken out. [`expand`] gives the engine's list back (the comparison, and
//! the bridge's converter builds the marker from the engine's list). The derived squares are
//! read again from the board: within three squares of the marker's square, on the pitch, empty
//! or the acting player's own square (where he stands after the teleport). From the second
//! move until the activation ends (`clear_move_squares`) no player but the acting one moves and
//! no move square is read or added. `MoveSquares::get` does not see the derived squares.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::Fx;
use crate::state::{MoveSq, MoveSquares, Position};

// The derived form lives in `crate::fo_squares` (the bridge's conversion reads it).
pub use crate::fo_squares::{expand, insert_derived, marker, radius_squares, FO_MARK, MAX_EXPANDED};

/// `game.field_model.move_squares.insert(c, MoveSquare::new(c, 0, 0))` for every square of
/// `squares`; `false` (nothing changed) when the squares do not fit.
pub fn insert_squares(pos: &mut Position, squares: &[Coord]) -> bool {
    const NO_SQ: MoveSq = MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 };
    let mut buf = [NO_SQ; MoveSquares::CAP];
    let cur = pos.move_squares.as_slice();
    let mut n = cur.len();
    buf[..n].copy_from_slice(cur);
    for &c in squares {
        match buf[..n].iter().position(|m| m.c == c) {
            Some(i) => buf[i] = MoveSq { c, dodge: 0, gfi: 0 },
            None => {
                if n == MoveSquares::CAP {
                    return false;
                }
                buf[n] = MoveSq { c, dodge: 0, gfi: 0 };
                n += 1;
            }
        }
    }
    pos.move_squares.replace(&buf[..n]);
    true
}

/// The selected player of the target selection, `NO_SLOT` for none.
pub fn selected(pos: &Position) -> Slot {
    pos.target.map_or(NO_SLOT, |t| t.selected)
}

/// `with_ball`: the ball lies on the acting player's square.
pub fn with_ball(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    slot != NO_SLOT && pos.g.ball == pos.board.coord(slot)
}

/// The teleport of both moves: the acting player (and the ball he holds) to `to`.
pub fn teleport(pos: &mut Position, to: Coord, ball: bool) {
    let slot = pos.acting.slot;
    if slot != NO_SLOT {
        pos.board.set_coord(slot, to);
        if ball {
            pos.g.ball = to;
        }
    }
}

/// `bounce_ball`: a player put on the moving ball without the ball scatters it.
pub fn bounce(pos: &Position, to: Coord, ball: bool, fx: &mut Fx) {
    if !ball && pos.g.ball == to && pos.g.ball_moving {
        fx.publish(ParamKey::CatchScatterThrowInMode, crate::steps::catch_scatter_throw_in::mode::SCATTER_BALL as i32 - 1);
    }
}

/// The players `StepInitFuriousOutburst::find_eligible_players` finds: opponents (of the
/// playing team) within three squares of the acting player that can be blocked and have an
/// empty square next to them. Calls `f` with each.
pub fn eligible_players(pos: &Position, mut f: impl FnMut(Slot)) {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return;
    }
    let at = pos.board.coord(slot);
    if !at.is_some() {
        return;
    }
    let opponents_home = !pos.g.home_playing;
    for dx in -3i8..=3 {
        for dy in -3i8..=3 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let c = Coord::new(at.x + dx, at.y + dy);
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s == NO_SLOT || is_home_slot(s) != opponents_home {
                continue;
            }
            if !pos.board.state(s).is_some_and(|st| st.can_be_blocked()) {
                continue;
            }
            if c.neighbours().iter().any(|n| n.is_on_pitch() && pos.board.player_at(*n) == NO_SLOT) {
                f(s);
            }
        }
    }
}

/// The engine's tests of the four steps (`step_init_furious_outburst.rs`,
/// `step_first_move_furious_outburst.rs`, `step_second_move_furious_outburst.rs`,
/// bb2025 `step_end_furious_outburst.rs`), plus the eligibility of the commands.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, SkillId, StepId, TurnMode};
    use crate::geom::Path;
    use crate::machine::{Flow, Param, Recv};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_SELECTED_BLITZ_TARGET, PRONE, STANDING};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{ap, ts, PlayerData, SkillSet, TargetSel};
    use crate::steps::{end_furious_outburst as end, first_move_furious_outburst as first, init_furious_outburst as init};
    use crate::steps::{second_move_furious_outburst as second, sq_word};

    const ATT: u8 = 1;
    const DEF: u8 = 40;

    fn player(skills: &[SkillId]) -> PlayerData {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY)
    }

    /// The acting player (Furious Outburst) on (5, 5), an opponent on (7, 5).
    fn game(skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.players[ATT as usize] = player(skills);
        pos.players[DEF as usize] = player(&[]);
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::FuriousOutburst);
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_coord(DEF, Coord::new(7, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_state(DEF, PState(STANDING));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn fo() -> Ctx<SeededDice> {
        game(&[SkillId::FuriousOutburst])
    }

    fn targeted() -> Ctx<SeededDice> {
        let mut ctx = fo();
        ctx.pos.target = Some(TargetSel { selected: DEF, ..TargetSel::NEW });
        ctx
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|i| fx.published(i)).map(|p| (p.key, p.v)).collect()
    }

    fn entry(step: StepId, end_label: usize) -> Entry {
        let mut e = Entry::new(step);
        e.p[end_label] = Label::END as i16;
        e
    }

    // StepInitFuriousOutburst.

    /// `prone_player_goes_to_label`.
    #[test]
    fn init_a_prone_player_goes_to_the_end() {
        let mut ctx = fo();
        ctx.pos.board.set_state(ATT, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::start(&mut ctx, &mut entry(StepId::InitFuriousOutburst, init::GOTO_ON_END), &mut fx), Flow::Goto(Label::END));
        assert!(published(&fx).is_empty());
    }

    /// `end_turn_publishes_end_turn_and_check_forgo`.
    #[test]
    fn init_end_turn_publishes_end_turn_and_check_forgo() {
        let mut ctx = fo();
        let mut e = entry(StepId::InitFuriousOutburst, init::GOTO_ON_END);
        e.p[init::END_TURN] = 1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::start(&mut ctx, &mut e, &mut fx), Flow::Goto(Label::END));
        assert_eq!(published(&fx), vec![(ParamKey::EndTurn, 1), (ParamKey::CheckForgo, 1)]);
    }

    /// `end_player_action_publishes_epa` and `end_player_action_cancels_target_selection_state`.
    #[test]
    fn init_end_player_action_cancels_and_publishes() {
        let mut ctx = fo();
        let mut e = entry(StepId::InitFuriousOutburst, init::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::command(&mut ctx, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Goto(Label::END));
        assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
        assert_eq!(ctx.pos.target.map(|t| t.status), Some(ts::CANCELED));
    }

    /// The empty choice of a Squig Rage player changes the action: unported.
    #[test]
    fn init_the_empty_choice_of_a_squig_rage_player_is_unported() {
        let mut ctx = game(&[SkillId::FuriousOutburst, SkillId::SquigRage]);
        let mut e = entry(StepId::InitFuriousOutburst, init::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::command(&mut ctx, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Unported);
    }

    /// `target_id_sets_target_selection_state`, and the prompt of the eligible players.
    #[test]
    fn init_asks_for_the_target_and_takes_an_eligible_one() {
        let mut ctx = fo();
        let mut e = entry(StepId::InitFuriousOutburst, init::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[init::PLAYERS], 1);
        // Not an eligible player (his own team mate): still waiting.
        assert_eq!(init::command(&mut ctx, &mut e, &Action::new(act::SELECT_PLAYER, 2, 0), &mut fx), Flow::Continue);
        assert_eq!(init::command(&mut ctx, &mut e, &Action::new(act::SELECT_PLAYER, DEF as i16, 0), &mut fx), Flow::Next);
        assert_eq!(ctx.pos.target, Some(TargetSel { selected: DEF, ..TargetSel::NEW }));
    }

    /// An opponent out of reach (four squares), or a prone one, is not eligible: the end label.
    #[test]
    fn init_without_eligible_players_goes_to_the_end() {
        for (c, state) in [(Coord::new(9, 5), PState(STANDING)), (Coord::new(7, 5), PState(PRONE))] {
            let mut ctx = fo();
            ctx.pos.board.set_coord(DEF, c);
            ctx.pos.board.set_state(DEF, state);
            let mut fx = Box::new(Fx::new());
            assert_eq!(init::start(&mut ctx, &mut entry(StepId::InitFuriousOutburst, init::GOTO_ON_END), &mut fx), Flow::Goto(Label::END));
        }
    }

    /// `no_furious_outburst_skill_goes_to_label`, and a used skill.
    #[test]
    fn init_without_the_skill_goes_to_the_end() {
        let mut ctx = game(&[]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(init::start(&mut ctx, &mut entry(StepId::InitFuriousOutburst, init::GOTO_ON_END), &mut fx), Flow::Goto(Label::END));
        let mut ctx = fo();
        ctx.pos.used[ATT as usize].insert(SkillId::FuriousOutburst);
        assert_eq!(init::start(&mut ctx, &mut entry(StepId::InitFuriousOutburst, init::GOTO_ON_END), &mut fx), Flow::Goto(Label::END));
    }

    /// `set_parameter`: nothing is consumed.
    #[test]
    fn init_set_param() {
        let mut e = Entry::new(StepId::InitFuriousOutburst);
        assert_eq!(init::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(init::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END as i32 }), Recv::Pass);
        assert_eq!((e.p[init::END_PLAYER_ACTION], e.p[init::GOTO_ON_END]), (1, Label::END as i16));
    }

    // StepFirstMoveFuriousOutburst.

    /// `no_coordinate_continues` and `first_pass_marks_stab_target_without_clearing_blitz_target`.
    #[test]
    fn first_move_marks_the_stab_target_and_waits() {
        let mut ctx = targeted();
        ctx.pos.board.set_state(DEF, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        let mut e = entry(StepId::FirstMoveFuriousOutburst, first::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(first::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        let s = ctx.pos.board.state(DEF).unwrap();
        assert!(s.is_selected_stab_target() && s.is_selected_blitz_target());
        assert_eq!(ctx.pos.g.defender, DEF);
        assert_eq!(e.p[first::SQUARES], 1);
        // The eight squares around (7, 5) are free but (6, 5)... all eight free.
        assert_eq!(ctx.pos.move_squares.as_slice().len(), 8);
        assert!(ctx.pos.move_squares.as_slice().iter().all(|m| m.dodge == 0 && m.gfi == 0));
    }

    /// `end_player_action_goes_to_label` and `end_player_action_cancels_target_selection_state`.
    #[test]
    fn first_move_end_player_action_cancels() {
        let mut ctx = targeted();
        let mut e = entry(StepId::FirstMoveFuriousOutburst, first::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(first::command(&mut ctx, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Goto(Label::END));
        assert_eq!(ctx.pos.target.map(|t| t.status), Some(ts::CANCELED));
    }

    /// `coordinate_set_publishes_using_stab_and_next_steps`, `coordinate_moves_player_to_target`,
    /// `second_pass_marks_stab_target_and_clears_blitz_target`,
    /// `second_pass_commits_target_selection_state`; a square not next to the target is not taken.
    #[test]
    fn first_move_teleports_next_to_the_target() {
        let mut ctx = targeted();
        ctx.pos.board.set_state(DEF, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        ctx.pos.g.ball = Coord::new(5, 5);
        let mut e = entry(StepId::FirstMoveFuriousOutburst, first::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(first::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[first::WITH_BALL], 1);
        let far = Action::new(act::FURIOUS_OUTBURST_SQUARE, Coord::new(10, 5).pack(), 0);
        assert_eq!(first::command(&mut ctx, &mut e, &far, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        let to = Coord::new(8, 6);
        assert_eq!(first::command(&mut ctx, &mut e, &Action::new(act::FURIOUS_OUTBURST_SQUARE, to.pack(), 0), &mut fx), Flow::Next);
        assert_eq!(e.p[first::COORD], sq_word(to));
        assert_eq!((ctx.pos.board.coord(ATT), ctx.pos.g.ball), (to, to));
        let s = ctx.pos.board.state(DEF).unwrap();
        assert!(s.is_selected_stab_target() && !s.is_selected_blitz_target());
        assert!(ctx.pos.target.unwrap().committed);
        assert_eq!(published(&fx), vec![(ParamKey::UsingStab, 1)]);
    }

    /// The moving ball under the square scatters.
    #[test]
    fn first_move_onto_the_moving_ball_scatters_it() {
        let mut ctx = targeted();
        ctx.pos.g.ball = Coord::new(8, 5);
        ctx.pos.g.ball_moving = true;
        let mut e = entry(StepId::FirstMoveFuriousOutburst, first::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(first::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::FURIOUS_OUTBURST_SQUARE, Coord::new(8, 5).pack(), 0);
        assert_eq!(first::command(&mut ctx, &mut e, &a, &mut fx), Flow::Next);
        let scatter = crate::steps::catch_scatter_throw_in::mode::SCATTER_BALL as i32 - 1;
        assert_eq!(published(&fx), vec![(ParamKey::UsingStab, 1), (ParamKey::CatchScatterThrowInMode, scatter)]);
    }

    // StepSecondMoveFuriousOutburst.

    fn expanded(pos: &Position) -> Vec<MoveSq> {
        let mut out = [MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 }; MAX_EXPANDED];
        let n = expand(pos, &mut out);
        out[..n].to_vec()
    }

    /// `no_coordinate_continues` and `no_coordinate_clears_selected_stab_target`: the 47 free
    /// squares within three of (5, 5) are held as one marker and expand in the engine's order.
    #[test]
    fn second_move_clears_the_stab_target_and_waits() {
        let mut ctx = targeted();
        ctx.pos.board.set_state(DEF, PState(STANDING).change_selected_stab_target(true));
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(second::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert!(!ctx.pos.board.state(DEF).unwrap().is_selected_stab_target());
        assert_eq!(ctx.pos.move_squares.as_slice(), [marker(Coord::new(5, 5), false)]);
        let all = expanded(&ctx.pos);
        assert_eq!(all.len(), 47);
        assert!(!all.iter().any(|m| m.c == Coord::new(7, 5) || m.c == Coord::new(5, 5)));
        assert_eq!((all[0].c, all[46].c), (Coord::new(2, 2), Coord::new(8, 8)));
        assert!(all.iter().all(|m| m.dodge == 0 && m.gfi == 0));
        // Near the corner: 15 squares on the pitch, one taken.
        let mut ctx = targeted();
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        ctx.pos.board.set_coord(ATT, Coord::new(0, 0));
        ctx.pos.board.set_coord(DEF, Coord::new(1, 1));
        assert_eq!(second::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[second::SQUARES], expanded(&ctx.pos).len()), (1, 14));
    }

    /// The map insert: a held square among the derived ones is replaced (no dodge, no rush), the
    /// others stay; after the teleport the same list expands (the acting player's new square
    /// counts); a second marker, or entries that do not fit, are unported.
    #[test]
    fn the_derived_squares_replace_held_ones_and_survive_the_teleport() {
        let mut ctx = targeted();
        ctx.pos.move_squares.add(MoveSq { c: Coord::new(6, 6), dodge: 2, gfi: 1 });
        ctx.pos.move_squares.add(MoveSq { c: Coord::new(9, 9), dodge: 3, gfi: 0 });
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(second::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!(
            ctx.pos.move_squares.as_slice(),
            [MoveSq { c: Coord::new(9, 9), dodge: 3, gfi: 0 }, marker(Coord::new(5, 5), false)]
        );
        let before = expanded(&ctx.pos);
        assert_eq!(before.len(), 48);
        assert!(before.contains(&MoveSq { c: Coord::new(6, 6), dodge: 0, gfi: 0 }));
        let to = Coord::new(3, 3);
        assert_eq!(second::command(&mut ctx, &mut e, &Action::new(act::FURIOUS_OUTBURST_SQUARE, to.pack(), 0), &mut fx), Flow::Next);
        let mut a = before.clone();
        let mut b = expanded(&ctx.pos);
        a.sort_by_key(|m| (m.c.x, m.c.y));
        b.sort_by_key(|m| (m.c.x, m.c.y));
        assert_eq!(a, b);
        assert!(!insert_derived(&mut ctx.pos, to, false));
        let mut pos = targeted().pos;
        for i in 0..MoveSquares::CAP as i8 {
            pos.move_squares.add(MoveSq { c: Coord::new(20 + i % 6, i / 6), dodge: 1, gfi: 0 });
        }
        let held = pos.move_squares;
        assert!(!insert_derived(&mut pos, Coord::new(5, 5), false));
        assert_eq!(pos.move_squares.as_slice(), held.as_slice());
    }

    /// `end_turn_goes_to_label`.
    #[test]
    fn second_move_end_turn_goes_to_the_end() {
        let mut ctx = targeted();
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(second::command(&mut ctx, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Goto(Label::END));
    }

    /// `coordinate_set_teleports_and_next_steps`.
    #[test]
    fn second_move_teleports() {
        let mut ctx = targeted();
        ctx.pos.board.set_coord(ATT, Coord::new(1, 0));
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(second::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        let to = Coord::new(3, 3);
        assert_eq!(second::command(&mut ctx, &mut e, &Action::new(act::FURIOUS_OUTBURST_SQUARE, to.pack(), 0), &mut fx), Flow::Next);
        assert_eq!(ctx.pos.board.coord(ATT), to);
    }

    /// The ball carrier who scores stays in the end zone.
    #[test]
    fn second_move_a_scoring_ball_carrier_stays_in_the_end_zone() {
        let mut ctx = targeted();
        ctx.pos.board.set_coord(ATT, Coord::new(25, 1));
        ctx.pos.board.set_coord(DEF, Coord::new(20, 10));
        ctx.pos.g.ball = Coord::new(25, 1);
        ctx.pos.g.ball_in_play = true;
        let mut e = entry(StepId::SecondMoveFuriousOutburst, second::GOTO_ON_END);
        let mut fx = Box::new(Fx::new());
        assert_eq!(second::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!(ctx.pos.move_squares.as_slice(), [marker(Coord::new(25, 1), true)]);
        let squares = expanded(&ctx.pos);
        assert!(!squares.is_empty() && squares.iter().all(|m| m.c.x == 25));
    }

    /// `set_parameter_accepts_expected_keys`.
    #[test]
    fn second_move_set_param() {
        let mut e = Entry::new(StepId::SecondMoveFuriousOutburst);
        for key in [ParamKey::EndPlayerAction, ParamKey::EndTurn] {
            assert_eq!(second::set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!((e.p[second::END_TURN], e.p[second::END_PLAYER_ACTION]), (1, 1));
    }

    // bb2025 StepEndFuriousOutburst.

    /// `default_pushes_end_player_action_sequence`, `clears_target_selection_state`,
    /// `clears_selected_stab_target_flag`, `does_not_mark_blitz_used_when_not_acted`.
    #[test]
    fn end_clears_the_target_and_ends_the_action() {
        let mut ctx = targeted();
        ctx.pos.board.set_state(DEF, PState(STANDING).change_selected_stab_target(true));
        let mut e = Entry::new(StepId::EndFuriousOutburst);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end::start(&mut ctx, &mut e, &mut fx), Flow::Next);
        assert!(!fx.pushed().is_empty());
        assert!(ctx.pos.target.is_none());
        assert!(!ctx.pos.board.state(DEF).unwrap().is_selected_stab_target());
        assert!(!ctx.pos.active_turn().flag(crate::state::td::BLITZ_USED));
    }

    /// `marks_blitz_used_when_has_acted` and
    /// `marks_blitz_used_from_the_computed_acted_predicate_not_the_bare_flag`.
    #[test]
    fn end_marks_the_skill_and_the_blitz_used_when_acted() {
        let mut ctx = targeted();
        ctx.pos.acting.set_flag(ap::ACTED, true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(end::start(&mut ctx, &mut Entry::new(StepId::EndFuriousOutburst), &mut fx), Flow::Next);
        assert!(ctx.pos.acting.used_skills.has(SkillId::FuriousOutburst));
        assert!(ctx.pos.active_turn().flag(crate::state::td::BLITZ_USED));
        let mut ctx = targeted();
        ctx.pos.acting.used_skills.insert(SkillId::Dodge);
        assert_eq!(end::start(&mut ctx, &mut Entry::new(StepId::EndFuriousOutburst), &mut fx), Flow::Next);
        assert!(ctx.pos.active_turn().flag(crate::state::td::BLITZ_USED));
    }

    /// jd006_end_furious_outburst.rs (the defect left in): no target selection, the step waits
    /// without a prompt and changes nothing, whatever the command.
    #[test]
    fn end_without_a_target_selection_waits() {
        let mut ctx = fo();
        let blitz = ctx.pos.active_turn().flag(crate::state::td::BLITZ_USED);
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::EndFuriousOutburst);
        assert_eq!(end::start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        assert_eq!(end::command(&mut ctx, &mut e, &crate::rules::Action::new(crate::rules::act::END_TURN, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(ctx.pos.active_turn().flag(crate::state::td::BLITZ_USED), blitz);
        assert!(fx.published(0).is_none() && fx.pushed().is_empty());
    }

    /// `set_parameter_end_turn` and `set_parameter_check_forgo`.
    #[test]
    fn end_set_param() {
        let mut e = Entry::new(StepId::EndFuriousOutburst);
        assert_eq!(end::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(end::set_param(&mut e, &Param { key: ParamKey::CheckForgo, v: 1 }), Recv::Consumed);
        assert_eq!((e.p[end::END_TURN], e.p[end::CHECK_FORGO]), (1, 1));
    }
}
