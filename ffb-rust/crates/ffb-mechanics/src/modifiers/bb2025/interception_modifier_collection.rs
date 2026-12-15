use ffb_model::model::property::named_properties::NamedProperties;
use crate::modifiers::interception_modifier::InterceptionModifier;
use crate::modifiers::interception_context::InterceptionContext;
use crate::modifiers::interception_modifier_collection::InterceptionModifierCollection as BaseInterceptionModifierCollection;
use crate::modifiers::modifier_type::ModifierType;
use crate::pass_result::PassResult;

pub struct InterceptionModifierCollection {
    inner: BaseInterceptionModifierCollection,
}

impl InterceptionModifierCollection {
    pub fn new() -> Self {
        let mut inner = BaseInterceptionModifierCollection::new();
        inner.add(InterceptionModifier::new("Accurate Pass", 3, ModifierType::REGULAR)
            .with_predicate(|ctx| ctx.pass_result == PassResult::ACCURATE));
        inner.add(InterceptionModifier::new("Inaccurate Pass", 2, ModifierType::REGULAR)
            .with_predicate(|ctx| ctx.pass_result == PassResult::INACCURATE));
        for i in 1i32..=8 {
            let name = if i == 1 { "1 Tacklezone".to_string() } else { format!("{} Tacklezones", i) };
            inner.add(InterceptionModifier::new(name, i, ModifierType::TACKLEZONE)
                .with_predicate(move |ctx| ctx.nr_of_tacklezones == i));
        }
        inner.add(InterceptionModifier::new("Thrower has Stunty", -1, ModifierType::REGULAR)
            .with_predicate(|ctx| {
                // §U1.5 STUNTY_NO_EASIER_INTERCEPTION (upstream c44abb0d5, master 08-23): from
                // 0909 the bb2025 Stunty (`skill/bb2025/Stunty.java`, new) no longer registers
                // passesAreInterceptedEasier, the only skill that did; 3.2.0 `skill/mixed/
                // Stunty.java:50` registers it for bb2020 and bb2025.
                !ctx.game.server_revision.is_on(ffb_model::model::server_revision::sw::STUNTY_NO_EASIER_INTERCEPTION) &&
                ctx.game.thrower().map(|t| t.has_skill_property(NamedProperties::PASSES_ARE_INTERCEPTED_EASIER)).unwrap_or(false)
                    && !ctx.bomb
            }));
        Self { inner }
    }

    pub fn get_modifiers(&self) -> &[InterceptionModifier] { self.inner.get_modifiers() }
    pub fn find_applicable<'a>(&'a self, ctx: &InterceptionContext<'_>) -> Vec<&'a InterceptionModifier> { self.inner.find_applicable(ctx) }
}

impl Default for InterceptionModifierCollection {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_twenty_three_modifiers() {
        // base 11 disturbing_presence + 1 pouring_rain + 2 pass_result + 8 tacklezone + 1 stunty = 23
        assert_eq!(InterceptionModifierCollection::new().get_modifiers().len(), 23);
    }

    #[test]
    fn includes_accurate_pass_modifier() {
        let col = InterceptionModifierCollection::new();
        assert!(col.get_modifiers().iter().any(|m| m.get_name() == "Accurate Pass"));
    }

    #[test]
    fn tacklezone_count_is_eight() {
        let col = InterceptionModifierCollection::new();
        let tz_count = col.get_modifiers().iter().filter(|m| m.get_type() == ModifierType::TACKLEZONE).count();
        assert_eq!(tz_count, 8);
    }

    #[test]
    fn includes_inaccurate_pass_modifier() {
        let col = InterceptionModifierCollection::new();
        assert!(col.get_modifiers().iter().any(|m| m.get_name() == "Inaccurate Pass"));
    }

    /// §U1.5 STUNTY_NO_EASIER_INTERCEPTION. A Stunty thrower: 3.2.0 (`skill/mixed/Stunty.java:50`
    /// registers passesAreInterceptedEasier for bb2025) gets "Thrower has Stunty"; at 0909 the
    /// bb2025 Stunty (upstream c44abb0d5) has no such property, so the modifier never applies.
    #[test]
    fn a_stunty_thrower_is_not_intercepted_easier_from_the_switch_on() {
        use ffb_model::enums::{Rules, SkillId};
        use ffb_model::model::{Game, Player, Team};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::server_revision::ServerRevision;
        let team = |id: &str, players: Vec<Player>| Team {
            id: id.into(), name: id.into(), race: "goblin".into(), roster_id: "goblin".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0,
            bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0, assistant_coaches: 0,
            fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players,
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        };
        let col = InterceptionModifierCollection::new();
        let stunty = col.get_modifiers().iter().find(|m| m.get_name() == "Thrower has Stunty").unwrap();
        for (rev, applies) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let thrower = Player {
                id: "t".into(), name: "t".into(), nr: 1, position_id: "p".into(),
                starting_skills: vec![SkillWithValue::new(SkillId::Stunty)], ..Default::default()
            };
            let mut game = Game::new(team("h", vec![thrower]), team("a", vec![]), Rules::Bb2025);
            game.server_revision = rev;
            game.thrower_id = Some("t".into());
            let interceptor = Player { id: "i".into(), ..Default::default() };
            let ctx = InterceptionContext::new(&game, &interceptor, PassResult::INACCURATE, false);
            assert_eq!(stunty.applies_to_context(&ctx), applies, "{rev:?}");
        }
    }

    #[test]
    fn includes_stunty_modifier() {
        let col = InterceptionModifierCollection::new();
        assert!(col.get_modifiers().iter().any(|m| m.get_name() == "Thrower has Stunty"));
    }
}
