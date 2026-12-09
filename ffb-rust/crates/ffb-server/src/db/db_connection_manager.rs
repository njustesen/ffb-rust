/// 1:1 translation of com.fumbbl.ffb.server.db.DbConnectionManager.
///
/// Java uses raw JDBC connections (DriverManager.getConnection + autocommit=false).
/// Rust uses mysql_async::Pool — semantically equivalent: each open_db_connection()
/// checks out a Conn from the pool; close_db_connection() commits and returns it.
use mysql_async::{prelude::Queryable, Conn, Error as DbError, Opts, Pool};

/// `Clone` is not a Java concept — it exists so async tasks (e.g.
/// `ServerDbKeepAliveTask`) can pull an owned, independently-lockable copy out
/// from behind a `std::sync::Mutex` before `.await`ing, since holding a
/// `std::sync::MutexGuard` across an await point would make the enclosing
/// future non-`Send` (and thus unusable with `tokio::spawn`). `mysql_async::Pool`
/// is itself a cheap, `Arc`-backed handle, so cloning is inexpensive.
#[derive(Clone)]
pub struct DbConnectionManager {
    pub db_url: String,
    pub db_user: String,
    pub db_password: String,
    pub db_type: String,
    pool: Option<Pool>,
    /// Java's DB statements reach `getServer().getDebugLog()`; here the server hands its log to
    /// the manager every statement runs through (`set_debug_log`).
    pub debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>,
    /// Java `fServer.getMode()` (isStandalone); set by the server with its mode.
    pub mode: Option<ffb_engine::server_mode::ServerMode>,
    /// Java `getServer().getDbUpdater()`: every DB caller holds this manager, so the server's
    /// updater is reached through it (`queue_transaction`). Set by the server when a database
    /// is configured.
    pub db_updater: Option<std::sync::Arc<crate::db_updater::DbUpdater>>,
}

impl DbConnectionManager {
    pub fn new() -> Self {
        Self {
            db_url: String::new(),
            db_user: String::new(),
            db_password: String::new(),
            db_type: String::new(),
            pool: None,
            debug_log: None,
            mode: None,
            db_updater: None,
        }
    }

    /// Java `getServer().getDbUpdater().add(transaction)`: queued for the updater's thread;
    /// false when refused (stopped) or when the server runs without a database.
    pub fn queue_transaction(&self, transaction: crate::db::db_transaction::DbTransaction) -> bool {
        match &self.db_updater {
            Some(updater) => updater.add(transaction),
            None => false,
        }
    }

    /// The server's debug log for the statements' lines.
    pub fn set_debug_log(&mut self, debug_log: Option<std::sync::Arc<crate::debug_log::DebugLog>>) {
        self.debug_log = debug_log;
    }

    /// `getServer().getDebugLog().log(level, id, text)` when it logs at `level`.
    pub fn log(&self, level: i32, id: i64, text: impl FnOnce() -> String) {
        if let Some(log) = &self.debug_log {
            if log.is_logging(level) {
                log.log(level, id, &text());
            }
        }
    }

    // --- field accessors (1:1 Java getters/setters) ---

    pub fn get_db_url(&self) -> &str {
        &self.db_url
    }

    pub fn set_db_url(&mut self, url: String) {
        self.db_url = url;
    }

    pub fn get_db_user(&self) -> &str {
        &self.db_user
    }

    pub fn set_db_user(&mut self, user: String) {
        self.db_user = user;
    }

    pub fn get_db_password(&self) -> &str {
        &self.db_password
    }

    pub fn set_db_password(&mut self, password: String) {
        self.db_password = password;
    }

    pub fn set_db_type(&mut self, db_type: String) {
        self.db_type = db_type;
    }

    /// Java `useMysqlDialect()` (:92-94). (Java's DbInitializer writes its HSQLDB-style DDL when
    /// this is true and the InnoDB / AUTO_INCREMENT DDL otherwise, e.g. for "mariadb".)
    pub fn use_mysql_dialect(&self) -> bool {
        self.db_type.eq_ignore_ascii_case("mysql")
    }

    /// Java `isStandalone()` (:84-86): `fServer.getMode().isStandalone()` -- false before the
    /// server set its mode.
    pub fn is_standalone(&self) -> bool {
        self.mode.is_some_and(|m| m.is_standalone())
    }

    /// Not a Java method — callers (e.g. request handlers) use this to check whether
    /// `init_pool()` has succeeded before attempting `open_db_connection()`, since the
    /// latter's Java equivalent (`DriverManager.getConnection`) would throw rather than
    /// silently no-op when unconfigured. This lets DB-backed handlers degrade gracefully
    /// (skip persistence) in DB-less test/dev runs instead of panicking.
    pub fn pool_ready(&self) -> bool {
        self.pool.is_some()
    }

    // --- pool lifecycle ---

    /// Build the connection pool from current db_url/user/password.
    /// Java builds a new Connection per openDbConnection() call; here we use a Pool
    /// which is semantically equivalent (each get_conn() checks out one connection).
    pub fn init_pool(&mut self) -> Result<(), String> {
        // Java URL format: jdbc:mysql://host:port/db — strip "jdbc:" prefix.
        let opts = self.pool_opts()?;
        self.pool = Some(Pool::new(opts));
        Ok(())
    }

    /// The connection options Java's `DriverManager.getConnection(url, user, password)` uses
    /// (:31): the URL (its `jdbc:` prefix dropped) with the DB_USER / DB_PASSWORD properties.
    pub fn pool_opts(&self) -> Result<Opts, String> {
        let url = self.db_url.strip_prefix("jdbc:").unwrap_or(&self.db_url);
        let opts = Opts::from_url(url).map_err(|e| format!("invalid DB URL: {e}"))?;
        Ok(mysql_async::OptsBuilder::from_opts(opts)
            .user(Some(self.db_user.clone()))
            .pass(Some(self.db_password.clone()))
            .into())
    }

    /// Java: DriverManager.getConnection(url, user, password) + setAutoCommit(false).
    /// Returns a checked-out Conn with auto-commit disabled (SET autocommit=0).
    pub async fn open_db_connection(&self) -> Result<Conn, DbError> {
        let pool = self.pool.as_ref().expect("pool not initialized — call init_pool() first");
        let mut conn = pool.get_conn().await?;
        conn.query_drop("SET autocommit=0").await?;
        Ok(conn)
    }

    /// Java: if !connection.getAutoCommit() { connection.commit() } + connection.close().
    /// Commits any pending transaction then returns the connection to the pool.
    pub async fn close_db_connection(&self, mut conn: Conn) -> Result<(), DbError> {
        conn.query_drop("COMMIT").await?;
        conn.disconnect().await
    }

    /// Java: for each tracked connection, execute "SELECT 1;" to keep it alive.
    /// mysql_async Pool handles keep-alive internally; we verify the pool is
    /// reachable by checking out one connection and running SELECT 1.
    pub async fn do_keep_alive_ping(&self) -> Result<(), DbError> {
        let pool = self.pool.as_ref().expect("pool not initialized");
        let mut conn = pool.get_conn().await?;
        conn.query_drop("SELECT 1").await?;
        conn.disconnect().await
    }
}

impl Default for DbConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java openDbConnection (:31): `DriverManager.getConnection(fDbUrl, fDbUser, fDbPassword)`
    /// -- the user and password come from their own properties, not the URL.
    #[test]
    fn the_pool_connects_with_the_configured_user_and_password() {
        let mut m = DbConnectionManager::new();
        m.set_db_url("jdbc:mysql://127.0.0.1:3307/ffblive".into());
        m.set_db_user("ffb".into());
        m.set_db_password("secret".into());
        let opts = m.pool_opts().unwrap();
        assert_eq!(opts.user(), Some("ffb"));
        assert_eq!(opts.pass(), Some("secret"));
        assert_eq!(opts.db_name(), Some("ffblive"));
        assert_eq!(opts.tcp_port(), 3307);
    }

    /// Java useMysqlDialect (:92-94): `"mysql".equalsIgnoreCase(fDbType)` -- "mariadb" (the type
    /// Java's shipped server.ini names) and an unset type are not it.
    #[test]
    fn use_mysql_dialect_is_mysql_only() {
        let mut m = DbConnectionManager::new();
        assert!(!m.use_mysql_dialect(), "unset");
        m.set_db_type("mysql".to_string());
        assert!(m.use_mysql_dialect());
        m.set_db_type("MYSQL".to_string());
        assert!(m.use_mysql_dialect());
        m.set_db_type("mariadb".to_string());
        assert!(!m.use_mysql_dialect());
        m.set_db_type("other".to_string());
        assert!(!m.use_mysql_dialect());
    }

    #[test]
    fn jdbc_prefix_stripped_by_init_pool_does_not_panic_on_valid_url() {
        let mut m = DbConnectionManager::new();
        m.set_db_url("jdbc:mysql://127.0.0.1:3306/ffblive".to_string());
        m.set_db_user("root".to_string());
        // init_pool just builds Opts — no network call yet, so this is unit-testable
        let result = m.init_pool();
        assert!(result.is_ok(), "init_pool should succeed with valid URL: {:?}", result);
    }

    /// Java isStandalone (:84-86): the server's mode decides (standalone and standalone initDb).
    #[test]
    fn is_standalone_follows_the_server_mode() {
        use ffb_engine::server_mode::ServerMode;
        let mut m = DbConnectionManager::new();
        assert!(!m.is_standalone(), "no mode yet");
        for (mode, standalone) in [(ServerMode::Standalone, true), (ServerMode::StandaloneInitDb, true),
            (ServerMode::Fumbbl, false), (ServerMode::FumbblInitDb, false)] {
            m.mode = Some(mode);
            assert_eq!(m.is_standalone(), standalone, "{mode:?}");
        }
    }

    #[test]
    fn pool_ready_false_before_init() {
        assert!(!DbConnectionManager::new().pool_ready());
    }

    #[test]
    fn pool_ready_true_after_successful_init() {
        let mut m = DbConnectionManager::new();
        m.set_db_url("jdbc:mysql://127.0.0.1:3306/ffblive".to_string());
        m.init_pool().unwrap();
        assert!(m.pool_ready());
    }
}
