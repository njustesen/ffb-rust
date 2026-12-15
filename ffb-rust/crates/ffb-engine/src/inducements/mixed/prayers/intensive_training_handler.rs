/// 1:1 translation of `com.fumbbl.ffb.server.inducements.mixed.prayers.IntensiveTrainingHandler`.
/// Extends DialogPrayerHandler — shuffles eligible players, picks one, shows a dialog
/// for the coach to select a primary skill from that player's position categories.
///
/// The player's enhancement is tracked so remove_effect_internal can clean it up, and the chosen
/// player is recoverable from `field_model.prayer_enhancements[PRAYER_NAME]` — which is how the
/// step finds the dialog's subject, mirroring Java carrying the id on the dialog parameter and
/// getting it back in `PrayerDialogSelection(playerId, skill)`.
use ffb_model::model::animation_type::AnimationType;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::SkillId;
use ffb_model::factory::skill_factory::SkillFactory;
use crate::inducements::mixed::prayers::player_selector::PlayerSelector;
use crate::inducements::mixed::prayers::random_selection_prayer_handler::remove_effect_internal_random_selection;
use crate::prayer_state::PrayerState;

pub const PRAYER_NAME: &str = "INTENSIVE_TRAINING";

pub fn animation_type() -> AnimationType {
    AnimationType::PRAYER_INTENSIVE_TRAINING
}

/// Java `IntensiveTrainingHandler.createDialog`:
///     Collections.shuffle(players); Player player = players.get(0);
/// `init_effect_random_selection` with `nr_of_players == 1` is exactly that — the bb2020 selector
/// does ONE `collections_shuffle` on the shared `game.collections_rng` and takes element 0 — so the
/// player pick already matched Java before this handler granted anything.
///
/// Returns Java's `handled()`, i.e. `game.getDialogParameter() == null`: true when NO dialog is
/// pending. A dialog is pending exactly when the chosen player has at least one eligible skill;
/// with an empty list Java reports the prayer wasted and moves on.
pub fn init_effect(_prayer_state: &mut PrayerState, game: &mut Game, _rng: &mut GameRng, team_id: &str, selector: &dyn PlayerSelector) -> bool {
    // Java `DialogPrayerHandler.initEffect` + `IntensiveTrainingHandler.createDialog`: the
    // selector's one Collections shuffle picks the player; an empty list is
    // `ReportPrayerWasted(name)` (no player). Unlike `RandomSelectionPrayerHandler` there is NO
    // `ReportPlayerEvent(prayer.eventMessage())` here — the event is "gains <skill>", written by
    // `applySelection` (amazon bb2020 seed 3: Rust wrote an empty-message playerEvent at init).
    // The enhancement only records the chosen player so the dialog answer can find it.
    let mut collections_rng = game.collections_rng.lock().clone();
    let selected = selector.select_players(game, team_id, 1, &mut collections_rng, &[]);
    *game.collections_rng.lock() = collections_rng;
    if selected.is_empty() {
        game.report_list.add(ffb_model::report::mixed::report_prayer_wasted::ReportPrayerWasted::new(
            Some("Intensive Training".to_string()), None));
    }
    for player_id in &selected {
        game.field_model.add_prayer_enhancement(player_id, PRAYER_NAME);
    }
    // Java: `if (!skills.isEmpty()) showDialog(...) else reports.add(new ReportPrayerWasted(...))`
    // for `players.get(0)` -- the player this shuffle picked, never one an earlier Intensive
    // Training left in the enhancement map (the other team's, khemri_vs_human bb2020 seed 1230664:
    // Rust trained away_04 a second time where Java trained home_11).
    match selected.first().cloned() {
        Some(player_id) => {
            let skills = eligible_skills(game, &player_id);
            let wasted = skills.is_empty();
            if !wasted {
                // Java: UtilServerDialog.showDialog(gameState, new DialogSelectSkillParameter(
                //   player.getId(), skills, SkillChoiceMode.INTENSIVE_TRAINING), false)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectSkill(
                        ffb_model::dialog::dialog_select_skill_parameter::DialogSelectSkillParameter {
                            skills,
                            player_id: Some(player_id.clone()),
                            skill_choice_mode: Some(
                                ffb_model::model::skill_choice_mode::SkillChoiceMode::INTENSIVE_TRAINING.name().to_string()),
                            null_skill_slots: Vec::new(),
                        },
                    ),
                    false,
                );
            }
            if wasted {
                // Java: reports.add(new ReportPrayerWasted(handledPrayer().getName(), player.getId()))
                // — the display name (gnome bb2020 seed 50: "Intensive Training").
                game.report_list.add(ffb_model::report::mixed::report_prayer_wasted::ReportPrayerWasted::new(
                    Some("Intensive Training".to_string()), Some(player_id)));
            }
            wasted
        }
        None => true,
    }
}

/// The player this prayer selected, recovered from the enhancement `init_effect` recorded.
/// Java keeps it on the dialog parameter and receives it back with the selection.
pub fn chosen_player(game: &Game) -> Option<String> {
    // Java carries the subject on the dialog (`new DialogSelectSkillParameter(player.getId(), ..,
    // INTENSIVE_TRAINING)`, IntensiveTrainingHandler :40). The enhancement map can hold an
    // earlier Intensive Training's player too (either team), so the open dialog comes first.
    if let Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectSkill(d)) = &game.dialog_parameter {
        if d.skill_choice_mode.as_deref().map_or(false, |m|
            m == ffb_model::model::skill_choice_mode::SkillChoiceMode::INTENSIVE_TRAINING.name())
        {
            if let Some(pid) = &d.player_id {
                return Some(pid.clone());
            }
        }
    }
    game.field_model
        .prayer_enhancements
        .get(PRAYER_NAME)
        .and_then(|players| {
            // `nr_of_players == 1`, so there is at most one; `min()` keeps it deterministic
            // regardless of the HashSet's iteration order.
            players.iter().min().cloned()
        })
}

/// Java `IntensiveTrainingHandler.createDialog`, the skill-list half:
///
/// ```text
/// List<SkillCategory> categories = Arrays.asList(player.getPosition().getSkillCategories(false));
/// skillFactory.getSkills().stream()
///     .filter(skill -> skill.eligible()
///         && categories.contains(skill.getCategory())
///         && !Arrays.asList(player.getSkills()).contains(skill)
///         && skill.canBeAssignedTo(player))
///     .sorted(Comparator.comparing(Skill::getName))
/// ```
///
/// `eligible()` is `true` on the base class and no shipped skill overrides it, so it is not modelled.
/// `canBeAssignedTo(player)` is `!conflictsWithAnySkill(player)` — no skill the player already has
/// registers a property this one conflicts with.
pub fn eligible_skills(game: &Game, player_id: &str) -> Vec<SkillId> {
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let categories = &player.skill_categories_normal;
    if categories.is_empty() {
        return Vec::new();
    }
    let rules = game.rules;
    // Java iterates the game's own SkillFactory: the skills of `rules` only (`name_in` is that
    // registry), each `skill.eligible()` -- false only for bb2020 PilingOn (skill/bb2020/
    // PilingOn.java:17-20). U6.2 found Rust offering KickOffReturn, PassBlock and Taunt in bb2020.
    let mut skills: Vec<SkillId> = SkillFactory::new()
        .get_skills()
        .filter(|s| SkillFactory::name_in(rules, *s).is_some())
        .filter(|s| !(rules == ffb_model::enums::Rules::Bb2020 && *s == SkillId::PilingOn))
        .filter(|s| categories.contains(&s.category_and_name_for(rules).0))
        .filter(|s| !player.has_skill(*s))
        .filter(|s| can_be_assigned_to(player, *s, rules))
        .collect();
    // Java: Comparator.comparing(Skill::getName) — by DISPLAY name, not class name.
    skills.sort_by_key(|s| s.category_and_name_for(rules).1);
    skills.dedup();
    skills
}

/// Java `skill.canBeAssignedTo(player)`: `!conflictsWithAnySkill(player)` (Skill.java:330-332),
/// except where a skill class overrides it with a property the player must have: StrongArm
/// (skill/mixed/StrongArm.java:34-37, bb2020+bb2025) and bb2025 Bullseye (:29-32) need
/// canThrowTeamMates, bb2025 LethalFlight (:62-65) canBeThrown, bb2025 Saboteur (:33-36)
/// getsSentOffAtEndOfDrive. U6.2 found Rust offering Strong Arm to an orc blitzer.
fn can_be_assigned_to(player: &ffb_model::model::player::Player, skill: SkillId, rules: ffb_model::enums::Rules) -> bool {
    use ffb_model::enums::Rules;
    use ffb_model::model::property::named_properties::NamedProperties;
    match (skill, rules) {
        (SkillId::StrongArm, Rules::Bb2020 | Rules::Bb2025) | (SkillId::Bullseye, Rules::Bb2025) =>
            player.has_skill_property(NamedProperties::CAN_THROW_TEAM_MATES),
        (SkillId::LethalFlight, Rules::Bb2025) => player.has_skill_property(NamedProperties::CAN_BE_THROWN),
        (SkillId::Saboteur, Rules::Bb2025) => player.has_skill_property(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE),
        _ => !conflicts_with_any_skill(player, skill, rules),
    }
}

/// Java `Skill.conflictsWithAnySkill(player)` (Skill.java:334-336):
/// `conflictingProperties.stream().anyMatch(player::hasSkillProperty)` -- the properties the
/// skill registers with `registerConflictingProperty` (`SkillId::conflicting_properties_for`).
/// A `CancelSkillProperty` (the `cancels*` entries, Tackle's cancelling of Dodge) is not one: the
/// cancels were read as conflicts here, so Intensive Training never offered Tackle to a player
/// with Dodge (U4.3 buy bb2025 seed 1199123).
fn conflicts_with_any_skill(player: &ffb_model::model::player::Player, skill: SkillId, rules: ffb_model::enums::Rules) -> bool {
    skill.conflicting_properties_for(rules).iter()
        .any(|prop| player.has_skill_property_in(rules, prop))
}

/// Java `applySelection`:
/// `game.getFieldModel().addIntensiveTrainingSkill(selection.getPlayerId(), selection.getSkill())`,
/// which is `player.addTemporarySkills(intensivePrayer().getName(), {skill})`.
pub fn apply_skill_selection(_prayer_state: &mut PrayerState, game: &mut Game, player_id: &str, skill_id: SkillId) {
    // Java: new SkillWithValue(skill, String.valueOf(skill.getDefaultSkillValue()))
    let value = ffb_model::factory::skill_factory::SkillFactory::default_skill_value_in(game.rules, skill_id)
        .map(|v| v.to_string());
    // Java source: intensivePrayer().getName() (the display name)
    let source = crate::inducements::mixed::prayers::prayer_player_effect::java_prayer_source(game.rules, PRAYER_NAME);
    if let Some(player) = game.player_mut(player_id) {
        player.add_prayer_skill(&source, skill_id, value);
    }
    // Java applySelection: reports.add(new ReportPlayerEvent(playerId, "gains " + skill.getName())).
    // `skill.getName()` of this ruleset's skill object (bb2020 / bb2025 mixed Claws.java:22
    // "Claws", bb2016 Claw.java "Claw"; bc RED s1248082).
    let skill_name = ffb_model::factory::skill_factory::SkillFactory::name_in(game.rules, skill_id)
        .unwrap_or_else(|| skill_id.category_and_name_for(game.rules).1).to_string();
    game.report_list.add(ffb_model::report::mixed::report_player_event::ReportPlayerEvent::new(
        Some(player_id.to_string()), Some(format!("gains {}", skill_name))));
}

pub fn remove_effect_internal(game: &mut Game, team_id: &str, selector: &dyn PlayerSelector) {
    remove_effect_internal_random_selection(game, team_id, PRAYER_NAME, selector);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, PS_RESERVE, PlayerState};
    use ffb_model::model::player::Player;
    use ffb_model::model::player_status::PlayerStatus;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::util::rng::GameRng;
    use crate::step::framework::test_team;
    use crate::inducements::mixed::prayers::player_selector::StubPlayerSelector;
    use crate::inducements::bb2020::prayers::player_selector::PlayerSelector as BB2020Selector;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    fn add_reserve_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            player_status: PlayerStatus::ACTIVE,
            ..Default::default()
        });
        game.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
    }

    /// Java offers only skills whose category is in `getSkillCategories(false)`, sorted by name,
    /// so a General-only position (the lineman parity fixture, mirroring
    /// `roster_lineman_parity.xml`) is offered Block first - which is what the harness picks.
    #[test]
    fn eligible_skills_are_general_only_and_block_sorts_first() {
        use ffb_model::enums::SkillCategory;
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        game.player_mut("h1").unwrap().skill_categories_normal = vec![SkillCategory::General];

        let skills = eligible_skills(&game, "h1");
        assert!(!skills.is_empty(), "a General position must have skills to offer");
        assert_eq!(skills.first().copied(), Some(SkillId::Block),
            "Comparator.comparing(Skill::getName) puts Block first among General skills");
        let rules = game.rules;
        assert!(skills.iter().all(|s| s.category_and_name_for(rules).0 == SkillCategory::General),
            "no skill outside the position's normal categories may be offered");
    }

    /// Java IntensiveTrainingHandler.createDialog :31-37 takes the skills from the game's
    /// SkillFactory (the ruleset's skills) that are `eligible()`: a bb2020 General + Strength
    /// position is offered exactly Java's list (seed 1198593: no KickOffReturn / PassBlock /
    /// Taunt, which bb2020 does not have, and no Piling On, PilingOn.java:17-20, and no Strong Arm
    /// for a player who cannot throw team-mates, skill/mixed/StrongArm.java:34-37).
    #[test]
    fn eligible_skills_are_the_rulesets_own() {
        use ffb_model::enums::SkillCategory;
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        game.player_mut("h1").unwrap().skill_categories_normal = vec![SkillCategory::General, SkillCategory::Strength];
        let names: Vec<&str> = eligible_skills(&game, "h1").iter()
            .map(|s| SkillFactory::name_in(Rules::Bb2020, *s).unwrap()).collect();
        assert_eq!(names, ["Arm Bar", "Block", "Brawler", "Break Tackle", "Dauntless", "Dirty Player",
            "Fend", "Frenzy", "Grab", "Guard", "Juggernaut", "Kick", "Mighty Blow", "Multiple Block",
            "Pile Driver", "Pro", "Shadowing", "Stand Firm", "Strip Ball", "Sure Hands", "Tackle",
            "Thick Skull", "Wrestle"]);
        // A thrower (canThrowTeamMates) may be given Strong Arm (StrongArm.java:34-37).
        game.player_mut("h1").unwrap().add_skill(SkillId::ThrowTeamMate);
        assert!(eligible_skills(&game, "h1").contains(&SkillId::StrongArm));
    }

    /// Java filters `!Arrays.asList(player.getSkills()).contains(skill)` - a skill the player
    /// already has is not offered again.
    #[test]
    fn eligible_skills_excludes_skills_the_player_already_has() {
        use ffb_model::enums::SkillCategory;
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        {
            let p = game.player_mut("h1").unwrap();
            p.skill_categories_normal = vec![SkillCategory::General];
            p.add_skill(SkillId::Block);
        }
        let skills = eligible_skills(&game, "h1");
        assert!(!skills.contains(&SkillId::Block));
        assert!(!skills.is_empty(), "the rest of the General list is still on offer");
    }

    /// Java `canBeAssignedTo` = `!conflictsWithAnySkill(player)` over the skill's
    /// registerConflictingProperty list (Skill.java:330-336). Tackle registers only
    /// CancelSkillProperty entries (skill/common/Tackle.java:25-27), so a Dodge player is offered
    /// Tackle; Frenzy conflicts with movesRandomly (skill/mixed/Frenzy.java:33-34), so a player
    /// who moves randomly is not offered Frenzy.
    #[test]
    fn only_registered_conflicts_keep_a_skill_off_the_list() {
        use ffb_model::enums::SkillCategory;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        add_reserve_player(&mut game, "h1");
        {
            let p = game.player_mut("h1").unwrap();
            p.skill_categories_normal = vec![SkillCategory::General];
            p.add_skill(SkillId::Dodge);
        }
        assert!(eligible_skills(&game, "h1").contains(&SkillId::Tackle), "a cancel is not a conflict");
        assert!(eligible_skills(&game, "h1").contains(&SkillId::Frenzy));
        game.player_mut("h1").unwrap().add_skill(SkillId::BallAndChain);
        assert!(!eligible_skills(&game, "h1").contains(&SkillId::Frenzy), "Frenzy conflicts with movesRandomly");
    }

    /// A position with NO normal categories can be offered nothing, which is Java's
    /// `ReportPrayerWasted` branch - and the reason the lineman fixture had to declare its
    /// categories before this port could have any effect.
    #[test]
    fn a_position_without_categories_is_offered_nothing() {
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        assert!(game.player("h1").unwrap().skill_categories_normal.is_empty());
        assert!(eligible_skills(&game, "h1").is_empty());
    }

    /// Java `applySelection` -> `addIntensiveTrainingSkill` -> `addTemporarySkills(prayer, {skill})`.
    #[test]
    fn apply_skill_selection_grants_the_chosen_skill() {
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        apply_skill_selection(&mut state, &mut game, "h1", SkillId::Block);
        assert!(game.player("h1").unwrap().has_skill(SkillId::Block));
        // Tracked against Java's source (the prayer's display name) so `remove_effect_internal`
        // can take it away again, with the default skill value (Java String.valueOf).
        let source = crate::inducements::mixed::prayers::prayer_player_effect::java_prayer_source(game.rules, PRAYER_NAME);
        assert!(game.player("h1").unwrap().temporary_skill_sources.iter()
            .any(|(src, s)| *src == source && *s == SkillId::Block));
        assert!(game.player("h1").unwrap().temporary_skills_map.iter().any(|(src, _)| *src == source));
        // Java: ReportPlayerEvent(playerId, "gains " + skill.getName()).
        let ev = game.report_list.get_reports().iter().filter_map(|r| r.to_json())
            .find(|j| j["reportId"] == "playerEvent").expect("gains event");
        assert_eq!(ev["message"], "gains Block");
    }

    /// Java IntensiveTrainingHandler.applySelection :50 `"gains " + skill.getName()`: the
    /// ruleset's skill object names Claws "Claws" (skill/mixed/Claws.java:22, bb2020 + bb2025),
    /// not bb2016's "Claw" (bc RED s1248082: Rust wrote "gains Claw").
    #[test]
    fn the_gains_event_names_the_rulesets_skill() {
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            let mut state = PrayerState::new();
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            add_reserve_player(&mut game, "h1");
            apply_skill_selection(&mut state, &mut game, "h1", SkillId::Claw);
            let ev = game.report_list.get_reports().iter().filter_map(|r| r.to_json())
                .find(|j| j["reportId"] == "playerEvent").expect("gains event");
            assert_eq!(ev["message"], "gains Claws", "{rules:?}");
        }
    }

    #[test]
    fn animation_type_is_correct() {
        assert_eq!(animation_type(), AnimationType::PRAYER_INTENSIVE_TRAINING);
    }

    /// Java: a chosen player with no eligible skill → `ReportPrayerWasted("Intensive Training",
    /// playerId)` and no dialog (gnome bb2020 seed 50).
    #[test]
    fn a_player_with_nothing_to_learn_reports_the_prayer_wasted() {
        struct PickH1;
        impl PlayerSelector for PickH1 {
            fn select_players(&self, _g: &Game, _t: &str, _n: i32,
                _r: &mut ffb_model::util::java_random::JavaRandom, _a: &[SkillId]) -> Vec<String> {
                vec!["h1".to_string()]
            }
        }
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        assert!(init_effect(&mut state, &mut game, &mut GameRng::new(0), "home", &PickH1));
        let json = game.report_list.get_reports().iter().filter_map(|r| r.to_json())
            .find(|j| j["reportId"] == "prayerWasted").expect("prayerWasted report");
        assert_eq!(json["name"], "Intensive Training");
        assert_eq!(json["playerId"], "h1");
    }

    /// Java IntensiveTrainingHandler.createDialog :28-40 trains `players.get(0)` of THIS shuffle
    /// and names him on the dialog. A player trained by an earlier Intensive Training (the other
    /// team's, still in the enhancement map) is not the subject (khemri_vs_human bb2020 seed
    /// 1230664: Rust offered away_04 a second skill where Java offered home_11).
    #[test]
    fn the_dialog_names_the_player_this_prayer_picked() {
        use ffb_model::enums::SkillCategory;
        struct PickH1;
        impl PlayerSelector for PickH1 {
            fn select_players(&self, _g: &Game, _t: &str, _n: i32,
                _r: &mut ffb_model::util::java_random::JavaRandom, _a: &[SkillId]) -> Vec<String> {
                vec!["h1".to_string()]
            }
        }
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        game.player_mut("h1").unwrap().skill_categories_normal = vec![SkillCategory::General];
        game.field_model.add_prayer_enhancement("a0", PRAYER_NAME);
        assert!(!init_effect(&mut state, &mut game, &mut GameRng::new(0), "home", &PickH1));
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectSkill(d)) =>
                assert_eq!(d.player_id.as_deref(), Some("h1")),
            other => panic!("expected the select-skill dialog, got {other:?}"),
        }
        assert_eq!(chosen_player(&game).as_deref(), Some("h1"));
    }

    #[test]
    fn init_effect_returns_true() {
        let mut state = PrayerState::new();
        let mut game = make_game();
        let stub = StubPlayerSelector;
        assert!(init_effect(&mut state, &mut game, &mut GameRng::new(0), "home", &stub));
    }

    #[test]
    fn init_effect_marks_prayer_on_selected_player() {
        let mut state = PrayerState::new();
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        let selector = BB2020Selector::new();
        init_effect(&mut state, &mut game, &mut GameRng::new(0), "home", &selector);
        assert!(game.field_model.has_prayer_enhancement("h1", PRAYER_NAME));
    }

    // NOTE (test equalization): `apply_selection_is_noop` pruned - the Rust headless
    // apply_selection is a no-op stub, but Java's applySelection applies the dialog-chosen
    // skill (addIntensiveTrainingSkill); asserting noop-ness has no Java counterpart.

    #[test]
    fn remove_effect_clears_enhancement() {
        let mut game = make_game();
        add_reserve_player(&mut game, "h1");
        game.field_model.add_prayer_enhancement("h1", PRAYER_NAME);
        assert!(game.field_model.has_prayer_enhancement("h1", PRAYER_NAME));
        remove_effect_internal(&mut game, "home", &StubPlayerSelector);
        assert!(!game.field_model.has_prayer_enhancement("h1", PRAYER_NAME));
    }
}
