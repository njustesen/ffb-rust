/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.TakeRootBehaviour.
///
/// Its StepTakeRoot hook (moved from bb2020's StepTakeRoot: no `startedStanding` condition, a
/// prone player standing up still rolls) and its StepPushback hook (a rooted defender is not
/// pushed; the shared modifier carries the bb2020 / bb2025 difference in what it publishes).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::framework::{StepId, StepOutcome};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::step::bb2020::shared::step_take_root::{cancel_take_root_player_action, StepTakeRootHookState, TakeRootStatus};
use ffb_mechanics::mechanics::{is_skill_roll_successful, minimum_roll_confusion};
#[allow(unused_imports)]
use ffb_model::enums::{PS_STANDING, ReRollSource, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

pub struct TakeRootBehaviour;

impl TakeRootBehaviour {
    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(TakeRootStepModifier));
        sb.register_step_modifier(Box::new(crate::skill_behaviour::bb2025::take_root_behaviour::TakeRootPushbackStepModifier));
        registry.register(SkillId::TakeRoot, sb);
    }
}

pub struct TakeRootStepModifier;

impl StepModifierTrait for TakeRootStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::TakeRoot }

    fn priority(&self) -> i32 { 0 }

    /// Java: TakeRootBehaviour.handleExecuteStepHook(StepTakeRoot step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state
            .downcast_mut::<StepTakeRootHookState>()
            .expect("TakeRootStepModifier: step_state must be StepTakeRootHookState");
        hs.outcome = Some(execute(game, rng, hs));
        false
    }
}

fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepTakeRootHookState) -> StepOutcome {
        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // BB2016 ONLY. `bb2016.StepTakeRoot.executeStep` recovers the acting player's tacklezones
        // before running the hooks:
        //   `PlayerState playerState = ...getPlayerState(actingPlayer.getPlayer()).recoverTacklezones();
        //    game.getFieldModel().setPlayerState(actingPlayer.getPlayer(), playerState);`
        // Neither `bb2020.shared.StepTakeRoot` nor `bb2025.shared.StepTakeRoot` has that line.
        // (This is the bb2020 class: no tacklezone recovery here.)

        // Java: actingPlayer.getOldPlayerState().getBase() == PlayerState.STANDING. Read it from the
        // ActingPlayer (captured at activation in change_player_action), falling back to the
        // step-parameter copy, then the conservative STANDING default. A prone Treeman blitzing has
        // old_player_state=PRONE → started_standing=false → NO Take Root roll (matching Java; wood_elf
        // seed 1 i=49: Rust was defaulting to STANDING and rolling Take Root twice, shifting block dice).
        // `startedStanding` is a **BB2025-ONLY** condition. Java's three TakeRootBehaviours differ:
        //   bb2025: `if (startedStanding && !playerState.isRooted())`
        //   bb2020: `if (!playerState.isRooted())`
        //   bb2016: `if (!playerState.isRooted())`
        // So in bb2016/bb2020 a PRONE player standing up STILL rolls Take Root. Applying the bb2025
        // condition to every edition silently dropped that d6 for a prone bb2016 Treeman (wood_elf
        // bb2016 seed 1 step 46: Java rolls Take Root then the stand-up d6; Rust rolled only the
        // stand-up, shifting every later die in the game).
        // Java bb2020 TakeRootBehaviour: `if (!playerState.isRooted())`, no startedStanding term.
        let started_standing = true;

        let is_rooted = game.field_model.player_state(&player_id)
            .map(|s| s.is_rooted())
            .unwrap_or(false);

        if !started_standing || is_rooted {
            // Java: hook returns false → executeStep falls through to NEXT_STEP
            return StepOutcome::next();
        }

        // Java: if (reRolledAction == step.getReRolledAction()) { if (source == null || !useReRoll) cancel }
        //       else { doRoll = hasUnusedSkill(actingPlayer, TakeRoot) }
        let mut do_roll;
        if hs.re_rolled_action.as_deref() == Some("TAKE_ROOT") {
            if let Some(ref source_name) = hs.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if use_reroll(game, &source, &player_id, rng) {
                    do_roll = true;
                } else {
                    hs.status = TakeRootStatus::Success;
                    return cancel_take_root_player_action(game, &player_id);
                }
            } else {
                // Player declined — cancel
                hs.status = TakeRootStatus::Success;
                return cancel_take_root_player_action(game, &player_id);
            }
        } else {
            // Java (ALL editions): `doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill)` — the
            // ACTING PLAYER's per-activation used-skill set. This matters now that bb2016/bb2020 no
            // longer short-circuit on `startedStanding`: TAKE_ROOT appears in BOTH the Select and the
            // Move sequence, so without the unused-skill check one activation would roll it TWICE.
            do_roll = game.player(&player_id)
                .map(|p| p.has_skill(ffb_model::enums::SkillId::TakeRoot))
                .unwrap_or(false)
                && !game.acting_player.used_skills.contains(&ffb_model::enums::SkillId::TakeRoot);
        }

        if !do_roll {
            return StepOutcome::next();
        }

        // Java: int roll = rollSkill(); int minimumRoll = DiceInterpreter.minimumRollConfusion(true)
        // Java: step.commitTargetSelection() right before the roll (`if (doRoll) {`).
        if let Some(ts) = game.field_model.target_selection_state.as_mut() {
            ts.commit();
        }
        let roll = rng.d6();
        // Java: actingPlayer.markSkillUsed(skill) — per-activation, pairing with hasUnusedSkill above.
        game.acting_player.used_skills.insert(ffb_model::enums::SkillId::TakeRoot);
        let minimum_roll = minimum_roll_confusion(true);
        let successful = is_skill_roll_successful(roll, minimum_roll);

        // Java: boolean reRolled = (reRolledAction != null) && (reRolledAction == step.getReRolledAction())
        //         && (step.getReRollSource() != null);
        //       getResult().addReport(new ReportConfusionRoll(playerId, successful, roll, minimumRoll, reRolled, skill));
        let report_rerolled = hs.re_rolled_action.as_deref() == Some("TAKE_ROOT")
            && hs.re_roll_source.is_some();
        game.report_list.add(ffb_model::report::report_confusion_roll::ReportConfusionRoll::new(
            Some(player_id.clone()),
            successful,
            roll,
            minimum_roll,
            report_rerolled,
            // Java passes the Skill, which serialises as its display NAME ("Take Root"), not the
            // class name ("TakeRoot").
            Some(ffb_model::enums::SkillId::TakeRoot.category_and_name_for(game.rules).1.to_string()),
        ));

        if successful {
            hs.status = TakeRootStatus::Success;
            StepOutcome::next()
        } else {
            hs.status = TakeRootStatus::Success; // may be overridden to WaitingForReRoll below
            // Java: if (reRolledAction != current && askForReRollIfAvailable) → WAITING_FOR_RE_ROLL
            if hs.re_rolled_action.is_none() {
                if let Some(prompt) = ask_for_reroll_if_available(game, "TAKE_ROOT", minimum_roll, false) {
                    hs.updated_re_rolled_action = Some("TAKE_ROOT".into());
                    hs.updated_re_roll_source = Some("TRR".into());
                    hs.status = TakeRootStatus::WaitingForReRoll;
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
            cancel_take_root_player_action(game, &player_id)
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_holds_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let sb = reg.get(SkillId::TakeRoot).expect("registered");
        let hook = sb.get_step_modifiers().iter().find(|m| m.applies_to(StepId::TakeRoot)).expect("hook");
        assert!(hook.type_name().contains("::bb2020::take_root_behaviour::"), "{}", hook.type_name());
    }
}
