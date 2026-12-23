//! The engine seam (`docs/FAST_CORE_SPEC.md` §14.2, backlog F4.1).
//!
//! One trait for what a tool needs from a running game: the model, the pending prompt, applying
//! an action, and the values the parity tools compare. `DriverGameState` implements it by
//! forwarding to the methods it already has; the fast BB2025 engine will implement it through an
//! adapter (backlog F17). This file adds a trait and changes no behaviour.
//!
//! Not a port of a Java class: Java has one `GameState` and no second engine.

use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;

use crate::action::Action;
use crate::legal_actions::TeamSide;
use crate::step::driver::DriverGameState;

/// A running game, whichever engine plays it.
pub trait GameEngine {
    /// The model the agents, the server and the GUI read.
    fn game(&self) -> &Game;
    /// The decision the engine waits on, if any.
    fn current_prompt(&self) -> Option<&AgentPrompt>;
    /// The side whose coach is asked (`Game.home_playing`).
    fn active_side(&self) -> TeamSide;
    fn is_finished(&self) -> bool;
    /// Applies the answer to the pending prompt and runs to the next decision. Returns the
    /// events since the last call.
    fn apply(&mut self, side: TeamSide, action: Action) -> Result<Vec<GameEvent>, String>;
    /// The events since the last call, for a caller that advanced the game without `apply`.
    fn take_all_events(&mut self) -> Vec<GameEvent>;
    /// `ffb_model::util::state_hash::state_hash` of the model.
    fn state_hash(&self) -> String;
    /// The current step, then the step stack top first, as `id:label` entries.
    fn step_stack_digest(&self) -> String;
    /// Raw draws made on the main dice stream so far.
    fn rng_call_count(&self) -> u64;
}

impl GameEngine for DriverGameState {
    fn game(&self) -> &Game { &self.game }
    fn current_prompt(&self) -> Option<&AgentPrompt> { DriverGameState::current_prompt(self) }
    fn active_side(&self) -> TeamSide { DriverGameState::active_side(self) }
    fn is_finished(&self) -> bool { DriverGameState::is_finished(self) }
    fn apply(&mut self, side: TeamSide, action: Action) -> Result<Vec<GameEvent>, String> {
        DriverGameState::apply(self, side, action)
    }
    fn take_all_events(&mut self) -> Vec<GameEvent> { DriverGameState::take_all_events(self) }
    fn state_hash(&self) -> String { DriverGameState::state_hash_str(self) }
    fn step_stack_digest(&self) -> String { DriverGameState::step_stack_digest(self) }
    fn rng_call_count(&self) -> u64 { DriverGameState::rng_call_count(self) }
}
