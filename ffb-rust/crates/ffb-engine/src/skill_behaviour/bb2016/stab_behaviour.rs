/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.StabBehaviour.
///
/// Gate: `UtilCards.hasSkill(actingPlayer, skill)`; the armour roll is `InjuryTypeStab(false)`;
/// on a broken armour the defender is dropped (`dropPlayer`, which rolls a Ball & Chain victim's
/// injury); the INJURY_RESULT is published and the step jumps to the success label.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_stab::StepStabHookState;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use ffb_model::enums::{ApothecaryMode, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::injury::injuryType::injury_type_stab::InjuryTypeStab;
use crate::step::util_server_injury::handle_injury;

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
        hs.outcome = Some(execute(game, rng, hs));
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

fn execute(game: &mut Game, rng: &mut GameRng, hs: &StepStabHookState) -> StepOutcome {
    let Some((player_id, defender_id)) = stab_parties(game, hs) else { return StepOutcome::next() };
    if !game.player(&player_id).map(|p| p.has_skill(SkillId::Stab)).unwrap_or(false) {
        return StepOutcome::next();
    }
    let defender_coord = game.field_model.player_coordinate(&defender_id)
        .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
    let mut injury_type = InjuryTypeStab::new(false);
    let injury_result = handle_injury(game, rng, &mut injury_type, Some(&player_id), &defender_id,
        defender_coord, None, None, ApothecaryMode::Defender);
    let mut outcome = StepOutcome::goto(&hs.goto_label_on_success);
    if injury_result.injury_context().is_armor_broken() {
        // `UtilServerInjury.dropPlayer(step, defender, DEFENDER)`, which rolls an
        // InjuryTypeBallAndChain injury for a placedProneCausesInjuryRoll victim (slann + Hemlock v
        // goblin + Ripper bb2016 seed 9).
        for param in crate::step::util_server_injury::drop_player_rng(game, rng, &defender_id, false, ApothecaryMode::Defender) {
            outcome = outcome.publish(param);
        }
    }
    outcome.publish(StepParameter::InjuryResult(Box::new(injury_result)))
}
