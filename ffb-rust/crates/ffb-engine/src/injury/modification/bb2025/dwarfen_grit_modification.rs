/// Translation of upstream com.fumbbl.ffb.server.injury.modification.bb2025.DwarfenGritModification
/// (0909 `b53c68235`, 29 lines; not in the 3.2.0 base: §U1.5 switch DWARFEN_GRIT). Registered by
/// upstream bb2025 `DwarfenGritBehaviour` for the skill Dwarfen Grit (Josef Bugman).
///
/// Java: `extends RerollArmourModification` with `super(true)` (valid for every injury type),
/// `tryArmourRollModification` = an armour roll was made and it broke the armour,
/// `appliesToDefender()` = true, `allowedForAttackerAndDefenderTeams` = true.
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::SkillUse;
use crate::injury::InjuryContext;
use crate::injury::modification::{InjuryContextModification, ModificationParams};

pub struct DwarfenGritModification {
    skill_id: Option<SkillId>,
}

impl DwarfenGritModification {
    pub fn new() -> Self { Self { skill_id: None } }
}

impl Default for DwarfenGritModification {
    fn default() -> Self { Self::new() }
}

impl InjuryContextModification for DwarfenGritModification {
    /// Java RerollArmourModification.skillUse(): RE_ROLL_ARMOUR.
    fn skill_use(&self) -> SkillUse { SkillUse::RE_ROLL_ARMOUR }
    /// Java `super(true)`: an empty set, `validForAllInjuryTypes = true` (see `is_valid_type`).
    fn valid_types(&self) -> &'static [&'static str] { &[] }
    /// Java InjuryContextModification.isValidType: `validForAllInjuryTypes || ...`.
    fn is_valid_type(&self, _injury_type_name: &str) -> bool { true }
    fn skill_id(&self) -> Option<SkillId> { self.skill_id }
    fn set_skill_id(&mut self, id: SkillId) { self.skill_id = Some(id); }

    /// Java :15-18: `getArmorRoll() != null && isArmorBroken()`.
    fn try_armour_roll_modification(&self, params: &ModificationParams) -> bool {
        params.new_context.armor_roll.is_some() && params.new_context.armor_broken
    }

    /// Java RerollArmourModification.modifyArmourInternal: `setArmorRoll(rollArmour())`, true.
    /// The alternate's armour is re-evaluated by the injury type (`armourRoll(.., false)`).
    fn modify_armour_internal(&self, params: &mut ModificationParams) -> bool {
        let d1 = params.rng.d6();
        let d2 = params.rng.d6();
        params.new_context.set_armor_roll([d1, d2]);
        true
    }

    /// Java :21-23.
    fn applies_to_defender(&self) -> bool { true }

    /// Java :26-28.
    fn allowed_for_attacker_and_defender_teams(&self, _game: &Game, _ctx: &InjuryContext) -> bool { true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{ApothecaryMode, Rules};
    use ffb_model::util::rng::GameRng;
    use crate::step::framework::test_team;

    /// 0909 `DwarfenGritModification.java:15-18`: only a rolled AND broken armour may be re-rolled.
    #[test]
    fn only_a_rolled_broken_armour_is_re_rolled() {
        let game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut rng = GameRng::new(1);
        let m = DwarfenGritModification::new();
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.armor_broken = true;
        assert!(!m.try_armour_roll_modification(&ModificationParams::new(&game, &mut rng, ctx.clone(), "Block")));
        ctx.armor_roll = Some([5, 6]);
        assert!(m.try_armour_roll_modification(&ModificationParams::new(&game, &mut rng, ctx.clone(), "Block")));
        ctx.armor_broken = false;
        assert!(!m.try_armour_roll_modification(&ModificationParams::new(&game, &mut rng, ctx, "Block")));
        assert!(m.applies_to_defender());
        assert!(m.is_valid_type("DropGFI") && m.is_valid_type("Fireball"));
    }
}
