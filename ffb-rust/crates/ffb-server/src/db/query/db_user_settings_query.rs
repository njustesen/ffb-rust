/// 1:1 translation of com.fumbbl.ffb.server.db.query.DbUserSettingsQuery.
use crate::db::db_statement_id::DbStatementId;
use ffb_model::model::common_property::CommonProperty;
use mysql_async::{prelude::Queryable, Conn, Error as DbError};
use std::collections::HashMap;

pub const SQL: &str = "SELECT * FROM ffb_user_settings WHERE coach=? ORDER BY name";

pub struct DbUserSettingsQuery {
    coach: String,
    settings: HashMap<String, String>,
}

impl DbUserSettingsQuery {
    pub fn new() -> Self {
        Self {
            coach: String::new(),
            settings: HashMap::new(),
        }
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::USER_SETTINGS_QUERY
    }

    /// prepare() is a JDBC artifact — mysql_async does not need it.
    // pub fn prepare(&mut self, conn: &mut Conn) { /* no-op */ }

    /// 1:1 translation of `execute(String pCoach)`, which delegates to
    /// `execute(pCoach, null)` in Java, storing results into `fSettings`.
    pub async fn execute(&mut self, conn: &mut Conn, coach: &str) -> Result<(), DbError> {
        self.coach = coach.to_string();
        self.settings.clear();
        // Java's QueryResult reads (coach, name, value) — coach is read and discarded. `value` is
        // a nullable column: Java's getString gives null; a String decode would panic.
        let rows: Vec<(Option<String>, Option<String>, Option<String>)> = conn.exec(SQL, (coach,)).await?;
        for (_coach, name, value) in rows {
            self.add_row(name.as_deref().unwrap_or_default(), value);
        }
        Ok(())
    }

    /// Java `execute` (:47-54): a row whose name is a known CommonProperty is kept. Java's
    /// HashMap stores a null value; here it is held as "" (`getSettingValue` callers treat
    /// a missing / null value alike).
    fn add_row(&mut self, name: &str, value: Option<String>) {
        // Java :52-55: keyed by the property `forKey` finds (case-insensitive), so any spelling
        // of a key lands on the property and a later row overwrites an earlier one.
        if let Some(property) = CommonProperty::for_key_java(Some(name)) {
            self.settings.insert(property.get_key().to_string(), value.unwrap_or_default());
        }
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }

    pub fn get_setting_value(&self, setting_name: &str) -> Option<&str> {
        self.settings.get(setting_name).map(|s| s.as_str())
    }

    /// Java :80-84: `Arrays.sort` of the CommonProperty keys = enum declaration order.
    pub fn get_setting_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.settings.keys().map(|k| k.as_str()).collect();
        names.sort_by_key(|k| CommonProperty::for_key(k).map(|p| p as u32));
        names
    }

    /// Java :94-100: one value per name, in `getSettingNames` order.
    pub fn get_setting_values(&self) -> Vec<&str> {
        self.get_setting_names().into_iter().map(|n| self.settings[n].as_str()).collect()
    }
}

impl Default for DbUserSettingsQuery {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java DbUserSettingsQuery :80-100: names sorted as CommonProperty (declaration order,
    /// SOUND_MODE before UI_LAYOUT although "setting.pitch..." < "setting.sound..."), values
    /// aligned with the names; an unknown name is dropped, a NULL value kept.
    #[test]
    fn names_follow_the_enum_order_and_values_align() {
        let mut q = DbUserSettingsQuery::new();
        q.add_row(CommonProperty::SETTING_UI_LAYOUT.get_key(), Some("portrait".into()));
        q.add_row(CommonProperty::SETTING_SOUND_MODE.get_key(), Some("on".into()));
        q.add_row("no.such.setting", Some("x".into()));
        q.add_row(CommonProperty::SETTING_ICONS.get_key(), None);
        assert_eq!(q.get_setting_names(), vec![
            CommonProperty::SETTING_SOUND_MODE.get_key(),
            CommonProperty::SETTING_ICONS.get_key(),
            CommonProperty::SETTING_UI_LAYOUT.get_key(),
        ]);
        assert_eq!(q.get_setting_values(), vec!["on", "", "portrait"]);
    }

    /// Java execute (:52-55): `CommonProperty.forKey` ignores case, the map is keyed by the
    /// property, so another spelling reads back under the canonical key and overwrites.
    #[test]
    fn rows_are_keyed_by_the_property_whatever_the_spelling() {
        let mut q = DbUserSettingsQuery::new();
        let key = CommonProperty::SETTING_SOUND_MODE.get_key();
        q.add_row(key, Some("on".into()));
        q.add_row(&key.to_uppercase(), Some("off".into()));
        assert_eq!(q.get_setting_value(key), Some("off"));
        assert_eq!(q.get_setting_names(), vec![key]);
    }

    #[test]
    fn sql_has_where_and_order_by() {
        assert!(SQL.contains("WHERE coach=?"));
        assert!(SQL.contains("ORDER BY name"));
    }
}
