//! F6.2: the fast core's once-per-turn action limits against the engine's
//! `TurnActionLimitService::allows`, for every player and every action at every decision of
//! played games.

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::util::turn_action_limit_service::TurnActionLimitService;
use ffb_fast::board::{Slot, NO_SLOT};
use ffb_fast::enums as fe;
use ffb_fast::limits;
use ffb_model::enums::PlayerAction;

fn run(home: &str, away: &str, seed: u64) -> (u64, u64) {
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(AgentKind::Random, seed);
    let (mut compared, mut refused) = (0u64, 0u64);
    while !g.is_finished() && g.current_prompt().is_some() {
        let map = SlotMap::of(g.game()).unwrap();
        if let Ok(pos) = position_of(g.game(), &map) {
            let game = g.game();
            assert!(TurnActionLimitService::applies(game));
            let ids: Vec<&String> = game.field_model.player_states.keys().collect();
            for a in PlayerAction::all() {
                let fa = Some(fe::PlayerAction::from_u8(*a as u8));
                assert_eq!(limits::allows(&pos, NO_SLOT, fa), TurnActionLimitService::allows(game, None, Some(*a)), "{a:?} no player");
                for id in &ids {
                    let want = TurnActionLimitService::allows(game, Some(id.as_str()), Some(*a));
                    let got = limits::allows(&pos, map.slot(id).unwrap() as Slot, fa);
                    assert_eq!(got, want, "{home} seed {seed} {id} {a:?}");
                    compared += 1;
                    refused += !want as u64;
                }
            }
            assert!(limits::allows(&pos, NO_SLOT, None));
        }
        let side = g.active_side();
        let action = p.act(&g);
        if g.apply(side, action).is_err() {
            break;
        }
    }
    (compared, refused)
}

#[test]
fn action_limits_equal_the_engines() {
    let (c1, r1) = run("lineman", "lineman", 9);
    let (c2, r2) = run("goblin", "human", 9);
    assert!(c1 + c2 > 500_000, "compared {}", c1 + c2);
    assert!(r1 > 1_000 && r2 > 1_000, "refused {r1} {r2}");
}
