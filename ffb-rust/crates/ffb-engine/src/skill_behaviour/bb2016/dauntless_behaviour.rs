/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.DauntlessBehaviour, its
/// StepDauntless modifier. Unlike the bb2020 / bb2025 class: the defender's strength gains the
/// multi-block modifier on a MULTIPLE_BLOCK, any lower strength qualifies (no +6 limit), only Stab
/// and makesStrengthTestObsolete skip it, there is no Blind Rage re-roll and no Indomitable, a
/// success marks Dauntless used, and a failure always asks for a re-roll.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dauntless::StepDauntlessHookState;
use crate::step::framework::{StepAction, StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::mechanics::minimum_roll_dauntless;
use ffb_model::enums::{PlayerAction, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::report_dauntless_roll::ReportDauntlessRoll;
use ffb_model::util::rng::GameRng;

pub struct DauntlessBehaviour;

impl DauntlessBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DauntlessStepModifier));
        registry.register(SkillId::Dauntless, sb);
    }
}

impl Default for DauntlessBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: `new StepModifier<StepDauntless, StepDauntless.StepState>()` (default priority).
pub struct DauntlessStepModifier;

impl StepModifierTrait for DauntlessStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Dauntless }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleExecuteStepHook(StepDauntless step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDauntlessHookState>().expect("StepDauntlessHookState");
        hs.outcome = Some(execute(game, rng, hs));
        false
    }
}

fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepDauntlessHookState) -> StepOutcome {
    let st = &mut hs.state;
    let mut outcome = StepOutcome::next();
    let Some(player_id) = game.acting_player.player_id.clone() else { return outcome };
    let mut do_next_step = true;
    // Java: int defenderStrength = game.getDefender().getStrengthWithModifiers();
    let mut defender_strength = game.defender_id.as_ref()
        .and_then(|id| game.player(id))
        .map(|p| p.strength_with_modifiers())
        .unwrap_or(3);
    if game.acting_player.player_action == Some(PlayerAction::MultipleBlock) {
        defender_strength += crate::mechanic::roll_mechanic_for(game.rules).multi_block_defender_modifier();
    }
    // Java: actingPlayer.getStrength() -- raw strength, as the bb2020 / bb2025 class reads it.
    let attacker_strength = game.player(&player_id).map(|p| p.strength).unwrap_or(3);
    let less_strength_than_defender = attacker_strength < defender_strength;
    let uses_special_blocking_rules = game.player(&player_id)
        .is_some_and(|p| p.has_skill_property(NamedProperties::MAKES_STRENGTH_TEST_OBSOLETE));
    // Java: UtilCards.hasSkill(actingPlayer, skill) (UtilCards :61-66 -> :21-27) -- the player HAS
    // the skill, used or not (`hasUnusedSkill` is the other method). The successful roll's
    // `markSkillUsed` does not stop the Frenzy second block from rolling again; Rust skipped it
    // (R3.4, skaven v dwarf bb2016 seed 1004202: Java's second dauntlessRoll, Rust's none).
    let has_dauntless = game.player(&player_id).is_some_and(|p| p.has_skill(SkillId::Dauntless));

    if has_dauntless && less_strength_than_defender && !st.using_stab && !uses_special_blocking_rules {
        let mut do_dauntless = true;
        if st.re_rolled_action.as_deref() == Some("DAUNTLESS") {
            let used = st.re_roll_source.clone()
                .is_some_and(|source| use_reroll(game, &ReRollSource::new(source.as_str()), &player_id, rng));
            if !used {
                do_dauntless = false;
            }
        }
        if do_dauntless {
            let dauntless_roll = rng.d6();
            let minimum_roll = minimum_roll_dauntless(attacker_strength, defender_strength);
            let successful = dauntless_roll >= minimum_roll;
            let re_rolled = st.re_rolled_action.as_deref() == Some("DAUNTLESS") && st.re_roll_source.is_some();
            game.report_list.add(ReportDauntlessRoll::new(
                Some(player_id.clone()), successful, dauntless_roll, minimum_roll, re_rolled, defender_strength, None,
            ));
            outcome = outcome.with_event(GameEvent::DauntlessRoll {
                player_id: player_id.clone(),
                roll: dauntless_roll,
                success: successful,
            });
            if successful {
                // Java: actingPlayer.markSkillUsed(skill)
                crate::step::util_server_steps::mark_skill_used(game, &player_id, SkillId::Dauntless);
                outcome = outcome.publish(StepParameter::SuccessfulDauntless(true));
            } else if let Some(prompt) = ask_for_reroll_if_available(game, "DAUNTLESS", minimum_roll, false) {
                st.re_rolled_action = Some("DAUNTLESS".into());
                st.re_roll_source = Some("TRR".into());
                do_next_step = false;
                outcome = outcome.with_prompt(prompt);
            }
        }
    }
    outcome.action = if do_next_step { StepAction::NextStep } else { StepAction::Continue };
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::action::block::step_dauntless::StepDauntless;
    use crate::step::framework::{test_team, Step};
    use ffb_model::enums::Rules;
    use ffb_model::model::skill_def::SkillWithValue;

    fn game(attacker_st: i32, defender_st: i32, action: PlayerAction) -> Game {
        use ffb_model::model::player::Player;
        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: "att".into(), nr: 1, movement: 6, strength: attacker_st, agility: 3, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Dauntless, value: None }],
            ..Default::default()
        });
        let mut away = test_team("away", 0);
        away.players.push(Player {
            id: "def".into(), nr: 2, movement: 6, strength: defender_st, agility: 3, armour: 8,
            ..Default::default()
        });
        let mut g = Game::new(home, away, Rules::Bb2016);
        g.home_playing = true;
        g.acting_player.set_player("att".into(), action);
        g.defender_id = Some("def".into());
        g
    }

    fn seed_for_d6(target: i32) -> u64 {
        (0u64..10_000).find(|s| GameRng::new(*s).d6() == target).expect("seed")
    }

    #[test]
    fn bb2016_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(Rules::Bb2016);
        let name = reg.get(SkillId::Dauntless).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::dauntless_behaviour::"), "{name}");
    }

    /// Java bb2016 DauntlessBehaviour:50-56: any lower strength rolls (no +6 limit: 2 v 9 rolls
    /// for a 6+; the bb2020 / bb2025 class skips it).
    #[test]
    fn a_strength_gap_of_seven_still_rolls() {
        let mut g = game(2, 9, PlayerAction::Block);
        let mut rng = GameRng::new(seed_for_d6(6));
        let out = StepDauntless::new().start(&mut g, &mut rng);
        assert_eq!(rng.call_count, 1);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(true))));
    }

    /// Java bb2016 DauntlessBehaviour:47-50: on a MULTIPLE_BLOCK the defender's strength gains
    /// RollMechanic.multiBlockDefenderModifier() (+2 in bb2016): 3 v 3 rolls, needing 3+.
    #[test]
    fn a_multiple_block_adds_the_defender_modifier() {
        let mut g = game(3, 3, PlayerAction::Block);
        let mut rng = GameRng::new(0);
        StepDauntless::new().start(&mut g, &mut rng);
        assert_eq!(rng.call_count, 0, "equal strength on a block: no roll");
        let mut g = game(3, 3, PlayerAction::MultipleBlock);
        let mut rng = GameRng::new(0);
        StepDauntless::new().start(&mut g, &mut rng);
        assert_eq!(rng.call_count, 1, "the multi-block defender is 5");
        let json = g.report_list.get_reports()[0].to_json().expect("json");
        assert_eq!(json["minimumRoll"], serde_json::json!(minimum_roll_dauntless(3, 5)));
    }

    /// Java bb2016 DauntlessBehaviour:71-73: a success marks Dauntless used.
    #[test]
    fn a_success_marks_dauntless_used() {
        let mut g = game(2, 4, PlayerAction::Block);
        StepDauntless::new().start(&mut g, &mut GameRng::new(seed_for_d6(6)));
        assert!(crate::step::util_server_steps::acting_skill_used(&g, "att", SkillId::Dauntless));
    }

    /// Java bb2016 DauntlessBehaviour:54 `UtilCards.hasSkill(actingPlayer, skill)` ignores usage,
    /// so the Frenzy second block (a fresh StepDauntless, Dauntless already marked used) rolls
    /// again.
    #[test]
    fn a_used_dauntless_still_rolls_on_the_second_block() {
        let mut g = game(2, 4, PlayerAction::Block);
        StepDauntless::new().start(&mut g, &mut GameRng::new(seed_for_d6(6)));
        assert!(crate::step::util_server_steps::acting_skill_used(&g, "att", SkillId::Dauntless));
        let mut rng = GameRng::new(seed_for_d6(6));
        StepDauntless::new().start(&mut g, &mut rng);
        assert_eq!(rng.call_count, 1, "the second block rolls Dauntless again");
    }
}
