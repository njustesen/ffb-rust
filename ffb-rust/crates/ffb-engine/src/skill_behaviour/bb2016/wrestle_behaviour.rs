/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.WrestleBehaviour.
///
/// Against bb2020 / bb2025: the attacker may not use Wrestle while ROOTED (live state); the
/// defender needs Wrestle and not to be rooted (live state, not `oldDefenderState`); a blitzer's
/// cancelling skill (Juggernaut) suppresses the defender's offer silently (no CANCEL_WRESTLE
/// report); the decline has no NO_TACKLEZONE report; no REVERT_END_TURN.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::bb2025::wrestle_behaviour::{ask, drop_both, record_answer, report_bring_down, report_declined, wrestle_cancelled};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_wrestle::StepWrestleHookState;
use crate::step::framework::{StepCommandStatus, StepId, StepOutcome};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct WrestleBehaviour;

impl WrestleBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(WrestleStepModifier));
        registry.register(SkillId::Wrestle, sb);
    }
}

pub struct WrestleStepModifier;

impl StepModifierTrait for WrestleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Wrestle }

    fn priority(&self) -> i32 { 0 }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill: SkillId, used: bool) -> StepCommandStatus {
        record_answer(step_state, used)
    }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepWrestleHookState>().expect("StepWrestleHookState");
        hs.outcome = Some(execute(game, rng, hs));
        false
    }
}

fn rooted(game: &Game, player_id: &str) -> bool {
    game.field_model.player_state(player_id).map(|s| s.is_rooted()).unwrap_or(false)
}

/// Java bb2016 `handleExecuteStepHook`.
fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepWrestleHookState) -> StepOutcome {
    let Some(player_id) = game.acting_player.player_id.clone() else { return StepOutcome::next() };

    // askAttackerForWrestleUse: hasSkill(actingPlayer, skill) && !attackerState.isRooted().
    if hs.using_wrestle_attacker.is_none() {
        let can_use = game.player(&player_id).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false)
            && !rooted(game, &player_id);
        if can_use {
            return ask(game, &player_id, false);
        }
        hs.using_wrestle_attacker = Some(false);
    }

    // askDefenderForWrestleUse: hasSkill(defender) && !defenderState.isRooted(), and no offer
    // when `actingPlayerIsBlitzing && cancelsSkill(actingPlayer, skill)`.
    if hs.using_wrestle_defender.is_none() {
        let defender_id = game.defender_id.clone();
        let defender_has_skill = defender_id.as_deref()
            .and_then(|id| game.player(id)).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        let defender_can_use = defender_has_skill && defender_id.as_deref().map(|id| !rooted(game, id)).unwrap_or(false);
        if hs.using_wrestle_attacker == Some(false) && defender_can_use
            && !wrestle_cancelled(game, &player_id, defender_has_skill)
        {
            if let Some(did) = defender_id {
                return ask(game, &did, true);
            }
        } else {
            hs.using_wrestle_defender = Some(false);
        }
    }

    // performWrestle
    let using_attacker = hs.using_wrestle_attacker.unwrap_or(false);
    let using_defender = hs.using_wrestle_defender.unwrap_or(false);
    let defender_id = game.defender_id.clone();
    let mut events = Vec::new();
    if using_attacker || using_defender {
        report_bring_down(game, &player_id, using_attacker, &defender_id, &mut events);
    } else {
        let attacker_has = game.player(&player_id).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        let defender_has = defender_id.as_deref().and_then(|id| game.player(id))
            .map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        if attacker_has || defender_has {
            report_declined(game, &player_id, &mut events);
        }
    }
    let mut out = StepOutcome::next();
    for e in events {
        out = out.with_event(e);
    }
    if using_attacker || using_defender {
        out = drop_both(game, rng, &player_id, defender_id.as_deref(), out);
    }
    out
}
