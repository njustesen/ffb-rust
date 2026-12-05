/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.LeapBehaviour, the bb2016
/// StepJump modifier: the Leap roll (old `7 - AG` scale, the player's own jump modifiers), its
/// team re-roll, and the skill marked used on success or failure.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::move_::step_jump::{StepJumpHookState, StepJumpState};
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::enums::ReRollSource;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_jump_roll::ReportJumpRoll;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::SteadyFootingContext;
use crate::step::framework::StepOutcome;
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::bb2016::jump_mechanic::JumpMechanic;
use ffb_mechanics::jump_mechanic::JumpMechanic as JumpMechanicTrait;
use ffb_mechanics::mechanics::minimum_roll_base_bb2016;
use ffb_mechanics::modifiers::jump_modifier_factory::JumpModifierFactory;
use ffb_mechanics::modifiers::jump_context::JumpContext;
use ffb_model::types::FieldCoordinate;

pub struct LeapBehaviour;

impl LeapBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(LeapStepModifier));
        registry.register(SkillId::Leap, sb);
    }
}

impl Default for LeapBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct LeapStepModifier;

impl StepModifierTrait for LeapStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Jump }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleExecuteStepHook(StepJump step, StepJump.StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepJumpHookState>().expect("StepJumpHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepJumpState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: doLeap = actingPlayer.isJumping() && mechanic.canStillJump(game, actingPlayer)
        let mechanic = JumpMechanic::new();
        let do_leap = game.acting_player.jumping
            && mechanic.can_still_jump(game, &game.acting_player.clone());

        if !do_leap {
            return StepOutcome::next();
        }

        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "JUMP").unwrap_or(false);

        if already_rerolled {
            let pid = game.acting_player.player_id.as_deref().unwrap_or("").to_owned();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &pid, rng))
                .unwrap_or(false);
            if !consumed {
                // Java (LeapBehaviour.handleExecuteStepHook): reRollSource == null || !useReRoll(...)
                // → publish INJURY_TYPE + GOTO_LABEL, doLeap = false. Crucially, this branch does
                // NOT call actingPlayer.setJumping(false) — only the leap() SUCCESS/FAILURE branch
                // does. So `jumping` remains true here, unlike the dice-roll-failure path below.
                return self.fail_without_clearing_jumping(game);
            }
            // Java NEVER clears `roll` when it OFFERS a re-roll: `doRoll` is `reRolled || ...`,
            // so a fresh die is drawn only once a re-roll has actually been CONSUMED. Zeroing it
            // at the offer made a DECLINED offer reach the failure path with `roll == 0`, and the
            // `roll > 1` test there is what decides whether a failed leaper lands on the target
            // square or is put back where he started
            // (`updatePlayerAndBallPosition(player, moveStart)`). Declining a jump re-roll
            // therefore teleported the faller back onto his own square - slann bb2025 seed 22,
            // where Java stunned him at (12,4) and Rust at (13,2).
            self.roll = 0;
        }

        if self.roll == 0 {
            self.roll = rng.d6();
        }

        let player_id = game.acting_player.player_id.clone();
        // agility_with_modifiers() == agility in current model.
        let agility = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.agility_with_modifiers())
            .unwrap_or(3);
        // Java `LeapBehaviour.leap`:
        //   Set<JumpModifier> jumpModifiers =
        //       modifierFactory.findModifiers(new JumpContext(game, player, null, null));
        //   int minimumRoll = mechanic.minimumRollJump(player, jumpModifiers);
        //
        // BB2016's `JumpModifierCollection` really is empty and its factory answers `false` to
        // `isAffectedByTackleZones`, which is what the old `&[]` was reasoning from — but
        // `super.findModifiers` still contributes the player's OWN registered modifiers, and
        // `bb2016.VeryLongLegs` registers `JumpModifier("Very Long Legs", -1, REGULAR)`. So a
        // Very-Long-Legs leaper jumps on one better than its bare agility, and Rust rolled it
        // one worse. Every BB2016 Leap carrier that has the mutation is affected: slann,
        // slann_fumbbl and goblin all field both on the same player.
        //
        // The second half of the same line: `mechanic` here is the BB2016 `AgilityMechanic`, whose
        // `minimumRollJump` is `max(2, getAgilityRollBase(ag) + modifiers)` on the old `7 - AG`
        // scale -- not the BB2020+ `ag + modifiers`. This called `minimum_roll_jump`, which IS the
        // BB2020 formula. The two errors CANCELLED for the only players who could reach this code
        // (AG3 leapers WITH Very Long Legs: 7-3-1 == 3 == 3+0), so fixing either one alone makes
        // the step wrong; they are one fix.
        let (modifier_total, modifier_names): (i32, Vec<String>) = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| {
                let ctx = JumpContext::new(game, p, FieldCoordinate::new(0, 0), FieldCoordinate::new(0, 0));
                let mods = JumpModifierFactory::for_rules(game.rules).find_skill_modifiers(&ctx, 0, 0);
                (mods.iter().map(|m| m.get_modifier()).sum(),
                 mods.iter().map(|m| m.get_name().to_string()).collect())
            })
            .unwrap_or((0, Vec::new()));
        let minimum_roll = minimum_roll_base_bb2016(agility, modifier_total);
        let successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Java (LeapBehaviour): step.getResult().addReport(new ReportJumpRoll(actingPlayer.getPlayerId(),
        //         successful, roll, minimumRoll, reRolled, jumpModifiers.toArray(...)))
        let re_rolled = self.re_roll_state.re_rolled_action.as_ref().map(|a| a.name == "JUMP").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();
        game.report_list.add(ReportJumpRoll::new(
            game.acting_player.player_id.clone(),
            successful,
            self.roll,
            minimum_roll,
            re_rolled,
            // Java: `jumpModifiers.toArray(...)` — the report names Very Long Legs (slann bb2016
            // seed 3); Rust computed the set for the minimum but reported an empty list.
            modifier_names,
        ));

        // `GameEvent::JumpRoll` had no producer anywhere in the engine (BACKLOG E12), so
        // `jumpRoll` would have stayed 0 in every coverage harvest even with the agent declaring
        // jumps. Emitted on `StepMoveDodge`'s rule: one event per RESOLVED roll.
        let roll_event = ffb_model::events::GameEvent::JumpRoll {
            player_id: player_id.clone().unwrap_or_default(),
            target: minimum_roll,
            roll: self.roll,
            success: successful,
        };

        if successful {
            game.acting_player.jumping = false;
            mark_leap_used(game);
            return StepOutcome::next()
                .publish(StepParameter::Jumped(true))
                .with_event(roll_event);
        }

        // Try re-roll on first failure
        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("JUMP"));

            // TRR offer (no skill re-roll for JUMP in BB2016)
            if let Some(prompt) = ask_for_reroll_if_available(game, "JUMP", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
            }
        }

        self.handle_failure(game).with_event(roll_event)
    }

    pub(crate) fn handle_failure(&mut self, game: &mut Game) -> StepOutcome {
        game.acting_player.jumping = false;
        mark_leap_used(game);
        self.fail_without_clearing_jumping(game)
    }

    /// Java (LeapBehaviour.handleExecuteStepHook): the `reRollSource == null || !useReRoll(...)`
    /// branch publishes INJURY_TYPE and GOTOs the failure label but does NOT reset
    /// `actingPlayer.setJumping(false)` — unlike the leap() FAILURE branch.
    pub(crate) fn fail_without_clearing_jumping(&mut self, _game: &mut Game) -> StepOutcome {
        // Java bb2016 LeapBehaviour: publishParameter(INJURY_TYPE, new InjuryTypeDropJump()).
        // bb2016 has no Steady Footing — its StepFallDown reads INJURY_TYPE only, so the
        // SteadyFootingContext left it on its default dropGfi (slann_fumbbl_vs_necromantic bb2016
        // seed 2) — the same fix the bb2016 dodge got. The context stays published for any
        // shared consumer that reads it; the injury name is what StepFallDown uses.
        let ctx = SteadyFootingContext::from_injury_type_name("InjuryTypeDropJump".into());
        let label = self.goto_label_on_failure.clone();
        StepOutcome::goto(&label)
            .publish(StepParameter::SteadyFootingContext(Box::new(ctx)))
            .publish(StepParameter::InjuryTypeName("InjuryTypeDropJump".into()))
    }
}

/// Java `LeapBehaviour`: BOTH the SUCCESS and the FAILURE arm of `leap(step)` run
/// `actingPlayer.markSkillUsed(skill)` right after `setJumping(false)`.
///
/// That mark is the whole of BB2016's once-per-activation rule — `JumpMechanic.canStillJump` is
/// `UtilCards.hasUnusedSkillWithProperty(actingPlayer, canLeap)`, and it is read again by
/// `updateMoveSquares` on every following move square. Without it a BB2016 leaper could jump
/// every square of its move. It was missing here because nothing in this harness had ever
/// DECLARED a jump (BACKLOG E12), so the rule had never been exercised.
pub(crate) fn mark_leap_used(game: &mut Game) {
    use ffb_model::model::property::named_properties::NamedProperties;
    let Some(pid) = game.acting_player.player_id.clone() else { return };
    let leaps: Vec<ffb_model::enums::SkillId> = match game.player(&pid) {
        Some(p) => p
            .all_skill_ids()
            .filter(|id| id.properties().contains(&NamedProperties::CAN_LEAP))
            .collect(),
        None => return,
    };
    for skill in leaps {
        crate::step::util_server_steps::mark_skill_used(game, &pid, skill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bb2016_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::Leap).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::leap_behaviour::"), "{name}");
    }
}
