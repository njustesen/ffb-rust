//! Building and playing games of the existing engine in this process (F1.1, F5.1).
//!
//! The game is built exactly as `ffb-parity --bench` builds it (`runner::run_bench_game`): the
//! same team constructor, the same option list, the same `new_full_pregame`, the same agent
//! seeding. No other process is involved.

use ffb_engine::action::Action;
use ffb_engine::agent::{Agent, ClassMask, HeuristicAgent, Mode, RandomAgent};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::GameState;
use ffb_model::enums::Rules;
use std::time::Instant;

/// The oracle game for a seed and two roster names, BB2025. The teams are built under the
/// process's team lock (`jobs::TEAMS`): `make_team` reads `FFB_TEAMS_DIR` and the star
/// variables, which a job of `jobs.rs` sets for the time it builds its teams, so a game built
/// beside it (another test thread) must not read them meanwhile.
pub fn new_oracle_game(seed: u64, home: &str, away: &str) -> GameState {
    let _lock = crate::jobs::TEAMS.lock().unwrap_or_else(|e| e.into_inner());
    new_oracle_game_locked(seed, home, away)
}

/// [`new_oracle_game`] with the team lock already held.
pub(crate) fn new_oracle_game_locked(seed: u64, home: &str, away: &str) -> GameState {
    let home = ffb_parity::harness_api::make_team(home, "home", "bb2025");
    let away = ffb_parity::harness_api::make_team(away, "away", "bb2025");
    GameState::new_full_pregame(home, away, Rules::Bb2025, seed, ffb_parity::harness_api::BASELINE_SETUP_OPTIONS)
}

/// (m37 r19) The version of the engine agents' answers and the games this file builds, in the
/// differential cache's key (`cache::cache_key`) in place of this file's text (`build.rs`
/// `SLOW_FILES`). Bump it when an edit here can change the engine's side of a recorded game (an
/// agent's answer, a team, a setup); an edit that cannot (diff or fast-side code) keeps it. The
/// test `cache.rs` `the_unkeyed_slow_files_match_their_versions` holds this value with the hash
/// of this file and fails on any edit until both are looked at.
///
/// 1 (m37 r19): the round 18 setup confirm (a setup with fewer than 11 players on the pitch).
pub const AGENT_VERSION: u32 = 1;

/// Which agent plays both coaches.
#[derive(Clone, Copy, Debug)]
pub enum AgentKind {
    /// `RandomAgent::new_parity`, the tier-3 parity driver.
    Random,
    /// `HeuristicAgent` with every prompt class on, wide mode.
    Heuristic { temp_scale: f32 },
}

pub enum Player {
    Random(RandomAgent),
    Heuristic(Box<HeuristicAgent>),
}

impl Player {
    pub fn new(kind: AgentKind, seed: u64) -> Player {
        match kind {
            AgentKind::Random => Player::Random(RandomAgent::new_parity(seed)),
            AgentKind::Heuristic { temp_scale } => Player::Heuristic(Box::new(
                HeuristicAgent::with_classes(seed, temp_scale, Mode::Wide, ClassMask::default()),
            )),
        }
    }

    /// The agents read the existing engine's state (F5.1); they are not generic until F17.
    pub fn act(&mut self, gs: &GameState) -> Action {
        match self {
            Player::Random(a) => {
                // (m37 r18, options2's ConfirmSetup STOPs) The random agent's setup
                // (`canonical_setup_action`, no draw) fields eleven whatever maxPlayersOnField
                // says; under a smaller maximum the engine refuses the confirmation and the agent
                // asks again forever. It confirms once the maximum stands on the pitch, as the
                // canonical setup does at eleven.
                if let Some(ffb_model::prompts::AgentPrompt::TeamSetup { team_id, .. }) = gs.current_prompt() {
                    if setup_full(gs, team_id) {
                        return Action::ConfirmSetup;
                    }
                }
                a.act(gs)
            }
            Player::Heuristic(a) => a.act(gs),
        }
    }
}

/// Whether the team fields as many players as the game's maxPlayersOnField allows, a maximum
/// under eleven (at eleven the random agent's own setup confirms).
fn setup_full(gs: &GameState, team_id: &str) -> bool {
    use ffb_model::option::{game_option_id, util_game_option};
    let game = &gs.game;
    let max = util_game_option::get_int_option(game, game_option_id::MAX_PLAYERS_ON_FIELD);
    if max >= 11 {
        return false;
    }
    let team = if game.team_home.id == team_id { &game.team_home } else { &game.team_away };
    let on_pitch = team.players.iter().filter(|p| game.field_model.player_coordinate(&p.id).is_some_and(|c| c.is_on_pitch())).count();
    on_pitch as i32 >= max
}

#[derive(Default, Clone, Copy, Debug)]
pub struct BenchTotals {
    pub games: u64,
    pub finished: u64,
    pub decisions: u64,
    pub events: u64,
    pub rng_calls: u64,
    pub setup_ns: u128,
    pub agent_ns: u128,
    pub engine_ns: u128,
    pub home_score: i64,
    pub away_score: i64,
}

/// One game through the engine seam, with agent time and engine time apart. `act` gets the
/// engine and answers its current prompt.
pub fn bench_game<E: GameEngine>(engine: &mut E, mut act: impl FnMut(&E) -> Action, t: &mut BenchTotals) {
    for _ in 0..100_000usize {
        if engine.is_finished() || engine.current_prompt().is_none() {
            break;
        }
        let side = engine.active_side();
        let t0 = Instant::now();
        let action = act(engine);
        t.agent_ns += t0.elapsed().as_nanos();
        t.decisions += 1;
        let t0 = Instant::now();
        let r = engine.apply(side, action);
        t.engine_ns += t0.elapsed().as_nanos();
        match r {
            Ok(events) => t.events += events.len() as u64,
            Err(_) => break,
        }
    }
    t.games += 1;
    t.finished += engine.is_finished() as u64;
    t.rng_calls += engine.rng_call_count();
    t.home_score += engine.game().game_result.home.score as i64;
    t.away_score += engine.game().game_result.away.score as i64;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lineman_game_plays_to_the_end_and_repeats_for_its_seed() {
        let run = |seed: u64| {
            let mut g = new_oracle_game(seed, "lineman", "lineman");
            let mut p = Player::new(AgentKind::Random, seed);
            let mut t = BenchTotals::default();
            bench_game(&mut g, |e| p.act(e), &mut t);
            (t.finished, t.decisions, t.rng_calls, g.state_hash())
        };
        let a = run(1);
        assert_eq!(a.0, 1, "the game finished");
        assert!(a.1 > 100, "decisions: {}", a.1);
        assert_eq!(a, run(1));
        assert_ne!(a.3, run(2).3);
    }
}
