//! 1:1 translation of com.fumbbl.ffb.DiceCategoryFactory.
use crate::model::block_dice_category;
use crate::model::dice_category::DiceCategory;
use crate::model::direction_dice_category;
use crate::model::game::Game;
use crate::model::team::Team;

pub struct DiceCategoryFactory;

impl DiceCategoryFactory {
    /// Java: `forCommandString(command, game, team)`: a number is a General roll, else a
    /// compass point a Direction roll, else a block face a Block roll, else null.
    pub fn for_command_string(command: &str, game: &Game, team: &Team) -> Option<DiceCategory> {
        if DiceCategory::is_command_valid(command, game, team) {
            let mut c = DiceCategory::new();
            c.parse_command(command, game, team);
            Some(c)
        } else if direction_dice_category::is_command_valid(command, game, team) {
            let mut c = direction_dice_category::new();
            c.parse_command(command, game, team);
            Some(c)
        } else if block_dice_category::is_command_valid(command) {
            let mut c = block_dice_category::new();
            c.parse_command(command, game, team);
            Some(c)
        } else {
            None
        }
    }

    /// Java: `forDiceSize(diceSize)`.
    pub fn for_dice_size(dice_size: i32) -> DiceCategory {
        DiceCategory::with_dice_type(dice_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    /// DiceCategoryFactory.java:8-25: number first, then direction, then block face. "s" is
    /// South (a direction) before anything else; "pow" a block face; "x" nothing.
    #[test]
    fn command_strings_as_java() {
        let g = Game::new(Team::default(), Team::default(), Rules::Bb2025);
        let t = &g.team_home;
        let n = DiceCategoryFactory::for_command_string("3", &g, t).unwrap();
        assert_eq!((n.name(), n.test_roll()), ("General", Some(3)));
        let d = DiceCategoryFactory::for_command_string("s", &g, t).unwrap();
        assert_eq!((d.name(), d.test_roll()), ("Direction", Some(5)));
        let b = DiceCategoryFactory::for_command_string("pow", &g, t).unwrap();
        assert_eq!((b.name(), b.test_roll()), ("Block", Some(6)));
        assert!(DiceCategoryFactory::for_command_string("x", &g, t).is_none());
        assert_eq!(DiceCategoryFactory::for_dice_size(16).dice_type(), Some(16));
    }
}
