/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.SneakyGitBehaviour.
///
/// The bb2025 class with two referee differences (Java bb2020 :97, :104): an armour double is
/// never spotted on a Sneaky Git fouler, and Under Scrutiny spots the foul whether or not the
/// armour broke. The StepEjectPlayer hook is the same as bb2025's.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::sneaky_git_behaviour::{referee, RefereeRules, SneakyGitEjectPlayerModifier};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::foul::step_referee::StepRefereeHookState;
use crate::step::framework::StepId;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct SneakyGitBehaviour;

impl SneakyGitBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SneakyGitEjectPlayerModifier));
        sb.register_step_modifier(Box::new(SneakyGitRefereeModifier));
        registry.register(SkillId::SneakyGit, sb);
    }
}

pub struct SneakyGitRefereeModifier;

impl StepModifierTrait for SneakyGitRefereeModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Referee }
    fn priority(&self) -> i32 { 0 }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepRefereeHookState>().expect("StepRefereeHookState");
        hs.outcome = referee(game, rng, hs, RefereeRules::BB2020);
        false
    }
}
