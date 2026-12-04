/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.WrestleBehaviour.
///
/// Java's StepWrestle only holds the state and calls the hooks: `handleCommandHook` records the
/// attacker's, then the defender's answer; `handleExecuteStepHook` asks the attacker, then the
/// defender, then performs the Wrestle. `bb2020.WrestleBehaviour` is this class without the
/// ball-carrier REVERT_END_TURN (Java bb2025 :85-87); it calls `execute` with that off.
/// `bb2016.WrestleBehaviour` differs more and has its own file.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_wrestle::StepWrestleHookState;
use crate::step::framework::{StepCommandStatus, StepId, StepOutcome, StepParameter};
use ffb_model::enums::{ApothecaryMode, PlayerAction, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;

pub struct WrestleBehaviour;

impl WrestleBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(WrestleStepModifier));
        registry.register(SkillId::Wrestle, sb);
    }
}

impl Default for WrestleBehaviour {
    fn default() -> Self { Self::new() }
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
        hs.outcome = Some(execute(game, rng, hs, true));
        false
    }
}

/// Java `handleCommandHook` (all three editions): the first answer is the attacker's, the second
/// the defender's; EXECUTE_STEP.
pub fn record_answer(step_state: &mut dyn std::any::Any, used: bool) -> StepCommandStatus {
    let hs = step_state.downcast_mut::<StepWrestleHookState>().expect("StepWrestleHookState");
    if hs.using_wrestle_attacker.is_none() {
        hs.using_wrestle_attacker = Some(used);
    } else {
        hs.using_wrestle_defender = Some(used);
    }
    StepCommandStatus::ExecuteStep
}

/// The BB2020 / BB2025 `handleExecuteStepHook`. `revert_end_turn_on_ball`: bb2025's
/// `if (UtilPlayer.hasBall(game, actingPlayer.getPlayer())) publish REVERT_END_TURN` (:85-87).
pub fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepWrestleHookState, revert_end_turn_on_ball: bool) -> StepOutcome {
    let Some(player_id) = game.acting_player.player_id.clone() else { return StepOutcome::next() };

    // askAttackerForWrestleUse: `UtilCards.hasSkill(actingPlayer, skill)`.
    if hs.using_wrestle_attacker.is_none() {
        let can_use = game.player(&player_id).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        if can_use {
            return ask(game, &player_id, false);
        }
        hs.using_wrestle_attacker = Some(false);
    }

    // askDefenderForWrestleUse: hasSkill(defender) && oldDefenderState.hasTacklezones(), unless a
    // blitzer's skill cancels Wrestle (Juggernaut), which is reported.
    if hs.using_wrestle_defender.is_none() {
        let defender_id = game.defender_id.clone();
        let defender_has_skill = defender_id.as_deref()
            .and_then(|id| game.player(id)).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        let defender_can_use = defender_has_skill && hs.old_defender_state.map(|s| s.has_tacklezones()).unwrap_or(false);
        let wrestle_prevented = wrestle_cancelled(game, &player_id, defender_has_skill);
        if hs.using_wrestle_attacker == Some(false) && defender_can_use && !wrestle_prevented {
            if let Some(did) = defender_id {
                return ask(game, &did, true);
            }
        } else {
            if wrestle_prevented {
                let cancelling = game.player(&player_id).and_then(|p|
                    UtilCards::get_skill_cancelling_property_in(p, game.rules, NamedProperties::CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN));
                if let Some(skill_id) = cancelling {
                    game.report_list.add(ReportSkillUse::new(Some(player_id.clone()), skill_id, true, SkillUse::CANCEL_WRESTLE));
                }
            }
            hs.using_wrestle_defender = Some(false);
        }
    }

    // performWrestle
    let using_attacker = hs.using_wrestle_attacker.unwrap_or(false);
    let using_defender = hs.using_wrestle_defender.unwrap_or(false);
    let defender_id = game.defender_id.clone();
    let defender_has_tacklezones = hs.old_defender_state.map(|s| s.has_tacklezones()).unwrap_or(true);
    let mut events = Vec::new();
    if using_attacker || using_defender {
        report_bring_down(game, &player_id, using_attacker, &defender_id, &mut events);
    } else {
        let attacker_has = game.player(&player_id).map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        let defender_has = defender_id.as_deref().and_then(|id| game.player(id))
            .map(|p| p.has_skill(SkillId::Wrestle)).unwrap_or(false);
        if !defender_has_tacklezones && defender_has {
            game.report_list.add(ReportSkillUse::new(defender_id.clone(), SkillId::Wrestle, false, SkillUse::NO_TACKLEZONE));
        } else if attacker_has || defender_has {
            report_declined(game, &player_id, &mut events);
        }
    }
    let revert = revert_end_turn_on_ball && (using_attacker || using_defender) && UtilPlayer::has_ball(game, &player_id);
    let mut out = StepOutcome::next();
    for e in events {
        out = out.with_event(e);
    }
    if revert {
        out = out.publish(StepParameter::RevertEndTurn(true));
    }
    if using_attacker || using_defender {
        out = drop_both(game, rng, &player_id, defender_id.as_deref(), out);
    }
    out
}

/// `wrestlePrevented = actingPlayerIsBlitzing && cancelsSkill(actingPlayer, skill) && hasSkill(defender)`.
pub fn wrestle_cancelled(game: &Game, player_id: &str, defender_has_skill: bool) -> bool {
    game.acting_player.player_action == Some(PlayerAction::Blitz)
        && defender_has_skill
        && game.player(player_id)
            .map(|p| UtilCards::has_skill_to_cancel_property_in(p, game.rules, NamedProperties::CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN))
            .unwrap_or(false)
}

/// `UtilServerDialog.showDialog(new DialogSkillUseParameter(playerId, skill, 0), stopTimer)` and CONTINUE.
pub fn ask(game: &mut Game, player_id: &str, stop_timer: bool) -> StepOutcome {
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                player_id: Some(player_id.to_string()),
                skill: Some(SkillId::Wrestle),
                minimum_roll: 0,
                ..Default::default()
            },
        ),
        stop_timer,
    );
    StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
        player_id: player_id.to_string(),
        skill_id: SkillId::Wrestle as u16,
        skill_name: format!("{:?}", SkillId::Wrestle),
    })
}

/// `ReportSkillUse(attacker or defender, skill, true, BRING_DOWN_OPPONENT)`.
pub fn report_bring_down(game: &mut Game, player_id: &str, attacker: bool, defender_id: &Option<String>, events: &mut Vec<GameEvent>) {
    let who = if attacker { Some(player_id.to_string()) } else { defender_id.clone() };
    if let Some(who) = who {
        game.report_list.add(ReportSkillUse::new(Some(who.clone()), SkillId::Wrestle, true, SkillUse::BRING_DOWN_OPPONENT));
        events.push(GameEvent::SkillUse { player_id: who, skill_id: SkillId::Wrestle as u16, used: true });
    }
}

/// `ReportSkillUse(null, skill, false, null)`: someone had Wrestle and nobody used it.
pub fn report_declined(game: &mut Game, player_id: &str, events: &mut Vec<GameEvent>) {
    game.report_list.add(ReportSkillUse::new_without_skill_use(None, SkillId::Wrestle, false));
    events.push(GameEvent::SkillUse { player_id: player_id.to_string(), skill_id: SkillId::Wrestle as u16, used: false });
}

/// Both players drop (`UtilServerInjury.dropPlayer(..., true)`, defender first, then the acting
/// player; the rng-aware drop rolls a Ball & Chain player's injury inside it), then a Ball & Chain
/// DEFENDER (placedProneCausesInjuryRoll) gets an InjuryTypeBallAndChain roll as INJURY_RESULT.
pub fn drop_both(game: &mut Game, rng: &mut GameRng, player_id: &str, defender_id: Option<&str>, mut out: StepOutcome) -> StepOutcome {
    let mut params = Vec::new();
    if let Some(did) = defender_id {
        params.extend(crate::step::util_server_injury::drop_player_rng(game, rng, did, true, ApothecaryMode::Defender));
    }
    params.extend(crate::step::util_server_injury::drop_player_rng(game, rng, player_id, true, ApothecaryMode::Attacker));
    let mut injury = None;
    if let Some(did) = defender_id {
        let is_bc = game.player(did).map(|p| p.has_skill_property(NamedProperties::PLACED_PRONE_CAUSES_INJURY_ROLL)).unwrap_or(false);
        if is_bc {
            if let Some(coord) = game.field_model.player_coordinate(did) {
                use crate::injury::injuryType::injury_type_ball_and_chain::InjuryTypeBallAndChain;
                let mut it = InjuryTypeBallAndChain::new();
                let result = crate::step::util_server_injury::handle_injury(
                    game, rng, &mut it, Some(player_id), did, coord, None, None, ApothecaryMode::Defender);
                injury = Some(StepParameter::InjuryResult(Box::new(result)));
            }
        }
    }
    for p in params {
        out = out.publish(p);
    }
    if let Some(p) = injury {
        out = out.publish(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        WrestleBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::Wrestle).expect("Wrestle must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(WrestleStepModifier.applies_to(StepId::Wrestle));
    }

    #[test]
    fn each_edition_registers_its_own_class() {
        use ffb_model::enums::Rules;
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::Wrestle).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
