/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.block.StepProjectileVomit`.
///
/// Step in the block sequence to handle skill PROJECTILE_VOMIT.
///
/// Needs to be initialized with stepParameter GOTO_LABEL_ON_FAILURE.
/// Needs to be initialized with stepParameter GOTO_LABEL_ON_SUCCESS.
///
/// Expects stepParameter USING_VOMIT to be set by a preceding step.
use ffb_model::enums::ApothecaryMode;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::mixed::report_projectile_vomit::ReportProjectileVomit;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::re_rolled_action::ReRolledAction;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::DropPlayerContext;
use crate::injury::injuryType::injury_type_projectile_vomit::InjuryTypeProjectileVomit;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use crate::step::util_server_injury::handle_injury;

/// Java: `StepProjectileVomit` (mixed/block, BB2020 + BB2025).
#[derive(Debug, Default)]
pub struct StepProjectileVomit {
    /// Java: `fGotoLabelOnSuccess` — mandatory init parameter.
    goto_label_on_success: String,
    /// Java: `fGotoLabelOnFailure` — mandatory init parameter.
    goto_label_on_failure: String,
    /// Java: `usingVomit`
    using_vomit: bool,
    /// AbstractStepWithReRoll embedded state.
    re_roll: ReRollState,
}

impl StepProjectileVomit {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let acting_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: if (actingPlayer.getPlayer().hasSkillProperty(NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFail) && usingVomit)
        let has_vomit_skill = game.player(&acting_id)
            .map(|p| p.has_skill_property(NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL))
            .unwrap_or(false);

        if !(has_vomit_skill && self.using_vomit) {
            // Java: else { getResult().setNextAction(StepAction.NEXT_STEP) }
            return StepOutcome::next();
        }

        // Java: actingPlayer.markSkillUsed(NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFail)
        // -- `getPlayer().getSkillWithProperty(property)`, then the activation's set (and the
        // player's only for a skill tracked outside the activation).
        if let Some(sid) = game.player(&acting_id).and_then(|p| p.all_skill_ids().find(|id|
            id.properties().contains(&NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL)))
        {
            crate::step::util_server_steps::mark_skill_used(game, &acting_id, sid);
        }

        let mut drop_self = false;
        let mut vomit_event: Option<GameEvent> = None;

        // Java: if (ReRolledActions.PROJECTILE_VOMIT == getReRolledAction()) {
        //         if ((getReRollSource() == null) || !UtilServerReRoll.useReRoll(...))
        //           dropSelf = true; }
        let is_vomit_reroll = self.re_roll.re_rolled_action.as_ref()
            .map(|a| a.name == "PROJECTILE_VOMIT")
            .unwrap_or(false);

        if is_vomit_reroll {
            if let Some(ref source) = self.re_roll.re_roll_source.clone() {
                if !use_reroll(game, source, &acting_id, rng) {
                    drop_self = true;
                }
            } else {
                drop_self = true;
            }
        }

        if !drop_self {
            // Java: int roll = getGameState().getDiceRoller().rollSkill()
            let roll = rng.d6();
            let minimum_roll = DiceInterpreter::minimum_roll_projectile_vomit();
            let successful = roll >= minimum_roll;

            let defender_id = game.defender_id.clone().unwrap_or_default();
            vomit_event = Some(GameEvent::ProjectileVomitRoll {
                attacker_id: acting_id.clone(),
                defender_id: defender_id.clone(),
                roll,
                success: successful,
                rerolled: is_vomit_reroll,
            });

            // Java: getResult().addReport(new ReportProjectileVomit(actingPlayer.getPlayerId(), successful, roll, minimumRoll, reRolled, game.getDefenderId()))
            game.report_list.add(ReportProjectileVomit::new(
                Some(acting_id.clone()),
                successful,
                roll,
                minimum_roll,
                is_vomit_reroll,
                game.defender_id.clone(),
            ));
            game.step_sound = Some(ffb_model::model::SoundId::VOMIT);

            if successful {
                let defender_coord = game.field_model.player_coordinate(&defender_id)
                    .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));

                // Java: InjuryResult injuryResultDefender = UtilServerInjury.handleInjury(...)
                let mut injury_type = InjuryTypeProjectileVomit::new();
                let injury_result = handle_injury(
                    game, rng, &mut injury_type,
                    Some(&acting_id.clone()), &defender_id,
                    defender_coord, None, None, ApothecaryMode::Defender,
                );

                // Java: publishParameter(new StepParameter(DROP_PLAYER_CONTEXT, new DropPlayerContext(...)))
                let ctx = DropPlayerContext {
                    injury_result: Some(Box::new(injury_result)),
                    end_turn: false,
                    eligible_for_safe_pair_of_hands: true,
                    label: Some(self.goto_label_on_success.clone()),
                    player_id: Some(defender_id),
                    apothecary_mode: Some(ApothecaryMode::Defender),
                    // Java passes requiresArmourBreak = true: the victim only goes down when the
                    // vomit breaks armour (a failed vomit with intact armour leaves the vomiter standing).
                    requires_armour_break: true,
                    ..DropPlayerContext::new()
                };
                let out = StepOutcome::next()
                    .publish(StepParameter::DropPlayerContext(Box::new(ctx)));
                return if let Some(ev) = vomit_event { out.with_event(ev) } else { out };
            } else {
                // Java: if (getReRolledAction() == PROJECTILE_VOMIT || !askForReRollIfAvailable(...))
                if is_vomit_reroll {
                    drop_self = true;
                } else if let Some(prompt) = ask_for_reroll_if_available(game, "PROJECTILE_VOMIT", minimum_roll, false) {
                    self.re_roll.set_re_rolled_action(ReRolledAction::new("PROJECTILE_VOMIT"));
                    // Stash the *offered* source here (mirroring `AgentPrompt::ReRollOffer.source`)
                    // so `handle_command` has something to commit-or-discard based on the reply —
                    // same bug shape/fix as `step_trap_door.rs` / `step_move_ball_and_chain.rs`.
                    // Without this, `re_roll.re_roll_source` stays `None`, so the next
                    // `execute_step` call always forces `drop_self = true` regardless of the
                    // player's choice, meaning accepting the re-roll offer never re-rolled.
                    if let ffb_model::prompts::AgentPrompt::ReRollOffer { ref source, .. } = prompt {
                        self.re_roll.re_roll_source = Some(source.clone());
                    }
                    let out = StepOutcome::cont().with_prompt(prompt);
                    return if let Some(ev) = vomit_event { out.with_event(ev) } else { out };
                } else {
                    drop_self = true;
                }
            }
        }

        if drop_self {
            let attacker_coord = game.field_model.player_coordinate(&acting_id)
                .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));

            // Java: InjuryResult injuryResultAttacker = UtilServerInjury.handleInjury(null, actingPlayer, ...)
            // SELF_INJURY_HAS_ATTACKER (n99 bc130db9d, 06-21; n100 keeps the bb2020 copy at null):
            // the bb2025 step (mixed StepProjectileVomit.java:138 at 0909) passes the vomiter as
            // attacker of his own injury.
            let self_attacker = (game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::SELF_INJURY_HAS_ATTACKER))
                .then(|| acting_id.clone());
            let mut injury_type = InjuryTypeProjectileVomit::new();
            let injury_result = handle_injury(
                game, rng, &mut injury_type,
                self_attacker.as_deref(), &acting_id,
                attacker_coord, None, None, ApothecaryMode::Attacker,
            );

            let ctx = DropPlayerContext {
                injury_result: Some(Box::new(injury_result)),
                end_turn: false,
                eligible_for_safe_pair_of_hands: true,
                label: Some(self.goto_label_on_failure.clone()),
                player_id: Some(acting_id),
                apothecary_mode: Some(ApothecaryMode::Attacker),
                // Java passes requiresArmourBreak = true: the victim only goes down when the
                // vomit breaks armour (a failed vomit with intact armour leaves the vomiter standing).
                requires_armour_break: true,
                ..DropPlayerContext::new()
            };
            let out = StepOutcome::next()
                .publish(StepParameter::DropPlayerContext(Box::new(ctx)));
            return if let Some(ev) = vomit_event { out.with_event(ev) } else { out };
        }

        StepOutcome::cont()
    }
}

impl Step for StepProjectileVomit {
    fn id(&self) -> StepId { StepId::ProjectileVomit }

    /// Java `toJsonValue` (:152-158) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_SUCCESS,
    /// GOTO_LABEL_ON_FAILURE, USING_VOMIT (a Java Boolean the block sequence always sets).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll.json_fields(obj);
        obj.insert("gotoLabelOnSuccess".into(), crate::step::step_json::label(&self.goto_label_on_success));
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("usingVomit".into(), self.using_vomit.into());
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_SUCCESS,
    /// GOTO_LABEL_ON_FAILURE, USING_VOMIT.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll.init_json(obj);
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.using_vomit = j.bool("usingVomit");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: StepCommandStatus commandStatus = super.handleCommand(pReceivedCommand)
        // Java: if (commandStatus == EXECUTE_STEP) executeStep()
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnSuccess(s) => { self.goto_label_on_success = s.clone(); true }
            StepParameter::GotoLabelOnFailure(s) => { self.goto_label_on_failure = s.clone(); true }
            StepParameter::UsingVomit(v) => { self.using_vomit = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::report::report_id::ReportId;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, state_bits: u32, skills: &[SkillId]) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: skills.iter().map(|&s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state_bits));
    }

    #[test]
    fn projectile_vomit_report_added_on_roll() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: true,
            ..Default::default()
        };
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING, &[SkillId::ProjectileVomit]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        // Add a defender
        game.team_home.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        // Check if ProjectileVomit skill has the needed property
        let has_prop = game.player("att")
            .map(|p| p.has_skill_property(NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL))
            .unwrap_or(false);
        assert!(has_prop, "Projectile Vomit must carry canPerformArmourRollInsteadOfBlockThatMightFail");
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(
            game.report_list.has_report(ReportId::PROJECTILE_VOMIT),
            "should add ReportProjectileVomit when vomit roll is made"
        );
    }

    /// §K: Java builds BOTH vomit drop contexts with `requiresArmourBreak = true` -- a failed
    /// vomit (roll 1) whose self-armour roll holds leaves the vomiter STANDING (snotling bb2025
    /// seed 5: Rust placed him prone). Walk seeds until both the success and the failure branch
    /// have published a context, and require the flag on each.
    #[test]
    fn both_vomit_drop_contexts_require_armour_break() {
        let (mut saw_hit, mut saw_self) = (false, false);
        for seed in 0..200u64 {
            let mut game = make_game();
            add_player(&mut game, "att", PS_STANDING, &[SkillId::ProjectileVomit]);
            game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
            game.team_home.players.push(Player { id: "def".into(), name: "def".into(), nr: 2,
                armour: 9, ..Default::default() });
            game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
            game.defender_id = Some("def".into());
            let mut step = StepProjectileVomit {
                goto_label_on_success: "success".into(),
                goto_label_on_failure: "failure".into(),
                using_vomit: true,
                ..Default::default()
            };
            let out = step.start(&mut game, &mut GameRng::new(seed));
            let Some(dpc) = out.published.iter().find_map(|p| match p {
                StepParameter::DropPlayerContext(c) => Some(c), _ => None }) else { continue };
            assert!(dpc.requires_armour_break, "seed {seed}: {:?}", dpc.label);
            match dpc.label.as_deref() { Some("success") => saw_hit = true, Some("failure") => saw_self = true, _ => {} }
            if saw_hit && saw_self { return; }
        }
        panic!("did not reach both branches: hit={saw_hit} self={saw_self}");
    }

    /// n99 (bc130db9d): from SELF_INJURY_HAS_ATTACKER a bb2025 vomiter's own injury names him
    /// as attacker (mixed StepProjectileVomit.java:138 at 0909); 3.2.0 :138 and the bb2020 copy
    /// (n100) pass null.
    #[test]
    fn a_failed_vomit_names_the_vomiter_as_attacker_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rules, rev, want) in [(Rules::Bb2025, "base", None), (Rules::Bb2025, "0909", Some("att")),
                                   (Rules::Bb2020, "0909", None)] {
            let mut seen = false;
            for seed in 0..200u64 {
                let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
                game.server_revision = ServerRevision::at(rev).unwrap();
                add_player(&mut game, "att", PS_STANDING, &[SkillId::ProjectileVomit]);
                game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
                game.team_home.players.push(Player { id: "def".into(), name: "def".into(), nr: 2,
                    armour: 9, ..Default::default() });
                game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
                game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
                game.defender_id = Some("def".into());
                let mut step = StepProjectileVomit {
                    goto_label_on_success: "success".into(), goto_label_on_failure: "failure".into(),
                    using_vomit: true, ..Default::default()
                };
                let out = step.start(&mut game, &mut GameRng::new(seed));
                let Some(dpc) = out.published.iter().find_map(|p| match p {
                    StepParameter::DropPlayerContext(c) => Some(c), _ => None }) else { continue };
                if dpc.label.as_deref() != Some("failure") { continue; }
                let ctx = dpc.injury_result.as_ref().unwrap().injury_context();
                assert_eq!(ctx.attacker_id.as_deref(), want, "{rules:?} {rev}");
                seen = true;
                break;
            }
            assert!(seen, "no failed vomit for {rules:?}");
        }
    }

    #[test]
    fn no_projectile_vomit_report_when_no_skill() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: true,
            ..Default::default()
        };
        let mut game = make_game();
        // Block skill has no canPerformArmourRollInsteadOfBlockThatMightFail property
        add_player(&mut game, "att", PS_STANDING, &[SkillId::Block]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(
            !game.report_list.has_report(ReportId::PROJECTILE_VOMIT),
            "should not add ReportProjectileVomit when skill is absent"
        );
    }

    #[test]
    fn without_vomit_skill_returns_next() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: true,
            ..Default::default()
        };
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        // Block skill has no canPerformArmourRollInsteadOfBlockThatMightFail property
        add_player(&mut game, "att", PS_STANDING, &[SkillId::Block]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn using_vomit_false_returns_next() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: false,
            ..Default::default()
        };
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        add_player(&mut game, "att", PS_STANDING, &[SkillId::ProjectileVomit]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "s".into(),
            goto_label_on_failure: "f".into(),
            ..Default::default()
        };
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_using_vomit() {
        let mut step = StepProjectileVomit::new();
        step.set_parameter(&StepParameter::UsingVomit(true));
        assert!(step.using_vomit);
    }

    #[test]
    fn set_parameter_goto_labels() {
        let mut step = StepProjectileVomit::new();
        step.set_parameter(&StepParameter::GotoLabelOnSuccess("s".into()));
        step.set_parameter(&StepParameter::GotoLabelOnFailure("f".into()));
        assert_eq!(step.goto_label_on_success, "s");
        assert_eq!(step.goto_label_on_failure, "f");
    }

    /// Regression test: the offered re-roll's `re_roll_source` must be stashed when the
    /// dialog is issued (same bug shape/fix as `step_trap_door.rs`). Before the fix,
    /// `execute_step`'s re-roll-offer branch called `set_re_rolled_action` but never
    /// touched `re_roll.re_roll_source`, so the *next* `execute_step` call (triggered by
    /// `handle_command`) always found `re_roll_source == None` and forced `drop_self = true`
    /// — accepting the re-roll offer never actually re-rolled, nor consumed the team re-roll.
    #[test]
    fn accepting_reroll_offer_stashes_source_and_consumes_trr() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: true,
            ..Default::default()
        };
        let mut game = make_game();
        // PutridRegurgitation registers canPerformArmourRollInsteadOfBlockThatMightFail.
        add_player(&mut game, "att", PS_STANDING, &[SkillId::PutridRegurgitation]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        game.team_home.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = false;

        // Seed 7 produces d6 == 1 on the first roll → failure triggers the re-roll offer
        // (same seed used by the analogous step_trap_door.rs regression test).
        let mut rng = GameRng::new(7);
        let out = step.start(&mut game, &mut rng);

        assert_eq!(out.action, StepAction::Continue);
        assert!(step.re_roll.re_roll_source.is_some(), "re_roll_source must be stashed when the offer is issued");

        let _ = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);

        assert_eq!(game.turn_data_home.rerolls, 0, "accepting the offer must consume the TRR");
    }

    #[test]
    fn declining_reroll_offer_clears_source_and_does_not_consume_trr() {
        let mut step = StepProjectileVomit {
            goto_label_on_success: "success".into(),
            goto_label_on_failure: "failure".into(),
            using_vomit: true,
            ..Default::default()
        };
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING, &[SkillId::PutridRegurgitation]);
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::ProjectileVomit);
        game.team_home.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = false;

        let mut rng = GameRng::new(7);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(step.re_roll.re_roll_source.is_some());

        let _ = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);

        assert!(step.re_roll.re_roll_source.is_none(), "declining must clear the stashed source");
        assert_eq!(game.turn_data_home.rerolls, 1, "declining must not consume the TRR");
    }
}
