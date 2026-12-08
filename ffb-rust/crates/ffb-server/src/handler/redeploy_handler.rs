/// 1:1 translation of com.fumbbl.ffb.server.handler.RedeployHandler.
///
/// The redeploy file path / default branch / exit code are Java's
/// `server.getProperty(IServerProperty.SERVER_REDEPLOY_*)`, from the server properties.
pub struct RedeployHandler;

impl RedeployHandler {
    pub fn new() -> Self {
        Self
    }

    /// Java `redeploy(server, branch)` (:20-36) over the server properties: an invalid or
    /// missing branch becomes SERVER_REDEPLOY_DEFAULT_BRANCH; the branch is written to
    /// SERVER_REDEPLOY_FILE (an IOException is logged and nothing else happens), then the
    /// process exits with SERVER_REDEPLOY_EXIT_CODE. `Err` where Java throws past its
    /// `catch (IOException)`: a missing default branch or file property (null), an exit code
    /// that is not a number (after the file was written, as in Java).
    pub fn redeploy_with_properties(
        &self,
        properties: &std::collections::HashMap<String, String>,
        branch: Option<&str>,
    ) -> Result<(), String> {
        self.redeploy_logged(properties, branch, None)
    }

    /// `redeploy` with the server's DebugLog: Java :33-34 `server.getDebugLog().logWithOutGameId(e)`
    /// for the IOException (ERROR level, no game id).
    pub fn redeploy_logged(
        &self,
        properties: &std::collections::HashMap<String, String>,
        branch: Option<&str>,
        debug_log: Option<&crate::debug_log::DebugLog>,
    ) -> Result<(), String> {
        use ffb_engine::i_server_property::IServerProperty;
        let branch = match branch {
            Some(b) if !b.is_empty() && self.is_valid_branch(b) => b.to_string(),
            _ => properties.get(IServerProperty::SERVER_REDEPLOY_DEFAULT_BRANCH).cloned()
                .ok_or("SERVER_REDEPLOY_DEFAULT_BRANCH is null")?,
        };
        let file = properties.get(IServerProperty::SERVER_REDEPLOY_FILE).ok_or("SERVER_REDEPLOY_FILE is null")?;
        if let Err(e) = self.write_redeploy_file(file, &branch) {
            match debug_log {
                Some(log) => log.log_with_out_game_id(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, &e.to_string()),
                None => log::error!("RedeployHandler: {file}: {e}"),
            }
            return Ok(());
        }
        let exit_code = properties.get(IServerProperty::SERVER_REDEPLOY_EXIT_CODE)
            .and_then(|c| c.parse::<i32>().ok())
            .ok_or("SERVER_REDEPLOY_EXIT_CODE is not a number")?;
        std::process::exit(exit_code);
    }

    /// Java: `Files.write(Paths.get(file.toURI()), branch.getBytes(UTF_8), TRUNCATE_EXISTING)`
    /// (preceded by `file.createNewFile()` / `file.setWritable(true)`, both no-ops on Rust's
    /// truncating `fs::write`, which creates the file if it does not exist).
    fn write_redeploy_file(&self, path: &str, branch: &str) -> std::io::Result<()> {
        std::fs::write(path, branch.as_bytes())
    }

    /// Java: `isValidBranch(String)` — `BRANCH_PATTERN.matcher(branch).matches()`
    /// where `BRANCH_PATTERN = Pattern.compile("[-_a-zA-Z0-9]+")`.
    fn is_valid_branch(&self, branch: &str) -> bool {
        !branch.is_empty()
            && branch
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }
}

impl Default for RedeployHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_valid_branch_accepts_alphanumeric_dash_underscore() {
        let h = RedeployHandler::new();
        assert!(h.is_valid_branch("feature-branch_1"));
        assert!(h.is_valid_branch("main"));
    }

    #[test]
    fn is_valid_branch_rejects_invalid_characters() {
        let h = RedeployHandler::new();
        assert!(!h.is_valid_branch("../etc/passwd"));
        assert!(!h.is_valid_branch("branch with spaces"));
        assert!(!h.is_valid_branch(""));
    }

    /// Java redeploy (:21-32): without the default branch property an invalid branch fails
    /// (NPE); a branch is written to the redeploy file before the exit code is parsed, and a
    /// bad exit code fails after the write (NumberFormatException).
    #[test]
    fn redeploy_with_properties_writes_then_fails_where_java_throws() {
        let h = RedeployHandler::new();
        let path = std::env::temp_dir().join(format!("ffb-redeploy-props-{}.txt", std::process::id()));
        let mut props = std::collections::HashMap::new();
        assert!(h.redeploy_with_properties(&props, Some("bad branch!")).is_err());
        props.insert("server.redeploy.file".to_string(), path.to_string_lossy().to_string());
        props.insert("server.redeploy.exitCode".to_string(), "x".to_string());
        assert!(h.redeploy_with_properties(&props, Some("feature-1")).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "feature-1");
        props.insert("server.redeploy.defaultBranch".to_string(), "main".to_string());
        assert!(h.redeploy_with_properties(&props, Some("bad branch!")).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "main", "an invalid branch: the default");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn write_redeploy_file_writes_branch_contents() {
        let h = RedeployHandler::new();
        let path = std::env::temp_dir().join(format!("ffb-redeploy-test-{}.txt", std::process::id()));
        let path_str = path.to_str().unwrap();
        h.write_redeploy_file(path_str, "my-branch").unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, "my-branch");
        let _ = std::fs::remove_file(&path);
    }
}
