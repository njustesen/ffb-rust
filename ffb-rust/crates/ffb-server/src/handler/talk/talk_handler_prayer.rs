/// 1:1 translation of com.fumbbl.ffb.server.handler.talk.TalkHandlerPrayer.
/// Handles /prayer command — applies a prayer inducement effect (test games): the prayer for
/// the roll, its handler's `initEffect`, the dialog that set up answered from the command, then
/// `applySelection`.
use std::collections::HashSet;
use ffb_engine::factory::mixed::prayer_handler_factory::PrayerHandlerFactory;
use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::enums::{Rules, SkillId};
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::util::rng::GameRng;
use crate::handler::talk::talk_handler::TalkHandler;
use crate::handler::talk::talk_requirements::{Client, Environment};

pub struct TalkHandlerPrayer {
    base: TalkHandler,
}

impl TalkHandlerPrayer {
    /// Java: `TalkHandlerPrayer()` — `super("/prayer", 0, Client.PLAYER, Environment.TEST_GAME)`.
    pub fn new() -> Self {
        let mut commands = HashSet::new();
        commands.insert("/prayer".to_string());
        Self {
            base: TalkHandler::new(commands, 0, Client::Player, Environment::TestGame, HashSet::new()),
        }
    }

    pub fn base(&self) -> &TalkHandler { &self.base }

    /// Java: `game.<PrayerFactory>getFactory(FactoryType.Factory.PRAYER).forRoll(roll)`,
    /// then `prayer.getName()`. Returns `(enumConstantName, displayName)` so the caller
    /// gets both the `PrayerHandlerFactory::for_prayer` lookup key and the user-visible text.
    fn prayer_for_roll(game: &Game, roll: i32) -> Option<(String, String)> {
        use ffb_model::factory::prayer_factory::PrayerFactory as PrayerFactoryTrait;
        match game.rules {
            Rules::Bb2025 => {
                let mut factory = ffb_model::factory::bb2025::prayer_factory::PrayerFactory::new();
                factory.initialize();
                factory.for_roll(roll).map(|p| (p.name().to_string(), p.get_name().to_string()))
            }
            Rules::Bb2020 => {
                let use_league_table = game
                    .options
                    .get_option_with_default(ffb_model::option::game_option_id::GameOptionId::INDUCEMENT_PRAYERS_USE_LEAGUE_TABLE)
                    .get_value_as_string()
                    == "true";
                let mut factory = ffb_model::factory::bb2020::prayer_factory::PrayerFactory::new();
                factory.initialize(use_league_table);
                factory.for_roll(roll).map(|p| (p.name().to_string(), p.get_name().to_string()))
            }
            _ => None,
        }
    }

    /// Java: `handle(FantasyFootballServer, GameState, String[], Team, Session)`
    /// (TalkHandlerPrayer.java). Returns the `sendPlayerTalk` lines, and `true` when Java
    /// reaches the trailing `syncGameModel`.
    pub fn handle(&self, game: &mut Game, commands: &[String], team: &Team, rng: &mut GameRng) -> (Vec<String>, bool) {
        let (info, synced, _) = self.handle_with_failure(game, commands, team, rng);
        (info, synced)
    }

    /// `handle` plus Java's exception: TalkHandler.handle (:87-99) catches it, logs it and the
    /// talk is chat. The lines sent before it stay sent.
    pub fn handle_with_failure(&self, game: &mut Game, commands: &[String], team: &Team, rng: &mut GameRng)
        -> (Vec<String>, bool, Option<String>)
    {
        let mut info = Vec::new();
        match self.handle_into(game, commands, team, rng, &mut info) {
            Ok(synced) => (info, synced, None),
            Err(e) => (info, false, Some(e)),
        }
    }

    fn handle_into(&self, game: &mut Game, commands: &[String], team: &Team, rng: &mut GameRng, info: &mut Vec<String>) -> Result<bool, String> {
        macro_rules! say_and_return {
            ($($t:tt)*) => {{ info.push(format!($($t)*)); return Ok(false); }};
        }
        // Java `commands[2]` past the end: an ArrayIndexOutOfBoundsException.
        let arg2 = || commands.get(2).cloned().ok_or_else(|| "ArrayIndexOutOfBoundsException: commands[2]".to_string());
        if commands.len() < 2 {
            say_and_return!("Prayer roll/Number missing.");
        }
        let roll: i32 = match commands[1].parse() {
            Ok(r) => r,
            Err(_) => say_and_return!("{} is not a number.", commands[1]),
        };
        // Java :43 `getFactory(PRAYER).forRoll(roll)`: BB2016 registers no PrayerFactory -- an NPE.
        if game.rules == Rules::Bb2016 {
            return Err("NullPointerException: no PrayerFactory for BB2016".to_string());
        }
        let Some((prayer_key, prayer_display_name)) = Self::prayer_for_roll(game, roll) else {
            say_and_return!("No prayer found for {} must be between 1 and 16 (inclusive).", commands[1]);
        };
        let mut handler_factory = PrayerHandlerFactory::new();
        handler_factory.initialize(game.rules);
        let Some(handler) = handler_factory.for_prayer(&prayer_key) else {
            say_and_return!("No handler found for prayer {prayer_display_name}");
        };

        let mut prayer_state = std::mem::take(&mut game.prayer_state);
        handler.init_effect(&mut prayer_state, game, rng, &team.id);
        game.prayer_state = prayer_state;
        // Java: `IDialogParameter genericParameter = game.getDialogParameter();
        // UtilServerDialog.hideDialog(gameState);` -- the dialog initEffect set up.
        let generic_parameter = game.dialog_parameter.clone();
        ffb_engine::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        let requires_argument = matches!(roll, 4 | 5 | 8 | 16);
        if commands.len() < 3 && requires_argument {
            say_and_return!("Prayer {prayer_display_name} requires an additional parameter.");
        }

        let mut skill: Option<SkillId> = None;
        let mut player_id: Option<String> = None;
        match &generic_parameter {
            Some(DialogParameter::SelectSkill(dialog_parameter)) => {
                let player_id_from_dialog = dialog_parameter.get_player_id().filter(|id| !id.is_empty());
                let Some(player_name) = player_id_from_dialog.and_then(|id| game.player(id)).map(|p| p.name.clone()) else {
                    say_and_return!("Could not select a random player.");
                };
                if dialog_parameter.get_skills().is_empty() {
                    say_and_return!("Randomly selected player {player_name} already has all primary skills.");
                }
                player_id = player_id_from_dialog.map(str::to_string);
                let skill_name = arg2()?.replace('_', " ");
                // Java: `s.getName().equalsIgnoreCase(skillName)` -- the edition's display name.
                let found = dialog_parameter.get_skills().iter().copied().find(|s| {
                    ffb_model::factory::skill_factory::SkillFactory::name_in(game.rules, *s)
                        .is_some_and(|n| n.eq_ignore_ascii_case(&skill_name))
                });
                match found {
                    Some(s) => {
                        skill = Some(s);
                        let name = ffb_model::factory::skill_factory::SkillFactory::name_in(game.rules, s).unwrap_or_default();
                        info.push(format!("Adding {name} to player {player_name}."));
                    }
                    None => say_and_return!("Skill {skill_name} is not available for this player."),
                }
            }
            Some(DialogParameter::PlayerChoice(dialog_parameter)) => {
                let arg = arg2()?;
                let player_number: i32 = match arg.parse() {
                    Ok(n) => n,
                    Err(_) => say_and_return!("{} is not a number.", arg),
                };
                let found = dialog_parameter.get_player_ids().iter()
                    .filter_map(|id| game.player(id))
                    .find(|p| p.nr == player_number)
                    .map(|p| (p.id.clone(), p.name.clone()));
                match found {
                    Some((id, name)) => {
                        player_id = Some(id);
                        info.push(format!("Adding effect of {prayer_display_name} to player {name}."));
                    }
                    None => say_and_return!("Player with #{} is not eligible for selection.", arg),
                }
            }
            _ => {}
        }

        match player_id.filter(|id| !id.is_empty()) {
            // Java: `handler.applySelection(null, gameState, new PrayerDialogSelection(playerId, skill))`.
            Some(id) => {
                let mut prayer_state = std::mem::take(&mut game.prayer_state);
                match skill {
                    Some(s) => handler.apply_skill_selection(&mut prayer_state, game, &id, s),
                    None => handler.apply_selection(&mut prayer_state, game, &id),
                }
                game.prayer_state = prayer_state;
            }
            None if requires_argument => say_and_return!("No eligible players/skills"),
            None => {}
        }

        info.push(format!("Added prayer {prayer_display_name} for coach {}.", team.coach));
        Ok(true)
    }
}

impl Default for TalkHandlerPrayer {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
    use ffb_model::model::player::Player;
    use std::collections::HashSet as Set;

    fn team(id: &str) -> Team {
        Team {
            id: id.into(), name: "Team".into(), race: "Human".into(), roster_id: "human".into(),
            coach: "Coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![], vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    fn make_player(id: &str, nr: i32) -> Player {
        Player {
            id: id.into(), name: format!("Player{nr}"), nr, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Set::new(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        }
    }

    fn game() -> Game {
        Game::new(team("home"), team("away"), Rules::Bb2025)
    }

    #[test]
    fn handle_returns_missing_roll_message() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        let commands = vec!["/prayer".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info, vec!["Prayer roll/Number missing.".to_string()]);
    }

    /// Java TalkHandlerPrayer :43 on BB2016 (no PrayerFactory: an NPE) -- TalkHandler.handle
    /// (:96-99) catches it and the talk is chat; nothing was sent before.
    #[test]
    fn bb2016_prayer_fails_and_the_talk_is_chat() {
        let h = TalkHandlerPrayer::new();
        let mut g = Game::new(team("home"), team("away"), Rules::Bb2016);
        let commands = vec!["/prayer".to_string(), "3".to_string()];
        let (info, synced, failure) = h.handle_with_failure(&mut g, &commands, &team("home"), &mut GameRng::new(0));
        assert!(info.is_empty() && !synced);
        assert!(failure.is_some());
    }

    #[test]
    fn handle_returns_not_a_number_message() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        let commands = vec!["/prayer".to_string(), "abc".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info, vec!["abc is not a number.".to_string()]);
    }

    #[test]
    fn handle_returns_no_prayer_found_for_out_of_range_roll() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        let commands = vec!["/prayer".to_string(), "99".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info.len(), 1);
        assert!(info[0].contains("No prayer found for 99"));
    }

    #[test]
    fn handle_applies_non_argument_prayer_immediately() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        // roll 13 = FOULING_FRENZY (bb2025), no dialog argument required.
        let commands = vec!["/prayer".to_string(), "13".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info.len(), 1);
        assert!(info[0].contains("Added prayer Fouling Frenzy for coach Coach."));
    }

    #[test]
    fn handle_requires_argument_prayer_without_third_command_returns_message() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        // roll 4 = IRON_MAN (bb2025), requires an argument per Java's [4,5,8,16] list.
        let commands = vec!["/prayer".to_string(), "4".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info.len(), 1);
        assert!(info[0].contains("requires an additional parameter"));
    }

    #[test]
    fn handle_requires_argument_prayer_with_no_dialog_selection_reports_no_eligible() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        // roll 4 = IRON_MAN; third arg present but no dialog parameter wired → no eligible players/skills.
        let commands = vec!["/prayer".to_string(), "4".to_string(), "1".to_string()];
        let info = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0)).0;
        assert_eq!(info, vec!["No eligible players/skills".to_string()]);
    }

    /// TalkHandlerPrayer.java: the dialog Knuckle Dusters' initEffect sets up (a player choice)
    /// is read back, hidden, and answered from the command; then applySelection and the sync.
    #[test]
    fn handle_answers_the_player_choice_the_prayer_set_up() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        g.team_home.players.push(make_player("p1", 7));
        // The bb2025 PlayerSelector offers the team's players in reserve.
        g.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_RESERVE));
        // roll 5 = KNUCKLE_DUSTERS (bb2025), requires argument; commands[2] = player number 7.
        let commands = vec!["/prayer".to_string(), "5".to_string(), "7".to_string()];
        let (info, synced) = h.handle(&mut g, &commands, &team("home"), &mut GameRng::new(0));
        assert_eq!(info, vec![
            "Adding effect of Knuckle Dusters to player Player7.".to_string(),
            "Added prayer Knuckle Dusters for coach Coach.".to_string(),
        ]);
        assert!(synced);
        assert!(g.dialog_parameter.is_none(), "hideDialog");
    }

    /// The early returns send their message and do not sync.
    #[test]
    fn handle_early_returns_do_not_sync() {
        let h = TalkHandlerPrayer::new();
        let mut g = game();
        let (_, synced) = h.handle(&mut g, &["/prayer".to_string(), "abc".to_string()], &team("home"), &mut GameRng::new(0));
        assert!(!synced);
        let _ = SkillId::Block;
    }
}
