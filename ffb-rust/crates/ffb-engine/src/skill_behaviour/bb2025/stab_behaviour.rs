/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.StabBehaviour.
///
/// Gate: `hasUnusedSkillWithProperty(actingPlayer, canPerformArmourRollInsteadOfBlock)`; the
/// armour roll is `InjuryTypeStabForSpp` when the attacker has `grantsSppFromSpecialActionsCas`,
/// else `InjuryTypeStab(true)`; a DropPlayerContext (label, requiresArmourBreak) is published and
/// the step goes on (NEXT_STEP). `bb2020.StabBehaviour` is the same without the SPP choice.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_stab::StepStabHookState;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use ffb_model::enums::{ApothecaryMode, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::drop_player_context::DropPlayerContext;
use crate::injury::injuryType::injury_type_stab::InjuryTypeStab;
use crate::injury::injuryType::injury_type_stab_for_spp::InjuryTypeStabForSpp;
use crate::step::util_server_injury::handle_injury;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::util_cards::UtilCards;

pub struct StabBehaviour;

impl StabBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(StabStepModifier));
        registry.register(SkillId::Stab, sb);
    }
}

impl Default for StabBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct StabStepModifier;

impl StepModifierTrait for StabStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Stab }

    fn priority(&self) -> i32 { 0 }

    /// Java: StabBehaviour.handleExecuteStepHook(StepStab step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepStabHookState>().expect("StepStabHookState");
        hs.outcome = Some(execute(game, rng, hs, true));
        false
    }
}

/// `(state.usingStab != null) && state.usingStab`, with the acting player and the defender.
fn stab_parties(game: &Game, hs: &StepStabHookState) -> Option<(String, String)> {
    if hs.using_stab != Some(true) {
        return None;
    }
    Some((game.acting_player.player_id.clone()?, game.defender_id.clone()?))
}

/// The bb2020 / bb2025 hook body. `grants_spp_check`: bb2025's InjuryTypeStabForSpp choice.
pub fn execute(game: &mut Game, rng: &mut GameRng, hs: &StepStabHookState, grants_spp_check: bool) -> StepOutcome {
    let Some((player_id, defender_id)) = stab_parties(game, hs) else { return StepOutcome::next() };
    let has_property = game.player(&player_id)
        .map(|p| UtilCards::has_unused_skill_with_property(p, NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK))
        .unwrap_or(false);
    if !has_property {
        return StepOutcome::next();
    }
    // Java StabBehaviour:44-45: STAB once the stab is on.
    game.step_sound = Some(ffb_model::model::SoundId::STAB);
    let defender_coord = game.field_model.player_coordinate(&defender_id)
        .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
    let grants_spp = grants_spp_check
        && game.player(&player_id)
            .map(|p| UtilCards::has_skill_with_property(p, NamedProperties::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS))
            .unwrap_or(false);
    let injury_result = if grants_spp {
        let mut injury_type = InjuryTypeStabForSpp::new(true);
        handle_injury(game, rng, &mut injury_type, Some(&player_id), &defender_id, defender_coord, None, None, ApothecaryMode::Defender)
    } else {
        let mut injury_type = InjuryTypeStab::new(true);
        handle_injury(game, rng, &mut injury_type, Some(&player_id), &defender_id, defender_coord, None, None, ApothecaryMode::Defender)
    };
    // `new DropPlayerContext(injuryResultDefender, false, true, state.goToLabelOnSuccess,
    //  game.getDefenderId(), ApothecaryMode.DEFENDER, true)`
    let mut dpc = DropPlayerContext::with_injury(injury_result, defender_id.clone(), ApothecaryMode::Defender, true);
    dpc.label = Some(hs.goto_label_on_success.clone());
    dpc.requires_armour_break = true;
    StepOutcome::next().publish(StepParameter::DropPlayerContext(Box::new(dpc)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_edition_registers_its_own_class() {
        use ffb_model::enums::Rules;
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Stab).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
