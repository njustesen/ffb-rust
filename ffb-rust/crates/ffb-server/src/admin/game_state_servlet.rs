/// 1:1 translation of com.fumbbl.ffb.server.admin.GameStateServlet.
///
/// Java looks games up via `GameCache`/`UtilBackup.loadGameState`, renders `SkillFactory`
/// behaviours, and calls `GameStateService.resetStepStack`. None of that cache/factory wiring
/// exists in this simplified server crate yet, so the lookup result is passed in by the caller
/// (`game_found`) rather than performed here — this focuses on the command routing, JSON
/// envelope shape, and challenge/response gate, matching Java method-for-method.
///
/// The challenge and its check are Java's `PasswordChallenge` MD5 forms
/// ([`super::admin_challenge`], [`super::admin_response`]).
pub struct GameStateServlet {
    last_challenge: Option<String>,
}

impl GameStateServlet {
    pub const BEHAVIOURS: &'static str = "behaviours";
    pub const CHALLENGE: &'static str = "challenge";
    pub const GET: &'static str = "get";
    pub const SET: &'static str = "set";
    pub const RESULT: &'static str = "result";
    pub const RESET: &'static str = "reset";

    pub fn new() -> Self {
        Self { last_challenge: None }
    }

    /// Java GameStateServlet :277-278: MD5 of `ADMIN_SALT + currentTimeMillis`, hex.
    fn hash_challenge(salt: &str, now_millis: i64) -> String {
        super::admin_challenge(salt, now_millis)
    }

    /// Builds a fresh challenge and returns the
    /// `<admin><challenge>...</challenge><status>ok</status></admin>` XML response.
    pub fn handle_challenge(&mut self, admin_salt: &str, now_millis: i64) -> String {
        let challenge = Self::hash_challenge(admin_salt, now_millis);
        self.last_challenge = Some(challenge.clone());
        format!("<admin><challenge>{}</challenge><status>ok</status></admin>", challenge)
    }

    /// Validates `response` against the last issued challenge combined with `admin_password`.
    /// Consumes the challenge (one-shot).
    pub fn check_response(&mut self, response: &str, admin_password: &str) -> bool {
        let is_ok = match &self.last_challenge {
            // Java :304-307: `createResponse(lastChallenge, fromHexString(ADMIN_PASSWORD))`.
            Some(challenge) => super::admin_response(challenge, admin_password).as_deref() == Some(response),
            None => false,
        };
        self.last_challenge = None;
        is_ok
    }

    pub fn parse_game_id(&self, s: &str) -> i64 {
        if s.is_empty() {
            return 0;
        }
        s.parse::<i64>().unwrap_or(0)
    }

    /// Routes GET commands (other than [`Self::CHALLENGE`], which callers should dispatch to
    /// [`Self::handle_challenge`] before authorization). `game_found`/`game_json` stand in for
    /// the `GameCache`/`UtilBackup` lookup Java performs internally. Returns `(status_code,
    /// body)`.
    pub fn handle_get(
        &mut self,
        command: &str,
        game_id_string: &str,
        game_found: bool,
        game_json: Option<&str>,
    ) -> (u16, String) {
        let game_id = self.parse_game_id(game_id_string);
        match command {
            Self::GET | Self::RESULT | Self::BEHAVIOURS | Self::RESET => {
                if !game_found {
                    (404, format!("{{\"message\":\"Game '{}' not found\"}}", game_id))
                } else if command == Self::RESET {
                    (200, format!("{{\"message\":\"Game '{}' reset\"}}", game_id))
                } else {
                    (200, game_json.unwrap_or("{}").to_string())
                }
            }
            _ => (404, format!("{{\"message\":\"method '{}' not found\"}}", command)),
        }
    }

    /// Java `handleBehaviours` (:209-225) for a game found in the cache: for each skill of the
    /// game's SkillFactory with a behaviour, `{skill class canonical name: behaviour class
    /// canonical name}`. The pairs are generated from the Java tree per edition
    /// (`scripts/gen_skill_behaviour_names.py` -> `skill_behaviour_names.rs`).
    pub fn behaviours_json(rules: ffb_model::enums::Rules) -> String {
        use super::skill_behaviour_names as names;
        let table = match rules {
            ffb_model::enums::Rules::Bb2016 => names::BB2016,
            ffb_model::enums::Rules::Bb2020 => names::BB2020,
            _ => names::BB2025,
        };
        let mut object = serde_json::Map::new();
        for (skill, behaviour) in table {
            object.insert((*skill).to_string(), serde_json::Value::String((*behaviour).to_string()));
        }
        serde_json::Value::Object(object).to_string()
    }

    /// Java's `handleSet` parses the posted JSON into a fresh `GameState`, closes existing
    /// sessions for that game, and re-adds it to the cache; none of that exists here, so this
    /// only validates that a body was provided and echoes the `{"status":"ok"}` envelope.
    pub fn handle_post(&mut self, command: &str, body: &str) -> (u16, String) {
        if command == Self::SET {
            if body.is_empty() {
                (400, "{\"message\":\"empty body\"}".to_string())
            } else {
                (200, "{\"status\":\"ok\"}".to_string())
            }
        } else {
            (404, format!("{{\"message\":\"method '{}' not found\"}}", command))
        }
    }
}

impl Default for GameStateServlet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_then_correct_response_is_accepted() {
        let mut servlet = GameStateServlet::new();
        let xml = servlet.handle_challenge("salt", 1000);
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
    fn handle_get_missing_game_returns_404() {
        let mut servlet = GameStateServlet::new();
        let (status, body) = servlet.handle_get(GameStateServlet::GET, "42", false, None);
        assert_eq!(status, 404);
        assert!(body.contains("not found"));
    }

    #[test]
    fn handle_get_found_game_returns_json() {
        let mut servlet = GameStateServlet::new();
        let (status, body) = servlet.handle_get(GameStateServlet::GET, "42", true, Some("{\"half\":1}"));
        assert_eq!(status, 200);
        assert_eq!(body, "{\"half\":1}");
    }

    #[test]
    fn handle_get_reset_reports_reset_message() {
        let mut servlet = GameStateServlet::new();
        let (status, body) = servlet.handle_get(GameStateServlet::RESET, "42", true, None);
        assert_eq!(status, 200);
        assert!(body.contains("reset"));
    }

    #[test]
    fn handle_get_unknown_command_returns_404() {
        let mut servlet = GameStateServlet::new();
        let (status, body) = servlet.handle_get("unknown", "42", true, None);
        assert_eq!(status, 404);
        assert!(body.contains("not found"));
    }

    #[test]
    fn handle_post_set_with_body_returns_ok() {
        let mut servlet = GameStateServlet::new();
        let (status, body) = servlet.handle_post(GameStateServlet::SET, "{\"id\":1}");
        assert_eq!(status, 200);
        assert!(body.contains("ok"));
    }

    /// Java handleBehaviours :220-221 over a BB2025 game: Dodge carries
    /// `skillbehaviour.bb2025.DodgeBehaviour` (@RulesCollection(BB2025)), Horns the COMMON
    /// `skillbehaviour.common.HornsBehaviour`; a BB2016 game's Catch carries the bb2016 class.
    #[test]
    fn behaviours_name_each_editions_skill_and_behaviour_classes() {
        let v: serde_json::Value = serde_json::from_str(&GameStateServlet::behaviours_json(ffb_model::enums::Rules::Bb2025)).unwrap();
        assert_eq!(v["com.fumbbl.ffb.skill.bb2025.Dodge"], "com.fumbbl.ffb.server.skillbehaviour.bb2025.DodgeBehaviour");
        assert_eq!(v["com.fumbbl.ffb.skill.common.Horns"], "com.fumbbl.ffb.server.skillbehaviour.common.HornsBehaviour");
        let v16: serde_json::Value = serde_json::from_str(&GameStateServlet::behaviours_json(ffb_model::enums::Rules::Bb2016)).unwrap();
        assert_eq!(v16["com.fumbbl.ffb.skill.common.Catch"], "com.fumbbl.ffb.server.skillbehaviour.bb2016.CatchBehaviour");
    }

    #[test]
    fn handle_post_set_with_empty_body_fails() {
        let mut servlet = GameStateServlet::new();
        let (status, _) = servlet.handle_post(GameStateServlet::SET, "");
        assert_eq!(status, 400);
    }
}
