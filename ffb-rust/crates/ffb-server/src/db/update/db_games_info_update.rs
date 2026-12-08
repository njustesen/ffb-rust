/// 1:1 translation of com.fumbbl.ffb.server.db.update.DbGamesInfoUpdate.
use crate::db::db_statement_id::DbStatementId;
use crate::db::update::db_games_info_update_parameter::DbGamesInfoUpdateParameter;
use mysql_async::{prelude::Queryable, Conn, Error as DbError};

pub const SQL: &str = "UPDATE ffb_games_info SET \
    scheduled=?, started=?, finished=?, \
    coach_home=?, team_home_id=?, team_home_name=?, \
    coach_away=?, team_away_id=?, team_away_name=?, \
    half=?, turn=?, home_playing=?, status=?, testing=?, admin_mode=? \
    WHERE id=?";

pub struct DbGamesInfoUpdate;

impl DbGamesInfoUpdate {
    pub fn new() -> Self {
        Self
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::GAMES_INFO_UPDATE
    }

    /// prepare() is a JDBC artifact — mysql_async does not need it, the SQL is a
    /// plain constant and mysql_async prepares statements internally.
    // pub fn prepare(&mut self, conn: &mut Conn) { /* no-op */ }

    /// Mirrors DbGamesInfoUpdate.fillDbStatement(): binds every field of the
    /// update parameter in the exact column order of SQL, then executes it.
    pub async fn execute(
        &self,
        conn: &mut Conn,
        parameter: &DbGamesInfoUpdateParameter,
    ) -> Result<u64, DbError> {
        conn.exec_drop(SQL, parameter.bind_values()).await?;
        Ok(conn.affected_rows())
    }
}

impl Default for DbGamesInfoUpdate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_has_set_columns() {
        assert!(SQL.contains("scheduled=?"));
        assert!(SQL.contains("started=?"));
        assert!(SQL.contains("finished=?"));
        assert!(SQL.contains("coach_home=?"));
        assert!(SQL.contains("team_home_id=?"));
        assert!(SQL.contains("team_home_name=?"));
        assert!(SQL.contains("coach_away=?"));
        assert!(SQL.contains("team_away_id=?"));
        assert!(SQL.contains("team_away_name=?"));
        assert!(SQL.contains("half=?"));
        assert!(SQL.contains("turn=?"));
        assert!(SQL.contains("home_playing=?"));
        assert!(SQL.contains("status=?"));
        assert!(SQL.contains("testing=?"));
        assert!(SQL.contains("admin_mode=?"));
    }
}
