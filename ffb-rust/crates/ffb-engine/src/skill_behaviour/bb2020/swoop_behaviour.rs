/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.SwoopBehaviour, the hook of
/// the mixed StepSwoop: the chosen square only picks the TEMPLATE direction, the deflection is a
/// throw-in direction roll against it, published as DIRECTION for the scatter steps.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::mixed::ttm::step_swoop::{StepSwoopHookState, StepSwoopState};
use ffb_mechanics::throw_in_mechanic::ThrowInMechanic as _;
use ffb_model::enums::{Direction, SkillId};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;

pub struct SwoopBehaviour;

impl SwoopBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SwoopStepModifier));
        registry.register(SkillId::Swoop, sb);
    }
}

impl Default for SwoopBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct SwoopStepModifier;

impl StepModifierTrait for SwoopStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Swoop }

    fn priority(&self) -> i32 { 0 }

    /// Java: SwoopBehaviour.handleExecuteStepHook(StepSwoop step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepSwoopHookState>().expect("StepSwoopHookState");
        hs.outcome = execute(game, rng, &mut hs.state);
        false
    }
}

/// Java: the throw-in direction roll interpreted against the template the chosen square gives.
pub(crate) fn roll_swoop_direction(game: &Game, rng: &mut GameRng, from: FieldCoordinate, to: FieldCoordinate) -> (Direction, i32) {
    // Java: int scatterRoll = getDiceRoller().rollThrowInDirection();
    let roll = rng.d6();
    let template = if from.x < to.x {
        Direction::East
    } else if from.x > to.x {
        Direction::West
    } else if from.y < to.y {
        Direction::South
    } else {
        Direction::North
    };
    // Java: game.getMechanic(Mechanic.Type.THROW_IN).interpretThrowInDirectionRoll(template, roll)
    let direction = match game.rules {
        ffb_model::enums::Rules::Bb2016 => ffb_mechanics::bb2016::throw_in_mechanic::ThrowInMechanic::new()
            .interpret_throw_in_direction_roll_with_template(template, roll),
        _ => ffb_mechanics::bb2020::throw_in_mechanic::ThrowInMechanic::new()
            .interpret_throw_in_direction_roll_with_template(template, roll),
    };
    (direction, roll)
}

/// Java: handleExecuteStepHook.
fn execute(game: &mut Game, rng: &mut GameRng, state: &mut StepSwoopState) -> Option<StepOutcome> {
    // Java: Player<?> swoopingPlayer = actingPlayer.getPlayer();
    let swooping_id = game.acting_player.player_id.clone()?;
    let has_property = game.player(&swooping_id)
        .is_some_and(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION));
    if !has_property {
        return None;
    }
    // Java: state.coordinateFrom = fieldModel.getPlayerCoordinate(swoopingPlayer);
    let from = game.field_model.player_coordinate(&swooping_id)?;
    state.coordinate_from = Some(from);
    let to = state.coordinate_to?;
    let (direction, _roll) = roll_swoop_direction(game, rng, from, to);
    Some(StepOutcome::next().publish(StepParameter::Direction(direction)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(Rules::Bb2020);
        let name = reg.get(SkillId::Swoop).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2020::swoop_behaviour::"), "{name}");
    }
}
