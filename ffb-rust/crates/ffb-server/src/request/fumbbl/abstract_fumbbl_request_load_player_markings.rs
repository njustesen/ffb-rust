/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.AbstractFumbblRequestLoadPlayerMarkings.
use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;

/// Java: the body of `loadAutomarkingConfig` after `UtilServerHttpClient.fetchPage`:
/// `JsonValue jsonValue = JsonValue.readFrom(response); if (jsonValue != null && !jsonValue.isNull())
/// config.initFrom(rules, jsonValue);`.
///
/// Java starts from `new AutoMarkingConfig()` and fills it only from a non-null JSON value; an
/// empty or malformed body throws inside the `try` (:27-35) and is logged, so the result is
/// always a config, empty unless the body carried one.
pub(crate) fn parse_markings_response(response: &str) -> AutoMarkingConfig {
    parse_markings_response_logged(response, None)
}

/// Where Java's catch (:33-35) logs: `server.getDebugLog().log(id, e)` -- the server's DebugLog
/// under the game's id.
pub(crate) type MarkingsLog<'a> = Option<(&'a crate::debug_log::DebugLog, i64)>;

fn log_failure(log: MarkingsLog<'_>, error: &str) {
    match log {
        Some((debug_log, id)) => debug_log.log_error(id, &error),
        None => log::error!("{error}"),
    }
}

fn parse_markings_response_logged(response: &str, log: MarkingsLog<'_>) -> AutoMarkingConfig {
    match serde_json::from_str::<serde_json::Value>(response) {
        Ok(value) if !value.is_null() => AutoMarkingConfig::from_json(&value),
        Ok(_) => AutoMarkingConfig::new(),
        Err(e) => {
            log_failure(log, &format!("Could not init auto marking config: {e}"));
            AutoMarkingConfig::new()
        }
    }
}

/// Java `loadAutomarkingConfig` (:21-37) after the URL: `fetchPage` and the parse inside one
/// `try { .. } catch (Throwable e) { server.getDebugLog().log(id, e) }`, so a failed fetch is
/// an empty config too.
pub(crate) fn fetch_markings_config(
    client: &dyn super::util_fumbbl_request::HttpClient,
    url: &str,
    log: MarkingsLog<'_>,
) -> AutoMarkingConfig {
    match client.fetch_page(url) {
        Ok(response) => parse_markings_response_logged(&response, log),
        Err(e) => {
            log_failure(log, &e);
            AutoMarkingConfig::new()
        }
    }
}

pub struct AbstractFumbblRequestLoadPlayerMarkings {
    request_url: String,
}

impl AbstractFumbblRequestLoadPlayerMarkings {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Java: `loadAutomarkingConfig(FantasyFootballServer, String coach, long id, GameRules)`.
    ///
    /// Builds the FUMBBL_PLAYER_MARKINGS URL for `coach`, fetches it, and parses the JSON body
    /// into an `AutoMarkingConfig` (Java: `config.initFrom(rules, jsonValue)`); empty on any
    /// failure (see [`fetch_markings_config`]). The `rules`/`id` parameters Java threads through
    /// are only used for the `SkillFactory`/error logging, both of which are handled inside
    /// `AutoMarkingConfig::from_json`, so they are not needed here.
    pub fn load_automarking_config(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        markings_url_template: &str,
        coach: &str,
    ) -> AutoMarkingConfig {
        let url = super::util_fumbbl_request::UtilFumbblRequest::bind(markings_url_template, &[coach]);
        self.set_request_url(url);
        fetch_markings_config(client, self.get_request_url(), None)
    }
}

impl Default for AbstractFumbblRequestLoadPlayerMarkings {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn load_automarking_config_builds_url_and_parses_config() {
        let client = MockHttpClient {
            response: Ok(r#"{"autoMarkingSeparator":"/","autoMarkingRecords":[{"skillArray":["Block"],"marking":"B"}]}"#.to_string()),
        };
        let mut r = AbstractFumbblRequestLoadPlayerMarkings::new();
        let config = r.load_automarking_config(&client, "http://fumbbl/markings/$1", "coach");
        assert_eq!(r.get_request_url(), "http://fumbbl/markings/coach");
        assert_eq!(config.get_separator(), "/");
        assert_eq!(config.get_markings().len(), 1);
        assert_eq!(config.get_markings()[0].marking(), "B");
    }

    /// Java loadAutomarkingConfig (:33-35): the failure goes to `server.getDebugLog().log(id, e)`,
    /// the server's DebugLog under the game's id.
    #[test]
    fn a_failed_load_is_logged_under_the_game_id() {
        let dir = std::env::temp_dir().join(format!("ffb_markings_log_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let debug_log = crate::debug_log::DebugLog::new(dir.join("server.log"), dir.clone(),
            ffb_engine::i_server_log_level::IServerLogLevel::WARN, false);
        let client = MockHttpClient { response: Err("down".to_string()) };
        let config = fetch_markings_config(&client, "http://fumbbl/markings/coach", Some((&debug_log, 42)));
        assert!(config.get_markings().is_empty());
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        assert!(text.trim_end().ends_with(" 00000042 ---- down"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Java loadAutomarkingConfig (:23-36): a null body, an empty or malformed one and a failed
    /// fetch all leave the fresh, empty config.
    #[test]
    fn load_automarking_config_is_empty_on_every_failure() {
        for response in [Ok("null".to_string()), Ok(String::new()), Ok("{not valid json".to_string()), Err("down".to_string())] {
            let client = MockHttpClient { response };
            let config = AbstractFumbblRequestLoadPlayerMarkings::new()
                .load_automarking_config(&client, "http://fumbbl/markings/$1", "coach");
            assert!(config.get_markings().is_empty());
        }
    }
}
