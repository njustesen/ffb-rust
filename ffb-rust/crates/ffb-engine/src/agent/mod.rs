//! The step-engine agent boundary — a SEPARATE module from the driver, with a single clear
//! interface: `Agent::act(&GameState) -> Action`.
//!
//! Dependency direction is one-way: the agent reads the engine (`GameState`), never the
//! reverse. One `act` call per prompt — the agent inspects `gs.current_prompt()` (and `gs.game`
//! for legal-action queries) and returns the `Action` the driver should `apply`. State-in /
//! action-out: no separate response type.
//!
//! Two independent agent implementations live here:
//! - [`RandomAgent`] — the Java-parity driver. Its RNG-consumption order is load-bearing (see
//!   `AGENT_CONTRACT.md`); do not change its behavior.
//! - [`UniformAgent`] — a coverage-oriented driver with no RNG-stream discipline. It samples
//!   uniformly among all truly legal actions at every decision point, for "how much of the
//!   game's mechanic surface does random play exercise" runs.

pub mod det_math;
pub mod setup_heuristic;
mod heuristic_agent;
mod random_agent;
mod uniform_agent;

pub use heuristic_agent::{
    ClassMask, HeuristicAgent, Mode, PromptClass, ScoredOption, SkillPolicy, SkillPolicyRow,
    block_skill_reroll_answer, prompt_class_of,
};
pub use random_agent::{player_action_to_pac, RandomAgent};
pub use uniform_agent::UniformAgent;

use crate::action::Action;
use crate::step::GameState;

/// The step engine's decision-maker. Reads the game state (including the pending prompt) and
/// returns the action to apply. `&mut self` carries the agent's own RNG/turn state; `&GameState`
/// is read-only — the agent never mutates the engine.
pub trait Agent {
    fn act(&mut self, gs: &GameState) -> Action;
}

/// 1:1 mirror of `ParityRunner.filterStaleActions`.
///
/// Both agents snapshot their eligible list at TURN START, so an action that was legal then may
/// have been consumed by an earlier activation in the same turn — the team's one Blitz, its one
/// Pass, its one Foul. Java drops those before the action pick, and the pick is POSITIONAL, so a
/// list that is one entry longer on one side chooses a different action from identical weights.
///
/// Lives here rather than in either agent because Java's own comment makes the coupling explicit:
/// "Rust's RandomAgent applies the identical filter so idx % N stays aligned." The heuristic needs
/// the same rule for the same reason, and two copies would drift.
///
/// `Move`/`StandUp` always survive, so the result is never empty.
///
/// `Foul` survives a spent team foul for an `allowsAdditionalFoul` player (Sneakiest of the Lot,
/// BACKLOG §M 2b(t)) -- see [`allows_additional_foul`].
pub(crate) fn filter_stale_actions(
    game: &ffb_model::model::game::Game,
    player_id: &str,
    actions: &[ffb_model::enums::PlayerAction],
) -> Vec<ffb_model::enums::PlayerAction> {
    use ffb_model::enums::{PlayerAction, Rules, TurnMode};
    let td = if game.home_playing { &game.turn_data_home } else { &game.turn_data_away };
    let additional_foul = allows_additional_foul(game, player_id);
    let live: Vec<PlayerAction> = actions
        .iter()
        .filter(|a| match a {
            PlayerAction::Block | PlayerAction::Blitz | PlayerAction::StandUpBlitz => !td.blitz_used,
            PlayerAction::Pass | PlayerAction::HailMaryPass => !td.pass_used,
            PlayerAction::HandOver => !td.hand_over_used,
            PlayerAction::Foul => !td.foul_used || additional_foul,
            // BB2016 and BB2020 spend the team's PASS on a Throw Team-Mate; only BB2025 tracks it
            // on its own flag.
            PlayerAction::ThrowTeamMate => {
                if game.rules == Rules::Bb2025 { !td.ttm_used } else { !td.ttm_used && !td.pass_used }
            }
            // BB2016 spends the team's BLITZ on a Kick Team-Mate; later editions use ktm_used.
            PlayerAction::KickTeamMate => {
                if game.rules == Rules::Bb2016 { !td.blitz_used } else { !td.ktm_used }
            }
            _ => true,
        })
        .cloned()
        .collect();
    // Non-REGULAR window modes shrink the list to MOVE + the UseSkill specials. A window
    // Block/Blitz/Foul was always a declare-then-deselect no-op, and a window Blitz against a
    // suspended thrower re-fires CONFIRM_END_ACTION forever.
    // (`is_pass_block`: also the bb2025 DUMP_OFF_PASS_BLOCK window, §U1.5 DUMP_OFF_PASS_BLOCK.)
    if game.turn_mode.is_pass_block() {
        return live
            .into_iter()
            .filter(|a| {
                matches!(a, PlayerAction::Move | PlayerAction::Treacherous | PlayerAction::BlackInk)
            })
            .collect();
    }
    live
}

/// R3.3c: under `--coverage-bias` a kick-off Blitz turn (TurnMode::Blitz -- bb2016 / bb2020
/// Blitz!, bb2025 Charge!) is PLAYED: the contract's two turn guards (`turn < 1` ends the turn,
/// a non-REGULAR mode allows one activation) do not close it, so the team activates until its
/// eligible list is spent. Without the bias the guards stand. Mirrored in ParityRunner's
/// INIT_SELECTING arm (`kickoffBlitzOpen`).
/// Whether `--coverage-bias` is on (`heuristic_agent::coverage_bias() > 0`), for engine code
/// outside the agent module (the bias-gated harness rules in `legal_actions`).
pub(crate) fn coverage_bias_on() -> bool {
    crate::agent::heuristic_agent::coverage_bias() > 0.0
}

/// The coverage-bias Secure the Ball walk (`random_agent::secure_the_ball_path`), for the
/// eligibility rule in `legal_actions`.
pub(crate) fn secure_the_ball_path(game: &ffb_model::model::game::Game, player_id: &str)
    -> Vec<ffb_model::types::FieldCoordinate>
{
    random_agent::secure_the_ball_path(game, player_id)
}

/// ParityRunner.sendGazeAction :3975-3984, the bb2020 gaze's second pass: with the acting player
/// back on GAZE_MOVE and a SELECTED target selection, the client sends CLIENT_GAZE naming the
/// selected target, with no draw. bb2020 StepInitSelecting waits for it at a move prompt; every
/// agent answers that prompt with this before its own move logic.
pub fn bb2020_gaze_second_pass(game: &ffb_model::model::game::Game) -> Option<Action> {
    use ffb_model::enums::{PlayerAction, Rules};
    if game.rules != Rules::Bb2020 || game.acting_player.player_action != Some(PlayerAction::GazeMove) {
        return None;
    }
    let tss = game.field_model.target_selection_state.as_ref().filter(|t| t.is_selected())?;
    tss.get_selected_player_id().cloned().map(|target_id| Action::HypnoticGaze { target_id })
}

pub fn kickoff_blitz_open(game: &ffb_model::model::game::Game) -> bool {
    crate::agent::heuristic_agent::coverage_bias() > 0.0
        && game.turn_mode == ffb_model::enums::TurnMode::Blitz
}

/// R3.3c: under `--coverage-bias` the kick-off windows are played -- a Blitz turn (above) and
/// the Kick-off Return window and the Pass Block window: the `turn < 1` guard does not close them
/// and the activated player is not deselected at phase 2 or on his Move prompt, so he moves (on
/// the squares the engine publishes, Java `UtilServerPlayerMove` :110-124). The Kick-off Return
/// and Pass Block windows keep their single activation (`kickoff_blitz_open` is false there).
/// Mirrored in ParityRunner (`kickoffWindowPlayed`).
pub fn kickoff_window_played(game: &ffb_model::model::game::Game) -> bool {
    use ffb_model::enums::TurnMode;
    crate::agent::heuristic_agent::coverage_bias() > 0.0
        && (matches!(game.turn_mode, TurnMode::Blitz | TurnMode::KickoffReturn) || game.turn_mode.is_pass_block())
}

/// R3.2g: under `--coverage-bias` a bb2025 re-roll dialog that lists Pro is answered with the
/// Pro source, else one that lists the Team Mascot with the Mascot source (Java
/// `ReRollSources.PRO` "Pro" / `MASCOT` "Team Mascot"), zero draws, before the team re-roll is
/// weighed. bb2016 / bb2020: their DialogReRollParameter's Pro option, the same way (Java
/// `isProReRollOption`). Mirrored by ParityRunner's RE_ROLL / RE_ROLL_PROPERTIES arms, and by
/// its RE_ROLL_MODIFIER_CHOICE arm (u14head ParityRunner.java:2306-2313): the head's bb2025
/// DialogReRollModifierChoiceParameter (failed Dodge, Rush, Pick Up, ...) takes Pro, else the
/// Mascot, the same way (U1.8 12-15, cert33h buy reds).
pub(crate) fn bias_re_roll_source(game: &ffb_model::model::game::Game) -> Option<&'static str> {
    bias_re_roll_source_at(game, crate::agent::heuristic_agent::coverage_bias())
}

fn bias_re_roll_source_at(game: &ffb_model::model::game::Game, bias: f32) -> Option<&'static str> {
    use ffb_model::enums::ReRollProperty;
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    if bias <= 0.0 {
        return None;
    }
    if game.rules != ffb_model::enums::Rules::Bb2025 {
        // ... else the listed single-use source (bb2020 Lord of Chaos, R3.2g).
        return match &game.dialog_parameter {
            Some(DialogParameter::ReRoll(p)) if p.pro_re_roll_option => Some("Pro"),
            Some(DialogParameter::ReRoll(p)) if p.single_use_re_roll_source.is_some() => Some("Lord of Chaos"),
            _ => None,
        };
    }
    let properties = match &game.dialog_parameter {
        Some(DialogParameter::ReRollProperties(p)) => &p.re_roll_properties,
        Some(DialogParameter::ReRollModifierChoice(p)) => &p.re_roll_properties,
        _ => return None,
    };
    if properties.contains(&Some(ReRollProperty::Pro)) {
        Some("Pro")
    } else if properties.contains(&Some(ReRollProperty::Mascot)) {
        Some("Team Mascot")
    } else {
        None
    }
}

/// u14 harness `ParityRunner.offeredTeamSource` (u14-1121 ParityRunner.java:5320-5331, applied
/// in the RE_ROLL_PROPERTIES :2283 and RE_ROLL_MODIFIER_CHOICE :2302 arms): from upstream's
/// explicit team re-roll sources on (§U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES, 1121) a team re-roll
/// is sent as the client sends the first offered team button
/// (`ReRollSourceComposer.teamReRollSources`: DRIVE_BONUS_RE_ROLL when the dialog lists
/// DRIVE_BONUS; a LEADER button composes back to TEAM_RE_ROLL). So an accepted team re-roll on a
/// dialog listing TRR and DRIVE_BONUS goes out as "Drive Bonus ReRoll"; everything else is kept.
pub(crate) fn offered_team_source(game: &ffb_model::model::game::Game, action: Action) -> Action {
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::ReRollProperty;
    if action != (Action::UseReRoll { use_reroll: true })
        || !crate::step::util_server_re_roll::explicit_team_re_roll_sources(game)
    {
        return action;
    }
    let properties = match &game.dialog_parameter {
        Some(DialogParameter::ReRollProperties(p)) => &p.re_roll_properties,
        Some(DialogParameter::ReRollModifierChoice(p)) => &p.re_roll_properties,
        _ => return action,
    };
    if properties.contains(&Some(ReRollProperty::Trr)) && properties.contains(&Some(ReRollProperty::DriveBonus)) {
        Action::UseNamedReRoll { source: "Drive Bonus ReRoll".to_string() }
    } else {
        action
    }
}

/// Java `StepInitSelecting` CLIENT_FOUL (bb2020 :203, bb2025 :221) and the client's
/// `LogicModule` :363 accept a foul when `!turnData.isFoulUsed() ||
/// player.hasSkillProperty(allowsAdditionalFoul)` -- Sneakiest of the Lot lets the Black Gobbo
/// foul after his team's foul (and his own foul never spends it, `StepInitFouling` :147). Every
/// agent-side "is the foul still live" filter must ask the same, in BOTH harnesses
/// (`ParityRunner.filterStaleActions` / `computeEligiblePlayers`).
pub(crate) fn allows_additional_foul(game: &ffb_model::model::game::Game, player_id: &str) -> bool {
    // Agent-side question: never a skill use in the §M touch ledger.
    let _quiet = ffb_model::skill_touch::suppress();
    game.player(player_id)
        .map(|p| p.has_skill_property(
            ffb_model::model::property::named_properties::NamedProperties::ALLOWS_ADDITIONAL_FOUL,
        ))
        .unwrap_or(false)
}

#[cfg(test)]
mod filter_stale_actions_tests {
    use super::filter_stale_actions;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, Rules, TurnMode};
    use ffb_model::model::game::Game;

    fn game(rules: Rules) -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), rules);
        g.home_playing = true;
        g
    }

    /// u14head ParityRunner.java RE_ROLL_PROPERTIES (:2285-2294) and RE_ROLL_MODIFIER_CHOICE
    /// (:2306-2313): under the coverage bias a bb2025 dialog listing PRO is answered with "Pro",
    /// else one listing MASCOT with "Team Mascot", for both dialog types. Unbiased: no source.
    #[test]
    fn the_biased_modifier_choice_dialog_takes_pro_then_the_mascot() {
        use super::bias_re_roll_source_at;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::dialog::dialog_re_roll_modifier_choice_parameter::DialogReRollModifierChoiceParameter;
        use ffb_model::enums::ReRollProperty::{Loner, Mascot, Pro, Trr};
        let mut g = game(Rules::Bb2025);
        let with = |props: Vec<_>| Some(DialogParameter::ReRollModifierChoice(
            DialogReRollModifierChoiceParameter { re_roll_properties: props, ..Default::default() }));
        g.dialog_parameter = with(vec![Some(Loner), Some(Mascot), Some(Trr)]);
        assert_eq!(bias_re_roll_source_at(&g, 1.0), Some("Team Mascot"));
        assert_eq!(bias_re_roll_source_at(&g, 0.0), None, "unbiased");
        g.dialog_parameter = with(vec![Some(Mascot), Some(Pro), Some(Trr)]);
        assert_eq!(bias_re_roll_source_at(&g, 1.0), Some("Pro"));
        g.dialog_parameter = with(vec![Some(Trr)]);
        assert_eq!(bias_re_roll_source_at(&g, 1.0), None);
    }

    /// ParityRunner.sendGazeAction :3975-3984: bb2020 only, GAZE_MOVE with a SELECTED target ->
    /// CLIENT_GAZE on it; anything else is left to the agent's own move logic.
    #[test]
    fn the_bb2020_gaze_second_pass_names_the_selected_target() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut g = game(Rules::Bb2020);
        g.acting_player.player_action = Some(PlayerAction::GazeMove);
        g.field_model.target_selection_state = Some(TargetSelectionState::new("v"));
        assert!(super::bb2020_gaze_second_pass(&g).is_none(), "not yet selected");
        g.field_model.target_selection_state.as_mut().unwrap().select();
        assert!(matches!(super::bb2020_gaze_second_pass(&g),
            Some(crate::action::Action::HypnoticGaze { ref target_id }) if target_id == "v"));
        g.acting_player.player_action = Some(PlayerAction::Move);
        assert!(super::bb2020_gaze_second_pass(&g).is_none());
        let mut g25 = game(Rules::Bb2025);
        g25.acting_player.player_action = Some(PlayerAction::GazeMove);
        let mut t = TargetSelectionState::new("v");
        t.select();
        g25.field_model.target_selection_state = Some(t);
        assert!(super::bb2020_gaze_second_pass(&g25).is_none());
    }

    /// ITER22 regression. The heuristic scored the engine's live action list RAW while Java ran
    /// `filterStaleActions` over its own recomputed list first (`ParityRunner.eligibleFor`). The
    /// action pick is positional, so one extra entry on the Rust side picks a different action
    /// from identical weights.
    #[test]
    fn spent_team_actions_are_dropped() {
        let mut g = game(Rules::Bb2025);
        let all = [
            PlayerAction::Move,
            PlayerAction::Block,
            PlayerAction::Blitz,
            PlayerAction::Pass,
            PlayerAction::HandOver,
            PlayerAction::Foul,
        ];
        assert_eq!(filter_stale_actions(&g, "nobody", &all).len(), all.len(), "nothing spent yet");

        g.turn_data_home.blitz_used = true;
        g.turn_data_home.pass_used = true;
        g.turn_data_home.hand_over_used = true;
        g.turn_data_home.foul_used = true;
        assert_eq!(
            filter_stale_actions(&g, "nobody", &all),
            vec![PlayerAction::Move],
            "Move always survives; every once-per-turn action is spent"
        );
    }

    /// The half that is NOT a no-op on a live list: a window shrinks to MOVE + the UseSkill
    /// specials, whatever the engine reports.
    #[test]
    fn pass_block_window_shrinks_to_move_and_specials() {
        let mut g = game(Rules::Bb2025);
        g.turn_mode = TurnMode::PassBlock;
        let offered = [
            PlayerAction::Move,
            PlayerAction::Block,
            PlayerAction::Blitz,
            PlayerAction::Foul,
            PlayerAction::Treacherous,
        ];
        assert_eq!(
            filter_stale_actions(&g, "nobody", &offered),
            vec![PlayerAction::Move, PlayerAction::Treacherous]
        );
    }

    /// The other non-no-op half: BB2016/BB2020 spend the team's PASS on a Throw Team-Mate and its
    /// BLITZ on a Kick Team-Mate; only BB2025 tracks either on its own flag.
    #[test]
    fn team_mate_throws_follow_the_edition_rules() {
        let ttm = [PlayerAction::ThrowTeamMate];
        let ktm = [PlayerAction::KickTeamMate];

        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let mut g = game(rules);
            g.turn_data_home.pass_used = true;
            assert!(filter_stale_actions(&g, "nobody", &ttm).is_empty(), "{rules:?} TTM spends the pass");
        }
        let mut g25 = game(Rules::Bb2025);
        g25.turn_data_home.pass_used = true;
        assert_eq!(filter_stale_actions(&g25, "nobody", &ttm), ttm, "bb2025 TTM has its own flag");

        let mut g16 = game(Rules::Bb2016);
        g16.turn_data_home.blitz_used = true;
        assert!(filter_stale_actions(&g16, "nobody", &ktm).is_empty(), "bb2016 KTM spends the blitz");
        let mut g20 = game(Rules::Bb2020);
        g20.turn_data_home.blitz_used = true;
        assert_eq!(filter_stale_actions(&g20, "nobody", &ktm), ktm, "bb2020 KTM has its own flag");
    }

    /// BACKLOG §M 2b(t). Java StepInitSelecting (bb2020 :203, bb2025 :221) accepts a foul after
    /// the team's foul from an `allowsAdditionalFoul` player -- the Black Gobbo's Sneakiest of the
    /// Lot. The stale filter (both harnesses) must keep his Foul and drop everyone else's.
    #[test]
    fn sneakiest_of_the_lot_keeps_the_foul_after_the_teams_foul() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            let mut home = test_team("home", 0);
            let mut gobbo = ffb_model::model::player::Player::default();
            gobbo.id = "gobbo".into();
            gobbo.starting_skills = vec![SkillWithValue::new(SkillId::SneakiestOfTheLot)];
            home.players.push(gobbo);
            let mut grunt = ffb_model::model::player::Player::default();
            grunt.id = "grunt".into();
            home.players.push(grunt);
            let mut g = Game::new(home, test_team("away", 0), rules);
            g.home_playing = true;
            g.turn_data_home.foul_used = true;
            let offered = [PlayerAction::Move, PlayerAction::Foul];
            assert_eq!(filter_stale_actions(&g, "gobbo", &offered), offered, "{rules:?} Gobbo");
            assert_eq!(filter_stale_actions(&g, "grunt", &offered), vec![PlayerAction::Move], "{rules:?}");
            assert!(super::allows_additional_foul(&g, "gobbo"));
            assert!(!super::allows_additional_foul(&g, "grunt"));
        }
    }
}
