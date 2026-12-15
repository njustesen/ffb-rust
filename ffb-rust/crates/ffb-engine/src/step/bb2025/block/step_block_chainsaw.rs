use ffb_model::enums::{ApothecaryMode, PlayerAction, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::drop_player_context::{DropPlayerContext, SteadyFootingContext};
use crate::step::framework::{Step, StepOutcome, StepParameter};
use crate::step::framework::StepId;
use crate::step::util_server_injury::handle_injury_by_name;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Java: GameOptionString constants for CHAINSAW_TURNOVER.
const CHAINSAW_TURNOVER_NEVER: &str = "never";
const CHAINSAW_TURNOVER_KICKBACK: &str = "kickback";
const CHAINSAW_TURNOVER_ALL_AV_BREAKS: &str = "allAvBreaks";

/// Java: StepBlockChainsaw.causesTurnOver(playerHasBall, chainsawOption, injuryContext).
fn causes_turn_over_chainsaw(player_has_ball: bool, chainsaw_option: &str, armor_broken: bool) -> bool {
    if armor_broken {
        if chainsaw_option.eq_ignore_ascii_case(CHAINSAW_TURNOVER_NEVER) {
            player_has_ball
        } else {
            true
        }
    } else {
        chainsaw_option == CHAINSAW_TURNOVER_KICKBACK
    }
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepBlockChainsaw.
///
/// Handles the Chainsaw skill during blocks (roll d6 ≥ 4 = hit).
/// - Attacker has no `blocksLikeChainsaw` or `usingChainsaw = false` → NEXT_STEP (normal block).
/// - Successful hit → injury on defender → publish `DROP_PLAYER_CONTEXT` → NEXT_STEP.
/// - Failed roll or re-roll unavailable → chainsaw backfires on attacker → publish
///   `STEADY_FOOTING_CONTEXT(DropPlayerContext{attacker})` → NEXT_STEP.
///
/// Game option `CHAINSAW_TURNOVER` defaults to `kickback` (`GameOptionFactory:321`
/// `setDefault(CHAINSAW_TURNOVER_KICKBACK)`): a successful chainsaw whose armour break would
/// only end the turn under `allAvBreaks` does NOT (goblin bb2025 seed 10, §K).
pub struct StepBlockChainsaw {
    pub goto_label_on_success: String,
    pub goto_label_on_failure: String,
    pub using_chainsaw: bool,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    /// Coverage events of this execution (the chainsaw roll), attached to whatever outcome
    /// `execute_step` returns.
    pending_events: Vec<ffb_model::events::GameEvent>,
}

impl StepBlockChainsaw {
    pub fn new(goto_label_on_success: String, goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_success,
            goto_label_on_failure,
            using_chainsaw: false,
            re_rolled_action: None,
            re_roll_source: None,
            pending_events: Vec::new(),
        }
    }
}

impl Step for StepBlockChainsaw {
    fn id(&self) -> StepId { StepId::BlockChainsaw }

    /// Java `toJsonValue` (:217-223) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_SUCCESS,
    /// GOTO_LABEL_ON_FAILURE, USING_CHAINSAW.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnSuccess".into(), crate::step::step_json::label(&self.goto_label_on_success));
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
    }

    /// Java `initFrom` (:226-233): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_SUCCESS,
    /// GOTO_LABEL_ON_FAILURE, USING_CHAINSAW.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.using_chainsaw = j.bool("usingChainsaw");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            _ => false,
        }
    }
}

impl StepBlockChainsaw {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut out = self.execute_step_body(game, rng);
        for event in self.pending_events.drain(..) {
            out = out.with_event(event);
        }
        out
    }

    fn execute_step_body(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let attacker_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let attacker_has_chainsaw = game.player(&attacker_id)
            .map(|p| p.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW))
            .unwrap_or(false);

        if !attacker_has_chainsaw || !self.using_chainsaw {
            return StepOutcome::next();
        }

        // Java: actingPlayer.markSkillUsed(blocksLikeChainsaw)
        {
            let sid = game.player(&attacker_id).and_then(|p| UtilCards::get_unused_skill_with_property(
                p, NamedProperties::BLOCKS_LIKE_CHAINSAW));
            if let Some(sid) = sid {
                // ActingPlayer.markSkillUsed (activation set; player set only if tracked).
                crate::step::util_server_steps::mark_skill_used(game, &attacker_id, sid);
            }
        }

        // Java: if (actingPlayer.getPlayerAction() == PlayerAction.MAXIMUM_CARNAGE) → markSkillUsed(canPerformSecondChainsawAttack)
        if game.acting_player.player_action == Some(PlayerAction::MaximumCarnage) {
            let sid = game.player(&attacker_id).and_then(|p| UtilCards::get_unused_skill_with_property(
                p, NamedProperties::CAN_PERFORM_SECOND_CHAINSAW_ATTACK));
            if let Some(sid) = sid {
                // ActingPlayer.markSkillUsed (activation set; player set only if tracked).
                crate::step::util_server_steps::mark_skill_used(game, &attacker_id, sid);
                // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), skillWithProperty.get(), true, SkillUse.PERFORM_SECOND_CHAINSAW_ATTACK))
                use ffb_model::model::skill_use::SkillUse;
                use ffb_model::report::report_skill_use::ReportSkillUse;
                game.report_list.add(ReportSkillUse::new(
                    Some(attacker_id.clone()), sid, true, SkillUse::PERFORM_SECOND_CHAINSAW_ATTACK,
                ));
            }
        }

        // Java: if (CHAINSAW == reRolledAction) { if (source == null || !useReRoll) → drop }
        let mut drop_chainsaw_player = false;
        if self.re_rolled_action.as_deref() == Some("CHAINSAW") {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if !use_reroll(game, &source, &attacker_id, rng) {
                    drop_chainsaw_player = true;
                }
            } else {
                drop_chainsaw_player = true; // player declined
            }
        }

        if drop_chainsaw_player {
            return self.backfire(game, rng, &attacker_id);
        }

        // Java: int roll = rollChainsaw(); int minimumRoll = minimumRollChainsaw() (= 2, only 1 fails)
        let re_rolled = self.re_rolled_action.as_deref() == Some("CHAINSAW") && self.re_roll_source.is_some();
        if !re_rolled {
            game.step_sound = Some(ffb_model::model::SoundId::CHAINSAW);
        }
        let roll = rng.d6();
        let minimum_roll = ffb_mechanics::mechanics::minimum_roll_chainsaw();
        let successful = roll >= minimum_roll;

        // Java: getResult().addReport(new ReportChainsawRoll(actingPlayer.getPlayerId(), successful, roll, minimumRoll, reRolled, null))
        {
            use ffb_model::report::report_chainsaw_roll::ReportChainsawRoll;
            game.report_list.add(ReportChainsawRoll::new(
                Some(attacker_id.clone()),
                successful,
                roll,
                minimum_roll,
                re_rolled,
                vec![],
                None, // Java: `new ReportChainsawRoll(..., reRolled, null)` -- no defender
            ));
            self.pending_events.push(ffb_model::events::GameEvent::ChainsawRoll {
                player_id: attacker_id.clone(),
                roll,
                minimum_roll,
                success: successful,
                rerolled: re_rolled,
            });
        }

        if successful {
            let defender_id = match game.defender_id.clone() {
                Some(id) => id,
                None => return StepOutcome::next(),
            };
            let defender_coord = game.field_model.player_coordinate(&defender_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            let defender_state = game.field_model.player_state(&defender_id);
            let already_dropped = defender_state.map(|s| s.is_prone_or_stunned()).unwrap_or(false);

            // Java: UtilCards.hasSkillWithProperty(actingPlayer.getPlayer(), NamedProperties.grantsSppFromSpecialActionsCas)
            let grants_spp = game.player(&attacker_id)
                .map(|p| UtilCards::has_skill_with_property(p, NamedProperties::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS))
                .unwrap_or(false);
            let injury_type_name = if grants_spp { "InjuryTypeChainsawForSpp" } else { "InjuryTypeChainsaw" };

            let injury_result_defender = handle_injury_by_name(
                game, rng, injury_type_name,
                Some(&attacker_id.clone()), &defender_id,
                defender_coord, None, None, ApothecaryMode::Defender,
            );

            let armor_broken = injury_result_defender.injury_context().is_armor_broken();
            let chainsaw_option = game.options.get(game_option_id::CHAINSAW_TURNOVER).unwrap_or(CHAINSAW_TURNOVER_KICKBACK);
            // Java: `CHAINSAW_TURNOVER_ALL_AV_BREAKS.equalsIgnoreCase(chainsawOption)` -- no armour
            // term (the bb2020 twin dropped the same invented `&& armor_broken`).
            let causes_turn_over = chainsaw_option.eq_ignore_ascii_case(CHAINSAW_TURNOVER_ALL_AV_BREAKS);

            let dpc = DropPlayerContext {
                injury_result: Some(Box::new(injury_result_defender)),
                end_turn: causes_turn_over,
                eligible_for_safe_pair_of_hands: true,
                label: if self.goto_label_on_success.is_empty() { None } else { Some(self.goto_label_on_success.clone()) },
                player_id: Some(defender_id.clone()),
                apothecary_mode: Some(ApothecaryMode::Defender),
                requires_armour_break: true,
                already_dropped,
                ..DropPlayerContext::new()
            };

            // Java: game.getFieldModel().setPlayerState(game.getDefender(), defenderState.removeSelectedBlitzTarget());
            // we usually do not need that but in case the player can continue after a chainsaw blitz we remove the
            // state as this can be confusing on the UI side, e.g. with Maximum Carnage
            if let Some(state) = defender_state {
                game.field_model.set_player_state(&defender_id, state.remove_selected_blitz_target());
            }

            StepOutcome::next().publish(StepParameter::DropPlayerContext(Box::new(dpc)))
        } else {
            // Failed roll — Java: if (reRolled || !askForReRollIfAvailable(...)) → drop
            if !re_rolled {
                if let Some(prompt) = ask_for_reroll_if_available(game, "CHAINSAW", minimum_roll, false) {
                    self.re_rolled_action = Some("CHAINSAW".into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
            self.backfire(game, rng, &attacker_id)
        }
    }

    /// Java: dropChainsawPlayer path — chainsaw backfires, injures attacker.
    fn backfire(&self, game: &mut Game, rng: &mut GameRng, attacker_id: &str) -> StepOutcome {
        let attacker_coord = game.field_model.player_coordinate(attacker_id)
            .unwrap_or(FieldCoordinate::new(0, 0));

        let player_has_ball = UtilPlayer::has_ball(game, attacker_id);

        // Java: UtilServerInjury.handleInjury(this, new InjuryTypeChainsaw(), null, attacker, ...)
        // SELF_INJURY_HAS_ATTACKER (n99 bc130db9d, 06-21): the acting player is the attacker of his
        // own kickback (bb2025 StepBlockChainsaw.java:179 at 0909).
        let self_attacker = (game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::SELF_INJURY_HAS_ATTACKER))
            .then_some(attacker_id);
        let injury_result_attacker = handle_injury_by_name(
            game, rng, "InjuryTypeChainsaw",
            self_attacker, attacker_id,
            attacker_coord, None, None, ApothecaryMode::Attacker,
        );

        let chainsaw_option = game.options.get(game_option_id::CHAINSAW_TURNOVER).unwrap_or(CHAINSAW_TURNOVER_KICKBACK);
        let armor_broken = injury_result_attacker.injury_context().is_armor_broken();
        let causes_turn_over = causes_turn_over_chainsaw(player_has_ball, chainsaw_option, armor_broken);

        // Java: if (injuryContext.getModifiedInjuryContext() != null) modifiedInjuryCausesTurnover =
        //   causesTurnOver(hasBall, chainsawOption, modifiedInjuryContext). Rust hardcoded false, so
        // an Old Pro armour re-roll on a kickback cancelled the turnover the default "kickback"
        // option always applies (star tier: Helmut Wulf, chaos_pact vs slann bb2020 seed 2).
        let modified_injury_causes_turnover = injury_result_attacker.injury_context()
            .get_modified_injury_context()
            .map(|m| causes_turn_over_chainsaw(player_has_ball, chainsaw_option, m.is_armor_broken()))
            .unwrap_or(false);

        let end_turn_without_knockdown = chainsaw_option == CHAINSAW_TURNOVER_KICKBACK;

        let dpc = DropPlayerContext {
            injury_result: Some(Box::new(injury_result_attacker)),
            end_turn: causes_turn_over,
            eligible_for_safe_pair_of_hands: true,
            label: if self.goto_label_on_failure.is_empty() { None } else { Some(self.goto_label_on_failure.clone()) },
            player_id: Some(attacker_id.to_owned()),
            apothecary_mode: Some(ApothecaryMode::Attacker),
            // From CHAINSAW_KICKBACK_KNOCKS_DOWN (upstream aacc69585, 0909 StepBlockChainsaw.java
            // :190): requiresArmourBreak false -- the kickback always knocks the player down.
            requires_armour_break: !game.server_revision
                .is_on(ffb_model::model::server_revision::sw::CHAINSAW_KICKBACK_KNOCKS_DOWN),
            already_dropped: false,
            modified_injury_ends_turn: modified_injury_causes_turnover,
            end_turn_without_knockdown,
            ..DropPlayerContext::new()
        };

        let ctx = SteadyFootingContext::from_drop_player(dpc);
        StepOutcome::next().publish(StepParameter::SteadyFootingContext(Box::new(ctx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::SkillId;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn add_player_with_skill(game: &mut Game, team: &str, id: &str, skill: Option<SkillId>) -> FieldCoordinate {
        let pos = FieldCoordinate::new(5, 5);
        let mut p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if let Some(s) = skill {
            p.starting_skills.push(SkillWithValue { skill_id: s, value: None });
        }
        if team == "home" {
            game.team_home.players.push(p);
        } else {
            game.team_away.players.push(p);
        }
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(PS_STANDING));
        pos
    }

    /// Java `initFrom` (:226-233) is the inverse of `toJsonValue` (:217-223).
    #[test]
    fn json_round_trip() {
        let mut step = StepBlockChainsaw::new("END_BLOCKING".into(), "FALL_DOWN".into());
        step.using_chainsaw = true;
        step.re_rolled_action = Some("CHAINSAW".into());
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepBlockChainsaw::new(String::new(), String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert!(back.using_chainsaw);
        assert_eq!(back.goto_label_on_success, "END_BLOCKING");
        assert_eq!(back.goto_label_on_failure, "FALL_DOWN");
        assert_eq!(back.re_rolled_action.as_deref(), Some("CHAINSAW"));
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
    }

    #[test]
    fn not_using_chainsaw_returns_next_step() {
        let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
        step.using_chainsaw = false;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn using_chainsaw_but_player_has_no_skill_returns_next_step() {
        let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
        step.using_chainsaw = true;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_using_chainsaw_accepted() {
        let mut step = StepBlockChainsaw::new("s".into(), "f".into());
        assert!(!step.using_chainsaw);
        step.set_parameter(&StepParameter::UsingChainsaw(true));
        assert!(step.using_chainsaw);
    }

    /// Successful chainsaw hit → publish DROP_PLAYER_CONTEXT.
    #[test]
    fn successful_hit_publishes_drop_player_context() {
        // Setup: attacker with Chainsaw skill, defender on the field
        let mut game = make_game();
        add_player_with_skill(&mut game, "home", "atk1", Some(SkillId::Chainsaw));
        add_player_with_skill(&mut game, "away", "def1", None);
        game.acting_player.player_id = Some("atk1".into());
        game.defender_id = Some("def1".into());

        // Find seed where d6 >= 2 (successful hit; minimum is 2, only 1 fails)
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() >= 2 {
                let mut g = make_game();
                add_player_with_skill(&mut g, "home", "atk1", Some(SkillId::Chainsaw));
                add_player_with_skill(&mut g, "away", "def1", None);
                g.acting_player.player_id = Some("atk1".into());
                g.defender_id = Some("def1".into());

                let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
                step.using_chainsaw = true;
                let out = step.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
                assert!(
                    out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))),
                    "seed={seed}: expected DropPlayerContext"
                );
                return;
            }
        }
        panic!("no seed produces d6>=2");
    }

    /// Failed chainsaw hit (roll = 1) → publish STEADY_FOOTING_CONTEXT (backfire).
    #[test]
    fn failed_hit_publishes_steady_footing_context() {
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() < 2 {
                let mut g = make_game();
                add_player_with_skill(&mut g, "home", "atk1", Some(SkillId::Chainsaw));
                add_player_with_skill(&mut g, "away", "def1", None);
                g.acting_player.player_id = Some("atk1".into());
                g.defender_id = Some("def1".into());

                let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
                step.using_chainsaw = true;
                let out = step.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
                assert!(
                    out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
                    "seed={seed}: expected SteadyFootingContext"
                );
                return;
            }
        }
        panic!("no seed produces d6<2 (only 1 fails)");
    }

    /// 3.2.0 StepBlockChainsaw.java:190 builds the kickback context with requiresArmourBreak
    /// true; 0909 (upstream aacc69585, switch CHAINSAW_KICKBACK_KNOCKS_DOWN) passes false.
    #[test]
    fn the_kickback_needs_an_armour_break_only_before_the_switch() {
        use ffb_model::model::server_revision::ServerRevision;
        let seed = (0..200u64).find(|&s| GameRng::new(s).d6() < 2).expect("a failing seed");
        for (rev, requires) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut g = make_game();
            g.server_revision = rev;
            add_player_with_skill(&mut g, "home", "atk1", Some(SkillId::Chainsaw));
            add_player_with_skill(&mut g, "away", "def1", None);
            g.acting_player.player_id = Some("atk1".into());
            g.defender_id = Some("def1".into());
            let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
            step.using_chainsaw = true;
            let out = step.start(&mut g, &mut GameRng::new(seed));
            let dpc = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(c) => match &c.inner {
                    crate::drop_player_context::SteadyFootingInner::DropPlayer(d) => Some(d.clone()),
                    _ => None,
                },
                _ => None,
            }).expect("kickback context");
            assert_eq!(dpc.requires_armour_break, requires, "{rev:?}");
        }
    }

    /// Java: `boolean grantsSpp = UtilCards.hasSkillWithProperty(actingPlayer.getPlayer(),
    /// NamedProperties.grantsSppFromSpecialActionsCas);` selects `InjuryTypeChainsawForSpp`
    /// (is_worth_spps() == true) instead of the plain `InjuryTypeChainsaw` (false). Regression
    /// test for a previous stub that always used the non-SPP injury type.
    #[test]
    fn successful_hit_with_grants_spp_skill_uses_spp_injury_type() {
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() >= 2 {
                let mut g = make_game();
                add_player_with_skill(&mut g, "home", "atk1", Some(SkillId::Chainsaw));
                // Attacker also has ViolentInnovator, which grants
                // `grantsSppFromSpecialActionsCas` per NamedProperties.java.
                if let Some(p) = g.team_home.player_mut("atk1") {
                    p.starting_skills.push(SkillWithValue { skill_id: SkillId::ViolentInnovator, value: None });
                }
                add_player_with_skill(&mut g, "away", "def1", None);
                g.acting_player.player_id = Some("atk1".into());
                g.defender_id = Some("def1".into());

                let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
                step.using_chainsaw = true;
                let out = step.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
                let dpc = out.published.iter().find_map(|p| match p {
                    StepParameter::DropPlayerContext(dpc) => Some(dpc),
                    _ => None,
                }).unwrap_or_else(|| panic!("seed={seed}: expected DropPlayerContext"));
                let injury_result = dpc.injury_result.as_ref().expect("injury_result present");
                assert!(
                    injury_result.injury_context().is_worth_spps,
                    "seed={seed}: expected is_worth_spps to be true for ViolentInnovator attacker"
                );
                return;
            }
        }
        panic!("no seed produces d6>=2");
    }

    /// Java: after a successful chainsaw hit, `game.getFieldModel().setPlayerState(game.getDefender(),
    /// defenderState.removeSelectedBlitzTarget())` clears the defender's "selected blitz target" bit
    /// so the UI is not left showing a stale blitz-target highlight (e.g. with Maximum Carnage).
    #[test]
    fn successful_hit_clears_defender_selected_blitz_target() {
        for seed in 0..200u64 {
            let mut rng = GameRng::new(seed);
            if rng.d6() >= 2 {
                let mut g = make_game();
                add_player_with_skill(&mut g, "home", "atk1", Some(SkillId::Chainsaw));
                add_player_with_skill(&mut g, "away", "def1", None);
                g.acting_player.player_id = Some("atk1".into());
                g.defender_id = Some("def1".into());
                let flagged = ffb_model::enums::PlayerState::new(PS_STANDING).add_selected_blitz_target();
                g.field_model.set_player_state("def1", flagged);
                assert!(g.field_model.player_state("def1").unwrap().is_selected_blitz_target());

                let mut step = StepBlockChainsaw::new("success".into(), "failure".into());
                step.using_chainsaw = true;
                let out = step.start(&mut g, &mut GameRng::new(seed));
                assert_eq!(out.action, StepAction::NextStep, "seed={seed}");
                assert!(
                    !g.field_model.player_state("def1").unwrap().is_selected_blitz_target(),
                    "seed={seed}: expected selected-blitz-target flag to be cleared"
                );
                return;
            }
        }
        panic!("no seed produces d6>=2");
    }
}
