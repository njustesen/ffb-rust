// 1:1 translation of com.fumbbl.ffb.server.util.UtilServerDialog.

use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::model::game::Game;

use crate::util::util_server_timer::{now_millis, UtilServerTimer};

pub struct UtilServerDialog;

impl UtilServerDialog {
    /// Java: UtilServerDialog.showDialog(GameState, IDialogParameter, boolean stopTurnTimer)
    /// `game.setDialogParameter(dialogParameter)` -- the Java client reacts to the parameter
    /// (BACKLOG §P: it reaches the client as the `gameSetDialogParameter` model change).
    pub fn show_dialog(game: &mut Game, dialog_parameter: DialogParameter, stop_turn_timer: bool) {
        game.dialog_id = Some(dialog_parameter.get_id());
        game.dialog_parameter = Some(dialog_parameter);
        game.dialog_set_count += 1;
        if stop_turn_timer {
            game.waiting_for_opponent = true;
            UtilServerTimer::stop_turn_timer(game, now_millis());
        }
    }

    /// Java: UtilServerDialog.hideDialog(GameState)
    pub fn hide_dialog(game: &mut Game) {
        game.dialog_id = None;
        if game.dialog_parameter.take().is_some() {
            game.dialog_set_count += 1;
        }
        game.waiting_for_opponent = false;
        UtilServerTimer::start_turn_timer(game, now_millis());
    }
}

impl Default for UtilServerDialog {
    fn default() -> Self {
        Self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::dialog::dialog_id::DialogId;
    fn p(id: DialogId) -> DialogParameter { ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory.create_dialog_parameter(Some(id)).unwrap() }
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::model::team::Team;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn empty_game() -> Game {
        Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025)
    }

    /// `Game::dialog_set_count` (Rust-only, not state) counts Java's GAME_SET_DIALOG_PARAMETER
    /// notifications: `Game.setDialogParameter` (`Game.java` :451-457) returns early only for null
    /// over null and otherwise notifies, also for the same question asked again; `showDialog`
    /// sets a parameter, `hideDialog` sets null (`UtilServerDialog.java` :13-27).
    #[test]
    fn dialog_set_count_counts_java_dialog_parameter_notifications() {
        let mut game = empty_game();
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), false);
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), false);
        assert_eq!(game.dialog_set_count, 2, "the same question again notifies again");
        UtilServerDialog::hide_dialog(&mut game);
        assert_eq!(game.dialog_set_count, 3, "non-null -> null notifies");
        UtilServerDialog::hide_dialog(&mut game);
        assert_eq!(game.dialog_set_count, 3, "null -> null returns early");
    }

    #[test]
    fn show_dialog_sets_dialog_id() {
        let mut game = empty_game();
        assert!(game.dialog_id.is_none());
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), false);
        assert_eq!(game.dialog_id, Some(DialogId::RE_ROLL));
    }

    #[test]
    fn show_dialog_with_stop_timer_sets_waiting_for_opponent() {
        let mut game = empty_game();
        UtilServerDialog::show_dialog(&mut game, p(DialogId::SKILL_USE), true);
        assert!(game.waiting_for_opponent);
        assert_eq!(game.dialog_id, Some(DialogId::SKILL_USE));
    }

    #[test]
    fn show_dialog_without_stop_timer_leaves_waiting_for_opponent_unchanged() {
        let mut game = empty_game();
        game.waiting_for_opponent = false;
        UtilServerDialog::show_dialog(&mut game, p(DialogId::SKILL_USE), false);
        assert!(!game.waiting_for_opponent);
    }

    #[test]
    fn hide_dialog_clears_dialog_id_and_waiting() {
        let mut game = empty_game();
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), true);
        UtilServerDialog::hide_dialog(&mut game);
        assert!(game.dialog_id.is_none());
        assert!(!game.waiting_for_opponent);
    }

    #[test]
    fn hide_dialog_idempotent_when_already_hidden() {
        let mut game = empty_game();
        UtilServerDialog::hide_dialog(&mut game);
        assert!(game.dialog_id.is_none());
        assert!(!game.waiting_for_opponent);
    }

    /// UtilServerDialog.java:16-19, :26: a dialog that waits for the opponent stops the turn
    /// timer (the time spent is kept), hiding it starts the timer again.
    #[test]
    fn dialogs_stop_and_restart_the_turn_timer() {
        let mut game = empty_game();
        game.started = Some(ffb_model::util::java_json::format_date_millis(0));
        game.turn_mode = ffb_model::enums::TurnMode::Regular;
        game.turn_time_started = 1;
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), false);
        assert_eq!(game.turn_time_started, 1, "no stop without stopTurnTimer");
        UtilServerDialog::show_dialog(&mut game, p(DialogId::RE_ROLL), true);
        assert_eq!(game.turn_time_started, 0);
        assert!(game.turn_time > 0);
        UtilServerDialog::hide_dialog(&mut game);
        assert!(game.turn_time_started > 0);
    }

    #[test]
    fn show_then_hide_round_trips() {
        let mut game = empty_game();
        UtilServerDialog::show_dialog(&mut game, p(DialogId::USE_APOTHECARY), true);
        assert!(game.waiting_for_opponent);
        UtilServerDialog::hide_dialog(&mut game);
        assert!(!game.waiting_for_opponent);
        assert!(game.dialog_id.is_none());
    }
}
