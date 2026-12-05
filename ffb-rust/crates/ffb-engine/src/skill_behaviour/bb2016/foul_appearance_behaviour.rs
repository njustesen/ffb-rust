/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.FoulAppearanceBehaviour, the bb2016
/// StepFoulAppearance modifier: the blocker's 2+ roll to block a Foul Appearance defender, its
/// re-roll, and on a failure the lost block (hasBlocked, turn started, the failure label).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::step_foul_appearance::{StepFoulAppearanceHookState, StepFoulAppearanceState};
use ffb_model::model::game::Game;
use ffb_model::enums::{SkillId, ReRollSource, PlayerAction};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::events::GameEvent;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{StepOutcome, StepId};
use crate::step::abstract_step_with_re_roll::find_skill_reroll_source;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

pub struct FoulAppearanceBehaviour;

impl FoulAppearanceBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(FoulAppearanceStepModifier));
        registry.register(SkillId::FoulAppearance, sb);
    }
}

impl Default for FoulAppearanceBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct FoulAppearanceStepModifier;

impl StepModifierTrait for FoulAppearanceStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::FoulAppearance }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleExecuteStepHook(StepFoulAppearance step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepFoulAppearanceHookState>().expect("StepFoulAppearanceHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepFoulAppearanceState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java (`bb2025/FoulAppearanceBehaviour.handleExecuteStepHook`, and the bb2016/bb2020
        // twins alike) resolves the defender as a strict either/or:
        //
        //     if (game.getFieldModel().getTargetSelectionState() != null) {
        //         defender = game.getPlayerById(targetSelectionState.getSelectedPlayerId());
        //     } else {
        //         defender = game.getDefender();
        //     }
        //
        // When a TargetSelectionState EXISTS it is the only source — even if its selected id is
        // null, in which case `hasSkill(null, skill)` is false and Java rolls nothing. Java never
        // falls back to `game.getDefender()` while a TargetSelectionState is present.
        //
        // Rust filtered on `is_selected() && is_committed()` and then fell back to
        // `game.defender_id`, which is STALE — it still names the victim of an earlier block. On a
        // PASS_MOVE with a target-selection state open, that resurrected a Foul Appearance
        // defender and rolled a d6 Java never rolls, putting Rust one die ahead for the rest of the
        // game (necromantic bb2025 seed 6 i=20: Rust's die 44 is StepFoulAppearance, so its pass
        // roll lands at 46 = 5 INACCURATE where Java's is 45 = 2 FUMBLE).
        let from_target_selection = game.field_model.target_selection_state.is_some();
        let defender_id = match game.field_model.target_selection_state.as_ref() {
            Some(ts) => ts.get_selected_player_id().cloned(),
            None => game.defender_id.clone(),
        };
        // Java only ever SETS `game.defenderId` for actions that can actually block: StepInitBlocking
        // (block), StepInitFouling (foul) and StepEndMoving (the blitz's block defender). A
        // PASS_MOVE / HAND_OVER_MOVE leaves it null, so Java's `game.getDefender()` is null here and
        // it rolls nothing.
        //
        // Rust reuses `Action::ActivatePlayer.block_defender_id` as a GENERIC target channel
        // (`step_init_selecting.rs:382` — TTM and the give chain need it), so a pass RECEIVER lands
        // in `game.defender_id`. That made this step roll a Foul Appearance check against our own
        // receiver whenever the receiver happened to have the skill — one d6 Java never spends,
        // putting Rust's whole dice stream one ahead (necromantic bb2025 seed 6 i=20: away_10's
        // PassMove resolved `defender=away_05`, a Wraith with Foul Appearance).
        //
        // Gate on the acting action instead of on the channel, so the legitimate BLITZ_MOVE case
        // (whose defender StepEndMoving publishes) is untouched.
        let action_can_block = game.acting_player.player_action
            .map(|pa| pa.is_block_action() || pa.is_blitzing() || pa.is_kicking_downed())
            .unwrap_or(false);
        // The one other way Java's defender becomes non-null mid-move: bb2025 `StepShadowing`'s
        // PLAYER_CHOICE arm sets `game.setDefenderId(shadower)`, and the next square's move sequence
        // runs this step against it — a Foul-Appearance shadower costs the mover a d6 on every
        // square (star tier: Gretchen Wächter, elf vs vampire bb2025 seed 1). A shadower is always
        // an OPPONENT, while the receiver channel above carries a team-mate. The foul victim that
        // channel also carries is an opponent Java has not made the defender yet (StepInitFouling
        // does), so fouls stay excluded. A GAZE victim IS Java's defender here: the bb2025 Move
        // sequence runs SET_DEFENDER (`withEventualDefender(gazeVictimId)`) before this step
        // (star tier: Count Luthor gazing a Nurgle player, vampire vs nurgle bb2025 seed 1).
        let shadower_defender = !action_can_block
            && !game.acting_player.player_action
                .map(|pa| matches!(pa, PlayerAction::Foul | PlayerAction::FoulMove))
                .unwrap_or(true)
            && defender_id.as_deref().map(|d| {
                let acting_home = game.home_playing;
                if acting_home { game.team_away.has_player(d) } else { game.team_home.has_player(d) }
            }).unwrap_or(false);
        // The action gate guards only the `game.defender_id` channel. A defender read from the
        // TargetSelectionState is exactly Java's, whatever the action: the bb2020 gaze's
        // SelectGazeTarget sequence rolls Foul Appearance against the selected victim (star tier:
        // Count Luthor gazing a Nurgle player, vampire vs nurgle bb2020 seed 2 -- Java die 99).
        if !from_target_selection && !action_can_block && !shadower_defender {
            return StepOutcome::next();
        }
        let defender_has_fa = defender_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill(SkillId::FoulAppearance))
            .unwrap_or(false);
        // Java: `!UtilCards.hasSkillToCancelProperty(actingPlayer.getPlayer(),
        // NamedProperties.forceRollBeforeBeingBlocked)` — the attacker skips the Foul Appearance roll
        // only if it has a skill that CANCELS the property (e.g. Nerves of Steel), NOT if it merely
        // HAS the property itself. The old code tested `has_skill_property(FORCE_ROLL_BEFORE_BEING_
        // BLOCKED)` — so a Foul-Appearance attacker (e.g. any Nurgle player) wrongly cancelled its own
        // Foul Appearance roll against a Foul-Appearance defender, skipping the d6 Java always rolls
        // and desyncing the dice stream (nurgle seed 1 i=1: away_03 blitz).
        let attacker_cancels = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| ffb_model::util::util_cards::UtilCards::has_skill_to_cancel_property_in(p, game.rules, NamedProperties::FORCE_ROLL_BEFORE_BEING_BLOCKED))
            .unwrap_or(false);

        if !defender_has_fa || attacker_cancels {
            return StepOutcome::next();
        }

        // Java: if (FOUL_APPEARANCE == reRolledAction)
        //         if (source == null || !useReRoll) → handleFailure
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "FOUL_APPEARANCE").unwrap_or(false);

        if already_rerolled {
            let pid = game.acting_player.player_id.clone();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, pid.as_deref().unwrap_or(""), rng))
                .unwrap_or(false);
            if !consumed {
                return self.fail_fa(game);
            }
            self.roll = 0;
        }

        // Java: roll = diceRoller.rollSkill() (1d6); minimumRoll = 2
        if self.roll == 0 {
            self.roll = rng.d6();
        }
        let minimum_roll = DiceInterpreter::minimum_roll_resisting_foul_appearance();
        let may_block = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Coverage: `GameEvent::FoulAppearanceRoll` had no construction site anywhere in the engine,
        // so the counter read 0 across 8,700 games for a roll that demonstrably fires — this file's
        // own BB2020 ordering bug was found by watching it in a dice trace. Report-only.
        // Java `FoulAppearanceBehaviour` (bb2016:58, bb2020/bb2025:73):
        //   `addReport(new ReportFoulAppearanceRoll(pid, mayBlock, roll, minimumRoll, reRolled, null))`
        // — the six-argument form, so no defender id. Rust emitted the event and wrote no report.
        game.report_list.add(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
            game.acting_player.player_id.clone(),
            may_block,
            self.roll,
            minimum_roll,
            already_rerolled && self.re_roll_state.re_roll_source.is_some(),
            Vec::new(),
            None,
        ));
        let roll_event = GameEvent::FoulAppearanceRoll {
            player_id: game.acting_player.player_id.clone().unwrap_or_default(),
            roll: self.roll,
            failed: !may_block,
        };

        if may_block {
            // Java: step.commitTargetSelection() — calls targetSelectionState.commit() if not null
            if let Some(ref mut ts) = game.field_model.target_selection_state {
                ts.commit();
            }
            return StepOutcome::next().with_event(roll_event);
        }

        // Failure — try re-roll if first failure
        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("FOUL_APPEARANCE"));

            let pid = game.acting_player.player_id.clone();
            let skill_source = find_skill_reroll_source(game, "FOUL_APPEARANCE");
            if let Some(source) = skill_source {
                use_reroll(game, &source, pid.as_deref().unwrap_or(""), rng);
                self.re_roll_state.re_roll_source = Some(source);
                self.roll = 0;
                return self.execute_hook(game, rng);
            }

            // Java: if (reRolled || !askForReRollIfAvailable) → handleFailure
            // Note: BB2020 version only asks if NOT already reRolled
            if let Some(prompt) = ask_for_reroll_if_available(game, "FOUL_APPEARANCE", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                self.roll = 0;
                return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
            }
        }

        self.fail_fa(game).with_event(roll_event)
    }

    pub(crate) fn fail_fa(&mut self, game: &mut Game) -> StepOutcome {
        let player_action = game.acting_player.player_action;

        // Java bb2016 FoulAppearanceBehaviour failure: `actingPlayer.setHasBlocked(true);
        // turnData.setTurnStarted(true); GOTO_LABEL goToLabelOnFailure` -- nothing else: no PRONE
        // revert of a stood-up blocker/blitzer, no END_PLAYER_ACTION publish, no target-selection
        // or defender change (§Q3.9: the bb2020/bb2025 extras below ran for bb2016 too).
        let _ = player_action;
        game.acting_player.has_blocked = true;
        game.turn_data_mut().turn_started = true;
        StepOutcome::goto(&self.goto_label_on_failure.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bb2016_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2016);
        let name = reg.get(SkillId::FoulAppearance).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::foul_appearance_behaviour::"), "{name}");
    }
}
