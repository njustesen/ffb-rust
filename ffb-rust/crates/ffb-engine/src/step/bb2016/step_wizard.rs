/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepWizard`.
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
/// Java: `StepWizard extends AbstractStep` (BB2016: the team is the one playing, game.isHomePlaying(), not HOME_TEAM).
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
use crate::step::generator::bb2016::special_effect::{
    SpecialEffect as SeGen2016, SpecialEffectParams as SeParams2016,
};
use crate::step::generator::sequence::SequenceStep;

/// Java: `StepWizard` (BB2016: the team is the one playing, game.isHomePlaying(), not HOME_TEAM).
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
                let team_id = if game.home_playing {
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

                // Java: find matching inducement with SPELL usage, use it
                let inducement_id = if game.home_playing {
                    game.turn_data_home.inducement_set.for_usage(Usage::SPELL).map(|s| s.to_string())
                } else {
                    game.turn_data_away.inducement_set.for_usage(Usage::SPELL).map(|s| s.to_string())
                };
                if let Some(type_id) = inducement_id {
                    if game.home_playing {
                        game.turn_data_home.inducement_set.use_one_of(&type_id);
                    } else {
                        game.turn_data_away.inducement_set.use_one_of(&type_id);
                    }
                }

                // Java bb2016 :143-152: the spell's animation at fTargetCoordinate.
                {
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
                    } else {
                        vec![coord]
                    };
                    if spell == SpecialEffect::ZAP {
                        coords.iter()
                            .filter_map(|c| game.field_model.player_at(*c))
                            .map(|id| id.to_string())
                            .collect()
                    } else {
                        coords.iter()
                            .filter_map(|c| game.field_model.player_at(*c))
                            .filter(|id| {
                                game.field_model.player_state(id)
                                    .map(|s| !s.is_prone() && !s.is_stunned())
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
                    let seq = build_spell_seq(rules, &spell_name, &player_id);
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
        let team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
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

/// Java: `factory.forName(SequenceGenerator.Type.SpecialEffect.name())` in a BB2016 game is
/// `generator.bb2016.SpecialEffect`: SPECIAL_EFFECT, APOTHECARY(SPECIAL_EFFECT), NEXT_STEP.
/// No PLACE_BALL and no STEADY_FOOTING (those are the bb2020 / bb2025 generators').
fn build_spell_seq(_rules: Rules, spell_name: &str, player_id: &str) -> Vec<SequenceStep> {
    SeGen2016::build_sequence(&SeParams2016 {
        special_effect: Some(spell_name.to_string()),
        player_id: Some(player_id.to_string()),
        roll_for_effect: true,
    })
}

impl Default for StepWizard {
    fn default() -> Self { Self::new() }
}

impl Step for StepWizard {
    fn id(&self) -> StepId { StepId::Wizard }

    /// Java `bb2016.StepWizard.toJsonValue` (:195-203): WIZARD_SPELL (its `getName()`),
    /// TARGET_COORDINATE, END_INDUCEMENT, OLD_TURN_MODE, HOME_TEAM.
    fn json_fields(&self, _rules: Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("wizardSpell".into(), self.wizard_spell.map(|s| s.get_name()).into());
        obj.insert("targetCoordinate".into(), crate::step::step_json::coordinate(self.target_coordinate));
        obj.insert("endInducement".into(), self.end_inducement.into());
        obj.insert("oldTurnMode".into(), self.old_turn_mode.map(|m| m.name()).into());
        obj.insert("homeTeam".into(), self.home_team.into());
    }

    /// Java `initFrom` (:206-216): a null HOME_TEAM reads as false.
    fn init_json_fields(&mut self, _rules: Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.wizard_spell = j.opt_str("wizardSpell").and_then(|s| SpecialEffect::for_name(&s));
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
                self.target_coordinate = Some(if game.home_playing { *coord } else { coord.transform() });
            }
            Action::Acknowledge => {
                self.end_inducement = true;
            }
            _ => {}
        }
        self.execute_step(game)
    }

    // Java bb2016 reads HOME_TEAM in `init` only and has no `setParameter` (the mixed class
    // takes a published HOME_TEAM too). The field is stored and never read: every use is
    // `game.isHomePlaying()`.
    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::HomeTeam(v) => { self.home_team = *v; true }
            _ => false,
        }
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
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

    /// Java bb2016 StepWizard.toJsonValue :195-203, initFrom :206-216.
    #[test]
    fn json_round_trip() {
        let mut step = StepWizard::new();
        step.wizard_spell = Some(SpecialEffect::ZAP);
        step.target_coordinate = Some(FieldCoordinate::new(8, 9));
        step.end_inducement = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.home_team = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["wizardSpell"], serde_json::json!("zap"));
        assert_eq!(obj["targetCoordinate"], serde_json::json!([8, 9]));
        assert_eq!(obj["endInducement"], serde_json::json!(true));
        assert_eq!(obj["oldTurnMode"], serde_json::json!(TurnMode::Regular.name()));
        assert_eq!(obj["homeTeam"], serde_json::json!(true));
        let mut back = StepWizard::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.wizard_spell, Some(SpecialEffect::ZAP));
        assert_eq!(back.target_coordinate, Some(FieldCoordinate::new(8, 9)));
        assert!(back.end_inducement && back.home_team);
        assert_eq!(back.old_turn_mode, Some(TurnMode::Regular));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn make_bb2020_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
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

    /// Java bb2016: HOME_TEAM is read in `init` only; there is no `setParameter`.
    #[test]
    fn home_team_is_an_init_parameter_only() {
        let mut step = StepWizard::new();
        assert!(!step.set_parameter(&StepParameter::HomeTeam(true)));
        assert!(!step.home_team);
        assert!(step.init_parameter(&StepParameter::HomeTeam(true)));
        assert!(step.home_team);
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepWizard`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::Wizard, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_wizard::"));
    }

    /// Java bb2016: the casting team and the un-mirroring of the square follow
    /// `game.isHomePlaying()`, whatever HOME_TEAM said.
    #[test]
    fn the_playing_team_casts_the_spell() {
        let mut step = StepWizard::new();
        step.init_parameter(&StepParameter::HomeTeam(true));
        let mut game = make_game();
        game.home_playing = false;
        let coord = FieldCoordinate::new(5, 5);
        // not yet in WIZARD turn mode: the command is stored and the dialog is shown
        let out = step.handle_command(
            &Action::WizardSpell { spell: WizardSpellChoice::Lightning, coord },
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.target_coordinate, Some(coord.transform()), "the away coach's square is un-mirrored");
        match out.prompt {
            Some(ffb_model::prompts::AgentPrompt::WizardSpell { team_id, .. }) =>
                assert_eq!(team_id, game.team_away.id),
            other => panic!("expected the wizard dialog, got {other:?}"),
        }
    }

    #[test]
    fn spell_and_target_in_wizard_mode_next_steps() {
        let mut step = StepWizard::new();
        step.wizard_spell = Some(SpecialEffect::LIGHTNING);
        step.target_coordinate = Some(FieldCoordinate::new(5, 5));
        step.old_turn_mode = Some(TurnMode::Regular);
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn lightning_on_standing_player_pushes_sequence() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::LIGHTNING);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut game = make_game();
        game.set_turn_mode(TurnMode::Wizard);

        // Add a standing player at the target coordinate
        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        game = Game::new(team, test_team("away", 0), Rules::Bb2025);
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.pushes.is_empty(), "should push a sequence for the standing player");
    }

    #[test]
    fn lightning_on_prone_player_skips_sequence() {
        let mut step = StepWizard::new();
        step.home_team = true;
        step.old_turn_mode = Some(TurnMode::Regular);
        step.wizard_spell = Some(SpecialEffect::LIGHTNING);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2025);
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
        step.wizard_spell = Some(SpecialEffect::LIGHTNING);
        let coord = FieldCoordinate::new(5, 5);
        step.target_coordinate = Some(coord);

        let mut team = test_team("home", 0);
        team.players.push(Player { id: "p1".into(), name: "P1".into(), nr: 1, ..Default::default() });
        let mut game = Game::new(team, test_team("away", 0), Rules::Bb2020);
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
        game.set_turn_mode(TurnMode::Wizard);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STUNNED));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.pushes.is_empty(), "stunned player should not be affected");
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
