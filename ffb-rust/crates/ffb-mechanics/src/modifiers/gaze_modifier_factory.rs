use ffb_model::enums::Rules;
use ffb_model::util::util_player::UtilPlayer;
use crate::modifiers::gaze_modifier::GazeModifier;
use crate::modifiers::gaze_modifier_context::GazeModifierContext;
use crate::modifiers::modifier_type::ModifierType;

/// 1:1 translation of com.fumbbl.ffb.factory.GazeModifierFactory, with the part of its base
/// com.fumbbl.ffb.factory.GenerifiedModifierFactory it uses (Rust has no generic base: each
/// modifier factory carries its own `findModifiers`).
///
/// `initialize` takes the edition's GazeModifierCollection (bb2016 / bb2020; the Scanner finds
/// none for bb2025, whose StepHypnoticGaze passes an empty set). No skill registers a gaze
/// modifier (`Skill.getGazeModifiers` is never filled) and no card carries one, so
/// `findModifiers` is the collection's applicable REGULAR modifiers plus the one TACKLEZONE
/// modifier whose multiplier is the player's tackle-zone count
/// (`isAffectedByTackleZones` = true, `isAffectedByDisturbingPresence` = false).
pub struct GazeModifierFactory {
    modifiers: Vec<GazeModifier>,
}

impl GazeModifierFactory {
    /// Java `initialize(game)`: the edition's collection.
    pub fn for_rules(rules: Rules) -> Self {
        let modifiers = match rules {
            Rules::Bb2016 => crate::modifiers::bb2016::gaze_modifier_collection::GazeModifierCollection::new()
                .get_modifiers().iter().map(Self::copy).collect(),
            Rules::Bb2020 => crate::modifiers::bb2020::gaze_modifier_collection::GazeModifierCollection::new()
                .get_modifiers().iter().map(Self::copy).collect(),
            _ => Vec::new(),
        };
        Self { modifiers }
    }

    fn copy(m: &GazeModifier) -> GazeModifier {
        GazeModifier::new_full(m.get_name(), m.get_report_string(), m.get_modifier(), m.get_multiplier(), m.get_type())
    }

    /// Java `forName` (:61-68): the collection's (and the aggregator's, always empty for gaze)
    /// modifier of that name.
    pub fn for_name(&self, name: &str) -> Option<&GazeModifier> {
        self.modifiers.iter().find(|m| m.get_name() == name)
    }

    /// Java `GenerifiedModifierFactory.findModifiers` (:77-101) for gaze.
    pub fn find_modifiers<'a>(&'a self, context: &GazeModifierContext<'_>) -> Vec<&'a GazeModifier> {
        let mut result: Vec<&GazeModifier> = self.modifiers.iter()
            .filter(|m| m.get_type() == ModifierType::REGULAR && m.applies_to_context(context))
            .collect();
        // getTacklezoneModifier (:57-62): the TACKLEZONE modifier with multiplier == tackle zones.
        let tacklezones = UtilPlayer::find_tacklezones(context.game, &context.player.id) as i32;
        if let Some(tz) = self.modifiers.iter()
            .find(|m| m.get_type() == ModifierType::TACKLEZONE && m.get_multiplier() == tacklezones)
        {
            result.push(tz);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GazeModifierFactory.initialize: bb2016 / bb2020 have a collection, bb2025 none.
    #[test]
    fn only_bb2016_and_bb2020_have_gaze_modifiers() {
        assert!(!GazeModifierFactory::for_rules(Rules::Bb2020).modifiers.is_empty());
        assert!(!GazeModifierFactory::for_rules(Rules::Bb2016).modifiers.is_empty());
        assert!(GazeModifierFactory::for_rules(Rules::Bb2025).modifiers.is_empty());
    }

    /// GazeModifierFactory.forName :61-68 by the modifier's name.
    #[test]
    fn for_name_finds_a_collection_modifier() {
        let f = GazeModifierFactory::for_rules(Rules::Bb2020);
        let first = f.modifiers[0].get_name().to_string();
        assert_eq!(f.for_name(&first).map(|m| m.get_name()), Some(first.as_str()));
        assert!(f.for_name("no such modifier").is_none());
    }
}
