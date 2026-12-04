/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.BombardierBehaviour.
///
/// Java's `bb2016.BombardierBehaviour` and `bb2020.BombardierBehaviour` are the same class bound to
/// that edition's `Bombardier` skill class (the Java-to-Java diff is the package, the import of the
/// skill class and a removed TODO); Rust has one `SkillId::Bombardier`, so this class is registered
/// for all three editions.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::StepId;
use ffb_model::enums::{PlayerAction, SkillId, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct BombardierBehaviour;

impl BombardierBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BombardierStepModifier));
        registry.register(SkillId::Bombardier, sb);
    }
}

impl Default for BombardierBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct BombardierStepModifier;

impl StepModifierTrait for BombardierStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Bombardier }

    /// Java: BombardierBehaviour.handleExecuteStepHook(StepBombardier step, StepState state). Like
    /// every hook it runs for whoever is acting, Bombardier or not (a bomb catcher's re-throw).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, _step_state: &mut dyn std::any::Any) -> bool {
        let bomb_action = matches!(
            game.acting_player.player_action,
            Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)
        );
        if !game.turn_mode.is_bomb_turn() && bomb_action {
            // `actingPlayer.markSkillUsed(skill)`: the ACTING player's set, a term of hasActed(), so
            // the bomber is retired when EndBomb's re-throw hands the acting slot to the catcher
            // (goblin bb2016 seed 21 k=2).
            if let Some(pid) = game.acting_player.player_id.clone() {
                crate::step::util_server_steps::mark_skill_used(game, &pid, SkillId::Bombardier);
            }
            let is_home = game.acting_player.player_id.as_deref()
                .map(|id| game.team_home.players.iter().any(|p| p.id == id))
                .unwrap_or(false);
            if std::env::var("FFB_BOMB").is_ok() {
                eprintln!("RBOMBARDIER set mode from {:?} is_home={} pid={:?}",
                    game.turn_mode, is_home, game.acting_player.player_id);
            }
            let blitz = game.turn_mode == TurnMode::Blitz;
            let mode = match (is_home, blitz) {
                (true, true) => TurnMode::BombHomeBlitz,
                (true, false) => TurnMode::BombHome,
                (false, true) => TurnMode::BombAwayBlitz,
                (false, false) => TurnMode::BombAway,
            };
            game.set_turn_mode(mode);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        BombardierBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::Bombardier).expect("Bombardier must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(BombardierStepModifier.applies_to(StepId::Bombardier));
        assert!(!BombardierStepModifier.applies_to(StepId::BlockRoll));
    }

    /// Every edition's registry holds the hook (Java registers a BombardierBehaviour in each).
    #[test]
    fn every_edition_registers_the_hook() {
        use ffb_model::enums::Rules;
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            assert!(reg.get(SkillId::Bombardier).is_some(), "{rules:?}");
        }
    }
}
