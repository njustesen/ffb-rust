/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.multiblock.AbstractStepMultiple`.
///
/// Abstract base for multiple-target steps that support a LORD_OF_CHAOS single-use team
/// re-roll.  Subclasses implement `state()` to expose their `SingleReRollUseState`.
///
/// Rust note: because Rust has no runtime inheritance, this is a plain trait object that
/// subclasses _may_ embed and delegate to.  The `HasIdForSingleUseReRoll` Java interface
/// maps to the `id_for_single_use_re_roll()` method here.
use std::collections::HashMap;
use ffb_model::enums::{ReRollSource, SkillId};
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_model::prompts::AgentPrompt;
use crate::util::util_server_re_roll::UtilServerReRoll;

/// Java: `AbstractStepMultiple` — shared re-roll state for multi-target block steps.
///
/// Subclasses carry a `SingleReRollUseState` and expose it so this base can populate it
/// when a LORD_OF_CHAOS command arrives.
///
/// Concrete re-roll state stored by the subclass:
///   - `id`: chosen Lord-of-Chaos player id
///   - `re_roll_source`: resolved re-roll source name
#[derive(Debug, Default, Clone)]
pub struct SingleReRollUseState {
    /// Java: `id` — the player ID selected as the Lord of Chaos (or empty if unused)
    pub id: Option<String>,
    /// Java: `reRollSource` — the re-roll source name (e.g. "LORD_OF_CHAOS")
    pub re_roll_source: Option<String>,
    /// Java: `reRollTarget` — target player ID that triggered this re-roll
    pub re_roll_target: Option<String>,
}

impl SingleReRollUseState {
    pub fn new() -> Self { Self::default() }

    /// Java: `setId`
    pub fn set_id(&mut self, id: impl Into<String>) {
        self.id = Some(id.into());
    }

    /// Java: `getId`
    pub fn get_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Java: `setReRollSource`
    pub fn set_re_roll_source(&mut self, source: impl Into<String>) {
        self.re_roll_source = Some(source.into());
    }
}

/// Java: `AbstractStepMultiple.reRollSourceSuccessfully(ReRollSource)`.
///
/// When `source` is "LORD_OF_CHAOS", searches the acting team for players with the
/// `grantsSingleUseTeamRerollWhenOnPitch` property (i.e. Lord of Chaos players with an
/// unused skill).  If > 1, shows the LORD_OF_CHAOS player-choice dialog (returns `false`
/// to signal waiting-for-command).  If exactly 1, sets the id automatically and returns
/// `true`.  If 0, returns `true` (no dialog needed).
/// For all other re-roll sources always returns `true`.
pub fn re_roll_source_successfully(
    state: &mut SingleReRollUseState,
    source: &str,
    game: &mut Game,
) -> bool {
    if source == "LORD_OF_CHAOS" {
        state.set_re_roll_source(source);
        // Java: Arrays.stream(game.getActingTeam().getPlayers())
        //         .filter(p -> UtilCards.hasUnusedSkillWithProperty(p, grantsSingleUseTeamRerollWhenOnPitch))
        //         .map(Player::getId)
        let lords: Vec<String> = game.active_team().players.iter()
            .filter(|p| ffb_model::util::util_cards::UtilCards::has_unused_skill_with_property_for(
                p, NamedProperties::GRANTS_SINGLE_USE_TEAM_REROLL_WHEN_ON_PITCH, game.rules))
            .map(|p| p.id.clone())
            .collect();
        match lords.len() {
            0 => true,
            1 => {
                state.set_id(lords[0].clone());
                true
            }
            _ => {
                // Java: UtilServerDialog.showDialog(getGameState(),
                //   new DialogPlayerChoiceParameter(actingTeam.getId(), PlayerChoiceMode.LORD_OF_CHAOS,
                //     lords.toArray(new String[0]), null, 1, 1), false)
                let team_id = game.active_team().id.clone();
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(team_id),
                            player_choice_mode: Some(
                                ffb_model::model::player_choice_mode::PlayerChoiceMode::LORD_OF_CHAOS.get_name().to_string(),
                            ),
                            player_ids: lords,
                            descriptions: Vec::new(),
                            max_selects: 1,
                            min_selects: 1,
                        },
                    ),
                    false,
                );
                false
            }
        }
    } else {
        state.set_re_roll_source(source);
        true
    }
}

/// Java: `AbstractStepModifierMultipleBlock.decideNextStep`'s dialog-showing branch —
/// `createDialogParameter` + the team/pro/skill/single-use re-roll availability checks.
///
/// Returns `None` when `re_roll_available_against` is empty, or when the acting player has no
/// team, pro, skill or single-use re-roll (Java's `nextStep()` condition, :129-130) — the caller
/// falls through to its own `nextStep`-equivalent then. Otherwise returns the prompt to show,
/// mirroring `DialogReRollForTargetsParameter`'s fields (the skill is Blind Rage on DAUNTLESS).
#[allow(clippy::too_many_arguments)]
pub fn build_reroll_prompt(
    game: &mut Game,
    player_id: &str,
    re_rolled_action: &str,
    block_targets: &[String],
    minimum_rolls: &HashMap<String, i32>,
    re_roll_available_against: &[String],
) -> Option<AgentPrompt> {
    if re_roll_available_against.is_empty() {
        return None;
    }
    let player = game.player(player_id)?;
    let team_re_roll_available = UtilServerReRoll::is_team_re_roll_available(game, player);
    let pro_re_roll_available = UtilServerReRoll::is_pro_re_roll_available(game, player);
    let consummate_available = player.has_unused_skill_with_property_in(game.rules, NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
    let single_use_re_roll_source = UtilServerReRoll::is_single_use_re_roll_available(game, player)
        .then(|| ReRollSource::new("LORD_OF_CHAOS"));
    // Java `reRollSkill` (:96-98): `UtilCards.getUnusedRerollSource(actingPlayer, reRolledAction())`
    // as its skill. Only Blind Rage registers one (for DAUNTLESS, skill/mixed/special/BlindRage);
    // its automatic re-roll in the roll loop does not mark it used, so it is still offered here.
    let re_roll_skill = (re_rolled_action == "DAUNTLESS"
        && player.has_skill(SkillId::BlindRage)
        && !player.used_skills.contains(&SkillId::BlindRage))
        .then_some(SkillId::BlindRage);

    // Java :129-130: no dialog without a team, pro, skill or single-use re-roll (Consummate is
    // not in the condition, only in the dialog).
    if !team_re_roll_available && !pro_re_roll_available && re_roll_skill.is_none() && single_use_re_roll_source.is_none() {
        return None;
    }

    // Java: UtilServerDialog.showDialog(step.getGameState(), createDialogParameter(actingPlayer.getPlayer(),
    //   state, reRollSkill.orElse(null)), false) -- new DialogReRollForTargetsParameter(player.getId(),
    //   state.blockTargets, reRolledAction(), state.minimumRolls, state.reRollAvailableAgainst,
    //   state.proReRollAvailable, state.teamReRollAvailable, skill, state.singleUseReRollSource,
    //   state.consummateAvailable)
    // Java ReRolledActions.DAUNTLESS / FOUL_APPEARANCE are `new ReRolledAction(Dauntless.class)`
    // (ReRolledActions.java:27/:29), whose name is the class name (ReRolledAction.java:20-23,
    // `skill.getName()`): the dialog JSON carries "com.fumbbl.ffb.skill.common.Dauntless".
    // §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n328 / n329): 1121 bb2025
    // AbstractStepModifierMultipleBlock.createDialogParameter (:24-36) sends
    // DialogReRollForTargetsPropertiesParameter with findTeamReRollProperties, PRO when Pro is
    // available, LONER when the player has to roll to use a team re-roll.
    let re_roll_properties = crate::step::util_server_re_roll::explicit_team_re_roll_sources(game).then(|| {
        let mut properties: Vec<Option<ffb_model::enums::ReRollProperty>> =
            crate::step::util_server_re_roll::find_team_re_roll_properties(game, player_id).into_iter().map(Some).collect();
        if pro_re_roll_available {
            properties.push(Some(ffb_model::enums::ReRollProperty::Pro));
        }
        if game.player(player_id).is_some_and(|p| p.has_skill_property(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL)) {
            properties.push(Some(ffb_model::enums::ReRollProperty::Loner));
        }
        properties
    });
    let java_re_rolled_action =
        ffb_model::model::re_rolled_actions::java_name(re_rolled_action).unwrap_or(re_rolled_action);
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollForTargets(
            ffb_model::dialog::dialog_re_roll_for_targets_parameter::DialogReRollForTargetsParameter {
                player_id: Some(player_id.to_string()),
                target_ids: block_targets.to_vec(),
                minimum_rolls: minimum_rolls.clone(),
                re_rolled_action: Some(java_re_rolled_action.to_string()),
                re_roll_available_against: re_roll_available_against.to_vec(),
                pro_re_roll_available,
                team_re_roll_available,
                consummate_available,
                re_roll_skill,
                single_use_re_roll_source: single_use_re_roll_source.clone(),
                re_roll_properties,
            },
        ),
        false,
    );

    Some(AgentPrompt::ReRollForTargets {
        player_id: player_id.to_string(),
        target_ids: block_targets.to_vec(),
        minimum_rolls: minimum_rolls.clone(),
        re_rolled_action: re_rolled_action.to_string(),
        re_roll_available_against: re_roll_available_against.to_vec(),
        pro_re_roll_available,
        team_re_roll_available,
        consummate_available,
        re_roll_skill,
        single_use_re_roll_source,
    })
}

/// Java: `AbstractStepMultiple` embedded base type for use by subclasses.
///
/// Subclasses should embed this and call `apply_lord_of_chaos_command` from their
/// `handle_command` before delegating to their own logic.
#[derive(Debug, Default)]
pub struct AbstractStepMultiple {
    pub state: SingleReRollUseState,
}

impl AbstractStepMultiple {
    pub fn new() -> Self { Self::default() }

    /// Java: `handleCommand` — processes `CLIENT_PLAYER_CHOICE(LORD_OF_CHAOS)`.
    /// Returns `true` if the command was consumed (should trigger `executeStep`).
    pub fn apply_lord_of_chaos_command(&mut self, _game: &mut Game, player_id: Option<&str>) -> bool {
        if let Some(id) = player_id {
            self.state.set_id(id);
            true
        } else {
            false
        }
    }

    /// Java: `idForSingleUseReRoll`
    pub fn id_for_single_use_re_roll(&self) -> Option<&str> {
        self.state.get_id()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lord_of_chaos_command_sets_id() {
        let mut b = AbstractStepMultiple::new();
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2025,
        );
        let consumed = b.apply_lord_of_chaos_command(&mut game, Some("p1"));
        assert!(consumed);
        assert_eq!(b.id_for_single_use_re_roll(), Some("p1"));
    }

    #[test]
    fn none_player_not_consumed() {
        let mut b = AbstractStepMultiple::new();
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2025,
        );
        let consumed = b.apply_lord_of_chaos_command(&mut game, None);
        assert!(!consumed);
        assert!(b.id_for_single_use_re_roll().is_none());
    }

    fn make_game_with_lords(count: usize) -> ffb_model::model::game::Game {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::{SkillId, SkillWithValue};
        let mut home = crate::step::framework::test_team("home", 0);
        for i in 0..count {
            let mut p = Player::default();
            p.id = format!("lord{}", i);
            p.starting_skills.push(SkillWithValue { skill_id: SkillId::LordOfChaos, value: None });
            home.players.push(p);
        }
        // bb2020: only `skill/bb2020/special/LordOfChaos.java` registers
        // grantsSingleUseTeamRerollWhenOnPitch (the bb2025 class has another property).
        ffb_model::model::game::Game::new(
            home,
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2020,
        )
    }

    #[test]
    fn re_roll_source_non_lord_always_succeeds() {
        let mut state = SingleReRollUseState::new();
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2025,
        );
        let result = re_roll_source_successfully(&mut state, "PRO", &mut game);
        assert!(result);
        assert_eq!(state.re_roll_source.as_deref(), Some("PRO"));
    }

    #[test]
    fn re_roll_source_lord_zero_returns_true() {
        let mut state = SingleReRollUseState::new();
        let mut game = make_game_with_lords(0);
        let result = re_roll_source_successfully(&mut state, "LORD_OF_CHAOS", &mut game);
        assert!(result);
    }

    #[test]
    fn re_roll_source_lord_single_sets_id() {
        let mut state = SingleReRollUseState::new();
        let mut game = make_game_with_lords(1);
        let result = re_roll_source_successfully(&mut state, "LORD_OF_CHAOS", &mut game);
        assert!(result);
        assert_eq!(state.id.as_deref(), Some("lord0"));
    }

    #[test]
    fn re_roll_source_lord_multiple_returns_false() {
        let mut state = SingleReRollUseState::new();
        let mut game = make_game_with_lords(2);
        let result = re_roll_source_successfully(&mut state, "LORD_OF_CHAOS", &mut game);
        assert!(!result);
    }

    fn make_game_with_acting(rules: ffb_model::enums::Rules) -> ffb_model::model::game::Game {
        use ffb_model::model::player::Player;
        let mut home = crate::step::framework::test_team("home", 0);
        let mut p = Player::default();
        p.id = "p1".into();
        home.players.push(p);
        let mut game = ffb_model::model::game::Game::new(
            home,
            crate::step::framework::test_team("away", 0),
            rules,
        );
        game.home_playing = true;
        game.acting_player.player_id = Some("p1".into());
        game
    }

    #[test]
    fn build_reroll_prompt_none_when_no_targets_available() {
        let mut game = make_game_with_acting(ffb_model::enums::Rules::Bb2025);
        let minimum_rolls = HashMap::new();
        let prompt = build_reroll_prompt(&mut game, "p1", "DAUNTLESS", &["t1".to_string()], &minimum_rolls, &[]);
        assert!(prompt.is_none());
    }

    #[test]
    fn build_reroll_prompt_none_when_no_reroll_source_available() {
        let mut game = make_game_with_acting(ffb_model::enums::Rules::Bb2025);
        let minimum_rolls = HashMap::new();
        let targets = vec!["t1".to_string()];
        let prompt = build_reroll_prompt(&mut game, "p1", "DAUNTLESS", &targets, &minimum_rolls, &targets);
        assert!(prompt.is_none(), "no TRR/pro/consummate/single-use source → no dialog");
    }

    #[test]
    fn build_reroll_prompt_some_when_team_reroll_available() {
        let mut game = make_game_with_acting(ffb_model::enums::Rules::Bb2025);
        game.turn_data_home.rerolls = 1;
        let mut minimum_rolls = HashMap::new();
        minimum_rolls.insert("t1".to_string(), 4);
        let targets = vec!["t1".to_string()];
        let prompt = build_reroll_prompt(&mut game, "p1", "DAUNTLESS", &targets, &minimum_rolls, &targets);
        match prompt {
            Some(AgentPrompt::ReRollForTargets { team_re_roll_available, target_ids, minimum_rolls, re_rolled_action, .. }) => {
                assert!(team_re_roll_available);
                assert_eq!(target_ids, vec!["t1".to_string()]);
                assert_eq!(minimum_rolls.get("t1"), Some(&4));
                assert_eq!(re_rolled_action, "DAUNTLESS");
            }
            other => panic!("expected ReRollForTargets prompt, got {other:?}"),
        }
    }

    /// Java `new ReRolledAction(Dauntless.class)` (ReRolledActions.java:27) is named
    /// `Dauntless.class.getName()` (ReRolledAction.java:20-23); DialogReRollForTargetsParameter
    /// .toJsonValue writes that name (cert25 star, ogre_vs_undead bb2020 seed 1200573 record 195:
    /// Java "com.fumbbl.ffb.skill.common.Dauntless", Rust "Dauntless").
    #[test]
    fn the_dialog_names_the_re_rolled_skill_by_its_java_class() {
        let mut game = make_game_with_acting(ffb_model::enums::Rules::Bb2025);
        game.turn_data_home.rerolls = 1;
        let targets = vec!["t1".to_string()];
        for (engine, java) in [("DAUNTLESS", "com.fumbbl.ffb.skill.common.Dauntless"),
                               ("FOUL_APPEARANCE", "com.fumbbl.ffb.skill.common.FoulAppearance")] {
            build_reroll_prompt(&mut game, "p1", engine, &targets, &HashMap::new(), &targets).unwrap();
            let json = game.dialog_parameter.as_ref().unwrap().to_json_value(game.rules).unwrap();
            assert_eq!(json["reRolledAction"], serde_json::json!(java));
        }
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n328 / n329): 3.2.0 sends reRollForTargets
    /// (AbstractStepModifierMultipleBlock.createDialogParameter); 1121 bb2025
    /// AbstractStepModifierMultipleBlock.java:24-36 sends reRollForTargetsProperties with
    /// findTeamReRollProperties, then PRO / LONER. bb2020 keeps reRollForTargets.
    #[test]
    fn the_bb2025_dialog_carries_re_roll_properties_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let targets = vec!["t1".to_string()];
        for (rules, rev, id, props) in [
            (ffb_model::enums::Rules::Bb2025, ServerRevision::base(), "reRollForTargets", None),
            (ffb_model::enums::Rules::Bb2025, ServerRevision::at("1121").unwrap(), "reRollForTargetsProperties", Some(serde_json::json!(["TRR", "LEADER"]))),
            (ffb_model::enums::Rules::Bb2020, ServerRevision::at("1121").unwrap(), "reRollForTargets", None),
        ] {
            let mut game = make_game_with_acting(rules);
            game.server_revision = rev;
            game.turn_data_home.rerolls = 2;
            game.turn_data_home.leader_state = ffb_model::enums::LeaderState::Available;
            build_reroll_prompt(&mut game, "p1", "DAUNTLESS", &targets, &HashMap::new(), &targets).unwrap();
            let json = game.dialog_parameter.as_ref().unwrap().to_json_value(game.rules).unwrap();
            assert_eq!(json["dialogId"], serde_json::json!(id), "{rules:?} {rev:?}");
            assert_eq!(json.get("reRollProperties").cloned(), props, "{rules:?} {rev:?}");
        }
    }

    #[test]
    fn build_reroll_prompt_none_for_unknown_player() {
        let mut game = make_game_with_acting(ffb_model::enums::Rules::Bb2025);
        let minimum_rolls = HashMap::new();
        let targets = vec!["t1".to_string()];
        let prompt = build_reroll_prompt(&mut game, "missing", "DAUNTLESS", &targets, &minimum_rolls, &targets);
        assert!(prompt.is_none());
    }
}
