use ffb_model::model::kick_team_mate_range::KickTeamMateRange;
use crate::modifiers::right_stuff_modifier::RightStuffModifier;
use crate::modifiers::right_stuff_context::RightStuffContext;
use crate::modifiers::right_stuff_modifier_collection::RightStuffModifierCollection as BaseRightStuffModifierCollection;
use crate::modifiers::modifier_type::ModifierType;

pub struct RightStuffModifierCollection {
    inner: BaseRightStuffModifierCollection,
}

impl RightStuffModifierCollection {
    pub fn new() -> Self {
        let mut inner = BaseRightStuffModifierCollection::new();
        // Java: `context.getKtmRange() == KickTeamMateRange.MEDIUM` / `.LONG`.
        inner.add(RightStuffModifier::new("Medium Kick", 1, ModifierType::REGULAR)
            .with_predicate(|ctx| ctx.ktm_range == Some(KickTeamMateRange::MEDIUM)));
        inner.add(RightStuffModifier::new("Long Kick", 2, ModifierType::REGULAR)
            .with_predicate(|ctx| ctx.ktm_range == Some(KickTeamMateRange::LONG)));
        for i in 1i32..=8 {
            let name = if i == 1 { "1 Tacklezone".to_string() } else { format!("{} Tacklezones", i) };
            inner.add(RightStuffModifier::new_full(name, "1 for being marked".to_string(), i, ModifierType::TACKLEZONE));
        }
        Self { inner }
    }

    pub fn get_modifiers(&self) -> &[RightStuffModifier] { self.inner.get_modifiers() }
    pub fn find_applicable<'a>(&'a self, ctx: &RightStuffContext<'_>) -> Vec<&'a RightStuffModifier> { self.inner.find_applicable(ctx) }
}

impl Default for RightStuffModifierCollection {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_ten_modifiers() {
        // 2 kick range (medium + long) + 8 tacklezone = 10
        assert_eq!(RightStuffModifierCollection::new().get_modifiers().len(), 10);
    }

    #[test]
    fn includes_medium_kick_modifier() {
        let col = RightStuffModifierCollection::new();
        assert!(col.get_modifiers().iter().any(|m| m.get_name() == "Medium Kick"));
    }

    #[test]
    fn tacklezone_count_is_eight() {
        let col = RightStuffModifierCollection::new();
        let tz_count = col.get_modifiers().iter().filter(|m| m.get_type() == ModifierType::TACKLEZONE).count();
        assert_eq!(tz_count, 8);
    }

    #[test]
    fn includes_long_kick_modifier() {
        let col = RightStuffModifierCollection::new();
        assert!(col.get_modifiers().iter().any(|m| m.get_name() == "Long Kick"));
    }

    /// RightStuffModifierCollection.java (bb2016): Medium Kick applies to a MEDIUM kick, Long
    /// Kick to a LONG one, neither to a short kick or a throw (null range).
    #[test]
    fn kick_modifiers_follow_the_kick_range() {
        use ffb_model::enums::Rules;
        use ffb_model::model::{Game, Player, Team};
        let game = Game::new(Team::default(), Team::default(), Rules::Bb2016);
        let player = Player::default();
        let col = RightStuffModifierCollection::new();
        let applies = |range, name: &str| {
            let ctx = RightStuffContext::new_full(&game, &player, None, range);
            col.get_modifiers().iter().find(|m| m.get_name() == name).unwrap().applies_to_context(&ctx)
        };
        assert!(applies(Some(KickTeamMateRange::MEDIUM), "Medium Kick"));
        assert!(!applies(Some(KickTeamMateRange::LONG), "Medium Kick"));
        assert!(applies(Some(KickTeamMateRange::LONG), "Long Kick"));
        assert!(!applies(Some(KickTeamMateRange::SHORT), "Long Kick"));
        assert!(!applies(None, "Long Kick"));
    }

    #[test]
    fn long_kick_is_regular_type() {
        let col = RightStuffModifierCollection::new();
        let lk = col.get_modifiers().iter().find(|m| m.get_name() == "Long Kick").unwrap();
        assert_eq!(lk.get_type(), ModifierType::REGULAR);
    }
}
