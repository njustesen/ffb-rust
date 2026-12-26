//! The reference for `ffb_fast::legal::prompt::decider`: the coach the existing engine's prompt
//! is addressed to, read off the engine's game.
//!
//! This is `ffb-server` `bot::addressee` (and `util::server_game_sync::prompt_without_dialog`),
//! the server's routing of a prompt to a coach after the Java client's `Dialog*Handler`s. It is
//! copied here, not called, because a dependency on `ffb-server` would change this crate's
//! manifest and the lock file, which are in the differential cache's slow key. Keep the two in
//! step (the test below pins the cases the server's own test pins).

use ffb_engine::step::GameState;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;

/// `prompt_without_dialog`: prompts that Java answers without a dialog.
fn without_dialog(prompt: &AgentPrompt) -> bool {
    use AgentPrompt as P;
    matches!(
        prompt,
        P::ActivatePlayer { .. }
            | P::Move { .. }
            | P::TeamSetup { .. }
            | P::KickBall
            | P::Pushback { .. }
            | P::BlockTarget { .. }
            | P::ReBlockTarget { .. }
            | P::ThrowTeamMateTarget { .. }
            | P::PuntTarget { .. }
            | P::SwoopTarget { .. }
            | P::HitAndRun { .. }
            | P::FuriousOutburstSquare { .. }
            | P::PlaceCarriedPlayer { .. }
            | P::RaidingParty { .. }
            | P::BlastinTarget { .. }
            | P::TricksterMove { .. }
            | P::PlaceBallSquare { .. }
            | P::KickoffEventPlacement { .. }
            | P::BombRethrow { .. }
            | P::MultiBlockTargets { .. }
            | P::BlitzBlockSkill { .. }
            | P::BlockKind { .. }
            | P::StartGame
    )
}

/// Who answers the engine's prompt: `Some(true)` the home coach, `Some(false)` the away coach,
/// `None` both (the start of the game, a penalty shoot-out) or no prompt.
pub fn addressee(gs: &GameState) -> Option<bool> {
    let prompt = gs.current_prompt()?;
    addressee_of(&gs.game, prompt)
}

/// `bot::addressee` with the home coach as `true`.
pub fn addressee_of(game: &Game, prompt: &AgentPrompt) -> Option<bool> {
    use ffb_model::dialog::dialog_id::DialogId;
    let acting = Some(game.home_playing);
    if let AgentPrompt::Pushback { .. } = prompt {
        if let Some(sq) = game.field_model.pushback_squares.iter().find(|s| !s.locked) {
            return Some(sq.home_choice);
        }
        return acting;
    }
    if without_dialog(prompt) {
        return acting;
    }
    let Some(dialog) = game.dialog_parameter.as_ref() else { return acting };
    let json = dialog.to_json_value(game.rules).unwrap_or(serde_json::Value::Null);
    let owner = |player_id: Option<&str>| match player_id {
        Some(id) if game.team_home.has_player(id) => Some(Some(true)),
        Some(id) if game.team_away.has_player(id) => Some(Some(false)),
        _ => None,
    };
    let team = |team_id: Option<&str>| match team_id {
        Some(id) if id == game.team_home.id => Some(Some(true)),
        Some(id) if id == game.team_away.id => Some(Some(false)),
        _ => None,
    };
    let by_rule = match dialog.get_id() {
        DialogId::START_GAME | DialogId::PENALTY_SHOOTOUT => Some(None),
        DialogId::FOLLOWUP_CHOICE | DialogId::BLOODLUST_ACTION => owner(game.acting_player.player_id.as_deref()),
        DialogId::PICK_UP_CHOICE => owner(game.defender_id.as_deref()),
        DialogId::DEFENDER_ACTION => {
            let selected = game.field_model.target_selection_state.as_ref().and_then(|t| t.get_selected_player_id().cloned());
            owner(selected.as_deref().or(game.defender_id.as_deref()))
        }
        DialogId::INTERCEPTION => match owner(json["throwerId"].as_str()) {
            Some(Some(home)) => Some(Some(!home)),
            other => other,
        },
        DialogId::TOUCHBACK => Some(Some(!game.home_playing)),
        DialogId::RE_ROLL_REGENERATION_MULTIPLE => owner(json["playerIds"][0].as_str()),
        DialogId::USE_INDUCEMENT => team(json["teamId"].as_str()),
        _ => team(json["choosingTeamId"].as_str()).or_else(|| team(json["teamId"].as_str())).or_else(|| owner(json["playerId"].as_str())),
    };
    by_rule.unwrap_or(acting)
}

/// The engine's prompt by its variant name (for the mismatch report).
pub fn prompt_kind(gs: &GameState) -> &'static str {
    match gs.current_prompt() {
        None => "none",
        Some(p) => variant_name(p),
    }
}

fn variant_name(p: &AgentPrompt) -> &'static str {
    use AgentPrompt as P;
    match p {
        P::BlockTarget { .. } => "BlockTarget",
        P::ReBlockTarget { .. } => "ReBlockTarget",
        P::BlitzTarget { .. } => "BlitzTarget",
        P::BlockChoice { own_choice: true, .. } => "BlockChoice(own)",
        P::BlockChoice { own_choice: false, .. } => "BlockChoice(opponent)",
        P::BlockSkillReRoll { .. } => "BlockSkillReRoll",
        P::GazeTarget { .. } => "GazeTarget",
        P::BlockChoiceProperties { .. } => "BlockChoiceProperties",
        P::ActivatePlayer { .. } => "ActivatePlayer",
        P::Move { .. } => "Move",
        P::ThrowTeamMateTarget { .. } => "ThrowTeamMateTarget",
        P::PuntTarget { .. } => "PuntTarget",
        P::SwoopTarget { .. } => "SwoopTarget",
        P::FollowUp { .. } => "FollowUp",
        P::HitAndRun { .. } => "HitAndRun",
        P::FuriousOutburstSquare { .. } => "FuriousOutburstSquare",
        P::PlaceCarriedPlayer { .. } => "PlaceCarriedPlayer",
        P::RaidingParty { .. } => "RaidingParty",
        P::BlastinTarget { .. } => "BlastinTarget",
        P::TricksterMove { .. } => "TricksterMove",
        P::PlaceBallSquare { .. } => "PlaceBallSquare",
        P::Pushback { .. } => "Pushback",
        P::ReRollOffer { .. } => "ReRollOffer",
        P::ReRollForTargets { .. } => "ReRollForTargets",
        P::SkillUse { .. } => "SkillUse",
        P::PilingOn { .. } => "PilingOn",
        P::DefenderAction { .. } => "DefenderAction",
        P::Interception { .. } => "Interception",
        P::ApothecaryChoice { .. } => "ApothecaryChoice",
        P::UseApothecary { .. } => "UseApothecary",
        P::UseApothecaries { .. } => "UseApothecaries",
        P::TeamSetup { .. } => "TeamSetup",
        P::SwarmingPlacement { .. } => "SwarmingPlacement",
        P::SetupError { .. } => "SetupError",
        P::CoinChoice { .. } => "CoinChoice",
        P::ReceiveChoice { .. } => "ReceiveChoice",
        P::Touchback { .. } => "Touchback",
        P::KickoffReturn { .. } => "KickoffReturn",
        P::KickBall => "KickBall",
        P::KickoffEventPlacement { .. } => "KickoffEventPlacement",
        P::BombRethrow { .. } => "BombRethrow",
        P::DumpOffTarget { .. } => "DumpOffTarget",
        P::KickSkill { .. } => "KickSkill",
        P::BlitzBlockSkill { .. } => "BlitzBlockSkill",
        P::BlockKind { .. } => "BlockKind",
        P::BuyCards { .. } => "BuyCards",
        P::BuyInducements { .. } => "BuyInducements",
        P::BuyPrayersAndInducements { .. } => "BuyPrayersAndInducements",
        P::PettyCash { .. } => "PettyCash",
        P::WinningsReRoll { .. } => "WinningsReRoll",
        P::UseInducement { .. } => "UseInducement",
        P::WizardSpell { .. } => "WizardSpell",
        P::IllegalSubstitution { .. } => "IllegalSubstitution",
        P::Journeymen { .. } => "Journeymen",
        P::MultiBlockTargets { .. } => "MultiBlockTargets",
        P::PlayerChoice { .. } => "PlayerChoice",
        P::SelectPosition { .. } => "SelectPosition",
        P::SelectKeyword { .. } => "SelectKeyword",
        P::RegenerationReRolls { .. } => "RegenerationReRolls",
        P::SelectSkill { .. } => "SelectSkill",
        P::SelectWeather { .. } => "SelectWeather",
        P::ArgueTheCall { .. } => "ArgueTheCall",
        P::Bribes { .. } => "Bribes",
        P::BriberyAndCorruption { .. } => "BriberyAndCorruption",
        P::KickOffResult { .. } => "KickOffResult",
        P::PuntToCrowd { .. } => "PuntToCrowd",
        P::PickUpChoice { .. } => "PickUpChoice",
        P::BlockRollsForTargets { .. } => "BlockRollsForTargets",
        P::ConcedeGame { .. } => "ConcedeGame",
        P::ConfirmEndAction { .. } => "ConfirmEndAction",
        P::InformationOkay { .. } => "InformationOkay",
        P::BloodlustAction { .. } => "BloodlustAction",
        P::SwarmingPlayers { .. } => "SwarmingPlayers",
        P::StartGame => "StartGame",
        P::GameStatistics => "GameStatistics",
    }
}

/// The engine's block-dice prompt, when it is up: the dice faces (1-6 as the engine numbers
/// them) and whether the acting coach chooses.
pub fn block_choice(gs: &GameState) -> Option<(&[i32], bool, i32)> {
    match gs.current_prompt()? {
        AgentPrompt::BlockChoice { dice, own_choice, nr_of_dice, .. } => Some((dice.as_slice(), *own_choice, *nr_of_dice)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ffb_fast::enums::SkillId as Fast;
    use ffb_model::enums::SkillId as Engine;

    /// The engine's skill of a fast skill (the discriminants and variant names are the same).
    fn engine(s: Fast) -> Engine {
        // The engine's serde names are the variant names in camelCase.
        let name = format!("{s:?}");
        let camel = name[..1].to_lowercase() + &name[1..];
        serde_json::from_str(&format!("\"{camel}\"")).unwrap_or_else(|e| panic!("{s:?}: {e}"))
    }

    /// `ffb_fast::legal::prompt::skill_name` is the engine's `SkillId::display_name` (Java
    /// `Skill.getName()`, the bb2025 spelling) for every skill.
    #[test]
    fn the_skill_names_are_the_engines() {
        for s in Fast::ALL {
            assert_eq!(ffb_fast::legal::prompt::skill_name(s), engine(s).display_name(), "{s:?}");
        }
    }

    /// Prints the name table of `legal::prompt` (run with --ignored --nocapture to regenerate).
    #[test]
    #[ignore]
    fn print_the_skill_name_table() {
        for s in Fast::ALL {
            println!("    {:?}, // {s:?}", engine(s).display_name());
        }
    }
}
