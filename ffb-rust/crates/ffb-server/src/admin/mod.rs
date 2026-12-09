pub mod admin_connector;
pub mod admin_list;
pub mod admin_list_entry;
pub mod admin_servlet;
pub mod backup_servlet;
pub mod game_state_connector;
pub mod game_state_service;
pub mod game_state_servlet;
pub mod s3_client;
pub mod skill_behaviour_names;
pub mod util_backup;

use ffb_model::model::password_challenge::PasswordChallenge;

/// The challenge the Admin / Backup / GameState servlets hand out (`handleChallenge`):
/// `PasswordChallenge.toHexString(PasswordChallenge.md5Encode((salt + System.currentTimeMillis()).getBytes()))`.
pub(crate) fn admin_challenge(salt: &str, now_millis: i64) -> String {
    PasswordChallenge::to_hex_string(&PasswordChallenge::md5_encode(format!("{salt}{now_millis}").as_bytes()))
}

/// The response to an admin challenge, as the servlets' `checkResponse` and the connectors
/// compute it: `PasswordChallenge.createResponse(challenge, fromHexString(ADMIN_PASSWORD))` (the
/// property holds the hex of the password's MD5). `None` where Java throws (odd-length hex).
pub(crate) fn admin_response(challenge: &str, admin_password: &str) -> Option<String> {
    PasswordChallenge::create_response(challenge, &PasswordChallenge::from_hex_string(admin_password)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values Java's PasswordChallenge gives for the same inputs (salt "salt", 1000 ms;
    /// password "secret" stored as its MD5 hex).
    #[test]
    fn challenge_and_response_as_java() {
        assert_eq!(admin_challenge("salt", 1000), "335974e44ce1f1063c058caeca134b87");
        assert_eq!(
            admin_response("0a1b2c3d4e5f", "5ebe2294ecd0e0f08eab7690d2a6ee69").as_deref(),
            Some("cc7a424f69dd990404bd529958f3d465")
        );
        assert_eq!(admin_response("0a1b", "abc"), None);
    }
}
