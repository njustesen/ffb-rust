/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.PassBehaviour, its
/// StepHailMaryPass modifier: the Hail Mary roll, the Pass skill and team re-rolls, the result.
///
/// The edition's StepHailMaryPass holds the state and calls the hooks (moved out of the step,
/// FINISH_BACKLOG R4.3b). The command hooks (the Pass skill re-roll answer on StepPass /
/// StepHailMaryPass) are still handled in the steps.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2020::pass::step_hail_mary_pass::*;
use ffb_model::enums::{PassOutcome, PassingDistance, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_pass_roll::ReportPassRoll;
use ffb_mechanics::bb2025::pass_mechanic::PassMechanic as Bb2025PassMechanic;
use ffb_mechanics::modifiers::pass_context::PassContext;
use ffb_mechanics::modifiers::pass_modifier_factory::PassModifierFactory;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use crate::action::Action;
use crate::model::step_modifier::RerollHookState;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepCommandStatus, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

pub struct PassBehaviour;

impl PassBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(PassStepModifier));
        sb.register_step_modifier(Box::new(PassStepPassModifier));
        registry.register(SkillId::Pass, sb);
    }
}

impl Default for PassBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java: StepModifier<StepHailMaryPass, StepHailMaryPass.StepState>.
pub struct PassStepModifier;

impl crate::model::step_modifier::StepModifierTrait for PassStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::HailMaryPass }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleCommandHook -- setReRolledAction(PASS); setReRollSource(isSkillUsed ? PASS : null).
    /// (The modifying-skill and Safe Pass answers never reach it: the step routes them first.)
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: ffb_model::enums::SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        set_re_roll(step_state, "PASS", skill_used)
    }

    /// Java: PassBehaviour.handleExecuteStepHook(StepHailMaryPass step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepHailMaryPassHookState>().expect("StepHailMaryPassHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng));
        false
    }
}

impl StepHailMaryPassState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: PassBehaviour.handleExecuteStepHook -- StepHailMaryPass variant.
        //
        // Hail Mary Pass rule (Phase AAV): a real Passing Ability Test treated as a Long Bomb,
        // using the thrower's real Passing stat + modifiers (not a fixed "always 4" stub) — see
        // step_hail_mary_pass.rs (bb2020) for the same fix. Note this only affects the *reported*
        // minimum roll here: routing below is fumble (roll==1) vs not, independent of
        // minimum_roll, and ACCURATE/INACCURATE both route identically (line 149's conversion),
        // so this doesn't change gameplay outcomes in bb2025 — only report/log fidelity.
        // Java line 149: raw ACCURATE result -> INACCURATE (Hail Mary always deviates).
        // Routing: FUMBLE / SAVED_FUMBLE -> GOTO_LABEL; INACCURATE -> NEXT_STEP.
        // Java PassBehaviour(bb2025) :80: UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        if self.minimum_roll == 0 {
            let thrower = game.thrower_id.clone().and_then(|id| game.player(&id)).cloned();
            self.minimum_roll = thrower.as_ref().map(|t| {
                let factory = PassModifierFactory::for_rules(game.rules);
                let ctx = PassContext::new(game, t, PassingDistance::LongBomb, false);
                let mut modifiers: Vec<ffb_mechanics::modifiers::PassModifier> = factory.find_modifiers(&ctx)
                    .into_iter()
                    .map(|m| ffb_mechanics::modifiers::PassModifier::with_report(
                        m.get_name(), m.get_report_string(), m.get_modifier(), m.get_type(),
                    ))
                    .collect();
                // Skill modifiers (Cannoneer on LONG_BOMB) -- StepPass folds them in, this step did not.
                modifiers.extend(factory.find_skill_modifiers(&ctx));
                modifiers.extend(factory.find_card_modifiers(&ctx));
                Bb2025PassMechanic.minimum_roll_simple(t, PassingDistance::LongBomb, &modifiers)
            }).flatten().unwrap_or(4);
        }
        // Java: AbstractStepWithReRoll retry contract — if a reroll was granted for this step's
        // own action key (e.g. TheBallista's handleCommandHook), consuming it successfully forces
        // a genuine second roll instead of reusing the cached one.
        // Java PassBehaviour(bb2025) :111-127 — `doRoll` is false for a declined (source null) or
        // unusable re-roll; a spent one rolls fresh and `step.setReRollSource(null)`, so the
        // second ReportPassRoll carries reRolled=false like the first (elf bb2025 seed 5).
        let mut do_roll = true;
        use crate::skill_behaviour::bb2025::pass_behaviour as hm;
        let bomb_action = game.thrower_action == Some(ffb_model::enums::PlayerAction::HailMaryBomb);
        let hm_mods = hm::long_bomb_modifiers(game);
        // Java bb2020 :103-117: the re-roll block only while Strong Passing Game is not in use.
        if self.re_rolled_action.as_deref() == Some(REROLLED_ACTION_PASS) && self.using_modifying_skill != Some(true) {
            if let Some(source_name) = self.re_roll_source.clone() {
                let thrower_id_for_reroll = game.thrower_id.clone().unwrap_or_default();
                if use_reroll(game, &ReRollSource::new(source_name), &thrower_id_for_reroll, rng) {
                    self.roll = 0;
                } else if self.using_modifying_skill.is_some()
                    || hm::show_use_modifying_skill_dialog(self.using_modifying_skill, self.roll, game, &hm_mods, bomb_action).is_none()
                {
                    do_roll = false;
                } else {
                    // Java :109-113: the modifying-skill dialog was shown, `doRoll` stays true and
                    // the hook rolls a fresh die (:135).
                    self.roll = 0;
                }
            } else {
                do_roll = false;
            }
        }

        let using_modifying = do_roll && self.using_modifying_skill == Some(true);
        if using_modifying {
            // Java :121-128: the minimum once, the die only if there is none yet.
            if self.roll == 0 {
                self.roll = if self.minimum_roll > 0 { rng.d6() } else { 0 };
            }
        } else if self.roll == 0 {
            self.roll = rng.d6();
        }

        // headless: showUseModifyingSkillDialog (canAddStrengthToPass) -- Phase ZT
        // headless: Safe Pass dialog (dontDropFumbles) -- Phase ZT
        // When wired, using_safe_pass == Some(true) marks FUMBLE as SAVED_FUMBLE.

        // Java PassBehaviour(bb2025) :146-149: the roll is evaluated through the REAL pass
        // mechanic against LONG_BOMB + the live modifiers — a roll whose modified result is <= 1
        // is a FUMBLE even when the die is not a 1 (elf bb2025 seed 8 i=243: roll 5 under Very
        // Sunny fumbled in Java; the old `roll == 1` shortcut called it INACCURATE and
        // triple-scattered instead of bouncing at the thrower). ACCURATE converts to INACCURATE
        // (a Hail Mary always deviates); the minimum reported/offered to the reroll dialog is
        // Java :148's explicit `max(2, 2 + distance.mod2020 + sum(mods))`.
        let mut report_mods: Vec<String> = Vec::new();
        let mut stat_used: Option<(SkillId, i32)> = None;
        let (raw_result, java_min) = if using_modifying {
            // Java bb2020 :129-133: ReportSkillUse(ADD_STRENGTH_TO_ROLL), the stat-based modifier,
            // the pass evaluated with it, the skill marked used; no ACCURATE -> INACCURATE.
            let thrower_id = game.thrower_id.clone().unwrap_or_default();
            let skill = game.player(&thrower_id).and_then(|p| p.skill_id_with_property(
                ffb_model::model::property::named_properties::NamedProperties::CAN_ADD_STRENGTH_TO_PASS));
            if let Some(skill) = skill {
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(thrower_id.clone()), skill, true, ffb_model::model::skill_use::SkillUse::ADD_STRENGTH_TO_ROLL));
            }
            stat_used = hm::unused_strength_pass_skill(game);
            let stat = hm::stat_modifier(game, stat_used);
            let result = match game.player(&thrower_id).cloned() {
                Some(t) => crate::mechanic::pass_mechanic_for(game.rules)
                    .evaluate_pass(&t, self.roll, PassingDistance::LongBomb, &hm_mods, bomb_action, stat.as_ref()),
                None => ffb_mechanics::pass_result::PassResult::FUMBLE,
            };
            if let Some(skill) = skill {
                crate::step::util_server_steps::mark_skill_used(game, &thrower_id, skill);
            }
            report_mods = hm_mods.iter().map(|m| m.get_name().to_string()).collect();
            (result, self.minimum_roll)
        } else {
            let thrower = game.thrower_id.clone().and_then(|id| game.player(&id)).cloned();
            match thrower {
                Some(t) => {
                    let factory = PassModifierFactory::for_rules(game.rules);
                    let ctx = PassContext::new(game, &t, PassingDistance::LongBomb, false);
                    let mut modifiers: Vec<ffb_mechanics::modifiers::PassModifier> = factory.find_modifiers(&ctx)
                        .into_iter()
                        .map(|m| ffb_mechanics::modifiers::PassModifier::with_report(
                            m.get_name(), m.get_report_string(), m.get_modifier(), m.get_type(),
                        ))
                        .collect();
                    // Skill modifiers (Cannoneer on LONG_BOMB): Java's PassModifierFactory includes
                    // the thrower's skills; Rust keeps them in find_skill_modifiers (star tier:
                    // Barik Farblast's Hail Mary).
                    modifiers.extend(factory.find_skill_modifiers(&ctx));
                    modifiers.extend(factory.find_card_modifiers(&ctx));
                    let bomb_action = game.thrower_action
                        == Some(ffb_model::enums::PlayerAction::HailMaryBomb);
                    let mechanic = crate::mechanic::pass_mechanic_for(game.rules);
                    let raw = mechanic.evaluate_pass_simple(
                        &t, self.roll, PassingDistance::LongBomb, &modifiers, bomb_action);
                    let min = std::cmp::max(2, 2 + PassingDistance::LongBomb.modifier_2020()
                        + modifiers.iter().map(|m| m.get_modifier()).sum::<i32>());
                    report_mods = modifiers.iter().map(|m| m.get_name().to_string()).collect();
                    (raw, min)
                }
                None => (ffb_mechanics::pass_result::PassResult::FUMBLE, self.minimum_roll),
            }
        };
        self.minimum_roll = java_min;
        let is_fumble = matches!(raw_result,
            ffb_mechanics::pass_result::PassResult::FUMBLE
            | ffb_mechanics::pass_result::PassResult::SAVED_FUMBLE);
        self.saved_fumble = raw_result == ffb_mechanics::pass_result::PassResult::SAVED_FUMBLE;
        // bb2020 PassBehaviour: the bb2020 pass mechanic can return WILDLY_INACCURATE, which
        // takes the same re-roll cascade as a fumble (`FUMBLE || WILDLY_INACCURATE ||
        // SAVED_FUMBLE`) and reaches StepMissedPass as WILDLY_INACCURATE (deviate from the
        // thrower). Rust folded it into INACCURATE (star tier: Barik Farblast, bb2020).
        let wildly = raw_result == ffb_mechanics::pass_result::PassResult::WILDLY_INACCURATE;

        // Java PassBehaviour(bb2025) :152-157: `passState.setResult(result); addReport(new
        // ReportPassRoll(thrower, roll, minimumRoll, reRolled, modifiers, LONG_BOMB, bombAction,
        // result, true, statBased))` — written under `doRoll`, BEFORE the fumble re-roll
        // cascade, so a fumble that is then re-rolled reports BOTH rolls. Rust wrote one report
        // after the cascade with no distance/result/modifiers (elf bb2025 seed 5).
        // bb2020's PassBehaviour hook writes this report (LONG_BOMB, live modifiers, result); a
        // bb2020 Cannoneer Hail Mary once reported no modifiers (star tier: Barik Farblast).
        // The engine's event channel for that report: one GameEvent::PassRoll per rolled die, as
        // StepPass and the bb2016 hook emit (the bb2025 hook had the same gap: EVENTS red, elf_sk
        // bb2025 seed 1000620).
        let mut roll_event: Option<GameEvent> = None;
        // Java bb2020 :80-81: the existing PassState gets the thrower square on every execution.
        game.pass_thrower_coordinate = game.thrower_id.as_deref().and_then(|id| game.field_model.player_coordinate(id));
        if do_roll {
            use ffb_mechanics::pass_result::PassResult as PR;
            let state_result = if !using_modifying && raw_result == PR::ACCURATE { PR::INACCURATE } else { raw_result };
            // Java bb2020 :141 `passState.setResult(state.result)` (R5.4d2).
            game.pass_result = Some(state_result.get_name().to_string());
            let re_rolled = self.re_rolled_action.as_deref() == Some(REROLLED_ACTION_PASS)
                && self.re_roll_source.is_some();
            roll_event = Some(GameEvent::PassRoll {
                player_id: game.thrower_id.clone().unwrap_or_default(),
                target: self.minimum_roll,
                distance: PassingDistance::LongBomb,
                roll: self.roll,
                result: match state_result {
                    PR::FUMBLE | PR::SAVED_FUMBLE => PassOutcome::Fumble,
                    PR::WILDLY_INACCURATE => PassOutcome::WildlyInaccurate,
                    _ => PassOutcome::Inaccurate,
                },
                rerolled: re_rolled,
            });
            let mut report = ReportPassRoll::new(
                game.thrower_id.clone(),
                // Java ReportPassRoll: ACCURATE || (hailMary && INACCURATE)
                matches!(state_result, PR::ACCURATE | PR::INACCURATE),
                self.roll,
                self.minimum_roll,
                re_rolled,
                report_mods.clone(),
                Some(PassingDistance::LongBomb.name().to_string()),
                game.thrower_action == Some(ffb_model::enums::PlayerAction::HailMaryBomb),
                Some(state_result.get_name().to_string()),
                true,
                None,
            );
            if let Some((skill, st)) = stat_used {
                report = report.with_stat_value(skill.category_and_name_for(game.rules).1.to_string(), st);
            }
            game.report_list.add(report);
        }

        // Java PassBehaviour :159-176 — fumble reroll cascade: the pass-skill re-roll is a
        // DialogSkillUseParameter (the coach may decline!), then the team reroll offer.
        // The old code auto-used the skill source: correct for the RANDOM contract
        // (ParityRunner answers every SKILL_USE with USE for free) but the HEURISTIC scores
        // it (HeuristicDriver.useSkill "Pass" w=0.50, two sampler draws) and can DECLINE —
        // elf bb2025 seed 51: Java declines the fumbled HMP's Pass re-roll (JSKILL idx=1)
        // while Rust silently re-rolled. Prompt like StepPass.pass_skill_offer instead.
        // `skillbehaviour/bb2020/PassBehaviour.java:148-184`: the cascade runs for FUMBLE,
        // WILDLY_INACCURATE **and SAVED_FUMBLE**. A saved fumble is offered the Pass-skill
        // re-roll first; without one it takes the SAVED_FUMBLE arm (lines 162-173) and no team
        // re-roll is asked.
        let mut saved_fumble_arm = false;
        if (is_fumble || wildly) && self.re_rolled_action.is_none() {
            // Java bb2020 :151: `getModifyingSkill(...)` (its ReportModifiedPassResult is a side
            // effect), offered with the Pass-skill and the team re-roll dialogs below.
            let modification = hm::modifying_skill(game, self.roll, &hm_mods, bomb_action);
            if !self.pass_skill_used {
                if let Some(source) = crate::step::abstract_step_with_re_roll::find_skill_reroll_source(game, REROLLED_ACTION_PASS) {
                    // Java: state.passSkillUsed = true; showDialog(DialogSkillUseParameter(
                    //   throwerId, passingReroll.getSkill(game), state.minimumRoll, modificationSkill))
                    self.pass_skill_used = true;
                    game.pass_skill_used = true; // Java bb2020 :157 passState.setPassSkillUsed(true)
                    self.pass_skill_source = Some(source.name.clone());
                    let skill_id = ffb_model::enums::SkillId::from_class_name(&source.name)
                        .unwrap_or(ffb_model::enums::SkillId::Pass);
                    // Java: showDialog(..., actingTeam.hasPlayer(game.getThrower()))
                    let thrower = game.thrower_id.clone();
                    let stop = thrower.as_deref().map(|t| if game.home_playing {
                        game.team_home.has_player(t)
                    } else {
                        game.team_away.has_player(t)
                    }).unwrap_or(false);
                    let minimum_roll = self.minimum_roll;
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: thrower,
                                skill: Some(skill_id),
                                minimum_roll,
                                modifying_skill: modification,
                                ..Default::default()
                            },
                        ),
                        stop,
                    );
                    return with_roll_event(StepOutcome::cont().with_prompt(
                        ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: game.thrower_id.clone().unwrap_or_default(),
                            skill_id: skill_id as u16,
                            skill_name: source.name.clone(),
                        },
                    ), roll_event);
                }
            }
            // Java bb2020 :175-176: askForReRollIfAvailable(gameState, actingPlayer, PASS,
            // minimumRoll, false, modificationSkill) -- `fumble` only feeds the dialog; with a
            // modification skill the properties dialog carries it and it is offered even without a
            // team re-roll (the StepPass handling of the same call).
            if self.saved_fumble {
                // Java :150 `step.setReRolledAction(PASS)`, then the SAVED_FUMBLE arm.
                self.re_rolled_action = Some(REROLLED_ACTION_PASS.into());
                saved_fumble_arm = true;
            } else {
                let mut prompt = ask_for_reroll_if_available(game, REROLLED_ACTION_PASS, self.minimum_roll, false);
                if prompt.is_none() && modification.is_some() {
                    let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
                    prompt = Some(ffb_model::prompts::AgentPrompt::ReRollOffer {
                        source: ReRollSource::new("TRR"),
                        action: REROLLED_ACTION_PASS.to_owned(),
                        re_roll_skill: None, team_re_roll_option: true,
                        team_id,
                    });
                }
                if prompt.is_some() && modification.is_some() {
                    let acting = game.acting_player.player_id.clone();
                    crate::step::util_server_re_roll::show_re_roll_properties_dialog(
                        game, acting.as_deref(), REROLLED_ACTION_PASS, self.minimum_roll, false, None, modification, Vec::new());
                }
                if let Some(prompt) = prompt {
                    self.re_rolled_action = Some(REROLLED_ACTION_PASS.into());
                    self.re_roll_source = Some("TRR".into());
                    return with_roll_event(StepOutcome::cont().with_prompt(prompt), roll_event);
                }
            }
        } else if do_roll && (is_fumble || wildly) && self.using_modifying_skill.is_none() {
            // Java bb2020 :180-183: a re-rolled pass that fails again offers the modifying skill.
            if let Some(prompt) = hm::show_use_modifying_skill_dialog(self.using_modifying_skill, self.roll, game, &hm_mods, bomb_action) {
                return with_roll_event(StepOutcome::cont().with_prompt(prompt), roll_event);
            }
        }

        // Java line 149: result = (raw == ACCURATE) ? INACCURATE : raw
        // Both ACCURATE (4+) and raw INACCURATE (2-3) become INACCURATE in state.
        // FUMBLE stays FUMBLE; SAVED_FUMBLE stays SAVED_FUMBLE.
        self.result = Some(if is_fumble {
            PassOutcome::Fumble  // Java: FUMBLE or SAVED_FUMBLE; model has no SAVED_FUMBLE variant
        } else if wildly {
            PassOutcome::WildlyInaccurate
        } else {
            PassOutcome::Inaccurate  // Java: INACCURATE (includes converted ACCURATE)
        });

        // Java PassBehaviour :188-217 — the ball placement follows the result:
        //   SAVED_FUMBLE → ball at the THROWER, not moving, GOTO;
        //   FUMBLE       → ball at the THROWER (moving), publish SCATTER_BALL mode, GOTO;
        //   INACCURATE   → ball at the PASS COORDINATE (MissedPass scatters from there), NEXT.
        // Note the ball is relocated to the thrower even when the thrower did not carry it —
        // the turn-start snapshot can offer a Hail Mary to a player who has since lost the ball,
        // and Java still drops THE ball at the thrower (elf bb2025 seed 83 i=75).
        let thrower_coord = game.thrower_id.as_deref()
            .and_then(|id| game.field_model.player_coordinate(id));
        let is_bomb = game.thrower_action == Some(ffb_model::enums::PlayerAction::HailMaryBomb);
        let label = self.goto_label_on_failure.clone();
        let out = if is_fumble && self.saved_fumble {
            // Java bb2020 PassBehaviour, a SAVED_FUMBLE, read literally:
            //   lines 162-173 (first pass only): a bomb is cleared and CATCHER_ID null,
            //     CATCH_SCATTER_THROW_IN_MODE null, DONT_DROP_FUMBLE true are published; a ball
            //     goes back to the thrower, not moving; next action GOTO failure label.
            //   `doNextStep` is still true, so lines 186-205 run as well: PASS_FUMBLE false, and
            //     because the result is not FUMBLE the "else" arm puts a bomb on the thrower's
            //     square (not moving) and the BALL ON THE PASS COORDINATE, and sets NEXT_STEP,
            //     which replaces the GOTO.
            // So a saved Hail Mary fumble continues like a missed one. The bb2025 class has a
            // separate SAVED_FUMBLE arm with the GOTO; this edition's does not.
            let mut out = StepOutcome::next();
            if saved_fumble_arm {
                if is_bomb {
                    out = out.publish(StepParameter::CatcherId(None))
                        .publish(StepParameter::CatchScatterThrowInModeCleared)
                        .publish(StepParameter::DontDropFumble(true));
                } else {
                    game.field_model.ball_moving = false;
                }
            }
            if is_bomb {
                game.field_model.bomb_coordinate = thrower_coord;
                game.field_model.bomb_moving = false;
            } else {
                game.field_model.ball_coordinate = game.pass_coordinate;
            }
            out.publish(StepParameter::PassFumble(false))
                .publish(StepParameter::PassResultParam(PassOutcome::Inaccurate))
        } else if is_fumble {
            if is_bomb {
                game.field_model.bomb_coordinate = thrower_coord;
                StepOutcome::goto(&label)
                    .publish(StepParameter::PassFumble(true))
            } else {
                game.field_model.ball_coordinate = thrower_coord;
                StepOutcome::goto(&label)
                    .publish(StepParameter::PassFumble(true))
                    .publish(StepParameter::CatchScatterThrowInMode(
                        ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode::ScatterBall))
            }
        } else {
            if is_bomb {
                game.field_model.bomb_coordinate = thrower_coord;
                game.field_model.bomb_moving = false;
            } else {
                game.field_model.ball_coordinate = game.pass_coordinate;
            }
            let out = StepOutcome::next()
                .publish(StepParameter::PassFumble(false));
            // Java bb2020 StepMissedPass reads PassState.result; Rust hands it over as a parameter.
            out.publish(StepParameter::PassResultParam(
                if wildly { PassOutcome::WildlyInaccurate } else { PassOutcome::Inaccurate }))
        };
        with_roll_event(out, roll_event)
    }
}

/// Attach the hook's PassRoll event (if this entry rolled) to whichever outcome it returns.
fn with_roll_event(out: StepOutcome, roll_event: Option<GameEvent>) -> StepOutcome {
    match roll_event {
        Some(ev) => out.with_event(ev),
        None => out,
    }
}


/// The re-roll a Pass command hook sets: Java `step.setReRolledAction(action)` and
/// `step.setReRollSource(isSkillUsed ? ReRollSources.PASS : null)`.
fn set_re_roll(step_state: &mut dyn std::any::Any, action: &str, skill_used: bool) -> crate::step::framework::StepCommandStatus {
    if let Some(hs) = step_state.downcast_mut::<crate::model::step_modifier::RerollHookState>() {
        hs.re_rolled_action = Some(action.to_string());
        hs.re_roll_source = skill_used.then(|| format!("{:?}", ffb_model::enums::SkillId::Pass));
    }
    crate::step::framework::StepCommandStatus::ExecuteStep
}

/// Java (AbstractPassBehaviour): the StepPass modifier -- its execute hook does nothing, its command hook takes the
/// Pass skill's re-roll answer.
pub struct PassStepPassModifier;

impl crate::model::step_modifier::StepModifierTrait for PassStepPassModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Pass }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: ffb_model::enums::SkillId,
                      skill_used: bool) -> crate::step::framework::StepCommandStatus {
        set_re_roll(step_state, "PASS", skill_used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let name = reg.get(SkillId::Pass).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2020::pass_behaviour::"), "{name}");
    }
}
