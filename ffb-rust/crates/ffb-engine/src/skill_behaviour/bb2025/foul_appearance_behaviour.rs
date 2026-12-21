/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.FoulAppearanceBehaviour, its
/// StepFoulAppearance hook (the mixed StepFoulAppearance of bb2020 / bb2025 only holds the state
/// and calls the hooks). `bb2020.FoulAppearanceBehaviour` shares the body; the editions differ in
/// `FoulAppearanceEdition`. The second modifier is the multi-block roll on
/// StepFoulAppearanceMultiple (`FoulAppearanceMultipleStepModifier`, an
/// AbstractStepModifierMultipleBlock, the same in both editions).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::mixed::abstract_step_modifier_multiple_block::{AbstractStepModifierMultipleBlock, MultipleRollsHookState};
use ffb_model::model::player::Player;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::mixed::step_foul_appearance::StepFoulAppearanceHookState;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::abstract_step_with_re_roll::find_skill_reroll_source;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_model::enums::{PlayerAction, ReRollSource, SkillId, PS_PRONE};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;

/// Where the bb2020 and bb2025 Foul Appearance hooks differ.
#[derive(Debug, Clone, Copy)]
pub struct FoulAppearanceEdition {
    /// bb2025 :114-115: a failed roll ends a BLITZING player's action too (bb2020: block / gaze only).
    pub end_action_on_blitz: bool,
    /// bb2020 only, a documented Rust bridge: the failed blitzer that stood up for it goes back to
    /// prone (Java resolves bb2020 Foul Appearance inside SelectBlitzTarget, before the stand-up).
    pub blitz_prone_bridge: bool,
}

impl FoulAppearanceEdition {
    pub const BB2020: FoulAppearanceEdition = FoulAppearanceEdition { end_action_on_blitz: false, blitz_prone_bridge: true };
    pub const BB2025: FoulAppearanceEdition = FoulAppearanceEdition { end_action_on_blitz: true, blitz_prone_bridge: false };
}

pub struct FoulAppearanceBehaviour;

impl FoulAppearanceBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(FoulAppearanceStepModifier));
        sb.register_step_modifier(Box::new(FoulAppearanceMultipleStepModifier));
        registry.register(SkillId::FoulAppearance, sb);
    }
}

impl Default for FoulAppearanceBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java (bb2020 :122, bb2025 :123): `new AbstractStepModifierMultipleBlock<StepFoulAppearanceMultiple,
/// StepStateMultipleRolls>()`.
pub struct FoulAppearanceMultipleStepModifier;

impl StepModifierTrait for FoulAppearanceMultipleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::FoulAppearanceMultiple }

    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<MultipleRollsHookState>().expect("MultipleRollsHookState");
        self.execute_multiple(game, rng, hs);
        false
    }
}

impl AbstractStepModifierMultipleBlock for FoulAppearanceMultipleStepModifier {
    fn re_rolled_action(&self) -> &'static str { "FOUL_APPEARANCE" }

    fn requires_roll(&self, _game: &Game, _acting_player: &Player, opponent_player: &Player) -> bool {
        ffb_model::util::util_cards::UtilCards::has_skill_with_property(
            opponent_player, NamedProperties::FORCE_ROLL_BEFORE_BEING_BLOCKED)
    }

    fn can_be_skipped(&self, game: &Game, acting_player: &Player) -> bool {
        ffb_model::util::util_cards::UtilCards::has_skill_to_cancel_property_in(
            acting_player, game.rules, NamedProperties::FORCE_ROLL_BEFORE_BEING_BLOCKED)
    }

    fn minimum_roll(&self, _game: &Game, _acting_player: &Player, _opponent_player: &Player) -> i32 {
        ffb_mechanics::mechanics::minimum_roll_resisting_foul_appearance()
    }

    /// Java: new ReportFoulAppearanceRoll(playerId, mayBlock, actualRoll, minimumRoll, reRolling, null, currentTargetId)
    fn add_report(&self, game: &mut Game, player_id: &str, may_block: bool, actual_roll: i32, minimum_roll: i32,
                  re_rolling: bool, current_target_id: &str) {
        game.report_list.add(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
            Some(player_id.to_string()), may_block, actual_roll, minimum_roll, re_rolling, vec![],
            Some(current_target_id.to_string())));
    }

    /// Java: every remaining target is deselected and published as PLAYER_ID_TO_REMOVE.
    fn unhandled_targets_callback(&self, game: &mut Game, hs: &MultipleRollsHookState, mut outcome: StepOutcome) -> StepOutcome {
        for target in hs.block_targets.clone() {
            if let Some(state) = game.field_model.player_state(&target) {
                game.field_model.set_player_state(&target,
                    state.change_selected_stab_target(false).change_selected_block_target(false));
            }
            outcome = outcome.publish(StepParameter::PlayerIdToRemove(target));
        }
        outcome
    }
}

pub struct FoulAppearanceStepModifier;

impl StepModifierTrait for FoulAppearanceStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::FoulAppearance }

    fn priority(&self) -> i32 { 0 }

    /// Java: FoulAppearanceBehaviour.handleExecuteStepHook(StepFoulAppearance step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepFoulAppearanceHookState>().expect("StepFoulAppearanceHookState");
        hs.outcome = Some(execute(game, rng, hs, FoulAppearanceEdition::BB2025));
        false
    }
}

pub fn execute(game: &mut Game, rng: &mut GameRng, hs: &mut StepFoulAppearanceHookState, ed: FoulAppearanceEdition) -> StepOutcome {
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
    // an OPPONENT, while the receiver channel above carries a team-mate. A FOUL / FOUL_MOVE mover
    // pays it too: Java's hook (:46-55) reads `game.getDefender()` whatever the action, and the
    // folded foul victim no longer lands in `game.defender_id` (StepInitSelecting keeps it on the
    // step-local `folded_target`; StepInitFouling :141 sets the defender, as Java's does) -- BC
    // cert38 s80229 tape command 531: a fouler dodging on after Shadowing, Java die 200 is this
    // roll, Rust skipped it and re-rolled the dodge with the Dodge skill instead. A GAZE victim IS
    // Java's defender here: the bb2025 Move sequence runs SET_DEFENDER
    // (`withEventualDefender(gazeVictimId)`) before this step (star tier: Count Luthor gazing a
    // Nurgle player, vampire vs nurgle bb2025 seed 1).
    let shadower_defender = !action_can_block
        && game.acting_player.player_action.is_some()
        && defender_id.as_deref().map(|d| {
            let acting_home = game.home_playing;
            if acting_home { game.team_away.has_player(d) } else { game.team_home.has_player(d) }
        }).unwrap_or(false);
    // The action gate guards only the `game.defender_id` channel. A defender read from the
    // TargetSelectionState is exactly Java's, whatever the action: the bb2020 gaze's
    // SelectGazeTarget sequence rolls Foul Appearance against the selected victim (star tier:
    // Count Luthor gazing a Nurgle player, vampire vs nurgle bb2020 seed 2 -- Java die 99).
    // A plain MOVE parks no target in `game.defender_id` (StepInitSelecting clears it when the
    // declaration names none), so whatever is there is Java's defender. Besides the shadower and
    // the gaze victim, that is the team-mate an Animal Savagery lash-out hit: bb2025
    // AnimalSavageryBehaviour.lashOut :225 `game.setDefenderId(player.getId())`, and the Move
    // sequence runs FOUL_APPEARANCE after the activation steps (bb2025 Move :26-29), so a
    // Foul-Appearance victim costs the mover the d6 (FUMBBL 1965329 tape command 887: Java 5
    // dice, Rust 4).
    let move_defender = matches!(game.acting_player.player_action, Some(PlayerAction::Move));
    if !from_target_selection && !action_can_block && !shadower_defender && !move_defender {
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
    let already_rerolled = hs.re_roll_state.re_rolled_action
        .as_ref().map(|a| a.name == "FOUL_APPEARANCE").unwrap_or(false);

    if already_rerolled {
        let pid = game.acting_player.player_id.clone();
        let source_opt = hs.re_roll_state.re_roll_source.clone();
        let consumed = source_opt
            .as_ref()
            .map(|s| use_reroll(game, s, pid.as_deref().unwrap_or(""), rng))
            .unwrap_or(false);
        if !consumed {
            return fail_fa(game, hs, ed);
        }
        hs.roll = 0;
    }

    // Java: roll = diceRoller.rollSkill() (1d6); minimumRoll = 2
    if hs.roll == 0 {
        hs.roll = rng.d6();
    }
    let minimum_roll = DiceInterpreter::minimum_roll_resisting_foul_appearance();
    let may_block = DiceInterpreter::is_skill_roll_successful(hs.roll, minimum_roll);

    // Coverage: `GameEvent::FoulAppearanceRoll` had no construction site anywhere in the engine,
    // so the counter read 0 across 8,700 games for a roll that demonstrably fires — this file's
    // own BB2020 ordering bug was found by watching it in a dice trace. Report-only.
    // Java `FoulAppearanceBehaviour` (bb2016:58, bb2020/bb2025:73):
    //   `addReport(new ReportFoulAppearanceRoll(pid, mayBlock, roll, minimumRoll, reRolled, null))`
    // — the six-argument form, so no defender id. Rust emitted the event and wrote no report.
    game.report_list.add(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
        game.acting_player.player_id.clone(),
        may_block,
        hs.roll,
        minimum_roll,
        already_rerolled && hs.re_roll_state.re_roll_source.is_some(),
        Vec::new(),
        None,
    ));
    // The GameEvent::FoulAppearanceRoll is bridged from this report (driver drain_report_events).
    // Java FoulAppearanceBehaviour:83-85 `if (!mayBlock && !reRolled) setSound(SoundId.EW)`.
    if !may_block && !(already_rerolled && hs.re_roll_state.re_roll_source.is_some()) {
        game.step_sound = Some(ffb_model::model::SoundId::EW);
    }

    if may_block {
        // Java: step.commitTargetSelection() — calls targetSelectionState.commit() if not null
        if let Some(ref mut ts) = game.field_model.target_selection_state {
            ts.commit();
        }
        return StepOutcome::next();
    }

    // Failure — try re-roll if first failure
    if !already_rerolled {
        use ffb_model::model::re_rolled_action::ReRolledAction;
        hs.re_roll_state.re_rolled_action = Some(ReRolledAction::new("FOUL_APPEARANCE"));

        let pid = game.acting_player.player_id.clone();
        let skill_source = find_skill_reroll_source(game, "FOUL_APPEARANCE");
        if let Some(source) = skill_source {
            use_reroll(game, &source, pid.as_deref().unwrap_or(""), rng);
            hs.re_roll_state.re_roll_source = Some(source);
            hs.roll = 0;
            return execute(game, rng, hs, ed);
        }

        // Java: if (reRolled || !askForReRollIfAvailable) → handleFailure
        // Note: BB2020 version only asks if NOT already reRolled
        if let Some(prompt) = ask_for_reroll_if_available(game, "FOUL_APPEARANCE", minimum_roll, false) {
            hs.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
            hs.roll = 0;
            return StepOutcome::cont().with_prompt(prompt);
        }
    }

    fail_fa(game, hs, ed)
}

pub fn fail_fa(game: &mut Game, hs: &mut StepFoulAppearanceHookState, ed: FoulAppearanceEdition) -> StepOutcome {
    let player_action = game.acting_player.player_action;

    // Java bb2016 FoulAppearanceBehaviour failure: `actingPlayer.setHasBlocked(true);
    // turnData.setTurnStarted(true); GOTO_LABEL goToLabelOnFailure` -- nothing else: no PRONE
    // revert of a stood-up blocker/blitzer, no END_PLAYER_ACTION publish, no target-selection
    // or defender change (§Q3.9: the bb2020/bb2025 extras below ran for bb2016 too).
    // (That bb2016 class is `bb2016/step_foul_appearance.rs`, dispatched since §R4.2; this mixed
    // class serves bb2020 and bb2025, as Java's does.)

    // Java: if (actingPlayer.isStandingUp() && (BLITZ_MOVE || blockAction || GAZE_MOVE || kickingDowned))
    //         setPlayerState(player, state.changeBase(PRONE).changeActive(false))
    // From JUMP_UP_BEFORE_FOUL_APPEARANCE (upstream ef74589d0) the bb2025 handleFailure has no
    // such revert (0909 bb2025/FoulAppearanceBehaviour.java:93-95); bb2020 keeps it.
    let bb2025_no_revert = game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::JUMP_UP_BEFORE_FOUL_APPEARANCE);
    if game.acting_player.standing_up && !bb2025_no_revert {
        let set_prone = player_action.map(|pa|
            pa == PlayerAction::BlitzMove
            || pa.is_block_action()
            || pa == PlayerAction::GazeMove
            || pa.is_kicking_downed()
            // BB2020 BRIDGE. Java's list has no BLITZ because it never needs one: BB2020
            // resolves Foul Appearance inside `SelectBlitzTarget`, BEFORE JUMP_UP/STAND_UP, so a
            // failure gotos END_BLITZING and the blitzer simply never stands
            // (`bb2020/SelectBlitzTarget.java:35-36`). Rust's agent commits to blitz+target in a
            // single command, so `StepEndSelecting` dispatches an inline activation and the
            // stand-up happens outside it — there is no abort point before the stand-up to jump
            // to. Relocating the step cannot fix that (ITER103-110: every variant measured
            // 0/100, 15/100 or 25/100 against an 86/100 baseline). Reverting the stand-up here
            // reaches the same END STATE Java reaches, on the same dice.
            // ...but ONLY before the blitzer has actually blocked. Frenzy forces a second block,
            // which re-runs this step; by then the first Foul Appearance roll has already
            // succeeded and Java has committed the stand-up, so a failure on the SECOND roll
            // leaves the player Standing (Java falls through to INIT_MOVING and the activation
            // is deselected). Without the has_blocked guard Rust retroactively undid a stand-up
            // Java keeps — necromantic seed 37 step 182: FA 4 (pass), block 4 (push), Frenzy FA
            // 1 (fail), Java h01 Standing vs Rust h01 Prone.
            // ...and not after a failed Take Root: Java's cancelPlayerAction turns BLITZ_MOVE
            // into BLITZ (rooted), which is NOT in Java's list, so the stood-up blitzer stays
            // Standing (star tier: halfling Treeman blitz, necromantic vs halfling bb2020).
            || (ed.blitz_prone_bridge
                && pa.is_blitzing()
                && !game.acting_player.has_blocked
                && !game.acting_player.player_id.as_deref()
                    .and_then(|id| game.field_model.player_state(id))
                    .map(|s| s.is_rooted())
                    .unwrap_or(false))
        ).unwrap_or(false);
        if set_prone {
            if let Some(pid) = game.acting_player.player_id.clone() {
                if let Some(state) = game.field_model.player_state(&pid) {
                    game.field_model.set_player_state(&pid, state.change_base(PS_PRONE).change_active(false));
                }
            }
        }
    }

    game.acting_player.has_blocked = true;
    game.turn_data_mut().turn_started = true;

    // Java: targetSelectionState.failed(); if blitzing → blitzUsed = true
    let is_blitzing = player_action.map(|pa| pa.is_blitzing()).unwrap_or(false);
    if let Some(ref mut ts) = game.field_model.target_selection_state {
        ts.failed();
        if is_blitzing {
            game.set_blitz_used(true);
        }
    }

    // Java handleFailure END_PLAYER_ACTION publish — a genuine EDITION SPLIT:
    //   bb2025 FoulAppearanceBehaviour: GAZE || isBlockAction() || isBlitzing()
    //   bb2020 FoulAppearanceBehaviour: GAZE || isBlockAction()      (NO isBlitzing)
    // This shared step ran the bb2025 shape for every edition, so a bb2020 Witch Elf whose
    // FRENZY second-block Foul Appearance failed had her whole activation ended where Java
    // cancels only the second block and CONTINUES THE BLITZ MOVE (dark_elf bb2020 @1e6
    // seed 48 i=67: Java resumes into a Tentacles check, Rust went to the next activation).
    let end_action = player_action.map(|pa|
        pa.is_gaze() || pa.is_block_action()
            || (ed.end_action_on_blitz && pa.is_blitzing())
    ).unwrap_or(false);

    // Java bb2020/bb2025 handleFailure: game.setDefenderId(null). (bb2016 returned above: its
    // blitz target stays the client's defender while EndBlocking continues the BLITZ_MOVE --
    // nurgle bb2016 seed 13 i=37: Java defenderId=home_03.)
    game.defender_id = None;

    let label = hs.goto_label_on_failure.clone();
    let out = StepOutcome::goto(&label);
    if end_action {
        out.publish(StepParameter::EndPlayerAction(true))
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editions_register_their_classes() {
        use ffb_model::enums::Rules;
        for (rules, module) in [(Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let sb = reg.get(SkillId::FoulAppearance).expect("registered");
            let hook = sb.get_step_modifiers().iter().find(|m| m.applies_to(StepId::FoulAppearance)).expect("hook");
            assert!(hook.type_name().contains(module), "{rules:?}: {}", hook.type_name());
        }
    }

    /// bb2025 FoulAppearanceBehaviour.java:46-55: the hook rolls against `game.getDefender()`
    /// whatever the acting player's action, so a FOUL_MOVE mover whose defender is the opposing
    /// Foul-Appearance shadower StepShadowing left there rolls the d6 (1 fails: :78-80
    /// handleFailure, the defender cleared :119). BC cert38 s80229 tape command 531.
    #[test]
    fn a_foul_move_mover_rolls_foul_appearance_against_the_shadower_defender() {
        use ffb_model::enums::{PlayerState, Rules, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        for action in [PlayerAction::FoulMove, PlayerAction::Foul] {
            let mut game = Game::new(crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0), Rules::Bb2025);
            let mover = Player { id: "fouler".into(), name: "f".into(), nr: 1, position_id: "pos".into(),
                movement: 7, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default() };
            let mut shadower = Player { id: "shadower".into(), name: "s".into(), nr: 2,
                position_id: "pos".into(), movement: 7, strength: 3, agility: 2, passing: 4, armour: 9,
                ..Default::default() };
            shadower.starting_skills.push(SkillWithValue { skill_id: SkillId::FoulAppearance, value: None });
            shadower.starting_skills.push(SkillWithValue { skill_id: SkillId::Shadowing, value: None });
            game.team_home.players.push(mover);
            game.team_away.players.push(shadower);
            game.field_model.set_player_state("fouler", PlayerState::new(PS_STANDING).change_active(true));
            game.field_model.set_player_state("shadower", PlayerState::new(PS_STANDING));
            game.home_playing = true;
            game.acting_player.set_player("fouler".into(), action);
            game.defender_id = Some("shadower".into());
            let mut hs = StepFoulAppearanceHookState {
                goto_label_on_failure: "FAIL".into(),
                re_roll_state: crate::step::abstract_step_with_re_roll::ReRollState::new(),
                roll: 1,
                outcome: None,
            };
            let out = execute(&mut game, &mut GameRng::new(0), &mut hs, FoulAppearanceEdition::BB2025);
            assert_eq!(out.action, crate::step::framework::StepAction::GotoLabel, "{action:?}: the roll of 1 fails");
            assert!(game.defender_id.is_none(), "{action:?}: handleFailure clears the defender (:119)");
            assert!(game.acting_player.has_blocked, "{action:?}: handleFailure :104");
        }
    }

    /// 3.2.0 bb2025 FoulAppearanceBehaviour.java:95-103: a failure puts a standing-up blocker
    /// back Prone. 0909 (upstream ef74589d0, switch JUMP_UP_BEFORE_FOUL_APPEARANCE) drops that
    /// branch for bb2025; bb2020 keeps it.
    #[test]
    fn a_failed_foul_appearance_reverts_the_stand_up_only_before_the_switch_in_bb2025() {
        use ffb_model::enums::{PlayerState, Rules, PS_STANDING};
        use ffb_model::model::server_revision::ServerRevision;
        for (rules, rev, prone) in [
            (Rules::Bb2025, ServerRevision::base(), true),
            (Rules::Bb2025, ServerRevision::at("0909").unwrap(), false),
            (Rules::Bb2020, ServerRevision::at("0909").unwrap(), true),
        ] {
            let mut game = Game::new(crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0), rules);
            game.server_revision = rev;
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(PlayerAction::Block);
            game.acting_player.standing_up = true;
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING).change_active(true));
            let mut hs = StepFoulAppearanceHookState {
                goto_label_on_failure: "END".into(),
                re_roll_state: crate::step::abstract_step_with_re_roll::ReRollState::new(),
                roll: 1,
                outcome: None,
            };
            let ed = if rules == Rules::Bb2025 { FoulAppearanceEdition::BB2025 } else { FoulAppearanceEdition::BB2020 };
            fail_fa(&mut game, &mut hs, ed);
            let base = game.field_model.player_state("p1").unwrap().base();
            assert_eq!(base == PS_PRONE, prone, "{rules:?} {rev:?}");
        }
    }
}
