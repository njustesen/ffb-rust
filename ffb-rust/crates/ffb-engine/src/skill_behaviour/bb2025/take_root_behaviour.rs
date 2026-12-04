/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.TakeRootBehaviour.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::step::framework::StepId;
use crate::step::bb2025::shared::step_take_root::{cancel_take_root_player_action, StepTakeRootHookState, TakeRootStatus};
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_model::enums::{PS_STANDING, ReRollSource, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::mechanics::{is_skill_roll_successful, minimum_roll_confusion};
use crate::step::framework::StepOutcome;

/// Take Root: roll 4+ or become rooted (cannot move) this turn.
pub struct TakeRootBehaviour;

impl TakeRootBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(TakeRootStepModifier));
        sb.register_step_modifier(Box::new(TakeRootPushbackStepModifier));
        registry.register(SkillId::TakeRoot, sb);
    }
}

impl Default for TakeRootBehaviour {
    fn default() -> Self { Self::new() }
}

// ── TakeRootPushbackStepModifier ─────────────────────────────────────────────

/// Java bb2025 `TakeRootBehaviour`'s second modifier: `StepModifier<StepPushback>(1)` — priority
/// 1, AHEAD of Stand Firm (2). A ROOTED defender is never pushed: the push is cancelled silently
/// (no ReportSkillUse) and the hook returns true, so Stand Firm never runs. Rust lacked it, so a
/// rooted Treeman fell through to Stand Firm's auto-stand-firm branch and reported AVOID_PUSH
/// (chaos_dwarf_vs_wood_elf bb2025 seed 2 i=72).
pub struct TakeRootPushbackStepModifier;

impl StepModifierTrait for TakeRootPushbackStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Pushback }

    fn priority(&self) -> i32 { 1 }

    fn handle_execute_step(
        &self,
        game: &mut Game,
        _rng: &mut GameRng,
        step_state: &mut dyn std::any::Any,
    ) -> bool {
        let state = step_state
            .downcast_mut::<crate::step::bb2025::block::step_pushback::StepPushbackHookState>()
            .expect("TakeRootPushbackStepModifier: step_state must be StepPushbackHookState");
        // Java: `playerState = fieldModel.getPlayerState(state.defender); if (playerState.isRooted())`
        // BB2016 has no TakeRootBehaviour pushback hook at all: its rooted defender is handled
        // by bb2016 StandFirmBehaviour's `isRooted()` branch (which reports AVOID_PUSH).
        if game.rules == ffb_model::enums::Rules::Bb2016 {
            return false;
        }
        let rooted = game.field_model.player_state(&state.defender_id)
            .map(|s| s.is_rooted()).unwrap_or(false);
        if !rooted {
            return false;
        }
        // Java: doPush = true; pushbackStack.clear(); publish STARTING_PUSHBACK_SQUARE(null),
        // FOLLOWUP_CHOICE(false), BALL_KNOCKED_LOSE(false), CATCH_SCATTER_THROW_IN_MODE(null).
        state.do_push = true;
        state.pushback_squares.clear();
        state.clear_pushback_stack = true;
        state.starting_pushback_square = None;
        state.published.push(crate::step::framework::StepParameter::FollowupChoice(false));
        // `skillbehaviour/bb2025/TakeRootBehaviour.java:106-107`; the bb2020 class stops at
        // FOLLOWUP_CHOICE.
        if game.rules == ffb_model::enums::Rules::Bb2025 {
            state.published.push(crate::step::framework::StepParameter::BallKnockedLoose(false));
            state.published.push(crate::step::framework::StepParameter::CatchScatterThrowInModeCleared);
        }
        // Java: if (UtilPlayer.hasBall(game, defender)) addReport(ReportEvent("Strip ball is
        // prevented as the player is rooted."))
        // BB2020's twin (`skillbehaviour/bb2020/TakeRootBehaviour`) stops at FOLLOWUP_CHOICE: no
        // strip-ball event (old_world_alliance_treeman bb2020 seed 53 @0).
        let defender_coord = game.field_model.player_coordinate(&state.defender_id);
        if game.rules == ffb_model::enums::Rules::Bb2025
            && defender_coord.is_some() && game.field_model.ball_coordinate == defender_coord
            && !game.field_model.ball_moving
        {
            game.report_list.add(ffb_model::report::mixed::report_event::ReportEvent::new(Some(
                "Strip ball is prevented as the player is rooted.".to_string(),
            )));
        }
        true
    }
}

// ── TakeRootStepModifier ──────────────────────────────────────────────────────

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

/// The bb2025 hook body (moved from the step). `cancel_take_root_player_action` is the step's
/// `cancelPlayerAction()`, which Java's hook calls on the step.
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
        // (Each edition has its own file since §R4.2; this one is the bb2025 class.)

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
        let started_standing = game.acting_player.old_player_state
            .or(hs.old_player_state)
            .map(|s| s.base() == PS_STANDING)
            .unwrap_or(true);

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
    use ffb_model::enums::{Rules, TurnMode, PlayerAction, PS_STANDING, PS_PRONE, PlayerState};
    use ffb_model::model::skill_def::SkillWithValue;
    use crate::step::framework::{test_team, StepAction};

    fn test_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_game_with_take_root() -> (Game, String) {
        let pid = "root".to_string();
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: pid.clone(),
            name: pid.clone(),
            nr: 1,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::TakeRoot, value: None }],
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        (game, pid)
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if ffb_model::util::rng::GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        TakeRootBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::TakeRoot).expect("TakeRoot must be registered");
        // Java registers two: the StepTakeRoot roll and the priority-1 StepPushback guard.
        assert_eq!(sb.get_step_modifiers().len(), 2);
        let pushback = sb.get_step_modifiers().iter()
            .find(|m| m.applies_to(StepId::Pushback)).expect("StepPushback modifier");
        assert_eq!(pushback.priority(), 1, "must run before Stand Firm (2)");
    }

    #[test]
    fn step_modifier_applies_to_correct_step() {
        let m = TakeRootStepModifier;
        assert!(m.applies_to(StepId::TakeRoot));
    }

    #[test]
    fn step_modifier_does_not_apply_to_wrong_step() {
        let m = TakeRootStepModifier;
        assert!(!m.applies_to(StepId::BlockRoll));
    }

    // NOTE (test equalization): `modifier_no_acting_player_returns_false` pruned - defensive
    // no-acting-player guard; Java's hook derefs game.getActingPlayer() unconditionally, the
    // state is inexpressible there.

    #[test]
    fn modifier_started_prone_skips_roll() {
        let m = TakeRootStepModifier;
        let (mut game, pid) = make_game_with_take_root();
        let mut hook = StepTakeRootHookState {
            re_rolled_action: None, re_roll_source: None,
            old_player_state: Some(PlayerState::new(PS_PRONE)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        assert!(!game.field_model.player_state(&pid).unwrap().is_rooted());
    }

    #[test]
    fn modifier_already_rooted_skips_roll() {
        let m = TakeRootStepModifier;
        let (mut game, pid) = make_game_with_take_root();
        let state = game.field_model.player_state(&pid).unwrap().change_rooted(true);
        game.field_model.set_player_state(&pid, state);
        let mut hook = StepTakeRootHookState {
            re_rolled_action: None, re_roll_source: None,
            old_player_state: Some(PlayerState::new(PS_STANDING)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        // still rooted, no crash
        assert!(game.field_model.player_state(&pid).unwrap().is_rooted());
    }

    #[test]
    fn modifier_failed_roll_roots_player() {
        let seed = seed_for_d6(1);
        let m = TakeRootStepModifier;
        let (mut game, pid) = make_game_with_take_root();
        let mut hook = StepTakeRootHookState {
            re_rolled_action: None, re_roll_source: None,
            old_player_state: Some(PlayerState::new(PS_STANDING)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(seed), &mut hook);
        assert!(game.field_model.player_state(&pid).unwrap().is_rooted());
    }

    #[test]
    fn modifier_successful_roll_not_rooted() {
        let seed = seed_for_d6(3);
        let m = TakeRootStepModifier;
        let (mut game, pid) = make_game_with_take_root();
        let mut hook = StepTakeRootHookState {
            re_rolled_action: None, re_roll_source: None,
            old_player_state: Some(PlayerState::new(PS_STANDING)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(seed), &mut hook);
        assert!(!game.field_model.player_state(&pid).unwrap().is_rooted());
    }

    #[test]
    fn modifier_failed_with_trr_sets_waiting() {
        let seed = seed_for_d6(1);
        let m = TakeRootStepModifier;
        let (mut game, _) = make_game_with_take_root();
        game.turn_data_home.rerolls = 1;
        let mut hook = StepTakeRootHookState {
            re_rolled_action: None, re_roll_source: None,
            old_player_state: Some(PlayerState::new(PS_STANDING)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(seed), &mut hook);
        assert!(hook.outcome.is_some());
        assert_eq!(
            hook.outcome.as_ref().unwrap().action,
            StepAction::Continue
        );
        assert_eq!(hook.updated_re_rolled_action.as_deref(), Some("TAKE_ROOT"));
    }

    #[test]
    fn modifier_declined_reroll_roots_player() {
        let m = TakeRootStepModifier;
        let (mut game, pid) = make_game_with_take_root();
        let mut hook = StepTakeRootHookState {
            re_rolled_action: Some("TAKE_ROOT".into()),
            re_roll_source: None, // declined
            old_player_state: Some(PlayerState::new(PS_STANDING)),
            status: TakeRootStatus::Success,
            outcome: None,
            updated_re_rolled_action: None, updated_re_roll_source: None,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        assert!(game.field_model.player_state(&pid).unwrap().is_rooted());
    }
}
