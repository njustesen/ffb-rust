//! F6.2: the stalling guards of the fast core against the engine's
//! `StallingExtension::is_considered_stalling` and `UtilPlayer::has_ball`, for every player at
//! every decision of played games. Where the fast core answers, the answers are equal; where it
//! reports the route search unported, the engine's answer is not checked.

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::bb2025::shared::stalling_extension::StallingExtension;
use ffb_fast::board::Slot;
use ffb_fast::select;
use ffb_model::util::util_player::UtilPlayer;

#[test]
fn the_stalling_guards_equal_the_engines() {
    let (mut answered, mut unported, mut carriers) = (0u64, 0u64, 0u64);
    for (home, away) in [("lineman", "lineman"), ("ogre", "norse")] {
        let mut g = new_oracle_game(11, home, away);
        let mut p = Player::new(AgentKind::Random, 11);
        while !g.is_finished() && g.current_prompt().is_some() {
            let map = SlotMap::of(g.game()).unwrap();
            if let Ok(pos) = position_of(g.game(), &map) {
                let game = g.game();
                for id in game.field_model.player_coordinates.keys() {
                    let slot = map.slot(id).unwrap() as Slot;
                    let has_ball = UtilPlayer::has_ball(game, id);
                    assert_eq!(select::has_ball(&pos, slot), has_ball, "{id} has_ball");
                    carriers += has_ball as u64;
                    match select::is_considered_stalling(&pos, slot) {
                        Ok(got) => {
                            assert_eq!(got, StallingExtension::new().is_considered_stalling(game, id), "{home} {id}");
                            answered += 1;
                        }
                        Err(_) => unported += 1,
                    }
                }
            }
            let side = g.active_side();
            let action = p.act(&g);
            if g.apply(side, action).is_err() {
                break;
            }
        }
    }
    assert!(answered > 20_000 && carriers > 200 && unported > 50, "answered {answered} carriers {carriers} unported {unported}");
    assert!(unported < carriers, "only carriers reach the route search");
}
