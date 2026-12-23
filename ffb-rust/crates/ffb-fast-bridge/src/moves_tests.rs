//! F6.2: the fast core's movement queries against `ffb_model::util::util_player::UtilPlayer`
//! on real game states: at every decision, for the game as it is and for each player made the
//! acting player (by the engine's own `change_acting_player`, so the acting fields are real).

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::util_server_steps;
use ffb_fast::board::Slot;
use ffb_fast::moves;
use ffb_fast::state::Position;
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::util::util_player::UtilPlayer;

fn check(game: &Game, pos: &Position, map: &SlotMap, what: &str) -> u64 {
    let mut n = 0;
    for jumping in [false, true] {
        assert_eq!(moves::has_move_left(pos, jumping), UtilPlayer::has_move_left(game, jumping), "{what} has_move_left {jumping}");
        assert_eq!(
            moves::is_next_move_possible(pos, jumping),
            UtilPlayer::is_next_move_possible(game, jumping),
            "{what} is_next_move_possible {jumping}"
        );
        n += 2;
    }
    assert_eq!(moves::is_next_move_going_for_it(pos), UtilPlayer::is_next_move_going_for_it(game), "{what} going_for_it");
    for id in game.field_model.player_coordinates.keys() {
        let slot = map.slot(id).unwrap() as Slot;
        assert_eq!(moves::find_tacklezones(pos, slot) as usize, UtilPlayer::find_tacklezones(game, id), "{what} tacklezones {id}");
        n += 1;
    }
    n + 1
}

fn run(home: &str, away: &str, seed: u64, every: usize) -> u64 {
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(AgentKind::Random, seed);
    let mut compared = 0;
    let mut d = 0usize;
    while !g.is_finished() && g.current_prompt().is_some() {
        let map = SlotMap::of(g.game()).unwrap();
        if let Ok(pos) = position_of(g.game(), &map) {
            compared += check(g.game(), &pos, &map, &format!("{home} seed {seed} decision {d}"));
            if d % every == 0 {
                let ids: Vec<String> = g.game().field_model.player_states.keys().cloned().collect();
                for (n, id) in ids.iter().enumerate() {
                    let mut game = g.game().clone();
                    util_server_steps::change_acting_player(&mut game, id, PlayerAction::Move, false);
                    // Spread the acting fields over their ranges.
                    game.acting_player.current_move = ((n + d) % 11) as i32;
                    game.acting_player.goes_for_it = (n + d) % 3 == 0;
                    game.acting_player.has_moved = (n + d) % 2 == 0;
                    game.acting_player.jumping = (n + d) % 5 == 0;
                    game.acting_player.held_in_place = (n + d) % 13 == 0;
                    if let Ok(pos) = position_of(&game, &map) {
                        compared += check(&game, &pos, &map, &format!("{home} seed {seed} decision {d} acting {id}"));
                    }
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
    compared
}

#[test]
fn movement_queries_equal_the_engines() {
    let mut total = run("lineman", "lineman", 6, 9);
    total += run("skaven", "wood_elf", 6, 9);
    assert!(total > 50_000, "compared {total}");
}
