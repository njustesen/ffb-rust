/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerUserSettings.
use std::sync::{Arc, Mutex};
use ffb_model::enums::NetCommandId;
use ffb_protocol::commands::client_command_user_settings::ClientCommandUserSettings;
use crate::db::db_connection_manager::DbConnectionManager;
use crate::db::db_transaction::DbTransaction;
use crate::db::delete::db_user_settings_delete_parameter::DbUserSettingsDeleteParameter;
use crate::db::insert::db_user_settings_insert_parameter::DbUserSettingsInsertParameter;
use crate::db::insert::db_user_settings_insert_parameter_list::DbUserSettingsInsertParameterList;
use crate::model::received_command::SessionId;
use crate::net::session_manager::SessionManager;

/// Java: `ServerCommandHandlerUserSettings extends ServerCommandHandler`.
pub struct ServerCommandHandlerUserSettings {
    session_manager: Arc<Mutex<SessionManager>>,
    db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    /// Java `getServer().getGameCache()` (head, n327); None in the unit tests that need no game.
    pub game_cache: Option<Arc<Mutex<crate::game_cache::GameCache>>>,
}

impl ServerCommandHandlerUserSettings {
    /// Java ClientCommandUserSettings.initFrom (:73-77) + getSettingNames (:41-44): each name is
    /// `CommonProperty.forKey`'d (case-insensitive) into the settings map, an unknown name is a
    /// null key and is left out; DbUserSettingsInsert then binds `getKey()`, the canonical key.
    pub(crate) fn canonical_settings(command: &ClientCommandUserSettings) -> Vec<(String, String)> {
        use ffb_model::model::common_property::CommonProperty;
        let mut by_property: std::collections::BTreeMap<u32, (String, String)> = std::collections::BTreeMap::new();
        for (name, value) in &command.settings {
            if let Some(property) = CommonProperty::for_key_java(Some(name)) {
                by_property.insert(property as u32, (property.get_key().to_string(), value.clone()));
            }
        }
        by_property.into_values().collect()
    }

    /// Java: `protected ServerCommandHandlerUserSettings(FantasyFootballServer pServer)`
    pub fn new(
        session_manager: Arc<Mutex<SessionManager>>,
        db_connection_manager: Arc<Mutex<DbConnectionManager>>,
    ) -> Self {
        Self { session_manager, db_connection_manager, game_cache: None }
    }

    /// Java: `getId()` — returns `NetCommandId.CLIENT_USER_SETTINGS`.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientUserSettings
    }

    /// Java: `handleCommand(ReceivedCommand)`.
    ///
    /// ```java
    /// String coach = getServer().getSessionManager().getCoachForSession(pReceivedCommand.getSession());
    /// if (StringTool.isProvided(coach)) {
    ///     DbTransaction transaction = new DbTransaction();
    ///     transaction.add(new DbUserSettingsDeleteParameter(coach));
    ///     DbUserSettingsInsertParameterList insertParameterList = new DbUserSettingsInsertParameterList();
    ///     for (Map.Entry<String, String> entry : userSettingsCommand.getSettings().entrySet()) {
    ///         insertParameterList.add(new DbUserSettingsInsertParameter(coach, entry.getKey(), entry.getValue()));
    ///     }
    ///     transaction.add(insertParameterList);
    ///     getServer().getDbUpdater().add(transaction);
    /// }
    /// return true;
    /// ```
    ///
    /// The delete and the inserts are one transaction on the DbUpdater: a failed insert rolls
    /// the delete back too (DbTransaction.executeUpdate :47-78).
    pub async fn handle_command(
        &self,
        session_id: SessionId,
        user_settings_command: &ClientCommandUserSettings,
    ) -> bool {
        let coach = {
            let sm = self.session_manager.lock().unwrap();
            sm.get_coach_for_session(session_id).map(|c| c.to_string())
        };

        if let Some(coach) = coach {
            if !coach.is_empty() {
                let transaction = Self::settings_transaction(&coach, user_settings_command);
                self.db_connection_manager.lock().unwrap().queue_transaction(transaction);
                self.update_gameplay_settings(session_id, user_settings_command);
            }
        }

        true
    }

    /// Upstream `updateGameplaySettings` (§U1.5 DODGE_BLOCK_SETTING, n327 6a4f0c052; head
    /// ServerCommandHandlerUserSettings.java:59-77): the settings of a playing coach go to the
    /// game's per-side gameplay settings; a coach playing against themselves sets both sides.
    fn update_gameplay_settings(&self, session_id: SessionId, user_settings_command: &ClientCommandUserSettings) {
        let Some(game_cache) = self.game_cache.as_ref() else { return };
        let (game_id, home_session, away_session) = {
            let sm = self.session_manager.lock().unwrap();
            let game_id = sm.get_game_id_for_session(session_id);
            (game_id, sm.get_session_of_home_coach(game_id), sm.get_session_of_away_coach(game_id))
        };
        let mut cache = game_cache.lock().unwrap();
        let Some(game) = cache.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) else { return };
        if !game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING) {
            return;
        }
        let settings: std::collections::BTreeMap<String, String> =
            Self::canonical_settings(user_settings_command).into_iter().collect();
        if home_session == Some(session_id) {
            game.set_gameplay_settings(true, &settings);
        }
        if away_session == Some(session_id) {
            game.set_gameplay_settings(false, &settings);
        }
    }

    /// The transaction Java builds (:33-41): the coach's settings deleted, then one insert per
    /// setting.
    pub fn settings_transaction(coach: &str, user_settings_command: &ClientCommandUserSettings) -> DbTransaction {
        let mut transaction = DbTransaction::new();
        transaction.add(Box::new(DbUserSettingsDeleteParameter::new(coach.to_string())));
        let mut insert_parameter_list = DbUserSettingsInsertParameterList::new();
        for (name, value) in Self::canonical_settings(user_settings_command) {
            insert_parameter_list.add_parameter(DbUserSettingsInsertParameter::new(coach.to_string(), name, value));
        }
        transaction.add_list(&insert_parameter_list);
        transaction
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::ClientMode;
    use tokio::sync::mpsc;

    fn setup() -> (Arc<Mutex<SessionManager>>, Arc<Mutex<DbConnectionManager>>) {
        (
            Arc::new(Mutex::new(SessionManager::new())),
            Arc::new(Mutex::new(DbConnectionManager::new())),
        )
    }

    /// Java ClientCommandUserSettings.initFrom (:73-77): names through CommonProperty.forKey --
    /// any case reads as the canonical key, an unknown name is dropped.
    #[test]
    fn settings_are_stored_under_their_canonical_keys() {
        use ffb_model::model::common_property::CommonProperty;
        let key = CommonProperty::SETTING_SOUND_MODE.get_key();
        let mut command = ClientCommandUserSettings::new();
        command.settings.insert(key.to_uppercase(), "on".into());
        command.settings.insert("no.such.setting".into(), "x".into());
        assert_eq!(ServerCommandHandlerUserSettings::canonical_settings(&command),
            vec![(key.to_string(), "on".to_string())]);
    }

    /// Java handleCommand (:33-41): one transaction, the coach's delete first, then one insert
    /// per (known) setting.
    #[test]
    fn the_settings_transaction_is_the_delete_then_one_insert_per_setting() {
        use ffb_model::model::common_property::CommonProperty;
        let mut command = ClientCommandUserSettings::new();
        command.settings.insert(CommonProperty::SETTING_SOUND_MODE.get_key().to_string(), "on".into());
        command.settings.insert(CommonProperty::SETTING_PLAYER_MARKING_TYPE.get_key().to_string(), "auto".into());
        command.settings.insert("no.such.setting".into(), "x".into());
        assert_eq!(ServerCommandHandlerUserSettings::settings_transaction("Kalimar", &command).size(), 3);
        assert_eq!(ServerCommandHandlerUserSettings::settings_transaction("Kalimar", &ClientCommandUserSettings::new()).size(), 1);
    }

    #[tokio::test]
    async fn unknown_session_is_a_noop() {
        let (sm, dcm) = setup();
        let handler = ServerCommandHandlerUserSettings::new(sm, dcm);
        let result = handler.handle_command(99, &ClientCommandUserSettings::new()).await;
        assert!(result);
    }

    /// Without a live DB pool configured (`DbConnectionManager::new()` has none), the DB
    /// persistence step is skipped entirely (`pool_ready()` is false) — the handler still
    /// extracts the coach/settings and returns `true`, matching the "no DB in this run"
    /// degradation used throughout this crate's DB-backed handlers.
    #[tokio::test]
    async fn known_coach_without_db_pool_is_still_a_noop_returning_true() {
        let (sm, dcm) = setup();
        let (tx, _rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 100, "Coach1".into(), ClientMode::PLAYER, true, vec![], tx);
        let handler = ServerCommandHandlerUserSettings::new(sm, dcm);
        let mut cmd = ClientCommandUserSettings::new();
        cmd.settings.insert("soundVolume".into(), "80".into());
        let result = handler.handle_command(1, &cmd).await;
        assert!(result);
    }

    #[tokio::test]
    async fn empty_coach_skips_db_step() {
        let (sm, dcm) = setup();
        let (tx, _rx) = mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(1, 100, "".into(), ClientMode::PLAYER, true, vec![], tx);
        let handler = ServerCommandHandlerUserSettings::new(sm, dcm);
        let result = handler.handle_command(1, &ClientCommandUserSettings::new()).await;
        assert!(result);
    }
}
