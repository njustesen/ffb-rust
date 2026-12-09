/// 1:1 translation of com.fumbbl.ffb.server.admin.BackupServlet.
///
/// The challenge (`PasswordChallenge.md5Encode`) and its check (`PasswordChallenge.createResponse`)
/// are Java's ([`super::admin_challenge`], [`super::admin_response`]).
pub struct BackupServlet {
    last_challenge: Option<String>,
}

impl BackupServlet {
    pub const CHALLENGE: &'static str = "challenge";
    pub const LOAD: &'static str = "load";
    pub const SAVE: &'static str = "save";

    pub const STATUS_OK: &'static str = "ok";
    pub const STATUS_FAIL: &'static str = "fail";

    pub fn new() -> Self {
        Self { last_challenge: None }
    }

    /// Java BackupServlet :101-102: MD5 of `salt + currentTimeMillis`, hex.
    fn hash_challenge(salt: &str, now_millis: i64) -> String {
        super::admin_challenge(salt, now_millis)
    }

    /// Builds a fresh challenge from `backup_salt` + `now_millis` and returns the
    /// `<backup><challenge>...</challenge><status>ok</status></backup>` XML response.
    pub fn execute_challenge(&mut self, backup_salt: &str, now_millis: i64) -> String {
        let challenge = Self::hash_challenge(backup_salt, now_millis);
        self.last_challenge = Some(challenge.clone());
        format!(
            "<backup><challenge>{}</challenge><status>{}</status></backup>",
            challenge,
            Self::STATUS_OK
        )
    }

    /// Validates `response` against the last issued challenge combined with `admin_password`.
    /// Consumes the challenge (one-shot), mirroring Java's `fLastChallenge = null` at the end.
    pub fn check_response(&mut self, response: &str, admin_password: &str) -> bool {
        let is_ok = match &self.last_challenge {
            // Java :127-130: `createResponse(lastChallenge, fromHexString(ADMIN_PASSWORD))`.
            Some(challenge) => super::admin_response(challenge, admin_password).as_deref() == Some(response),
            None => false,
        };
        self.last_challenge = None;
        is_ok
    }

    /// Validates the response and, if OK, returns the `<backup><save gameId=".."/></backup>`
    /// XML plus the parsed game id the caller should enqueue a `ServerRequestSaveReplay` for.
    pub fn execute_save(&mut self, game_id_string: &str, response: &str, admin_password: &str) -> (String, Option<i64>) {
        if !self.check_response(response, admin_password) {
            return (format!("<backup><status>{}</status></backup>", Self::STATUS_FAIL), None);
        }
        // Java :157-166: the `<save gameId>` element is written first (addAttribute skips a missing
        // value), then the request or the error.
        let save = if game_id_string.is_empty() {
            "<save/>".to_string()
        } else {
            let escaped = game_id_string.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
            format!("<save gameId=\"{escaped}\"/>")
        };
        let game_id = self.parse_game_id(game_id_string);
        if game_id > 0 {
            (format!("<backup>{save}<status>{}</status></backup>", Self::STATUS_OK), Some(game_id))
        } else {
            (
                format!(
                    "<backup>{save}<error>Invalid or missing gameId parameter</error><status>{}</status></backup>",
                    Self::STATUS_FAIL
                ),
                None,
            )
        }
    }

    pub fn parse_game_id(&self, s: &str) -> i64 {
        if s.is_empty() {
            return 0;
        }
        s.parse::<i64>().unwrap_or(0)
    }
}

impl Default for BackupServlet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execute_challenge_then_correct_response_is_accepted() {
        let mut servlet = BackupServlet::new();
        let xml = servlet.execute_challenge("salt", 1000);
        assert!(xml.contains("<challenge>"));
        assert!(xml.contains(BackupServlet::STATUS_OK));

        // Extract the challenge value the same way a client would.
        let challenge = xml
            .split("<challenge>")
            .nth(1)
            .unwrap()
            .split("</challenge>")
            .next()
            .unwrap();
        let response = crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap();
        assert!(servlet.check_response(&response, "5ebe2294ecd0e0f08eab7690d2a6ee69"));
    }

    #[test]
    fn check_response_is_one_shot() {
        let mut servlet = BackupServlet::new();
        let xml = servlet.execute_challenge("salt", 1000);
        let challenge = xml
            .split("<challenge>")
            .nth(1)
            .unwrap()
            .split("</challenge>")
            .next()
            .unwrap();
        let response = crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap();
        assert!(servlet.check_response(&response, "5ebe2294ecd0e0f08eab7690d2a6ee69"));
        // Second call with the same response fails: the challenge was consumed.
        assert!(!servlet.check_response(&response, "5ebe2294ecd0e0f08eab7690d2a6ee69"));
    }

    #[test]
    fn execute_save_without_challenge_fails() {
        let mut servlet = BackupServlet::new();
        let (xml, game_id) = servlet.execute_save("42", "whatever", "5ebe2294ecd0e0f08eab7690d2a6ee69");
        assert!(xml.contains(BackupServlet::STATUS_FAIL));
        assert!(game_id.is_none());
    }

    #[test]
    fn execute_save_with_valid_response_returns_game_id() {
        let mut servlet = BackupServlet::new();
        let xml = servlet.execute_challenge("salt", 1000);
        let challenge = xml
            .split("<challenge>")
            .nth(1)
            .unwrap()
            .split("</challenge>")
            .next()
            .unwrap()
            .to_string();
        let response = crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap();
        let (save_xml, game_id) = servlet.execute_save("42", &response, "5ebe2294ecd0e0f08eab7690d2a6ee69");
        assert_eq!(game_id, Some(42));
        assert!(save_xml.contains("gameId=\"42\""));
    }

    /// Java BackupServlet :157-166: the `<save gameId>` element comes before the error of an
    /// id that is not a positive number.
    #[test]
    fn execute_save_with_a_bad_id_still_writes_the_save_element() {
        let mut servlet = BackupServlet::new();
        let xml = servlet.execute_challenge("salt", 1000);
        let challenge = xml.split("<challenge>").nth(1).unwrap().split("</challenge>").next().unwrap().to_string();
        let response = crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap();
        let (save_xml, game_id) = servlet.execute_save("abc", &response, "5ebe2294ecd0e0f08eab7690d2a6ee69");
        assert_eq!(game_id, None);
        assert!(save_xml.contains("<save gameId=\"abc\"/><error>"), "{save_xml}");
    }

    #[test]
    fn parse_game_id_returns_zero_for_invalid_input() {
        let servlet = BackupServlet::new();
        assert_eq!(servlet.parse_game_id("not-a-number"), 0);
        assert_eq!(servlet.parse_game_id(""), 0);
        assert_eq!(servlet.parse_game_id("42"), 42);
    }
}
