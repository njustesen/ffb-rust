/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestLoadPlayerMarkingsForGameVersion.
/// Loads player markings for a specific replay version; checks DB for sort mode preference.
pub struct FumbblRequestLoadPlayerMarkingsForGameVersion {
    pub index: i32,
    pub coach: String,
    request_url: String,
}

impl FumbblRequestLoadPlayerMarkingsForGameVersion {
    pub fn new(index: i32, coach: String) -> Self {
        Self { index, coach, request_url: String::new() }
    }

    pub fn get_index(&self) -> i32 {
        self.index
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Java: `FumbblRequestLoadPlayerMarkingsForGameVersion.process(ServerRequestProcessor)`.
    ///
    /// If `existing_config` is `Some` (Java: `sessionManager.getAutoMarking(session)` returned a
    /// cached `AutoMarkingConfig`), it is reused; otherwise the config is loaded from
    /// FUMBBL_PLAYER_MARKINGS for [`Self::coach`] and parsed via the shared
    /// [`parse_markings_response`](super::abstract_fumbbl_request_load_player_markings::parse_markings_response).
    /// Java's `updateSearchMode` (a DB lookup of the coach's marking-sort preference) and the
    /// final `InternalServerCommandCalculateAutomaticPlayerMarkings` dispatch back through
    /// `server.getCommunication().handleCommand(...)` are done downstream; that command is now
    /// dispatched for real from the `ServerCommandHandlerFactory` once built, but this request
    /// type's only caller (`ServerCommandHandlerLoadAutomaticPlayerMarkings`) still discards the
    /// parsed result — there is no `ServerRequestProcessor`→dispatch channel for it yet.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        markings_url_template: &str,
        existing_config: Option<ffb_engine::marking::auto_marking_config::AutoMarkingConfig>,
    ) -> ffb_engine::marking::auto_marking_config::AutoMarkingConfig {
        self.process_logged(client, markings_url_template, existing_config, None)
    }

    /// As `process`, a failure logged as Java's (:42 `loadAutomarkingConfig(.., game.getId(), ..)`).
    pub fn process_logged(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        markings_url_template: &str,
        existing_config: Option<ffb_engine::marking::auto_marking_config::AutoMarkingConfig>,
        log: super::abstract_fumbbl_request_load_player_markings::MarkingsLog<'_>,
    ) -> ffb_engine::marking::auto_marking_config::AutoMarkingConfig {
        if let Some(config) = existing_config {
            return config;
        }
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(markings_url_template, &[self.coach.as_str()]);
        self.set_request_url(url);
        super::abstract_fumbbl_request_load_player_markings::fetch_markings_config(client, self.get_request_url(), log)
    }

    /// Java `updateSearchMode` (:52-66), the decision: the coach's SETTING_PLAYER_MARKING_TYPE
    /// "auto" sorts (DEFAULT), "auto, no sort" does not (NONE); anything else leaves the config.
    pub fn apply_search_mode(config: &mut ffb_engine::marking::auto_marking_config::AutoMarkingConfig, sort_mode: Option<&str>) {
        use crate::util::server_start_game::{SETTING_PLAYER_MARKING_TYPE_AUTO, SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT};
        use ffb_model::marking::sort_mode::SortMode;
        if sort_mode == Some(SETTING_PLAYER_MARKING_TYPE_AUTO) {
            config.set_sort_mode(SortMode::Default);
        } else if sort_mode == Some(SETTING_PLAYER_MARKING_TYPE_AUTO_NO_SORT) {
            config.set_sort_mode(SortMode::None);
        }
    }

    /// Java `updateSearchMode` (:52-66): `DbUserSettingsQuery.execute(coach, settings)` and the
    /// decision above; any failure goes to `server.getDebugLog().log(id, e)` and leaves the
    /// config. Without a DB pool there is nothing to read.
    pub async fn update_search_mode(
        db: &crate::db::db_connection_manager::DbConnectionManager,
        coach: &str,
        config: &mut ffb_engine::marking::auto_marking_config::AutoMarkingConfig,
        log: super::abstract_fumbbl_request_load_player_markings::MarkingsLog<'_>,
    ) {
        if !db.pool_ready() {
            return;
        }
        let read = async {
            let mut conn = db.open_db_connection().await?;
            let mut query = crate::db::query::db_user_settings_query::DbUserSettingsQuery::new();
            query.execute(&mut conn, coach).await?;
            Ok::<_, mysql_async::Error>(query
                .get_setting_value(ffb_model::model::common_property::CommonProperty::SETTING_PLAYER_MARKING_TYPE.get_key())
                .map(str::to_string))
        };
        match read.await {
            Ok(sort_mode) => Self::apply_search_mode(config, sort_mode.as_deref()),
            Err(e) => match log {
                Some((debug_log, id)) => debug_log.log_error(id, &e),
                None => log::error!("{e}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_fetches_and_parses_config_when_none_cached() {
        let client = MockHttpClient {
            response: Ok(r#"{"autoMarkingSeparator":"/","autoMarkingRecords":[{"skillArray":["Tackle"],"marking":"T"}]}"#.to_string()),
        };
        let mut r = FumbblRequestLoadPlayerMarkingsForGameVersion::new(3, "coach".to_string());
        let config = r.process(&client, "http://fumbbl/markings/$1", None);
        assert_eq!(r.get_request_url(), "http://fumbbl/markings/coach");
        assert_eq!(config.get_separator(), "/");
        assert_eq!(config.get_markings().len(), 1);
        assert_eq!(config.get_markings()[0].marking(), "T");
    }

    /// Java updateSearchMode (:57-62): "playerMarkingTypeAuto" -> DEFAULT,
    /// "playerMarkingTypeAutoNoSort" -> NONE, any other value or none leaves the sort mode.
    #[test]
    fn apply_search_mode_follows_the_coach_setting() {
        use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;
        use ffb_model::marking::sort_mode::SortMode;
        let mut config = AutoMarkingConfig::new();
        config.set_sort_mode(SortMode::None);
        FumbblRequestLoadPlayerMarkingsForGameVersion::apply_search_mode(&mut config, Some("playerMarkingTypeAuto"));
        assert_eq!(config.get_sort_mode(), SortMode::Default);
        FumbblRequestLoadPlayerMarkingsForGameVersion::apply_search_mode(&mut config, Some("playerMarkingTypeAutoNoSort"));
        assert_eq!(config.get_sort_mode(), SortMode::None);
        FumbblRequestLoadPlayerMarkingsForGameVersion::apply_search_mode(&mut config, Some("playerMarkingTypeManual"));
        FumbblRequestLoadPlayerMarkingsForGameVersion::apply_search_mode(&mut config, None);
        assert_eq!(config.get_sort_mode(), SortMode::None);
    }

    #[test]
    fn process_reuses_cached_config_without_fetching() {
        let client = MockHttpClient { response: Err("should not be called".to_string()) };
        let mut r = FumbblRequestLoadPlayerMarkingsForGameVersion::new(3, "coach".to_string());
        let mut cached = ffb_engine::marking::auto_marking_config::AutoMarkingConfig::new();
        cached.set_separator("cached-sep");
        let config = r.process(&client, "http://fumbbl/markings/$1", Some(cached));
        assert_eq!(config.get_separator(), "cached-sep");
        assert_eq!(r.get_request_url(), "");
    }
}
