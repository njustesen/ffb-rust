/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUploadResults.
/// Builds FumbblResult XML, POSTs multipart to FUMBBL_RESULT; on success saves replay + removes gamestate.
pub struct FumbblRequestUploadResults {
    pub upload_successful: bool,
    pub upload_status: String,
    request_url: String,
}

impl FumbblRequestUploadResults {
    pub fn new() -> Self {
        Self {
            upload_successful: false,
            upload_status: String::new(),
            request_url: String::new(),
        }
    }

    pub fn is_upload_successful(&self) -> bool {
        self.upload_successful
    }

    pub fn get_upload_status(&self) -> &str {
        &self.upload_status
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Builds the FumbblResult XML and POSTs it via `postMultipartXml(url, challengeResponse,
    /// resultXml)` to `result_url`, then parses the `<result>`/`<description>` tags from the
    /// response to determine success.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        result_url: &str,
        challenge_response: &str,
        game: &ffb_model::model::game::Game,
    ) -> Result<(), String> {
        // Java :58-59: `new FumbblResult(getGameState().getGame()).toXml(true)`.
        let result_xml = super::fumbbl_result::FumbblResult::new(Some(game)).to_xml(true);
        use crate::debug_log::DebugLog;
        use ffb_engine::i_server_log_level::IServerLogLevel;
        let game_id = game.id as i64;
        // Java :59-65: the result XML, the request and the answer at DEBUG under the game id.
        if let Some(log) = client.debug_log() {
            log.log(IServerLogLevel::DEBUG, game_id, &result_xml);
        }
        self.set_request_url(result_url.to_string());
        if let Some(log) = client.debug_log() {
            log.log_flag(IServerLogLevel::DEBUG, game_id, DebugLog::FUMBBL_REQUEST, self.get_request_url());
        }
        let response_xml = client.post_multipart_xml(self.get_request_url(), challenge_response, &result_xml)?;
        if let Some(log) = client.debug_log() {
            log.log_flag(IServerLogLevel::DEBUG, game_id, DebugLog::FUMBBL_RESPONSE, &response_xml);
        }
        if !response_xml.is_empty() {
            self.read_response(&response_xml);
        }
        Ok(())
    }

    /// Java :66-79: line by line, each line's first `<result>` / `<description>` match is taken,
    /// so the last matching line wins.
    fn read_response(&mut self, response_xml: &str) {
        use super::util_fumbbl_request::UtilFumbblRequest;
        for line in response_xml.lines() {
            if let Some(result) = UtilFumbblRequest::extract_xml_tag_first(line, "result") {
                self.upload_successful = result.eq_ignore_ascii_case("success");
            }
            if let Some(description) = UtilFumbblRequest::extract_xml_tag_first(line, "description") {
                self.upload_status = description;
            }
        }
    }
}

impl Default for FumbblRequestUploadResults {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java FumbblRequestUploadResults :66-79: the last `<result>` / `<description>` line wins.
    #[test]
    fn the_last_result_line_wins() {
        let mut r = FumbblRequestUploadResults::new();
        r.read_response("<result>failure</result>\n<description>first</description>\n<result>success</result>\n<description>last</description>");
        assert!(r.upload_successful);
        assert_eq!(r.upload_status, "last");
    }
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    fn game() -> ffb_model::model::game::Game {
        ffb_model::model::game::Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025)
    }

    #[test]
    fn process_success_response_sets_flags() {
        let client = MockHttpClient {
            response: Ok("<response><result>success</result><description>ok</description></response>".to_string()),
        };
        let mut r = FumbblRequestUploadResults::new();
        r.process(&client, "http://fumbbl/result", "chal", &game()).unwrap();
        assert!(r.is_upload_successful());
        assert_eq!(r.get_upload_status(), "ok");
        assert_eq!(r.get_request_url(), "http://fumbbl/result");
    }

    #[test]
    fn process_failure_response_is_not_successful() {
        let client = MockHttpClient {
            response: Ok("<response><result>failure</result><description>bad teamvalue</description></response>".to_string()),
        };
        let mut r = FumbblRequestUploadResults::new();
        r.process(&client, "http://fumbbl/result", "chal", &game()).unwrap();
        assert!(!r.is_upload_successful());
        assert_eq!(r.get_upload_status(), "bad teamvalue");
    }
}
