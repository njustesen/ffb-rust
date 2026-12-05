//! 1:1 translation of com.fumbbl.ffb.DiceCategory: a test roll a coach queues with `/roll`,
//! with the category it belongs to. Java's two subclasses (BlockDiceCategory,
//! DirectionDiceCategory) only set `name` and `diceType` in their constructors and override
//! `text` / `parseCommand`; here the overrides dispatch on `name`, and their bodies live in
//! `block_dice_category.rs` / `direction_dice_category.rs`.
use crate::model::game::Game;
use crate::model::team::Team;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceCategory {
    /// Java: `name = "General"`.
    pub(crate) name: &'static str,
    /// Java: `diceType = null`.
    pub(crate) dice_type: Option<i32>,
    /// Java: `testRoll = null`.
    pub(crate) test_roll: Option<i32>,
}

/// Java: the `name` of the plain category.
pub const GENERAL: &str = "General";

impl DiceCategory {
    /// Java: `DiceCategory()`.
    pub fn new() -> Self {
        Self { name: GENERAL, dice_type: None, test_roll: None }
    }

    /// Java: `DiceCategory(Integer diceType)`.
    pub fn with_dice_type(dice_type: i32) -> Self {
        Self { name: GENERAL, dice_type: Some(dice_type), test_roll: None }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn dice_type(&self) -> Option<i32> {
        self.dice_type
    }

    pub fn test_roll(&self) -> Option<i32> {
        self.test_roll
    }

    /// Java: `text(game)`, the subclass override chosen by the category.
    pub fn text(&self, game: &Game) -> String {
        Self::text_for(self.name, self.test_roll.unwrap_or(0), game)
    }

    /// `text(game)` of a category named `name` holding `test_roll`.
    pub fn text_for(name: &str, test_roll: i32, game: &Game) -> String {
        match name {
            crate::model::block_dice_category::NAME => crate::model::block_dice_category::text(test_roll),
            crate::model::direction_dice_category::NAME => crate::model::direction_dice_category::text(game, test_roll),
            // Java: `testRoll.toString()`.
            _ => test_roll.to_string(),
        }
    }

    /// Java: `static isCommandValid(command, game, team)`: `Integer.parseInt` succeeds.
    pub fn is_command_valid(command: &str, _game: &Game, _team: &Team) -> bool {
        command.parse::<i32>().is_ok()
    }

    /// Java: `parseCommand(command, game, team)`, the subclass override chosen by the category.
    pub fn parse_command(&mut self, command: &str, game: &Game, team: &Team) -> bool {
        match self.name {
            crate::model::block_dice_category::NAME => crate::model::block_dice_category::parse_command(self, command),
            crate::model::direction_dice_category::NAME => {
                crate::model::direction_dice_category::parse_command(self, command, game, team)
            }
            _ => match command.parse::<i32>() {
                Ok(roll) => {
                    self.test_roll = Some(roll);
                    true
                }
                Err(_) => false,
            },
        }
    }
}

impl Default for DiceCategory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    fn game() -> Game {
        Game::new(Team::default(), Team::default(), Rules::Bb2025)
    }

    /// DiceCategory.java:36-45: an integer command becomes the test roll, its text the number.
    #[test]
    fn a_number_is_a_general_test_roll() {
        let g = game();
        let mut c = DiceCategory::new();
        assert!(DiceCategory::is_command_valid("4", &g, &g.team_home));
        assert!(c.parse_command("4", &g, &g.team_home));
        assert_eq!(c.test_roll(), Some(4));
        assert_eq!(c.text(&g), "4");
        assert!(!DiceCategory::is_command_valid("pow", &g, &g.team_home));
        assert_eq!(DiceCategory::with_dice_type(12).dice_type(), Some(12));
    }
}
