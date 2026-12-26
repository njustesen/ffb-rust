//! A game the search can copy and step (`docs/fast/SEARCH_API.md`).
//!
//! [`Game`] bundles what decides the future of a BB2025 game in the fast core: the
//! [`Position`] (which refers to the match's player tables, fixed for the match, by one pointer:
//! `players.rs`), the step [`Machine`] at a decision, the last move path (`Ctx::path`) and the
//! dice. It is plain data: [`Clone`] is a memory copy, [`Game::copy_from`] a fork into a game the
//! caller already holds (of the step stack only the live entries are copied). Nothing here
//! allocates.
//!
//! A step needs a scratch buffer for what it asks of the stack ([`Fx`], about 2.6 KB): the caller
//! owns one per thread and passes it to every apply ([`Game::apply`]).
//!
//! Dice: the game holds its dice `D` (by default [`SeededDice`], the two streams of the existing
//! engine). [`Game::apply`] rolls on them and leaves them advanced; [`Game::apply_seeded`] first
//! replaces them with the dice of a seed, so the same game, action and seed give the same result
//! whatever the game rolled before; [`Game::apply_with`] rolls on a dice value the caller owns.
//!
//! The result of an apply is a [`Status`]: a decision (whose, and the waiting step), the end of
//! the game with the score, or [`Status::Unported`]: the fast core met a rule it does not play yet
//! (porting is not finished). An unported game is left as the machine stopped it (what the step
//! changed before is not undone): drop it. Nothing here panics on a game state.
//!
//! Where a `Game` comes from: the stand-alone start (`ffb-fast-start` `start_game`, two teams,
//! the options and a seed, no existing engine), or the bridge, which enters a running game of
//! the existing engine at a decision (`ffb-fast-bridge` `search_api.rs`).

use crate::dice::{Dice, SeededDice};
use crate::enums::{GameStatus, StepId, TurnMode};
use crate::geom::Path;
use crate::machine::{Fx, Halt, Machine};
use crate::rules::{Action, Bb25, Ctx};
use crate::stack::{Entry, Stack};
use crate::state::Position;

/// Why a game stopped that is neither at a decision, over, nor unported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// The step stack ran empty and the game is not finished (the engine would stand without a
    /// prompt).
    Empty,
    /// A fixed buffer of the machine is full (a defect of its caps, never a game state).
    Overflow,
}

/// A decision: who answers it and which step waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision {
    /// The side the action is applied for, as the existing engine names it
    /// (`DriverGameState::active_side`: `Game.home_playing`): `true` for the home team.
    pub home: bool,
    /// The waiting step: with [`Decision::phase`] the compact id of the prompt (the legal-action
    /// generator dispatches on the pair, `docs/fast/LEGAL_ACTIONS_DESIGN.md` §3).
    pub step: StepId,
    /// The waiting step's sub-state (`Entry::phase`).
    pub phase: u8,
}

/// Where a game stands after an apply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// A step waits for a command.
    Decision(Decision),
    /// The game is finished: the final score, home then away.
    Over { score: [i16; 2] },
    /// The fast core cannot go on natively: this step kind (or a branch of it) is not ported. The
    /// game is left as the machine stopped it; drop it.
    Unported(StepId),
    /// See [`Stop`].
    Stopped(Stop),
}

impl Status {
    /// The decision, when the game waits for one.
    #[inline]
    pub const fn decision(&self) -> Option<Decision> {
        match *self {
            Status::Decision(d) => Some(d),
            _ => None,
        }
    }

    /// The game can take another action.
    #[inline]
    pub const fn is_decision(&self) -> bool {
        matches!(self, Status::Decision(_))
    }
}

/// The rule set the game plays.
pub type Rules<D> = Bb25<D>;

/// A game in the fast core: position, step machine, last move path, dice. See the module doc.
pub struct Game<D: Dice = SeededDice> {
    m: Machine<Action>,
    ctx: Ctx<D>,
    /// How the machine stopped last (not part of the game: derived, never hashed).
    halt: Halt,
}

impl<D: Dice + Clone> Clone for Game<D> {
    #[inline]
    fn clone(&self) -> Self {
        Game { m: self.m, ctx: Ctx { pos: self.ctx.pos, dice: self.ctx.dice.clone(), path: self.ctx.path }, halt: self.halt }
    }
}

impl<D: Dice> Game<D> {
    /// A game from its parts: a position, a machine (at a decision, or about to run), the path
    /// of the last MOVE_STACK publish (`Path::EMPTY` when no step holds one) and the dice. The
    /// status is that of a machine at a decision when it waits, else of one that has not run
    /// (call [`Game::run`]).
    pub fn new(pos: Position, m: Machine<Action>, path: Path, dice: D) -> Game<D> {
        let halt = if m.is_waiting() { Halt::Decision } else { Halt::Empty };
        Game { m, ctx: Ctx { pos, dice, path }, halt }
    }

    /// A game at a decision: `current` waits for a command over `stack` (bottom first).
    pub fn at_decision(pos: Position, stack: Stack, current: Entry, path: Path, dice: D) -> Game<D> {
        Game::new(pos, Machine::at_decision(stack, current), path, dice)
    }

    /// A game from the parts the differential runner holds (`ffb-fast-bridge` `runner::Fast`).
    pub fn from_ctx(m: Machine<Action>, ctx: Ctx<D>) -> Game<D> {
        let halt = if m.is_waiting() { Halt::Decision } else { Halt::Empty };
        Game { m, ctx, halt }
    }

    /// The parts back.
    pub fn into_parts(self) -> (Machine<Action>, Ctx<D>) {
        (self.m, self.ctx)
    }

    /// A game that starts by running the steps of `stack` (bottom first; the top runs first)
    /// on `pos` to the first decision: the stand-alone start pushes its StartGame sequence and
    /// runs (`docs/fast/PREGAME_DESIGN.md` §6 step 4).
    pub fn start(pos: Position, stack: Stack, dice: D, fx: &mut Fx) -> (Game<D>, Status) {
        let mut m = Machine::new();
        m.stack = stack;
        let mut g = Game { m, ctx: Ctx { pos, dice, path: Path::EMPTY }, halt: Halt::Empty };
        let s = g.run(fx);
        (g, s)
    }

    /// Makes this game equal to `o`: a fork into a game the caller holds (a search's node
    /// buffer). Of the step stack only the live entries are copied.
    #[inline]
    pub fn copy_from(&mut self, o: &Game<D>)
    where
        D: Clone,
    {
        self.m.copy_from(&o.m);
        self.ctx.pos = o.ctx.pos;
        self.ctx.dice.clone_from(&o.ctx.dice);
        self.ctx.path = o.ctx.path;
        self.halt = o.halt;
    }

    /// Applies a coach's command to the waiting step and runs the game to the next decision, the
    /// end, or an unported rule, rolling on the game's own dice (left advanced).
    #[inline]
    pub fn apply(&mut self, a: Action, fx: &mut Fx) -> Status {
        self.halt = self.m.apply::<Rules<D>>(&mut self.ctx, a, fx);
        self.status()
    }

    /// [`Game::apply`] rolling on `dice`, which the caller owns: they are swapped in for the
    /// apply and swapped back out, advanced (the game's own dice are kept as they were).
    #[inline]
    pub fn apply_with(&mut self, a: Action, dice: &mut D, fx: &mut Fx) -> Status {
        core::mem::swap(&mut self.ctx.dice, dice);
        let s = self.apply(a, fx);
        core::mem::swap(&mut self.ctx.dice, dice);
        s
    }

    /// Runs a machine that is not at a decision (a game built by [`Game::new`] with steps to
    /// run) to the next decision, the end, or an unported rule. At a decision it changes
    /// nothing.
    #[inline]
    pub fn run(&mut self, fx: &mut Fx) -> Status {
        self.halt = self.m.run_tailed::<Rules<D>>(&mut self.ctx, fx);
        self.status()
    }

    /// Where the game stands: how the machine stopped last, read against the position.
    pub fn status(&self) -> Status {
        match self.halt {
            Halt::Decision => match self.m.current() {
                Some(e) if self.m.is_waiting() => {
                    Status::Decision(Decision { home: self.ctx.pos.g.home_playing, step: e.step, phase: e.phase })
                }
                _ => Status::Stopped(Stop::Empty),
            },
            Halt::Finished => Status::Over { score: self.ctx.pos.g.score },
            Halt::Empty if self.ctx.pos.g.status == GameStatus::Finished => Status::Over { score: self.ctx.pos.g.score },
            Halt::Empty => Status::Stopped(Stop::Empty),
            Halt::Unported(step) => Status::Unported(step),
            Halt::Overflow => Status::Stopped(Stop::Overflow),
        }
    }

    /// The position (for the encoder and the legal-action generator).
    #[inline]
    pub fn pos(&self) -> &Position {
        &self.ctx.pos
    }

    /// The step machine (the waiting step and the stack under it).
    #[inline]
    pub fn machine(&self) -> &Machine<Action> {
        &self.m
    }

    /// Position, dice and path together, as the steps read them (the legal-action generator's
    /// input, `legal::legal`; `Game::legal` there).
    #[inline]
    pub fn ctx(&self) -> &Ctx<D> {
        &self.ctx
    }

    /// The step that waits for a command, at a decision.
    #[inline]
    pub fn waiting(&self) -> Option<&Entry> {
        if self.m.is_waiting() {
            self.m.current()
        } else {
            None
        }
    }

    /// The path of the last MOVE_STACK publish (`Ctx::path`).
    #[inline]
    pub fn path(&self) -> &Path {
        &self.ctx.path
    }

    /// The dice.
    #[inline]
    pub fn dice(&self) -> &D {
        &self.ctx.dice
    }

    /// The dice, to replace them (`*g.dice_mut() = ..`).
    #[inline]
    pub fn dice_mut(&mut self) -> &mut D {
        &mut self.ctx.dice
    }

    /// Everything the steps work on, for a caller that drives the machine itself.
    #[inline]
    pub fn parts_mut(&mut self) -> (&mut Machine<Action>, &mut Ctx<D>) {
        (&mut self.m, &mut self.ctx)
    }

    /// The same game on other dice (a copy of the position).
    pub fn with_dice<E: Dice>(&self, dice: E) -> Game<E> {
        Game { m: self.m, ctx: Ctx { pos: self.ctx.pos, dice, path: self.ctx.path }, halt: self.halt }
    }

    /// The score, home then away.
    #[inline]
    pub fn score(&self) -> [i16; 2] {
        self.ctx.pos.g.score
    }

    /// The half: 1, 2, or 3 for overtime.
    #[inline]
    pub fn half(&self) -> i8 {
        self.ctx.pos.g.half
    }

    /// The turn number of each team, home then away (`TurnData.turn_nr`).
    #[inline]
    pub fn turns(&self) -> [i16; 2] {
        [self.ctx.pos.turn[0].turn_nr, self.ctx.pos.turn[1].turn_nr]
    }

    /// The turn number of the team that is playing.
    #[inline]
    pub fn turn(&self) -> i16 {
        self.ctx.pos.turn[!self.ctx.pos.g.home_playing as usize].turn_nr
    }

    /// The home team is the one playing (`Game.home_playing`, the engine's active side).
    #[inline]
    pub fn home_playing(&self) -> bool {
        self.ctx.pos.g.home_playing
    }

    /// `Game.turn_mode`.
    #[inline]
    pub fn turn_mode(&self) -> TurnMode {
        self.ctx.pos.g.turn_mode
    }

    /// The game is finished.
    #[inline]
    pub fn is_over(&self) -> bool {
        self.ctx.pos.g.status == GameStatus::Finished
    }

    /// The transposition hash of the game (`state_hash`): equal for games whose futures are the
    /// same, whatever their dice.
    #[inline]
    pub fn hash(&self) -> u64 {
        crate::state_hash::state_hash(&self.ctx.pos, &self.m, &self.ctx.path)
    }
}

impl Game<SeededDice> {
    /// [`Game::apply`] on the dice of `seed` (`SeededDice::new(seed)`): the same game, action and
    /// seed give the same result. The game's dice are those dice afterwards, advanced.
    #[inline]
    pub fn apply_seeded(&mut self, a: Action, seed: u64, fx: &mut Fx) -> Status {
        self.ctx.dice = SeededDice::new(seed);
        self.apply(a, fx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::NO_SLOT;
    use crate::enums::PlayerAction;
    use crate::geom::Coord;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::rules::act;
    use std::boxed::Box;

    /// A home player in slot 3 standing on (10, 7) of a blank position, nobody acting, the game
    /// waiting at InitSelecting (the activation decision of a regular turn).
    fn a_game() -> Game {
        let mut pos = Position::blank();
        pos.turn[0].turn_nr = 1;
        pos.turn[1].turn_nr = 1;
        pos.board.set_coord(3, Coord::new(10, 7));
        pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        let mut stats = [6, 3, 3, 4, 9];
        stats[0] = 6;
        pos.players[3] = crate::state::PlayerData::new(stats, crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        pos.acting.slot = NO_SLOT;
        let mut stack = Stack::new();
        assert!(stack.push(Entry::new(StepId::EndTurn)));
        Game::at_decision(pos, stack, Entry::new(StepId::InitSelecting), Path::EMPTY, SeededDice::new(7))
    }

    #[test]
    fn a_new_game_at_a_decision_says_whose_it_is() {
        let g = a_game();
        assert_eq!(g.status(), Status::Decision(Decision { home: true, step: StepId::InitSelecting, phase: 0 }));
        assert_eq!(g.waiting().map(|e| e.step), Some(StepId::InitSelecting));
        assert_eq!(g.score(), [0, 0]);
        assert_eq!(g.half(), 1);
        assert_eq!(g.turns(), [1, 1]);
        assert_eq!(g.turn(), 1);
        assert!(g.home_playing() && !g.is_over());
        assert_eq!(g.turn_mode(), TurnMode::Regular);
    }

    /// A fork is the same game; stepping the fork leaves the source as it was, and stepping the
    /// source the same way gives the same game.
    #[test]
    fn a_fork_steps_apart_from_its_source() {
        let mut fx = Box::new(Fx::new());
        let g = a_game();
        let mut f = g.clone();
        assert_eq!(f.hash(), g.hash());
        let a = Action::new(act::ACTIVATE, 3, PlayerAction::Move as i16);
        let s = f.apply_seeded(a, 1, &mut fx);
        assert!(s.is_decision(), "{s:?}");
        assert_ne!(f.hash(), g.hash());
        assert_eq!(g.status().decision().map(|d| d.step), Some(StepId::InitSelecting));
        let mut h = a_game();
        assert_eq!(h.apply_seeded(a, 1, &mut fx), s);
        assert!(crate::fastpath::same_position(h.pos(), f.pos()) && crate::fastpath::same_machine(h.machine(), f.machine()));
        // A fork into a buffer that held another game.
        let mut node = f.clone();
        node.copy_from(&g);
        assert!(crate::fastpath::same_position(node.pos(), g.pos()) && crate::fastpath::same_machine(node.machine(), g.machine()));
        assert_eq!(node.status(), g.status());
        assert_eq!(node.hash(), g.hash());
    }

    /// The same game, action and seed give the same result; the caller's dice are rolled on and
    /// handed back, the game's own kept.
    #[test]
    fn applies_are_deterministic_by_seed_and_by_dice() {
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE, 3, PlayerAction::Move as i16);
        let mut x = a_game();
        let mut y = a_game();
        // Different dice before: the seed decides.
        *y.dice_mut() = SeededDice::new(99);
        assert_eq!(x.apply_seeded(a, 5, &mut fx), y.apply_seeded(a, 5, &mut fx));
        assert_eq!(x.dice(), y.dice());
        let mut z = a_game();
        let own = *z.dice();
        let mut mine = SeededDice::new(5);
        let s = z.apply_with(a, &mut mine, &mut fx);
        assert_eq!(s, x.status());
        assert_eq!(*z.dice(), own);
        assert_eq!(mine, *x.dice());
        assert!(crate::fastpath::same_position(z.pos(), x.pos()));
    }

    /// An unported rule is a status, not a panic: a waiting step the fast core does not play.
    #[test]
    fn an_unported_step_is_a_status() {
        let mut fx = Box::new(Fx::new());
        let mut g = a_game();
        let (m, _) = g.parts_mut();
        let mut stack = Stack::new();
        assert!(stack.push(Entry::new(StepId::LookIntoMyEyes)));
        *m = Machine::new();
        m.stack = stack;
        assert!(!crate::rules::ported(StepId::LookIntoMyEyes));
        assert_eq!(g.run(&mut fx), Status::Unported(StepId::LookIntoMyEyes));
        assert_eq!(g.status(), Status::Unported(StepId::LookIntoMyEyes));
    }

    /// The end of the game is a status with the score; an empty stack before the end is a stop.
    #[test]
    fn the_end_and_an_empty_stack_are_statuses() {
        let mut fx = Box::new(Fx::new());
        let g = a_game();
        let mut pos = *g.pos();
        pos.g.score = [2, 1];
        let (mut e, s) = Game::start(pos, Stack::new(), SeededDice::new(1), &mut fx);
        assert_eq!(s, Status::Stopped(Stop::Empty));
        e.parts_mut().1.pos.g.status = GameStatus::Finished;
        assert_eq!(e.run(&mut fx), Status::Over { score: [2, 1] });
        assert!(e.is_over());
    }

    /// The other dice of `with_dice` are the game's from then on.
    #[test]
    fn a_game_moves_to_other_dice() {
        let g = a_game();
        let h: Game<SeededDice> = g.with_dice(SeededDice::new(123));
        assert_eq!(*h.dice(), SeededDice::new(123));
        assert_eq!(h.hash(), g.hash());
        let (m, ctx) = h.into_parts();
        let back = Game::from_ctx(m, ctx);
        assert_eq!(back.status(), g.status());
    }
}
