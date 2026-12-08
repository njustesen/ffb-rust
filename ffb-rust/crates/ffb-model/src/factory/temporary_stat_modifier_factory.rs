use crate::model::player::Player;

/// 1:1 translation of com.fumbbl.ffb.factory.TemporaryStatModifierFactory. Java's `forName`
/// (:21-30) splits `"<PlayerStatKey>-<canonical class>"` and instantiates the class by
/// reflection; the only subclasses are TemporaryStatIncrementer (+1) and TemporaryStatDecrementer
/// (-1). Rust represents the modifier as (stat code, delta), decoded by
/// `Player::temporary_stat_modifier_for_name`, which the player JSON and the model-change
/// processor already use.
pub struct TemporaryStatModifierFactory;

impl Default for TemporaryStatModifierFactory {
    fn default() -> Self { Self }
}

impl TemporaryStatModifierFactory {
    /// Java `forName`: (stat code, delta), or the error Java's reflection would throw
    /// (FantasyFootballException / IllegalArgumentException).
    pub fn for_name(&self, name: &str) -> Result<(u8, i32), String> {
        Player::temporary_stat_modifier_for_name(name)
    }

    /// Java `initialize(game)` keeps the game for the StatsMechanic the modifier is built with;
    /// the Rust representation needs none.
    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::player::{STAT_AV, STAT_MA};

    /// TemporaryStatModifierFactory.forName :21-30 with TemporaryStatModifier.getName :18-20.
    #[test]
    fn for_name_reads_the_key_and_the_class() {
        let f = TemporaryStatModifierFactory;
        assert_eq!(f.for_name("AV-com.fumbbl.ffb.modifiers.TemporaryStatIncrementer"), Ok((STAT_AV, 1)));
        assert_eq!(f.for_name("MA-com.fumbbl.ffb.modifiers.TemporaryStatDecrementer"), Ok((STAT_MA, -1)));
        assert!(f.for_name("XX-com.fumbbl.ffb.modifiers.TemporaryStatIncrementer").is_err());
        assert!(f.for_name("AV").is_err());
    }
}
