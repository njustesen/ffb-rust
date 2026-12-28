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
                // (m37 r13) Sorted: the map's own order changes from run to run (a HashMap), and
            // with it what each player is given below, so the met counts did (18 and 34 Two
            // Heads / Titchy dodgers in two runs of one build).
            let mut ids: Vec<String> = g.game().field_model.player_states.keys().cloned().collect();
            ids.sort();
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

#[test]
fn is_moving_equals_the_models_for_every_action() {
    for a in PlayerAction::all() {
        assert_eq!(moves::is_moving(ffb_fast::enums::PlayerAction::from_u8(*a as u8)), a.is_moving(), "{a:?}");
    }
}

/// What a move-square run met, so the test can show it was not empty-handed.
#[derive(Default, Debug)]
struct Met {
    compared: u64,
    squares: u64,
    dodges: u64,
    rushes: u64,
    random_movers: u64,
    break_tackle: u64,
    two_heads_or_titchy: u64,
    drunkard: u64,
    diving_tackle: u64,
    tails: u64,
}

/// Move squares: for each player made the acting player by the engine, with the acting fields,
/// the weather, the turn mode and the moles spread over their values, the engine's
/// update_move_squares against the fast core's on the same state.
fn run_squares(home: &str, away: &str, seed: u64, every: usize, met: &mut Met) {
    use ffb_engine::util::util_server_player_move::UtilServerPlayerMove;
    use ffb_fast::enums::SkillId as S;
    use ffb_fast::props::prop;
    let mut g = new_oracle_game(seed, home, away);
    let mut p = Player::new(AgentKind::Random, seed);
    let mut d = 0usize;
    while !g.is_finished() && g.current_prompt().is_some() {
        if d % every == 0 {
            let map = SlotMap::of(g.game()).unwrap();
            // (m37 r13) Sorted: the map's own order changes from run to run (a HashMap), and
            // with it what each player is given below, so the met counts did (18 and 34 Two
            // Heads / Titchy dodgers in two runs of one build).
            let mut ids: Vec<String> = g.game().field_model.player_states.keys().cloned().collect();
            ids.sort();
            for (n, id) in ids.iter().enumerate() {
                let k = n + d;
                let mut game = g.game().clone();
                // The rosters seldom bring these skills next to a dodge; grant them.
                use ffb_model::enums::SkillId as E;
                for (i, pl) in game.team_home.players.iter_mut().chain(game.team_away.players.iter_mut()).enumerate() {
                    let acting = pl.id == *id;
                    let mut grant = |on: bool, s: E| {
                        if on && !pl.has_skill(s) {
                            pl.starting_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: s, value: None });
                        }
                    };
                    if acting {
                        // k % 4 == 2 declares a Block, which has no move squares.
                        grant(k % 4 == 0, E::BreakTackle);
                        // (m37 r13) Every fourth (was every eighth: 18 such dodgers in the
                        // sorted order, under the test's 20).
                        grant(k % 4 == 1, E::TwoHeads);
                        grant(k % 10 == 3, E::BallAndChain);
                        grant(k % 3 == 0, E::Drunkard);
                    } else {
                        grant((i + d) % 3 == 0, E::DivingTackle);
                        grant((i + d) % 4 == 0, E::PrehensileTail);
                    }
                }
                let action = [PlayerAction::Move, PlayerAction::BlitzMove, PlayerAction::Block, PlayerAction::FoulMove][k % 4];
                util_server_steps::change_acting_player(&mut game, id, action, false);
                game.acting_player.current_move = (k % 11) as i32;
                game.acting_player.goes_for_it = k % 3 == 0;
                game.acting_player.has_moved = k % 2 == 0;
                game.acting_player.held_in_place = k % 13 == 0;
                if k % 5 == 0 {
                    game.field_model.weather = ffb_model::enums::Weather::Blizzard;
                }
                if k % 17 == 0 {
                    game.turn_mode = ffb_model::enums::TurnMode::KickoffReturn;
                }
                if k % 7 == 0 {
                    let team = if k % 2 == 0 { game.team_home.id.clone() } else { game.team_away.id.clone() };
                    game.prayer_state.add_moles_under_the_pitch(&team);
                }
                if k % 6 == 0 {
                    game.acting_player.used_skills.insert(ffb_model::enums::SkillId::BreakTackle);
                }
                let Ok(mut fast) = position_of(&game, &map) else { continue };
                if moves::update_move_squares(&mut fast, false).is_err() {
                    continue;
                }
                UtilServerPlayerMove::update_move_squares(&mut game, false);
                let Ok(want) = position_of(&game, &map) else { continue };
                let dd = crate::convert::diff(&want, &fast, &map);
                assert!(dd.is_empty(), "{home} v {away} seed {seed} decision {d} acting {id} {action:?}: {dd:?}");
                met.compared += 1;
                let sq = fast.move_squares.as_slice();
                met.squares += sq.len() as u64;
                met.dodges += sq.iter().filter(|m| m.dodge > 0).count() as u64;
                met.rushes += sq.iter().filter(|m| m.gfi > 0).count() as u64;
                if !sq.is_empty() {
                    met.random_movers += fast.players[fast.acting.slot as usize].has_prop(prop::MOVES_RANDOMLY) as u64;
                }
                if sq.iter().any(|m| m.dodge > 0) {
                    let slot = fast.acting.slot;
                    let pd = &fast.players[slot as usize];
                    let from = fast.board.coord(slot);
                    met.break_tackle += pd.has_skill(S::BreakTackle) as u64;
                    met.two_heads_or_titchy += (pd.has_skill(S::TwoHeads) || pd.has_skill(S::Titchy)) as u64;
                    met.diving_tackle += sq.iter().any(|m| moves::has_eligible_diving_tackler(&fast, from, m.c)) as u64;
                    met.tails += from.neighbours().iter().any(|c| {
                        let s = fast.board.player_at(*c);
                        c.is_on_pitch() && s != ffb_fast::board::NO_SLOT && fast.players[s as usize].has_prop(prop::MAKES_DODGING_HARDER)
                    }) as u64;
                }
                if sq.iter().any(|m| m.gfi > 0) {
                    met.drunkard += fast.players[fast.acting.slot as usize].has_skill(S::Drunkard) as u64;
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
}

#[test]
fn move_squares_equal_the_engines() {
    let mut met = Met::default();
    for (home, away) in [("lineman", "lineman"), ("lizardman", "ogre"), ("snotling", "norse"), ("amazon", "underworld"), ("skaven", "wood_elf")] {
        run_squares(home, away, 8, 13, &mut met);
    }
    eprintln!("move squares met: {met:?}");
    assert!(met.compared > 5_000 && met.dodges > 500 && met.rushes > 1_000, "{met:?}");
    assert!(
        met.break_tackle > 20 && met.two_heads_or_titchy > 20 && met.drunkard > 20 && met.diving_tackle > 20 && met.tails > 20,
        "{met:?}"
    );
    assert!(met.random_movers > 5, "{met:?}");
}
