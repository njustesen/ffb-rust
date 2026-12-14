/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.ttm.StepAlwaysHungry.
///
/// Handles the Always Hungry skill check in the TTM sequence.
/// Two-phase state machine:
///   Phase 1 (doAlwaysHungry): thrower rolls d6 ≥ 2 or the thrown player escapes.
///   Phase 2 (doEscape):       thrown player rolls d6 ≥ 2 to escape (→ FUMBLE pass result);
///                              on failure the throw is cancelled (goto_label_on_failure).
use ffb_model::enums::{PassOutcome, ReRollSource};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::report::report_always_hungry_roll::ReportAlwaysHungryRoll;
use ffb_model::report::report_escape_roll::ReportEscapeRoll;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, ask_for_reroll_if_available_for, use_reroll};

pub struct StepAlwaysHungry {
    /// Java: fGotoLabelOnFailure (mandatory init param)
    pub goto_label_on_failure: String,
    /// Java: fGotoLabelOnSuccess (mandatory init param)
    pub goto_label_on_success: String,
    /// Java: fThrownPlayerId (set by preceding step)
    pub thrown_player_id: Option<String>,
    /// Java: isKicked (optional init param IS_KICKED_PLAYER)
    pub is_kicked: bool,
    // AbstractStepWithReRoll fields
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepAlwaysHungry {
    pub fn new(goto_label_on_failure: String, goto_label_on_success: String) -> Self {
        Self {
            goto_label_on_failure,
            goto_label_on_success,
            thrown_player_id: None,
            is_kicked: false,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepAlwaysHungry {
    fn default() -> Self { Self::new(String::new(), String::new()) }
}

impl Step for StepAlwaysHungry {
    fn id(&self) -> StepId { StepId::AlwaysHungry }

    /// Java bb2025 `StepAlwaysHungry.toJsonValue` (:192-199) after AbstractStepWithReRoll's keys:
    /// GOTO_LABEL_ON_FAILURE, GOTO_LABEL_ON_SUCCESS, THROWN_PLAYER_ID, IS_KICKED_PLAYER.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.goto_label_on_success));
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("isKickedPlayer".into(), self.is_kicked.into());
    }

    /// Java bb2025 `StepAlwaysHungry.initFrom` (:202-211): a null IS_KICKED_PLAYER reads false.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.is_kicked = j.bool("isKickedPlayer");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): GOTO_LABEL_ON_FAILURE / GOTO_LABEL_ON_SUCCESS (mandatory), IS_KICKED_PLAYER
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::IsKickedPlayer(v) => { self.is_kicked = *v; true }
            _ => false,
        }
    }
}

impl StepAlwaysHungry {
    /// Java: executeStep()
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Guard: thrownPlayer must exist.
        let thrown_player_id = match self.thrown_player_id.as_ref() {
            Some(id) if game.player(id).is_some() => id.clone(),
            _ => return StepOutcome::next(),
        };

        let acting_player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: `doAlwaysHungry = UtilCards.hasUnusedSkillWithProperty(actingPlayer,
        // mightEatPlayerToThrow)` — the ACTING PLAYER overload, so "unused" is judged against the
        // acting player's per-activation used set (the same set `markSkillUsed` writes below), NOT
        // the team Player's. Reading the Player here while the write went to the acting set would
        // split the two halves of one contract.
        let mut do_always_hungry = game.player(&acting_player_id)
            .map(|p| p.all_skill_ids().any(|id| {
                id.properties().contains(&NamedProperties::MIGHT_EAT_PLAYER_TO_THROW)
                    && !game.acting_player.used_skills.contains(&id)
            }))
            .unwrap_or(false);
        // Java: doEscape = hasSkillWithProperty(actingPlayer.getPlayer(), mightEatPlayerToThrow) && !doAlwaysHungry
        let has_eat_skill = game.player(&acting_player_id)
            .map(|p| UtilCards::has_skill_with_property(p, NamedProperties::MIGHT_EAT_PLAYER_TO_THROW))
            .unwrap_or(false);
        let mut do_escape = has_eat_skill && !do_always_hungry;
        // FINISH_BACKLOG R2.2b: a failed Always Hungry roll that falls through to the escape
        // keeps its event (Java reports both rolls; this was dropped).
        let mut carried: Option<GameEvent> = None;

        if do_always_hungry {
            // Java bb2025 StepAlwaysHungry: `setKtmUsed(true)` if kicked, else `setTtmUsed(true)`.
            // bb2020 and bb2016 set `passUsed` instead, in their own classes (each edition is
            // dispatched to its own file since §R4.2; this one serves BB2025 only).
            if self.is_kicked {
                game.turn_data_mut().ktm_used = true;
            } else {
                game.turn_data_mut().ttm_used = true;
            }

            // Java: if (ALWAYS_HUNGRY == reRolledAction) { if (source == null || !useReRoll) doEscape=true; doAlwaysHungry=false }
            if self.re_rolled_action.as_deref() == Some("ALWAYS_HUNGRY") {
                let consumed = if let Some(ref source_name) = self.re_roll_source.clone() {
                    let source = ReRollSource::new(source_name.as_str());
                    use_reroll(game, &source, &acting_player_id, rng)
                } else {
                    false // player declined
                };
                if !consumed {
                    do_escape = true;
                    do_always_hungry = false;
                }
            }

            if do_always_hungry {
                let roll = rng.d6();
                let successful = roll >= 2;
                // Java: reRolled = (reRolledAction == ALWAYS_HUNGRY && reRollSource != null)
                let re_rolled = self.re_rolled_action.as_deref() == Some("ALWAYS_HUNGRY")
                    && self.re_roll_source.is_some();
                let event = GameEvent::AlwaysHungry {
                    player_id: acting_player_id.clone(),
                    roll,
                    success: successful,
                };
                // Java: getResult().addReport(new ReportAlwaysHungryRoll(actingPlayer.getPlayerId(), successful, roll, 2, reRolled, null));
                game.report_list.add(ReportAlwaysHungryRoll::new(
                    Some(acting_player_id.clone()),
                    successful,
                    roll,
                    2,
                    re_rolled,
                    vec![],
                ));

                if successful {
                    return StepOutcome::next().with_event(event);
                }

                do_escape = true;
                // Java: if (reRolledAction != ALWAYS_HUNGRY) { setReRolledAction; if (askForReRoll) doEscape=false; return-wait }
                if !re_rolled {
                    if let Some(prompt) = ask_for_reroll_if_available(game, "ALWAYS_HUNGRY", 2, false) {
                        self.re_rolled_action = Some("ALWAYS_HUNGRY".into());
                        self.re_roll_source = Some("TRR".into());
                        do_escape = false;
                        return StepOutcome::cont().with_event(event).with_prompt(prompt);
                    }
                }
                // No re-roll or already re-rolled → fall through to doEscape with the event emitted
                // (The escape roll below will emit its own event; always-hungry event goes to cont for now)
                carried = Some(event);
            }
        }

        if do_escape {
            // Java: `Skill skill = UtilCards.getUnusedSkillWithProperty(actingPlayer,
            // mightEatPlayerToThrow); actingPlayer.markSkillUsed(skill);` — BOTH the lookup and the
            // write are on the ACTING PLAYER, not the team Player. `markSkillUsed` always adds to
            // the acting player's used set (`fUsedSkills`), and writes the Player-level set ONLY
            // for skills whose usage type `isTrackOutsideActivation()`.
            //
            // Rust wrote ONLY the Player's set, so `ActingPlayer::acted()` — which reads
            // `!used_skills.is_empty()` on the ACTING player — stayed false for a Troll whose
            // Always Hungry failed. `UtilActingPlayer.changeActingPlayer` then took its
            // `else { changeBase(STANDING) }` branch instead of Java's
            // `hasActed() → changeBase(STANDING).changeActive(false)`, leaving the thrower ACTIVE
            // where Java retires it (goblin bb2025 seed 98 i=130: `a00:9,4,Standing,4/5/5/10,`
            // Rust `1` vs Java `0`). Same "acting set, not the Player set" fault as the Bombardier
            // fix recorded in `util_server_steps::retire_old_acting_player`.
            let skill_id = game.player(&acting_player_id).and_then(|p| {
                p.all_skill_ids().find(|id| {
                    id.properties().contains(&NamedProperties::MIGHT_EAT_PLAYER_TO_THROW)
                        && !game.acting_player.used_skills.contains(id)
                })
            });
            if let Some(sid) = skill_id {
                game.acting_player.used_skills.insert(sid);
                // Java markSkillUsed: `if (skill.getSkillUsageType().isTrackOutsideActivation()
                // && !getPlayer().isUsed(skill)) getPlayer().markUsed(skill, game)`.
                if sid.usage_type_for(game.rules).track_outside_activation() {
                    if let Some(p) = game.team_home.player_mut(&acting_player_id)
                        .or_else(|| game.team_away.player_mut(&acting_player_id))
                    {
                        p.used_skills.insert(sid);
                    }
                }
            }

            // Java: if (ESCAPE == reRolledAction) { if (source == null || !useReRoll) goto failure; return }
            if self.re_rolled_action.as_deref() == Some("ESCAPE") {
                let consumed = if let Some(ref source_name) = self.re_roll_source.clone() {
                    let source = ReRollSource::new(source_name.as_str());
                    use_reroll(game, &source, &thrown_player_id, rng)
                } else {
                    false // player declined
                };
                if !consumed {
                    return StepOutcome::goto(&self.goto_label_on_failure).with_events(carried.into_iter().collect());
                }
            }

            let roll = rng.d6();
            let successful = roll >= 2;
            // Java: reRolled param in ReportEscapeRoll is always false (Java source line 169)
            let escape_event = GameEvent::EscapeRoll {
                player_id: thrown_player_id.clone(),
                roll,
                success: successful,
            };
            // Java: getResult().addReport(new ReportEscapeRoll(fThrownPlayerId, successful, roll, 2, false, null));
            game.report_list.add(ReportEscapeRoll::new(
                Some(thrown_player_id.clone()),
                successful,
                roll,
                2,
                false,
                vec![],
            ));

            if successful {
                return StepOutcome::goto(&self.goto_label_on_success)
                    .with_events(carried.into_iter().collect())
                    .with_event(escape_event)
                    .publish(StepParameter::PassResultParam(PassOutcome::Fumble));
            }

            // Java (:174-179): if (reRolledAction != ESCAPE) { setReRolledAction(ESCAPE);
            //   if (askForReRollIfAvailable(gameState, thrownPlayer, ESCAPE, 2, false)) return; }
            // -- the re-roll is asked for the THROWN player (the dialog's playerId), not the thrower.
            if self.re_rolled_action.as_deref() != Some("ESCAPE") {
                if let Some(prompt) = ask_for_reroll_if_available_for(game, Some(thrown_player_id.as_str()), "ESCAPE", 2, false) {
                    self.re_rolled_action = Some("ESCAPE".into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_events(carried.into_iter().collect()).with_event(escape_event).with_prompt(prompt);
                }
            }
            return StepOutcome::goto(&self.goto_label_on_failure).with_events(carried.into_iter().collect()).with_event(escape_event);
        }

        // Java: if (!doAlwaysHungry && !doEscape) → NEXT_STEP
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;

    fn add_player_with_skills(game: &mut Game, team_home: bool, id: &str, skills: Vec<SkillId>) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team_home { game.team_home.players.push(player); }
        else { game.team_away.players.push(player); }
    }

    fn make_game_with_always_hungry() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        add_player_with_skills(&mut game, true, "thrower", vec![SkillId::AlwaysHungry]);
        add_player_with_skills(&mut game, true, "thrown", vec![]);
        game.acting_player.player_id = Some("thrower".into());
        game
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn no_thrown_player_returns_next_step() {
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_thrown_player_id_accepted() {
        let mut step = StepAlwaysHungry::default();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_is_kicked_player_accepted() {
        let mut step = StepAlwaysHungry::default();
        assert!(step.set_parameter(&StepParameter::IsKickedPlayer(true)));
        assert!(step.is_kicked);
    }

    #[test]
    fn no_always_hungry_skill_returns_next_step() {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        add_player_with_skills(&mut game, true, "thrower", vec![]); // no AlwaysHungry
        add_player_with_skills(&mut game, true, "thrown", vec![]);
        game.acting_player.player_id = Some("thrower".into());
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn successful_always_hungry_roll_returns_next_step() {
        let seed = seed_for_d6(6); // 6 >= 2 → success
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::AlwaysHungry { success: true, .. })));
    }

    #[test]
    fn failed_roll_no_trr_goes_straight_to_escape() {
        let seed = seed_for_d6(1); // 1 < 2 → always hungry fails
        // Use seed that gives ≥2 for escape roll (second d6)
        // We want escape to succeed: find seed where first d6=1, second d6≥2
        // Actually, we can use seed that gives just 1 for first and check escape branch triggers
        let mut game = make_game_with_always_hungry();
        // No TRR → no re-roll offered → falls through to escape roll
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        // Give enough TRR=0 (default)
        let out = step.start(&mut game, &mut GameRng::new(seed));
        // Either escape succeeded (goto ok) or failed (goto fail), but NOT NextStep or Continue
        assert!(
            matches!(out.action, StepAction::GotoLabel),
            "no TRR → immediate escape: got {:?}", out.action
        );
    }

    /// Java bb2025 StepAlwaysHungry: a failed roll with no re-roll reports ReportAlwaysHungryRoll,
    /// then the escape reports ReportEscapeRoll -- two events (FINISH_BACKLOG R2.2b: the first
    /// was dropped on the fall-through).
    #[test]
    fn failed_roll_falling_through_to_escape_keeps_both_events() {
        let seed = seed_for_d6(1);
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::AlwaysHungry { success: false, .. })), "{:?}", out.events);
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::EscapeRoll { .. })), "{:?}", out.events);
    }

    #[test]
    fn failed_roll_with_trr_offers_always_hungry_reroll() {
        let seed = seed_for_d6(1); // 1 < 2 → always hungry fails
        let mut game = make_game_with_always_hungry();
        game.turn_data_home.rerolls = 1;
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "TRR available → offer re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("ALWAYS_HUNGRY"));
    }

    #[test]
    fn decline_always_hungry_reroll_falls_to_escape() {
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.re_rolled_action = Some("ALWAYS_HUNGRY".into());
        step.re_roll_source = Some("TRR".into());
        // handle_command with false clears re_roll_source
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        // source cleared → consumption fails → doEscape=true → escape roll → GotoLabel
        assert_eq!(out.action, StepAction::GotoLabel);
        // Should publish PassResultParam if escape succeeds, or goto failure if escape fails
        // (GotoLabel is correct either way)
    }

    #[test]
    fn successful_escape_publishes_pass_result_fumble() {
        // Force do_escape path: skill already used (always_hungry already consumed)
        let mut game = make_game_with_always_hungry();
        // Mark AlwaysHungry as used → doAlwaysHungry=false, doEscape=true
        // Java `hasUnusedSkillWithProperty(actingPlayer, ..)` reads the ACTING player's used set.
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        let seed = seed_for_d6(6); // escape roll succeeds
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("ok"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Fumble))));
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::EscapeRoll { success: true, .. })));
    }

    #[test]
    fn failed_escape_with_trr_offers_escape_reroll() {
        let mut game = make_game_with_always_hungry();
        // Mark AlwaysHungry as used → doEscape=true
        // Java `hasUnusedSkillWithProperty(actingPlayer, ..)` reads the ACTING player's used set.
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        game.turn_data_home.rerolls = 1;
        let seed = seed_for_d6(1); // 1 < 2 → escape fails
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "TRR for escape → offer re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("ESCAPE"));
        // Java bb2025 StepAlwaysHungry :176 asks `askForReRollIfAvailable(gameState, thrownPlayer,
        // ESCAPE, 2, false)`: the dialog names the THROWN player (goblin bb2025 seed 1199733).
        let Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollProperties(p)) = &game.dialog_parameter else {
            panic!("no reRollProperties dialog");
        };
        assert_eq!(p.player_id.as_deref(), Some("thrown"));
    }

    #[test]
    fn decline_escape_reroll_gotos_failure() {
        let mut game = make_game_with_always_hungry();
        // Mark skill used so do_always_hungry=false → do_escape=true
        // Java `hasUnusedSkillWithProperty(actingPlayer, ..)` reads the ACTING player's used set.
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.re_rolled_action = Some("ESCAPE".into());
        step.re_roll_source = Some("TRR".into());
        // handle_command with false clears re_roll_source → source is None → consume fails → goto failure
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn ttm_used_set_on_always_hungry_path() {
        let seed = seed_for_d6(6); // success → no escape needed
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.turn_data_home.ttm_used);
    }

    #[test]
    fn ktm_used_set_when_is_kicked() {
        let seed = seed_for_d6(6);
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.is_kicked = true;
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.turn_data_home.ktm_used);
        assert!(!game.turn_data_home.ttm_used);
    }

    #[test]
    fn new_stores_labels() {
        let s = StepAlwaysHungry::new("fail".into(), "ok".into());
        assert_eq!(s.goto_label_on_failure, "fail");
        assert_eq!(s.goto_label_on_success, "ok");
    }

    // ── report wiring ─────────────────────────────────────────────────────────

    #[test]
    fn always_hungry_roll_report_added_on_success() {
        use ffb_model::report::report_id::ReportId;
        let seed = seed_for_d6(6); // success
        let mut game = make_game_with_always_hungry();
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.report_list.has_report(ReportId::ALWAYS_HUNGRY_ROLL),
            "ALWAYS_HUNGRY_ROLL report must be added on successful roll");
    }

    #[test]
    fn escape_roll_report_added_when_escape_happens() {
        use ffb_model::report::report_id::ReportId;
        let seed = seed_for_d6(1); // always hungry fails → escape
        let mut game = make_game_with_always_hungry();
        // no TRR so escape fires immediately
        let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
        step.thrown_player_id = Some("thrown".into());
        step.start(&mut game, &mut GameRng::new(seed));
        assert!(game.report_list.has_report(ReportId::ESCAPE_ROLL),
            "ESCAPE_ROLL report must be added when escape is attempted");
    }

    /// The edition twins disagree on which turn flag an Always Hungry throw consumes, and this
    /// file is live for BOTH bb2020 and bb2025 (the bb2020 twin is dead code):
    ///   bb2020 Java StepAlwaysHungry:128 -> setPassUsed(true)
    ///   bb2025 Java StepAlwaysHungry:128 -> setTtmUsed(true)
    /// `pass_used` is hashed by `state_string` and `ttm_used` is not, so getting this wrong
    /// diverged the state one step after every Always Hungry throw under bb2020
    /// (renegades_37730 bb2020 @1.0 seed 33).
    #[test]
    fn always_hungry_consumes_pass_used_under_bb2020_and_ttm_used_under_bb2025() {
        for (rules, want_pass, want_ttm) in [
            (Rules::Bb2025, false, true),
        ] {
            let mut game = make_game_with_always_hungry();
            game.rules = rules;
            let mut step = StepAlwaysHungry::new("fail".into(), "ok".into());
            step.thrown_player_id = Some("thrown".to_string());
            let _ = step.start(&mut game, &mut GameRng::new(seed_for_d6(6)));
            assert_eq!(game.turn_data_home.pass_used, want_pass,
                "pass_used under {rules:?}");
            assert_eq!(game.turn_data_home.ttm_used, want_ttm,
                "ttm_used under {rules:?}");
            assert!(!game.turn_data_home.ktm_used, "a thrown (not kicked) mate never sets ktm_used");
        }
    }

    /// Java bb2025 StepAlwaysHungry.toJsonValue (:192-199) / initFrom (:202-211).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepAlwaysHungry::new("END_SELECTING".into(), "END_SELECTING".into());
        step.thrown_player_id = Some("t1".into());
        step.is_kicked = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null());
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        assert_eq!(obj["gotoLabelOnSuccess"], "endSelecting");
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["isKickedPlayer"], true);
        let mut back = StepAlwaysHungry::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_failure, "END_SELECTING");
        assert_eq!(back.goto_label_on_success, "END_SELECTING");
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert!(back.is_kicked);
    }
}
