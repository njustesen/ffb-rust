//! `StepInitStartGame`: `ffb-engine/src/step/game/start/step_init_start_game.rs`, and the bb2025
//! start-of-game sequence (`step/generator/bb2025/start_game.rs`).
//!
//! Ported: the step of a game both coaches have started. The existing engine's parity
//! constructor (`GameState::new_full_pregame`) sends CLIENT_START_GAME for the home coach and
//! then for the away coach as soon as the step waits; the second sets `game.started`, and
//! `execute_step` leaves: the game goes ACTIVE and the next step runs. The standalone start is
//! always that game, so `start` leaves at once. No die is drawn, nothing is published.
//!
//! Not carried: the coaches' two flags and `game.started` (no step reads them after the
//! leave), the FUMBBL handshake (standalone mode only, as the engine), the debug log lines.
//!
//! Payload: none. The JSON's `fumbblGameCreated` is always false (`UNSET`).

use crate::dice::Dice;
use crate::enums::{GameStatus, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &["fumbblGameCreated"];

/// `start` after both CLIENT_START_GAME commands: `leave_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    ctx.pos.g.status = GameStatus::Active;
    Flow::Next
}

/// `set_parameter`: the step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

/// The bb2025 `StartGame` sequence: INIT_START_GAME, SPECTATORS, WEATHER, PETTY_CASH,
/// BUY_INDUCEMENTS, the first step first. `dedicated_fans` (home, away) is what StepSpectators
/// reads of the two teams (`spectators::DEDICATED_HOME`); `induce` the option bits of the
/// purchase step's `init` (`buy_inducements_start::init_bits`).
pub fn sequence(dedicated_fans: [i16; 2], induce: u8) -> [Entry; 5] {
    let mut buy = Entry::new(StepId::BuyInducements);
    buy.phase = induce & crate::steps::buy_inducements_start::INIT_MASK;
    [
        Entry::new(StepId::InitStartGame),
        Entry::new(StepId::Spectators)
            .with(crate::steps::spectators::DEDICATED_HOME, dedicated_fans[0])
            .with(crate::steps::spectators::DEDICATED_AWAY, dedicated_fans[1]),
        Entry::new(StepId::Weather),
        Entry::new(StepId::PettyCash),
        buy,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::state::Position;

    /// `start_without_both_coaches_ready_returns_continue_and_leaves_game_starting` and the
    /// leave after both coaches (`handle_command` with StartGame home, then away): the game is
    /// ACTIVE, the next step runs, no die is drawn.
    #[test]
    fn the_started_game_goes_active() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(3), path: Path::EMPTY };
        c.pos.g.status = GameStatus::Starting;
        let mut e = Entry::new(StepId::InitStartGame);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.g.status, GameStatus::Active);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        assert_eq!(e, Entry::new(StepId::InitStartGame));
    }

    /// `start_game.rs` tests: the sequence starts with INIT_START_GAME and ends with
    /// BUY_INDUCEMENTS, with SPECTATORS, WEATHER and PETTY_CASH between, in that order.
    #[test]
    fn the_sequence_has_the_engines_order() {
        let s = sequence([3, 2], 0);
        let ids: [StepId; 5] = [s[0].step, s[1].step, s[2].step, s[3].step, s[4].step];
        assert_eq!(ids, [StepId::InitStartGame, StepId::Spectators, StepId::Weather, StepId::PettyCash, StepId::BuyInducements]);
        assert_eq!((s[1].p[0], s[1].p[1]), (3, 2));
    }
}
