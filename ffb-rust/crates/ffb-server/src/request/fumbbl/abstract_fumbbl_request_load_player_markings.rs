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
    match serde_json::from_str::<serde_json::Value>(response) {
        Ok(value) if !value.is_null() => AutoMarkingConfig::from_json(&value),
        Ok(_) => AutoMarkingConfig::new(),
        Err(e) => {
            log::error!("Could not init auto marking config: {e}");
            AutoMarkingConfig::new()
        }
    }
}

/// Java `loadAutomarkingConfig` (:21-37) after the URL: `fetchPage` and the parse inside one
/// `try { .. } catch (Throwable e) { log }`, so a failed fetch is an empty config too.
pub(crate) fn fetch_markings_config(client: &dyn super::util_fumbbl_request::HttpClient, url: &str) -> AutoMarkingConfig {
    match client.fetch_page(url) {
        Ok(response) => parse_markings_response(&response),
        Err(e) => {
            log::error!("{e}");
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
        fetch_markings_config(client, self.get_request_url())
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
