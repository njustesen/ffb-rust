//! The sizes a search copies, on the build it uses (m38). An integration test links `ffb-fast`
//! without `cfg(test)`, so `Players` here is the production type (inside `ffb-fast`'s own unit
//! tests it is the test twin, a different size). The figures are the ones SEARCH_API.md and
//! SEARCH_CHANGES_SINCE_M37.md give; a change of any of them fails here first.

use ffb_fast::board::{Board, Slot, SLOTS};
use ffb_fast::game::Game;
use ffb_fast::players::Players;
use ffb_fast::state::{Acting, MoveSquares, PassBlockSave, Position, Scalars, TargetSel, TurnData, UsedSet};
use std::mem::size_of;

#[test]
fn a_position_is_3696_bytes_and_its_fields_add_up() {
    let fields = [
        ("target", size_of::<Option<TargetSel>>()),
        ("folded_blitz_target", size_of::<Slot>()),
        ("g", size_of::<Scalars>()),
        ("acting", size_of::<Acting>()),
        ("turn", size_of::<[TurnData; 2]>()),
        ("board", size_of::<Board>()),
        ("players", size_of::<Players>()),
        ("used", size_of::<[UsedSet; SLOTS]>()),
        ("move_squares", size_of::<MoveSquares>()),
        ("pass_block", size_of::<PassBlockSave>()),
    ];
    let sum: usize = fields.iter().map(|f| f.1).sum();
    println!("POSITION fields {fields:?} sum {sum} size {} game {}", size_of::<Position>(), size_of::<Game>());
    assert_eq!(size_of::<Position>(), 3_696, "Position changed: update SEARCH_API.md and the codec's FORMAT");
    assert_eq!(size_of::<Players>(), 216, "Players changed: update SEARCH_API.md and the codec's FORMAT");
    assert_eq!(size_of::<UsedSet>(), 16);
    assert_eq!(size_of::<Board>(), 1_680);
    // The layout: every field counted once, the rest is alignment padding.
    assert_eq!(size_of::<Position>() - sum, PADDING, "the fields of Position changed");
    assert_eq!(size_of::<Game>(), 7_200, "Game changed: update SEARCH_API.md");
}

/// Alignment padding of `Position` on this layout (measured 12-30: the fields add up to 3,690
/// bytes, `folded_blitz_target` and `move_squares` being odd-sized).
const PADDING: usize = 6;
