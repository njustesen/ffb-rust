//! The fast core's squares, state words and board against the existing engine's model types
//! (F3.3, F3.4): same answers on every value / on random operation sequences.

use ffb_fast::board::{Board, Slot, NO_SLOT, SLOTS};
use ffb_fast::geom::{Coord, Dir};
use ffb_fast::pstate::PState;
use ffb_model::enums::{Direction, PlayerState};
use ffb_model::model::field_model::FieldModel;
use ffb_model::types::FieldCoordinate;

fn fc(c: Coord) -> FieldCoordinate {
    FieldCoordinate::new(c.x as i32, c.y as i32)
}

fn co(c: FieldCoordinate) -> Coord {
    Coord::new(c.x as i8, c.y as i8)
}

const DIRS: [(Dir, Direction); 8] = [
    (Dir::North, Direction::North),
    (Dir::Northeast, Direction::Northeast),
    (Dir::East, Direction::East),
    (Dir::Southeast, Direction::Southeast),
    (Dir::South, Direction::South),
    (Dir::Southwest, Direction::Southwest),
    (Dir::West, Direction::West),
    (Dir::Northwest, Direction::Northwest),
];

fn dir_of(d: Direction) -> Dir {
    DIRS.iter().find(|(_, e)| *e == d).unwrap().0
}

#[test]
fn squares_answer_as_the_engine_coordinate_does() {
    // Every square from the home boxes to the away boxes, with a margin above and below.
    for x in -8i8..=37 {
        for y in -2i8..=16 {
            let c = Coord::new(x, y);
            let e = fc(c);
            assert_eq!(c.is_on_pitch(), e.is_on_pitch(), "{e}");
            assert_eq!(c.is_box(), e.is_box_coordinate(), "{e}");
            assert_eq!(co(e.transform()), c.transform(), "{e}");
            let n = c.neighbours();
            let en = e.neighbours();
            for i in 0..8 {
                assert_eq!(n[i], co(en[i]), "{e} neighbour {i}");
            }
            for (d, ed) in DIRS {
                assert_eq!(c.step(d, 2), co(e.step(ed, 2)), "{e}");
                assert_eq!((d.dx(), d.dy()), (ed.dx(), ed.dy()));
            }
            for ox in [-8i8, 0, 5, 12, 25, 37] {
                for oy in [-2i8, 0, 7, 14, 16] {
                    let o = Coord::new(ox, oy);
                    assert_eq!(c.distance_in_steps(o), e.distance_in_steps(fc(o)));
                    assert_eq!(c.is_adjacent(o), e.is_adjacent(fc(o)));
                    assert_eq!(c.direction_to(o), e.direction_to(fc(o)).map(dir_of));
                }
            }
        }
    }
}

#[test]
fn state_words_answer_as_the_engine_player_state_does() {
    // Every base the engine names (and two it does not) with every flag combination.
    for base in 0u32..=0x17 {
        for flags in 0u32..(1 << 11) {
            let id = base | (flags << 8);
            let f = PState(id);
            let e = PlayerState::new(id);
            assert_eq!(f.base(), e.base());
            assert_eq!(f.is_active(), e.is_active());
            assert_eq!(f.is_confused(), e.is_confused());
            assert_eq!(f.is_rooted(), e.is_rooted());
            assert_eq!(f.is_hypnotized(), e.is_hypnotized());
            assert_eq!(f.is_eye_gouged(), e.is_eye_gouged());
            assert_eq!(f.is_chomped(), e.is_chomped());
            assert_eq!(f.is_selected_stab_target(), e.is_selected_stab_target());
            assert_eq!(f.is_selected_block_target(), e.is_selected_block_target());
            assert_eq!(f.is_selected_blitz_target(), e.is_selected_blitz_target());
            assert_eq!(f.is_selected_gaze_target(), e.is_selected_gaze_target());
            assert_eq!(f.has_used_pro(), e.has_used_pro());
            assert_eq!(f.is_casualty(), e.is_casualty());
            assert_eq!(f.is_killed(), e.is_killed());
            assert_eq!(f.is_si(), e.is_si());
            assert_eq!(f.can_be_set_up_next_drive(), e.can_be_set_up_next_drive());
            assert_eq!(f.can_be_moved_during_setup(), e.can_be_moved_during_setup());
            assert_eq!(f.has_tacklezones(), e.has_tacklezones());
            assert_eq!(f.is_prone_or_stunned(), e.is_prone_or_stunned());
            assert_eq!(f.is_prone(), e.is_prone());
            assert_eq!(f.is_ko(), e.is_ko());
            assert_eq!(f.is_stunned(), e.is_stunned());
            assert_eq!(f.is_able_to_move(), e.is_able_to_move());
            assert_eq!(f.can_be_blocked(), e.can_be_blocked());
            assert_eq!(f.can_be_fouled(), e.can_be_fouled());
            assert_eq!(f.is_standing(), e.is_standing());
            assert_eq!(f.is_distracted(), e.is_distracted());
            assert_eq!(f.is_carried(), e.is_carried());
            assert_eq!(f.is_pinned(), e.is_pinned());
            for v in [false, true] {
                assert_eq!(f.change_active(v).0, e.change_active(v).id());
                assert_eq!(f.change_confused(v).0, e.change_confused(v).id());
                assert_eq!(f.change_rooted(v).0, e.change_rooted(v).id());
                assert_eq!(f.change_hypnotized(v).0, e.change_hypnotized(v).id());
                assert_eq!(f.change_eye_gouged(v).0, e.change_eye_gouged(v).id());
                assert_eq!(f.change_chomped(v).0, e.change_chomped(v).id());
                assert_eq!(f.change_selected_stab_target(v).0, e.change_selected_stab_target(v).id());
                assert_eq!(f.change_selected_block_target(v).0, e.change_selected_block_target(v).id());
                assert_eq!(f.change_selected_gaze_target(v).0, e.change_selected_gaze_target(v).id());
                assert_eq!(f.change_used_pro(v).0, e.change_used_pro(v).id());
            }
            assert_eq!(f.change_selected_blitz_target(true).0, e.add_selected_blitz_target().id());
            assert_eq!(f.change_selected_blitz_target(false).0, e.remove_selected_blitz_target().id());
            assert_eq!(f.remove_all_target_selections().0, e.remove_all_target_selections().id());
            assert_eq!(f.recover_tacklezones().0, e.recover_tacklezones().id());
            for nb in 0u32..=0x17 {
                assert_eq!(f.change_base(nb).0, e.change_base(nb).id(), "{id:#x} -> base {nb:#x}");
            }
        }
    }
}

/// Small generator for the operation sequences; the test only needs variety.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// Player ids whose string order is not the slot order, so the id tie-break is exercised.
fn ids() -> Vec<String> {
    (0..SLOTS).map(|s| format!("p{:02}", (s * 37) % SLOTS)).collect()
}

fn ranks(ids: &[String]) -> [u8; SLOTS] {
    let mut sorted: Vec<&String> = ids.iter().collect();
    sorted.sort();
    let mut rank = [0u8; SLOTS];
    for (s, id) in ids.iter().enumerate() {
        rank[s] = sorted.iter().position(|x| *x == id).unwrap() as u8;
    }
    rank
}

fn assert_same(board: &Board, fm: &FieldModel, ids: &[String], squares: &[Coord], at: &str) {
    board.check().unwrap_or_else(|e| panic!("{at}: {e}"));
    assert_eq!(board.arrival_counter() as u64, fm.arrival_counter, "{at}");
    for s in 0..SLOTS {
        let id = &ids[s];
        assert_eq!(fm.player_coordinate(id).map(co).unwrap_or(Coord::NONE), board.coord(s as Slot), "{at} {id}");
        assert_eq!(fm.player_state(id).map(|p| p.id()), board.state(s as Slot).map(|p| p.0), "{at} {id}");
        assert_eq!(fm.coordinate_arrival.get(id).copied().unwrap_or(0), board.arrival(s as Slot) as u64, "{at} {id}");
    }
    for &c in squares {
        let want = fm.player_at(fc(c)).map(|id| ids.iter().position(|x| x == id).unwrap() as Slot).unwrap_or(NO_SLOT);
        assert_eq!(board.player_at(c), want, "{at} player_at {:?}", c);
    }
}

#[test]
fn the_board_follows_the_engine_field_model_on_random_operations() {
    let ids = ids();
    // A small area, so squares are shared often, plus two box columns.
    let mut squares = Vec::new();
    for x in 0i8..4 {
        for y in 0i8..3 {
            squares.push(Coord::new(x, y));
        }
    }
    for y in 0i8..3 {
        squares.push(Coord::new(ffb_fast::geom::RSV_HOME_X, y));
        squares.push(Coord::new(ffb_fast::geom::KO_AWAY_X, y));
    }
    for seed in 0..40u64 {
        let mut rng = Lcg(seed);
        let mut fm = FieldModel::new();
        let mut board = Board::new(ranks(&ids));
        // Half the seeds start from coordinates written straight into the map, as team loading
        // does: no stamp, so the id decides a shared square.
        if seed % 2 == 0 {
            for s in 0..SLOTS {
                if rng.next(3) == 0 {
                    let c = squares[rng.next(squares.len() as u64) as usize];
                    fm.player_coordinates.insert(ids[s].clone(), fc(c));
                    board.load(s as Slot, c, None, 0);
                }
            }
            board.load_done(0);
            assert_same(&board, &fm, &ids, &squares, &format!("seed {seed} loaded"));
        }
        for op in 0..600 {
            let s = rng.next(SLOTS as u64) as usize;
            let id = &ids[s];
            match rng.next(10) {
                0..=5 => {
                    let c = squares[rng.next(squares.len() as u64) as usize];
                    fm.set_player_coordinate(id, fc(c));
                    board.set_coord(s as Slot, c);
                }
                6 | 7 => {
                    let st = (1 + rng.next(4) as u32) | ((rng.next(4) as u32) << 8);
                    fm.set_player_state(id, PlayerState::new(st));
                    board.set_state(s as Slot, PState(st));
                }
                8 => {
                    fm.remove_player_coordinate(id);
                    board.remove_coord(s as Slot);
                }
                _ => {
                    fm.remove_player(id);
                    board.remove(s as Slot);
                }
            }
            assert_same(&board, &fm, &ids, &squares, &format!("seed {seed} op {op}"));
        }
    }
}

#[test]
fn a_loaded_board_equals_one_built_by_the_same_operations() {
    let ids = ids();
    let mut rng = Lcg(7);
    let mut fm = FieldModel::new();
    for _ in 0..300 {
        let s = rng.next(SLOTS as u64) as usize;
        let c = Coord::new(rng.next(26) as i8, rng.next(15) as i8);
        fm.set_player_coordinate(&ids[s], fc(c));
        fm.set_player_state(&ids[s], PlayerState::new(1 + rng.next(4) as u32));
    }
    let mut board = Board::new(ranks(&ids));
    for (s, id) in ids.iter().enumerate() {
        board.load(
            s as Slot,
            fm.player_coordinate(id).map(co).unwrap_or(Coord::NONE),
            fm.player_state(id).map(|p| PState(p.id())),
            fm.coordinate_arrival.get(id).copied().unwrap_or(0) as u32,
        );
    }
    board.load_done(fm.arrival_counter as u32);
    let squares: Vec<Coord> = (0..ffb_fast::geom::SQUARES).map(Coord::from_index).collect();
    assert_same(&board, &fm, &ids, &squares, "loaded");
}
