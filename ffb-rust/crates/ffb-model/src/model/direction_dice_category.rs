//! 1:1 translation of com.fumbbl.ffb.DirectionDiceCategory: a scatter-direction test roll
//! named by its compass point, mirrored east-west for the away team.
use crate::enums::Direction;
use crate::model::dice_category::DiceCategory;
use crate::model::game::Game;
use crate::model::team::Team;

/// Java: `super.name = "Direction"`.
pub const NAME: &str = "Direction";

/// Java `DirectionEnums`: direction, the names that select it, its roll.
const DIRECTION_ENUMS: [(Direction, &[&str], i32); 8] = [
    (Direction::North, &["n", "north"], 1),
    (Direction::Northeast, &["ne", "northeast"], 2),
    (Direction::East, &["e", "east"], 3),
    (Direction::Southeast, &["se", "southeast"], 4),
    (Direction::South, &["s", "south"], 5),
    (Direction::Southwest, &["sw", "southwest"], 6),
    (Direction::West, &["w", "west"], 7),
    (Direction::Northwest, &["nw", "northwest"], 8),
];

/// Java: `DirectionDiceCategory()` (`name = "Direction"`, `diceType = 8`).
pub fn new() -> DiceCategory {
    DiceCategory { name: NAME, dice_type: Some(8), test_roll: None }
}

/// Java `DirectionEnums.fromDirection`: the entry for a direction, NORTH's if none.
fn from_direction(direction: Direction) -> usize {
    DIRECTION_ENUMS.iter().position(|(d, _, _)| *d == direction).unwrap_or(0)
}

/// Java `DirectionEnums.transform()`: the east-west mirror (north and south stay).
fn transform(index: usize) -> usize {
    match DIRECTION_ENUMS[index].0 {
        Direction::Northeast => from_direction(Direction::Northwest),
        Direction::Southeast => from_direction(Direction::Southwest),
        Direction::East => from_direction(Direction::West),
        Direction::West => from_direction(Direction::East),
        Direction::Northwest => from_direction(Direction::Northeast),
        Direction::Southwest => from_direction(Direction::Southeast),
        _ => index,
    }
}

/// Java: `text(game)` = `findDirectionFromRoll(game, testRoll).getName()`: the direction
/// factory's direction for the roll, NORTH when none.
pub fn text(_game: &Game, test_roll: i32) -> String {
    // Java: game.getFactory(DIRECTION).forRoll(roll), then the matching entry's direction.
    let direction = Direction::for_roll(test_roll);
    DIRECTION_ENUMS
        .iter()
        .find(|(d, _, _)| Some(*d) == direction)
        .map(|(d, _, _)| *d)
        .unwrap_or(Direction::North)
        .name()
        .to_string()
}

/// Java: `commandToDieRoll` = `findRollFromName(command, game, team)`: the named entry's roll,
/// mirrored when `team` is the away team (Java compares the Team objects); 0 when no name fits.
pub fn command_to_die_roll(command: &str, game: &Game, team: &Team) -> i32 {
    let name = command.to_lowercase();
    match DIRECTION_ENUMS.iter().position(|(_, names, _)| names.contains(&name.as_str())) {
        Some(i) if team.id == game.team_away.id => DIRECTION_ENUMS[transform(i)].2,
        Some(i) => DIRECTION_ENUMS[i].2,
        None => 0,
    }
}

/// Java: `isCommandValid`.
pub fn is_command_valid(command: &str, game: &Game, team: &Team) -> bool {
    command_to_die_roll(command, game, team) != 0
}

/// Java: `parseCommand`.
pub fn parse_command(category: &mut DiceCategory, command: &str, game: &Game, team: &Team) -> bool {
    let roll = command_to_die_roll(command, game, team);
    category.test_roll = Some(roll);
    roll != 0
}

/// The direction a scatter roll means (`DirectionFactory.forRoll`).
pub fn roll_to_direction(roll: i32) -> Option<Direction> {
    Direction::for_roll(roll)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    fn game() -> Game {
        let mut home = Team::default();
        home.id = "home".into();
        let mut away = Team::default();
        away.id = "away".into();
        Game::new(home, away, Rules::Bb2025)
    }

    /// DirectionDiceCategory.java:40-99: names to rolls, mirrored east-west for the away team;
    /// a roll's text is the direction's name.
    #[test]
    fn compass_points_as_java() {
        let g = game();
        assert_eq!(command_to_die_roll("NE", &g, &g.team_home), 2);
        assert_eq!(command_to_die_roll("ne", &g, &g.team_away), 8);
        assert_eq!(command_to_die_roll("east", &g, &g.team_away), 7);
        assert_eq!(command_to_die_roll("s", &g, &g.team_away), 5);
        assert_eq!(command_to_die_roll("up", &g, &g.team_home), 0);
        assert_eq!(text(&g, 6), "Southwest");
        assert_eq!(text(&g, 0), "North");
        let mut c = new();
        assert!(parse_command(&mut c, "w", &g, &g.team_home));
        assert_eq!((c.name(), c.dice_type(), c.test_roll()), ("Direction", Some(8), Some(7)));
        assert_eq!(roll_to_direction(1), Some(Direction::North));
    }
}
