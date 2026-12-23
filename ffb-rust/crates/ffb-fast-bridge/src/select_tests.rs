//! F6.2: the stalling guards of the fast core against the engine's
//! `StallingExtension::is_considered_stalling` and `UtilPlayer::has_ball`, for every player at
//! every decision of played games, the route search of guard 4 included. Where the fast core
//! answers, the answers are equal; where it reports itself unported, the engine's answer is not
//! checked.

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::step::bb2025::shared::stalling_extension::StallingExtension;
use ffb_fast::board::Slot;
use ffb_fast::select;
use ffb_model::util::util_player::UtilPlayer;

#[test]
fn the_stalling_guards_equal_the_engines() {
    let (mut answered, mut unported, mut carriers, mut stalling, mut searched) = (0u64, 0u64, 0u64, 0u64, 0u64);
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
                            stalling += got as u64;
                            // Guard 4 (the route search) decides for an unmarked carrier.
                            let marked = !UtilPlayer::find_adjacent_players_with_tacklezones(
                                game,
                                UtilPlayer::find_other_team(game, id),
                                game.field_model.player_coordinate(id).unwrap(),
                                false,
                            )
                            .is_empty();
                            searched += (has_ball && !marked) as u64;
                        }
                        Err(_) => unported += 1,
                    }
                    // Random play seldom brings the ball near an end zone: the same board with
                    // the carrier and the ball moved to each free square of his row in the
                    // nine columns before the end zone he attacks.
                    if has_ball {
                        let y = game.field_model.player_coordinate(id).unwrap().y;
                        for distance in 1..=9 {
                            let x = if game.team_home.has_player(id) { 25 - distance } else { distance };
                            let to = ffb_model::types::FieldCoordinate::new(x, y);
                            if game.field_model.player_at(to).is_some() {
                                continue;
                            }
                            let mut moved = game.clone();
                            moved.field_model.set_player_coordinate(id, to);
                            moved.field_model.ball_coordinate = Some(to);
                            let pos = position_of(&moved, &map).unwrap();
                            match select::is_considered_stalling(&pos, slot) {
                                Ok(got) => {
                                    let want = StallingExtension::new().is_considered_stalling(&moved, id);
                                    assert_eq!(got, want, "{home} {id} moved to {to:?}");
                                    searched += 1;
                                    stalling += got as u64;
                                }
                                Err(_) => unported += 1,
                            }
                        }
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
    println!("STALLING answered={answered} carriers={carriers} searched={searched} stalling={stalling} unported={unported}");
    assert!(answered > 20_000 && carriers > 200, "answered {answered} carriers {carriers} unported {unported}");
    // The route search is met with both answers.
    assert!(stalling > 100 && searched > stalling + 100, "searched {searched} stalling {stalling}");
    assert!(unported < carriers, "only carriers reach the route search");
}
