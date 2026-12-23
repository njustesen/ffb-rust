//! F6.2: the fast core's acting-player change against the existing engine's
//! `util_server_steps::change_acting_player`, on real game states.
//!
//! At decisions of played games, for every player with a state and several actions, both
//! functions run on the same state (the engine's on a clone of its `Game`) and the results are
//! compared as positions.

use crate::convert::{diff, position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::util_server_steps;
use ffb_fast::acting;
use ffb_fast::board::Slot;
use ffb_fast::enums as fe;
use ffb_model::enums::PlayerAction;

const ACTIONS: [PlayerAction; 6] = [
    PlayerAction::Move,
    PlayerAction::Block,
    PlayerAction::BlitzMove,
    PlayerAction::ThrowBomb,
    PlayerAction::AllYouCanEat,
    PlayerAction::SquigRage,
];

fn run(home: &str, away: &str, seed: u64, every: usize) -> (u64, u64) {
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(AgentKind::Random, seed);
    let (mut compared, mut unported) = (0u64, 0u64);
    let mut d = 0usize;
    while !g.is_finished() && g.current_prompt().is_some() {
        if d % every == 0 {
            let map = SlotMap::of(g.game()).unwrap();
            if let Ok(start) = position_of(g.game(), &map) {
                let ids: Vec<String> = g.game().field_model.player_states.keys().cloned().collect();
                for (n, id) in ids.iter().enumerate() {
                    let action = ACTIONS[(n + d) % ACTIONS.len()];
                    let jumping = (n + d) % 7 == 0;
                    let slot = map.slot(id).unwrap() as Slot;
                    let mut fast = start;
                    let r = acting::change_acting_player(&mut fast, slot, fe::PlayerAction::from_u8(action as u8), jumping);
                    if r.is_err() {
                        unported += 1;
                        continue;
                    }
                    let mut game = g.game().clone();
                    util_server_steps::change_acting_player(&mut game, id, action, jumping);
                    let Ok(want) = position_of(&game, &map) else { continue };
                    let dd = diff(&want, &fast, &map);
                    assert!(dd.is_empty(), "{home} seed {seed} decision {d} player {id} {action:?}: {dd:?}");
                    compared += 1;
                }
            }
        }
        d += 1;
        let side = g.active_side();
        let action = p.act(&g);
        if g.apply(side, action).is_err() {
            break;
        }
    }
    (compared, unported)
}

#[test]
fn the_acting_player_change_equals_the_engines_on_lineman_games() {
    let (compared, unported) = run("lineman", "lineman", 2, 7);
    assert!(compared > 2000, "compared {compared}");
    assert_eq!(unported, 0);
}

#[test]
fn the_acting_player_change_equals_the_engines_on_skilled_games() {
    let mut total = 0;
    for (home, away) in [("skaven", "dwarf"), ("goblin", "vampire")] {
        let (compared, _unported) = run(home, away, 4, 11);
        total += compared;
    }
    assert!(total > 2000, "compared {total}");
}
