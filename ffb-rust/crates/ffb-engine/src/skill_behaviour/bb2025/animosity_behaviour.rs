/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.AnimosityBehaviour.
///
/// `bb2020.AnimosityBehaviour` is the same class (the Java-to-Java diff is the package and the
/// bound skill class); the edition difference is `game.getMechanic(SKILL).animosityExists`, which
/// Java takes from the edition's factory, as `execute` does here. So this class is registered for
/// bb2020 and bb2025; bb2016's differs and has its own file.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::pass::step_animosity::StepAnimosityHookState;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use ffb_mechanics::mechanics::{is_skill_roll_successful, minimum_roll_animosity};
use ffb_model::enums::{ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::report_animosity_roll::ReportAnimosityRoll;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::bb2020::skill_mechanic::SkillMechanic as Bb2020SkillMechanic;
use ffb_mechanics::bb2025::skill_mechanic::SkillMechanic as Bb2025SkillMechanic;
use ffb_mechanics::skill_mechanic::SkillMechanic as SkillMechanicTrait;
use ffb_model::enums::Rules;

pub struct AnimosityBehaviour;

impl AnimosityBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(AnimosityStepModifier));
        registry.register(SkillId::Animosity, sb);
    }
}

impl Default for AnimosityBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct AnimosityStepModifier;

impl StepModifierTrait for AnimosityStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Animosity }

    fn priority(&self) -> i32 { 0 }

    /// Java: AnimosityBehaviour.handleExecuteStepHook(StepAnimosity step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepAnimosityHookState>().expect("StepAnimosityHookState");
        let out = execute(hs, game, rng);
        hs.outcome = Some(out);
        false
    }
}

/// Java: `AnimosityBehaviour(bb2020/bb2025).handleExecuteStepHook` (identical bodies apart from
/// `SkillMechanic.animosityExists`).
pub fn execute(hs: &mut StepAnimosityHookState, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
    let re_rolled = hs.re_rolled_action.as_deref() == Some("ANIMOSITY");

    let mut do_roll = false;
    if re_rolled {
        if let Some(ref source_str) = hs.re_roll_source.clone() {
            let source = ReRollSource::new(source_str.as_str());
            let thrower_id = game.thrower().map(|t| t.id.clone()).unwrap_or_default();
            if use_reroll(game, &source, &thrower_id, rng) {
                do_roll = true;
            } else {
                game.acting_player.suffering_animosity = true;
            }
        } else {
            game.acting_player.suffering_animosity = true;
        }
    } else {
        let thrower = game.thrower().cloned();
        let catcher = hs.catcher_id.as_deref().and_then(|id| game.player(id).cloned());
        let rules = game.rules;
        do_roll = match (&thrower, &catcher) {
            (Some(t), Some(c)) => match rules {
                Rules::Bb2020 => Bb2020SkillMechanic::new().animosity_exists(t, c),
                _ => {
                    // Keyword.forName resolves at the game's revision: custom keywords from
                    // CUSTOM_KEYWORDS (n302, bb2025 Animosity.java keywords() at 1121).
                    let _at = ffb_model::model::server_revision::LoadingRevision::set(game.server_revision);
                    Bb2025SkillMechanic::new().animosity_exists(t, c)
                }
            },
            _ => false,
        };
    }

    if do_roll {
        let roll = rng.d6();
        let min_roll = minimum_roll_animosity();
        let successful = is_skill_roll_successful(roll, min_roll);
        let thrower_id = game.thrower().map(|t| t.id.clone()).unwrap_or_default();
        // Java :58 `actingPlayer.markSkillUsed(skill)` and :71 `ReportAnimosityRoll(actingPlayer.
        // getPlayerId(), ...)`: the ACTING player, not the thrower. The two differ on a Dump-Off,
        // where the blocked defender throws during the blocker's activation (bc RED s1292054,
        // cert30: Java's acting blocker held Animosity used, Rust's did not).
        let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
        if !acting_id.is_empty() {
            crate::step::util_server_steps::mark_skill_used(game, &acting_id, SkillId::Animosity);
        }
        let event = GameEvent::AnimosityRoll { player_id: acting_id.clone(), roll, success: successful };

        // Java: `reRolled = (ANIMOSITY == getReRolledAction()) && (getReRollSource() != null)`,
        // evaluated before this call's own reroll-offer mutates those fields for the next call.
        let reported_rerolled = re_rolled && hs.re_roll_source.is_some();
        // Java: `step.getResult().addReport(new ReportAnimosityRoll(actingPlayer.getPlayerId(),
        //         successful, roll, minimumRoll, reRolled, null))`
        game.report_list.add(ReportAnimosityRoll::new(
            Some(acting_id),
            successful,
            roll,
            min_roll,
            reported_rerolled,
            Vec::new(),
        ));

        if successful {
            game.acting_player.suffering_animosity = false;
        } else if !re_rolled {
            // Java :64-65 `askForReRollIfAvailable(gameState, thrower, ANIMOSITY, minimumRoll,
            // false)`: the PLAYER overload, for the thrower.
            let thrower = (!thrower_id.is_empty()).then_some(thrower_id.as_str());
            if let Some(prompt) = ask_for_reroll_if_available_for(game, thrower, "ANIMOSITY", min_roll, false) {
                hs.re_rolled_action = Some("ANIMOSITY".into());
                hs.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_event(event).with_prompt(prompt);
            }
            game.acting_player.suffering_animosity = true;
        } else {
            game.acting_player.suffering_animosity = true;
        }

        if game.acting_player.suffering_animosity {
            StepOutcome::goto(&hs.goto_label_on_failure).with_event(event)
        } else {
            StepOutcome::next().with_event(event)
        }
    } else if game.acting_player.suffering_animosity {
        StepOutcome::goto(&hs.goto_label_on_failure)
    } else {
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editions_register_their_classes() {
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2025::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Animosity).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
