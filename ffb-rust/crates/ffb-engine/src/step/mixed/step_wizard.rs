/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepWizard`.
///
/// Handles the wizard inducement (ZAP / LIGHTNING / FIREBALL spells).
/// Needs `HOME_TEAM` initialisation parameter.
///
/// Java logic (executeStep):
///   1. If `end_inducement` (cancelled): restore old_turn_mode → next_step.
///   2. If spell + target set AND turn_mode == WIZARD:
///      - Mark inducement used for the matching inducementType.
///      - Collect affected players (1 for ZAP/LIGHTNING, 3x3 for FIREBALL).
///      - Restore old_turn_mode.
///      - Push SpecialEffect sequences → next_step.
///   3. Otherwise: set turn_mode = WIZARD, show dialog → CONTINUE.
///
/// Java fields: `fWizardSpell`, `fTargetCoordinate`, `fEndInducement`,
///              `fOldTurnMode`, `fHomeTeam`.
///
/// Java: `StepWizard extends AbstractStep` (mixed, BB2020 + BB2025).
use ffb_model::enums::{Rules, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::special_effect::SpecialEffect;
use ffb_model::report::report_wizard_use::ReportWizardUse;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::{Action, WizardSpellChoice};
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::bb2020::special_effect::{
    SpecialEffect as SeGen2020, SpecialEffectParams as SeParams2020,
};
use crate::step::generator::bb2025::special_effect::{
    SpecialEffect as SeGen2025, SpecialEffectParams as SeParams2025,
};
use crate::step::generator::sequence::SequenceStep;

/// Java: `StepWizard` (mixed, BB2020 + BB2025).
pub struct StepWizard {
    /// Java: `fWizardSpell`
    pub wizard_spell: Option<SpecialEffect>,
    /// Java: `fTargetCoordinate`
    pub target_coordinate: Option<FieldCoordinate>,
    /// Java: `fEndInducement`
    pub end_inducement: bool,
    /// Java: `fOldTurnMode`
    pub old_turn_mode: Option<TurnMode>,
    /// Java: `fHomeTeam`
    pub home_team: bool,
}

impl StepWizard {
    pub fn new() -> Self {
        Self {
            wizard_spell: None,
            target_coordinate: None,
            end_inducement: false,
            old_turn_mode: None,
            home_team: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        if self.end_inducement {
            // Java: cancel spellcasting — restore old turn mode
            if let Some(old) = self.old_turn_mode {
                game.set_turn_mode(old);
            }
            return StepOutcome::next();
        }

        if let (Some(spell), Some(coord)) = (self.wizard_spell, self.target_coordinate) {
            if game.turn_mode == TurnMode::Wizard {
                let spell_name = spell.get_name().to_string();
                let rules = game.rules;

                // Java: addReport(new ReportWizardUse(team.getId(), fWizardSpell))
                let team_id = if self.home_team {
                    game.team_home.id.clone()
                } else {
                    game.team_away.id.clone()
                };
                game.report_list.add(ReportWizardUse::new(team_id.clone(), spell));
                let wizard_event = GameEvent::WizardUse {
                    team_id,
                    spell: spell_name.clone(),
                    coord: Some(coord),
                };

                // Java :145-179: everything below runs inside
                //     inducementSet.getInducementMapping().keySet().stream()
                //         .filter(type -> type.hasUsage(Usage.SPELL) && type.effects().contains(fWizardSpell))
                //         .findFirst().ifPresent(type -> { useInducement(...); ... });
                // The only SPELL inducement is the "wizard" (InducementCollection :38-58), whose
                // effects() are FIREBALL and ZAP; every other type has none (InducementType :150).
                // So a spell no bought inducement carries -- Lightning, always -- is reported and
                // nothing else: no charge used, no animation, no blood spot, the turn mode stays.
                // (bc-set s1224083: Rust cast a bb2025 Lightning, Java did not.)
                let inducement_id = {
                    let set = if self.home_team { &game.turn_data_home.inducement_set } else { &game.turn_data_away.inducement_set };
                    set.for_usage(Usage::SPELL)
                        .filter(|type_id| spell_effects(type_id).contains(&spell))
                        .map(|s| s.to_string())
                };
                let Some(type_id) = inducement_id else {
                    return StepOutcome::next().with_event(wizard_event);
                };
                if self.home_team {
                    game.turn_data_home.inducement_set.use_one_of(&type_id);
                } else {
                    game.turn_data_away.inducement_set.use_one_of(&type_id);
                }

                // §U1.5 WIZARD_NO_LIGHTNING (upstream be46e5920, master 08-06): 0909 bb2025
                // StepWizard has no LIGHTNING branch (3.2.0 mixed `StepWizard.java:155-158`), so a
                // Lightning spell animates nothing and hits nobody; the blood spot stays.
                let no_lightning = game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::WIZARD_NO_LIGHTNING)
                    && spell == SpecialEffect::LIGHTNING;
                // Java :151-160: the spell's animation at fTargetCoordinate.
                if !no_lightning {
                    use ffb_model::model::animation_type::AnimationType as A;
                    let animation_type = if spell == SpecialEffect::ZAP {
                        Some(A::SPELL_ZAP)
                    } else if spell == SpecialEffect::LIGHTNING {
                        Some(A::SPELL_LIGHTNING)
                    } else if spell == SpecialEffect::FIREBALL {
                        Some(A::SPELL_FIREBALL)
                    } else {
                        None
                    };
                    if let Some(t) = animation_type {
                        game.step_animation = Some(ffb_model::model::animation::Animation::at(t, Some(coord)));
                    }
                }
                // Java: collect affected players.
                // ZAP adds the player at the target coordinate directly (no
                // prone/stunned filter — see `affectedPlayers.add(...)` in
                // StepWizard.executeStep). LIGHTNING and FIREBALL route through
                // `addToAffectedPlayers`, which skips prone or stunned players.
                let affected: Vec<String> = {
                    let coords: Vec<FieldCoordinate> = if spell == SpecialEffect::FIREBALL {
                        // Java: `findAdjacentCoordinates(target, FIELD, 1, true)` (y outer, x inner,
                        // -1..=1, start square included) walked from the LAST index down -- the
                        // order the special-effect sequences are pushed in (§Q3.2).
                        let mut v: Vec<FieldCoordinate> = Vec::new();
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                let c = FieldCoordinate::new(coord.x + dx, coord.y + dy);
                                if c.is_on_pitch() {
                                    v.push(c);
                                }
                            }
                        }
                        v.reverse();
                        v
                    } else if no_lightning {
                        Vec::new()
                    } else {
                        vec![coord]
                    };
                    if spell == SpecialEffect::ZAP {
                        coords.iter()
                            .filter_map(|c| game.field_model.player_at(*c))
                            .map(|id| id.to_string())
                            .collect()
                    } else {
                        // §U1.5 WIZARD_HITS_DOWN_PLAYERS (upstream 30400b7fd, master 08-06): the new
                        // 0909 bb2025 `StepWizard.java:189` keeps any placed player; 3.2.0 mixed
                        // `StepWizard.java:194-195` (and bb2020 throughout) skips prone / stunned.
                        let hits_down = game.rules == ffb_model::enums::Rules::Bb2025
                            && game.server_revision.is_on(ffb_model::model::server_revision::sw::WIZARD_HITS_DOWN_PLAYERS);
                        coords.iter()
                            .filter_map(|c| game.field_model.player_at(*c))
                            .filter(|id| {
                                game.field_model.player_state(id)
                                    .map(|s| hits_down || (!s.is_prone() && !s.is_stunned()))
                                    .unwrap_or(false)
                            })
                            .map(|id| id.to_string())
                            .collect()
                    }
                };

                // Restore old turn mode
                if let Some(old) = self.old_turn_mode {
                    game.set_turn_mode(old);
                }
                // Java: fieldModel.add(new BloodSpot(fTargetCoordinate, FIREBALL ? HIT_BY_FIREBALL : HIT_BY_LIGHTNING))
                let blood = if spell == SpecialEffect::FIREBALL {
                    ffb_model::enums::PS_HIT_BY_FIREBALL
                } else {
                    ffb_model::enums::PS_HIT_BY_LIGHTNING
                };
                game.field_model.bloodspots.push(ffb_model::model::blood_spot::BloodSpot::new(
                    coord, ffb_model::enums::PlayerState::new(blood)));

                // Push SpecialEffect sequences for each affected player
                let mut out = StepOutcome::next().with_event(wizard_event);
                for player_id in affected {
                    let seq = build_spell_seq(rules, game.server_revision, &spell_name, &player_id);
                    out = out.push_seq(seq);
                }
                return out;
            }
        }

        // Java: else — set WIZARD turn mode, show dialog
        if game.turn_mode != TurnMode::Wizard {
            self.old_turn_mode = Some(game.turn_mode);
        }
        game.set_turn_mode(TurnMode::Wizard);
        // Java: showDialog(new DialogWizardSpellParameter((fHomeTeam ? teamHome : teamAway).getId()), false)
        let team_id = if self.home_team { game.team_home.id.clone() } else { game.team_away.id.clone() };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::WizardSpell(
                ffb_model::dialog::dialog_wizard_spell_parameter::DialogWizardSpellParameter {
                    team_id: Some(team_id.clone()),
                },
            ),
            false,
        );
        // §Q3.2: the coach answers with CLIENT_WIZARD_SPELL (spell + target) or cancels.
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::WizardSpell { team_id, target_coord: None })
    }
}

/// Java `InducementType.effects()`: the "wizard" (InducementCollection.java:51-56) casts FIREBALL
/// and ZAP; every other type none (InducementType.java:150-152).
fn spell_effects(type_id: &str) -> &'static [SpecialEffect] {
    match type_id {
        "wizard" => &[SpecialEffect::FIREBALL, SpecialEffect::ZAP],
        _ => &[],
    }
}

/// Build the edition-specific SpecialEffect step sequence.
fn build_spell_seq(rules: Rules, server_revision: ffb_model::model::server_revision::ServerRevision,
                   spell_name: &str, player_id: &str) -> Vec<SequenceStep> {
    match rules {
        Rules::Bb2025 => SeGen2025::build_sequence(&SeParams2025 {
            special_effect_key: spell_name.to_string(),
            player_id: player_id.to_string(),
            roll_for_effect: true,
            server_revision,
        }),
        _ => SeGen2020::build_sequence(&SeParams2020 {
            special_effect_key: spell_name.to_string(),
            player_id: player_id.to_string(),
            roll_for_effect: true,
        }),
    }
}

impl Default for StepWizard {
    fn default() -> Self { Self::new() }
}

impl Step for StepWizard {
    fn id(&self) -> StepId { StepId::Wizard }

    /// Java `toJsonValue` (mixed/StepWizard.java:203-211): WIZARD_SPELL (`getName()`),
    /// TARGET_COORDINATE, END_INDUCEMENT, OLD_TURN_MODE (`getName()`), HOME_TEAM.
    fn json_fields(&self, _rules: Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("wizardSpell".into(), self.wizard_spell.map(|s| s.get_name()).into());
        obj.insert("targetCoordinate".into(), step_json::coordinate(self.target_coordinate));
        obj.insert("endInducement".into(), self.end_inducement.into());
        obj.insert("oldTurnMode".into(), self.old_turn_mode.map(|m| m.name()).into());
        obj.insert("homeTeam".into(), self.home_team.into());
    }

    /// Java `initFrom` (mixed/StepWizard.java:214-224): the same five keys; a null HOME_TEAM
    /// reads as false.
    fn init_json_fields(&mut self, _rules: Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.wizard_spell = j.opt_str("wizardSpell").and_then(|n| SpecialEffect::for_name(&n));
        self.target_coordinate = j.coordinate("targetCoordinate");
        self.end_inducement = j.bool("endInducement");
        self.old_turn_mode = j.opt_str("oldTurnMode").and_then(|m| TurnMode::for_name_loaded(&m));
        self.home_team = j.bool("homeTeam");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::WizardSpell { spell, coord } => {
                self.wizard_spell = Some(match spell {
                    WizardSpellChoice::Lightning => SpecialEffect::LIGHTNING,
                    WizardSpellChoice::Fireball => SpecialEffect::FIREBALL,
                    WizardSpellChoice::Zap => SpecialEffect::ZAP,
                });
                self.target_coordinate = Some(if self.home_team { *coord } else { coord.transform() });
            }
            Action::Acknowledge => {
                self.end_inducement = true;
            }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::HomeTeam(v) => { self.home_team = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, Rules};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::util::rng::GameRng;
    use ffb_model::enums::{PS_STANDING, PS_PRONE, PS_STUNNED};

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn make_bb2020_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// The home team bought the Wizard (InducementCollection :38-58, Usage.SPELL).
    fn with_wizard(game: &mut Game) {
        game.turn_data_home.inducement_set.add_inducement(
            ffb_model::inducement::inducement::Inducement::new("wizard", 1, vec![Usage::SPELL]));
    }

    /// Java mixed StepWizard :139-180: the spell takes effect only inside
    /// `.filter(hasUsage(SPELL) && effects().contains(fWizardSpell)).findFirst().ifPresent(..)`,
    /// and the Wizard's effects() are FIREBALL and ZAP (InducementCollection :51-56). A Lightning
    /// bolt is reported (:142) and does nothing else: no charge, no animation, no blood spot, no
    /// victim, the WIZARD turn mode stays. bc-set s1224083: Rust struck the target, Java did not.
    #[test]
    fn lightning_is_no_spell_the_wizard_casts() {
        use ffb_model::report::report_id::ReportId;
        for rules in [Rules::Bb2025, Rules::Bb2020] {
            let mut step = StepWizard::new();
            step.home_team = true;
            step.old_turn_mode = Some(TurnMode::Regular);
            step.wizard_spell = Some(SpecialEffect::LIGHTNING);
            let coord = FieldCoordinate::new(5, 5);
            step.target_coordinate = Some(coord);
            let mut team = test_team("home", 0);
            team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
            let mut game = Game::new(team, test_team("away", 0), rules);
            game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
            with_wizard(&mut game);
            game.set_turn_mode(TurnMode::Wizard);
            game.field_model.set_player_coordinate("p1", coord);
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert!(out.pushes.is_empty(), "{rules:?}: nobody is struck");
            assert!(game.step_animation.is_none());
            assert!(game.field_model.bloodspots.is_empty());
            assert_eq!(game.turn_mode, TurnMode::Wizard);
            assert!(game.turn_data_home.inducement_set.has_uses_left("wizard"), "no charge used");
            assert!(game.report_list.has_report(ReportId::WIZARD_USE));
        }
    }

    #[test]
    fn json_round_trip_fields() {
        // Java mixed/StepWizard.toJsonValue :205-209.
        let mut step = StepWizard::new();
        step.wizard_spell = Some(SpecialEffect::FIREBALL);
        step.target_coordinate = Some(FieldCoordinate::new(10, 4));
        step.end_inducement = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.home_team = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["wizardSpell"], serde_json::json!("fireball"));
        assert_eq!(obj["targetCoordinate"], serde_json::json!([10, 4]));
        assert_eq!(obj["endInducement"], serde_json::json!(true));
        assert_eq!(obj["oldTurnMode"], serde_json::json!(TurnMode::Regular.name()));
        assert_eq!(obj["homeTeam"], serde_json::json!(true));
        // Java initFrom :217-222.
        let mut back = StepWizard::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.wizard_spell, Some(SpecialEffect::FIREBALL));
        assert_eq!(back.target_coordinate, Some(FieldCoordinate::new(10, 4)));
        assert!(back.end_inducement);
        assert_eq!(back.old_turn_mode, Some(TurnMode::Regular));
        assert!(back.home_team);
    }

    #[test]
    fn start_sets_wizard_turn_mode_and_continues() {
        let mut step = StepWizard::new();
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::Wizard);
    }

    #[test]
    fn start_saves_old_turn_mode() {
        let mut step = StepWizard::new();
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.old_turn_mode, Some(TurnMode::Regular));
    }

    #[test]
    fn end_inducement_restores_turn_mode_and_next_steps() {
        let mut step = StepWizard::new();
        step.old_turn_mode = Some(TurnMode::Regular);
        step.end_inducement = true;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn set_parameter_home_team() {
        let mut step = StepWizard::new();
        assert!(step.set_parameter(&StepParameter::HomeTeam(true)));
        assert!(step.home_team);
    }

    #[test]
    fn spell_and_target_in_wizard_mode_next_steps() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.wizard_spell = Some(SpecialEffect::FIREBALL);
        step.target_coordinate = Some(FieldCoordinate::new(5, 5));
        step.old_turn_mode = Some(TurnMode::Regular);
        let mut game = make_game();
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn fireball_on_prone_player_skips_sequence() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::FIREBALL);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty(), "prone player should not be affected");
    }

    #[test]
    fn bb2020_rules_also_pushes_sequence() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::FIREBALL);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2020);
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty());
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepWizard::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn zap_on_prone_player_still_pushes_sequence() {
        // Java: StepWizard.executeStep adds the ZAP target directly
        // (`affectedPlayers.add(...)`), unlike LIGHTNING/FIREBALL which route
        // through `addToAffectedPlayers` and skip prone/stunned players.
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::ZAP);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2025);
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "ZAP must hit a prone player unlike lightning/fireball");
    }

    #[test]
    fn wizard_spell_action_zap_sets_zap_effect() {
        let mut step = StepWizard::new();
        step.home_team = true;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);
        let coord = FieldCoordinate::new(5, 5);
        step.handle_command(
            &Action::WizardSpell { spell: WizardSpellChoice::Zap, coord },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.wizard_spell, Some(SpecialEffect::ZAP));
    }

    #[test]
    fn stunned_player_not_affected_by_fireball() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::FIREBALL);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2025);
        // 3.2.0 mixed StepWizard :194-195 (WIZARD_HITS_DOWN_PLAYERS below).
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STUNNED));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.pushes.is_empty(), "stunned player should not be affected");
    }

    fn cast(rules: Rules, rev: ffb_model::model::server_revision::ServerRevision, spell: SpecialEffect, state: u32)
        -> (usize, bool) {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(spell);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);
        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), rules);
        game.server_revision = rev;
        with_wizard(&mut game);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(state));
        let out = step.start(&mut game, &mut GameRng::new(0));
        (out.pushes.len(), game.step_animation.is_some())
    }

    /// §U1.5 WIZARD_HITS_DOWN_PLAYERS. A Fireball on a stunned player: 3.2.0 mixed
    /// `StepWizard.java:194-195` skips him; the 0909 bb2025 `StepWizard.java:189` (upstream
    /// 30400b7fd) hits him. bb2020 keeps the filter (0909 `bb2020/StepWizard.java`).
    #[test]
    fn a_fireball_hits_a_stunned_player_in_bb2025_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let o909 = ServerRevision::at("0909").unwrap();
        assert_eq!(cast(Rules::Bb2025, ServerRevision::base(), SpecialEffect::FIREBALL, PS_STUNNED).0, 0);
        assert!(cast(Rules::Bb2025, o909, SpecialEffect::FIREBALL, PS_STUNNED).0 > 0);
        assert!(cast(Rules::Bb2025, o909, SpecialEffect::FIREBALL, PS_PRONE).0 > 0);
        assert_eq!(cast(Rules::Bb2020, o909, SpecialEffect::FIREBALL, PS_STUNNED).0, 0);
    }

    /// §U1.5 WIZARD_NO_LIGHTNING removes the 0909 bb2025 LIGHTNING branch (upstream be46e5920),
    /// but no revision reaches the branch: the Wizard's effects() (InducementCollection :51-56)
    /// never hold LIGHTNING, so the bolt does nothing on either side of the switch, in either
    /// edition (`lightning_is_no_spell_the_wizard_casts`). A Fireball is cast throughout.
    #[test]
    fn lightning_does_nothing_on_either_side_of_the_switch() {
        use ffb_model::model::server_revision::ServerRevision;
        let o909 = ServerRevision::at("0909").unwrap();
        for rules in [Rules::Bb2025, Rules::Bb2020] {
            for rev in [ServerRevision::base(), o909.clone()] {
                assert_eq!(cast(rules, rev.clone(), SpecialEffect::LIGHTNING, PS_STANDING), (0, false));
                let fireball = cast(rules, rev, SpecialEffect::FIREBALL, PS_STANDING);
                assert!(fireball.0 > 0 && fireball.1);
            }
        }
    }

    #[test]
    fn wizard_use_in_wizard_mode_adds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::LIGHTNING);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);

        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::WIZARD_USE),
            "should add a WIZARD_USE report when spell is cast");
    }

    #[test]
    fn end_inducement_does_not_add_wizard_use_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepWizard::new();
        step.old_turn_mode = Some(TurnMode::Regular);
        step.end_inducement = true;

        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);

        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::WIZARD_USE),
            "cancelling the spell should not add a WIZARD_USE report");
    }
}
