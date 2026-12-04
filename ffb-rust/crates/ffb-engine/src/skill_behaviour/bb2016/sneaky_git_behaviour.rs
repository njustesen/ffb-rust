/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.SneakyGitBehaviour, its
/// StepReferee hook: the armour dice (when looked at) and the injury dice decide; no Under
/// Scrutiny, no Biased Referee; the bb2016 ReportReferee. Its StepEjectPlayer hook is carried by
/// bb2016's own StepEjectPlayer, which does not dispatch hooks (R4.3b).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::sneaky_git_behaviour::armour_dice_checked;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::foul::step_referee::StepRefereeHookState;
use crate::step::framework::{StepId, StepOutcome};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct SneakyGitBehaviour;

impl SneakyGitBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SneakyGitRefereeModifier));
        registry.register(SkillId::SneakyGit, sb);
    }
}

pub struct SneakyGitRefereeModifier;

impl StepModifierTrait for SneakyGitRefereeModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Referee }
    fn priority(&self) -> i32 { 0 }

    /// Java bb2016 :78-102.
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepRefereeHookState>().expect("StepRefereeHookState");
        hs.outcome = referee(game, hs);
        false
    }
}

fn referee(game: &mut Game, hs: &StepRefereeHookState) -> Option<StepOutcome> {
    use ffb_model::events::GameEvent;
    let ctx = hs.injury_result_defender.as_ref()?.injury_context().clone();
    let Some(player_id) = game.acting_player.player_id.clone() else { return Some(StepOutcome::next()) };
    let has_sneaky_git = game.player(&player_id).map(|p| p.has_skill(SkillId::SneakyGit)).unwrap_or(false);
    let mut spotted = false;
    if armour_dice_checked(game, has_sneaky_git, ctx.is_armor_broken()) {
        match ctx.get_armor_roll() {
            Some(armor) => spotted = armor[0] == armor[1],
            // JD-002: Java's NullPointerException on a missing armour roll; see the bb2025 class.
            None => {
                if !game.defect_fixes.referee_survives_missing_armour_roll {
                    return Some(StepOutcome::cont());
                }
            }
        }
    }
    if !spotted && ctx.is_armor_broken() {
        if let Some(injury) = ctx.get_injury_roll() {
            spotted = injury[0] == injury[1];
        }
    }
    game.report_list.add(ffb_model::report::bb2016::report_referee::ReportReferee::new(spotted));
    let out = if spotted { StepOutcome::next() } else { StepOutcome::goto(&hs.goto_label_on_end) };
    Some(out.with_event(GameEvent::RefereeSpotsFoul { referee_spots_foul: spotted, under_scrutiny: false }))
}
