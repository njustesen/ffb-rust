/// 1:1 translation of com.fumbbl.ffb.server.db.DbQueryFactory.
///
/// Java's constructor registers the 10 query statements (plus DbPasswordForCoachQuery in
/// standalone mode) in a `Map<DbStatementId, DbStatement>`; `prepareStatements` opens the
/// factory's connection with autocommit ON and prepares them. Each Rust query statement has its
/// own typed `execute(conn, ..)` and the callers run it on a pooled connection
/// (`DbConnectionManager::open_db_connection`, closed with a COMMIT, so a query's write -- the
/// games-info insert -- is committed as under Java's autocommit); the registry keeps the ids
/// (`get_statement` confirms registration) and preparing is the driver's.
use crate::db::db_connection_manager::DbConnectionManager;
use crate::db::db_statement_id::DbStatementId;
use mysql_async::{prelude::Queryable, Conn};
use std::collections::HashMap;

pub struct DbQueryFactory {
    db_connection_manager: DbConnectionManager,
    db_connection: Option<Conn>,
    statement_by_id: HashMap<DbStatementId, DbStatementId>,
}

impl DbQueryFactory {
    pub fn new(db_connection_manager: DbConnectionManager) -> Self {
        let mut statement_by_id = HashMap::new();

        Self::register(&mut statement_by_id, DbStatementId::ADMIN_LIST_BY_ID_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::ADMIN_LIST_BY_STATUS_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::GAME_LIST_QUERY_OPEN_GAMES_BY_COACH);
        Self::register(&mut statement_by_id, DbStatementId::GAMES_SERIALIZED_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::GAMES_INFO_INSERT_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::TEAM_SETUPS_QUERY_ALL_FOR_A_TEAM);
        Self::register(&mut statement_by_id, DbStatementId::TEAM_SETUPS_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::USER_SETTINGS_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::PLAYER_MARKERS_QUERY);
        Self::register(&mut statement_by_id, DbStatementId::TEST_GAME_LIST_QUERY);

        // Java :51-53: only in standalone mode (the server sets the manager's mode).
        if db_connection_manager.is_standalone() {
            Self::register(&mut statement_by_id, DbStatementId::PASSWORD_FOR_COACH_QUERY);
        }

        Self {
            db_connection_manager,
            db_connection: None,
            statement_by_id,
        }
    }

    fn register(statement_by_id: &mut HashMap<DbStatementId, DbStatementId>, id: DbStatementId) {
        statement_by_id.insert(id, id);
    }

    pub fn get_statement(&self, id: DbStatementId) -> Option<DbStatementId> {
        self.statement_by_id.get(&id).copied()
    }

    pub async fn prepare_statements(&mut self) -> Result<(), mysql_async::Error> {
        // Java :64-70: open, setAutoCommit(true) (the manager opens with it off), prepare each.
        let mut conn = self.db_connection_manager.open_db_connection().await?;
        conn.query_drop("SET autocommit=1").await?;
        self.db_connection = Some(conn);
        Ok(())
    }

    pub async fn close_db_connection(&mut self) -> Result<(), mysql_async::Error> {
        if let Some(conn) = self.db_connection.take() {
            self.db_connection_manager.close_db_connection(conn).await?;
        }
        Ok(())
    }

    pub fn get_db_connection_manager(&self) -> &DbConnectionManager {
        &self.db_connection_manager
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construct() {
        let f = DbQueryFactory::new(DbConnectionManager::new());
        assert!(f.get_statement(DbStatementId::GAMES_SERIALIZED_QUERY).is_some());
    }

    #[test]
    fn password_for_coach_query_not_registered_when_not_standalone() {
        let f = DbQueryFactory::new(DbConnectionManager::new());
        // is_standalone() defaults to false, so this statement should not be registered.
        assert!(f.get_statement(DbStatementId::PASSWORD_FOR_COACH_QUERY).is_none());
    }

    /// Java :51-53: in standalone mode the password query is registered too.
    #[test]
    fn password_for_coach_query_registered_in_standalone_mode() {
        let mut manager = DbConnectionManager::new();
        manager.mode = Some(ffb_engine::server_mode::ServerMode::Standalone);
        let f = DbQueryFactory::new(manager);
        assert!(f.get_statement(DbStatementId::PASSWORD_FOR_COACH_QUERY).is_some());
    }

    #[test]
    fn unregistered_statement_returns_none() {
        let f = DbQueryFactory::new(DbConnectionManager::new());
        assert!(f.get_statement(DbStatementId::GAMES_INFO_UPDATE).is_none());
    }
}
