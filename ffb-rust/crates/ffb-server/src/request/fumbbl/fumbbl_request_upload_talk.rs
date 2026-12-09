/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUploadTalk.
/// POSTs talk JSON to FUMBBL_TALK URL.
pub struct FumbblRequestUploadTalk {
    request_url: String,
}

impl FumbblRequestUploadTalk {
    pub fn new() -> Self {
        Self { request_url: String::new() }
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Sets the FUMBBL_TALK request url and POSTs `chat_json` to it via
    /// `postAuthorizedForm(url, challengeResponse, "chat", chatJson)`. Java swallows any error
    /// by logging it; this mirrors that by never returning `Err`.
    pub fn process(
        &mut self,
        client: &dyn super::util_fumbbl_request::HttpClient,
        talk_url: &str,
        challenge_response: &str,
        chat_json: &str,
    ) -> String {
        self.set_request_url(talk_url.to_string());
        match client.post_authorized_form(self.get_request_url(), challenge_response, "chat", chat_json) {
            Ok(response) => response,
            Err(err) => err,
        }
    }
}

/// Java `FumbblRequestUploadTalk.process(ServerRequestProcessor)` (:25-46) on the processor: the
/// FUMBBL user's challenge response, the talk's JSON at DEBUG, FUMBBL_TALK with the payload at
/// DEBUG, the POST (`chat=<json>`), the answer at DEBUG; a failure is logged, never retried.
pub struct QueuedFumbblRequestUploadTalk {
    talk: ffb_engine::talk::Talk,
    client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
    properties: std::sync::Arc<std::collections::HashMap<String, String>>,
    debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
}

impl QueuedFumbblRequestUploadTalk {
    pub fn new(
        talk: ffb_engine::talk::Talk,
        client: std::sync::Arc<dyn super::util_fumbbl_request::HttpClient + Send + Sync>,
        properties: std::sync::Arc<std::collections::HashMap<String, String>>,
        debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    ) -> Self {
        Self { talk, client, properties, debug_log }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestUploadTalk {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestUploadTalk"
    }

    fn process(&self) -> Result<(), String> {
        use crate::util::server_url_property::ServerUrlProperty;
        use ffb_engine::i_server_log_level::IServerLogLevel;
        use ffb_engine::i_server_property::IServerProperty as P;
        let game_id = self.talk.game_id;
        let log = |level: i32, text: &str| {
            if let Some(log) = &self.debug_log {
                log.log(level, game_id, text);
            }
        };
        let challenge_response = super::util_fumbbl_request::UtilFumbblRequest::get_fumbbl_auth_challenge_response_for_fumbbl_user(
            self.client.as_ref(), &ServerUrlProperty::FUMBBL_AUTH_CHALLENGE.url(&self.properties),
            self.properties.get(P::FUMBBL_USER).map(String::as_str).unwrap_or(""),
            self.properties.get(P::FUMBBL_PASSWORD).map(String::as_str).unwrap_or(""),
        );
        let challenge_response = match challenge_response {
            Ok(c) => c.unwrap_or_default(),
            Err(e) => {
                // Java :43-45: any exception is logged.
                if let Some(debug_log) = &self.debug_log {
                    debug_log.log_error(game_id, &e);
                }
                return Ok(());
            }
        };
        let chat_json = self.talk.to_json_value().to_string();
        log(IServerLogLevel::DEBUG, &chat_json);
        let url = ServerUrlProperty::FUMBBL_TALK.url(&self.properties);
        if let Some(debug_log) = &self.debug_log {
            debug_log.log_flag(IServerLogLevel::DEBUG, game_id, crate::debug_log::DebugLog::FUMBBL_REQUEST,
                &format!("{url} with payload {chat_json}"));
        }
        match self.client.post_authorized_form(&url, &challenge_response, "chat", &chat_json) {
            Ok(response) => log(IServerLogLevel::DEBUG, &response),
            Err(e) => {
                if let Some(debug_log) = &self.debug_log {
                    debug_log.log_error(game_id, &e);
                }
            }
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

impl Default for FumbblRequestUploadTalk {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;

    #[test]
    fn process_sets_request_url_and_returns_response() {
        let client = MockHttpClient { response: Ok("ok".to_string()) };
        let mut r = FumbblRequestUploadTalk::new();
        let response = r.process(&client, "http://fumbbl/talk", "chal", "{\"msg\":\"hi\"}");
        assert_eq!(r.get_request_url(), "http://fumbbl/talk");
        assert_eq!(response, "ok");
    }

    struct Posting { posts: std::sync::Mutex<Vec<(String, String, String)>> }
    impl crate::request::fumbbl::util_fumbbl_request::HttpClient for Posting {
        fn fetch_page(&self, _: &str) -> Result<String, String> { Ok(String::new()) }
        fn load_file(&self, _: &str) -> Result<String, String> { unimplemented!() }
        fn post_multipart_xml(&self, _: &str, _: &str, _: &str) -> Result<String, String> { unimplemented!() }
        fn post_authorized_form(&self, url: &str, _: &str, key: &str, payload: &str) -> Result<String, String> {
            self.posts.lock().unwrap().push((url.into(), key.into(), payload.into()));
            Ok("ok".into())
        }
        fn post_file(&self, _: &str, _: &std::path::Path) -> Result<String, String> { unimplemented!() }
    }

    /// Java process (:25-46): the talk's JSON posted as `chat` to FUMBBL_TALK.
    #[test]
    fn the_queued_upload_posts_the_talk_as_chat() {
        use crate::request::server_request::ServerRequest;
        use std::sync::Arc;
        let client = Arc::new(Posting { posts: Default::default() });
        let properties = Arc::new(std::collections::HashMap::from([
            ("fumbbl.talk".to_string(), "http://f/talk".to_string())]));
        let talk = ffb_engine::talk::Talk::new(3, "Kalimar".into(), ffb_engine::session_mode::SessionMode::HOME, "hi".into());
        QueuedFumbblRequestUploadTalk::new(talk.clone(), client.clone(), properties, None).process().unwrap();
        let posts = client.posts.lock().unwrap().clone();
        assert_eq!(posts, vec![("http://f/talk".to_string(), "chat".to_string(), talk.to_json_value().to_string())]);
    }

    #[test]
    fn process_returns_error_message_on_failure() {
        let client = MockHttpClient { response: Err("boom".to_string()) };
        let mut r = FumbblRequestUploadTalk::new();
        let response = r.process(&client, "http://fumbbl/talk", "chal", "{}");
        assert_eq!(response, "boom");
    }
}
