//! 1:1 translation of com.fumbbl.ffb.BlockDiceCategory: a block-die test roll named by its
//! face ("pow", "skull", ...).
use crate::model::dice_category::DiceCategory;

/// Java: `super.name = "Block"`.
pub const NAME: &str = "Block";

/// Java `BlockEnums`: roll and the names that select it (the first is the text).
const BLOCK_ENUMS: [(i32, &[&str]); 6] = [
    (1, &["playerdown", "skull", "down"]),
    (2, &["bothdown", "bd", "both"]),
    (3, &["pushback", "pb", "push"]),
    (4, &["pushback"]),
    (5, &["stumble", "pbp", "pbpow"]),
    (6, &["pow"]),
];

/// Java: `BlockDiceCategory()` (`name = "Block"`, `diceType = 6`).
pub fn new() -> DiceCategory {
    DiceCategory { name: NAME, dice_type: Some(6), test_roll: None }
}

/// Java: `text(game)` = `BlockEnums.findNameFromRoll(testRoll)`.
pub fn text(test_roll: i32) -> String {
    BLOCK_ENUMS
        .iter()
        .find(|(roll, _)| *roll == test_roll)
        .map(|(_, names)| names[0].to_string())
        .unwrap_or_else(|| "Invalid".to_string())
}

/// Java: `commandToDiceRoll` = `BlockEnums.findRollFromName(command)` (lower-cased, 0 when
/// no face has that name).
pub fn command_to_dice_roll(command: &str) -> i32 {
    let name = command.to_lowercase();
    BLOCK_ENUMS
        .iter()
        .find(|(_, names)| names.contains(&name.as_str()))
        .map(|(roll, _)| *roll)
        .unwrap_or(0)
}

/// Java: `isCommandValid`.
pub fn is_command_valid(command: &str) -> bool {
    command_to_dice_roll(command) != 0
}

/// Java: `parseCommand`.
pub fn parse_command(category: &mut DiceCategory, command: &str) -> bool {
    let roll = command_to_dice_roll(command);
    category.test_roll = Some(roll);
    roll != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BlockDiceCategory.java:39-70: names to rolls (first match wins, so "pushback" is 3),
    /// rolls to the first name, anything else 0 / "Invalid".
    #[test]
    fn faces_by_name_as_java() {
        assert_eq!(command_to_dice_roll("POW"), 6);
        assert_eq!(command_to_dice_roll("skull"), 1);
        assert_eq!(command_to_dice_roll("pushback"), 3);
        assert_eq!(command_to_dice_roll("pbp"), 5);
        assert_eq!(command_to_dice_roll("7"), 0);
        assert_eq!(text(4), "pushback");
        assert_eq!(text(2), "bothdown");
        assert_eq!(text(9), "Invalid");
        let mut c = new();
        assert!(parse_command(&mut c, "both"));
        assert_eq!((c.name(), c.dice_type(), c.test_roll()), ("Block", Some(6), Some(2)));
    }
}
