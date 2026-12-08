/// 1:1 translation of com.fumbbl.ffb.server.db.query.DbPlayerMarkersQuery.
///
/// NOTE: Java's execute(GameState, boolean) resolves the team from the GameState and
/// then applies the returned (player_id, text) rows onto the FieldModel's PlayerMarkers.
/// There is no Rust GameState/FieldModel wiring available in this DB-layer crate yet, so
/// execute() takes the team_id directly (as the existing stub already did) and returns the
/// raw (player_id, text) rows for the caller to apply once that wiring exists.
use crate::db::db_statement_id::DbStatementId;
use mysql_async::{prelude::Queryable, Conn, Error as DbError};

pub const SQL: &str = "SELECT player_id, text FROM ffb_player_markers WHERE (team_id=?)";

pub struct DbPlayerMarkersQuery;

impl DbPlayerMarkersQuery {
    pub fn new() -> Self {
        Self
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::PLAYER_MARKERS_QUERY
    }

    /// prepare() is a JDBC artifact — mysql_async does not need it.
    // pub fn prepare(&mut self, conn: &mut Conn) { /* no-op */ }

    /// Returns (player_id, text) pairs for all markers in the given team.
    pub async fn execute(&self, conn: &mut Conn, team_id: &str) -> Result<Vec<(String, String)>, DbError> {
        if team_id.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<(Option<String>, Option<String>)> = conn.exec(SQL, (team_id,)).await?;
        Ok(Self::provided_markers(rows))
    }

    /// Java :72-74: a row applies only when both the player id and the text are provided
    /// (`StringTool.isProvided`: not null, not empty); nullable columns decode as None.
    fn provided_markers(rows: Vec<(Option<String>, Option<String>)>) -> Vec<(String, String)> {
        rows.into_iter()
            .filter_map(|(p, t)| match (p, t) {
                (Some(p), Some(t)) if !p.is_empty() && !t.is_empty() => Some((p, t)),
                _ => None,
            })
            .collect()
    }
}

impl Default for DbPlayerMarkersQuery {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod provided_tests {
    use super::*;

    /// Java DbPlayerMarkersQuery :71-74: a NULL or empty text (or no player) is skipped.
    #[test]
    fn rows_without_a_text_are_skipped() {
        let rows = vec![
            (Some("p1".to_string()), Some("A".to_string())),
            (Some("p2".to_string()), None),
            (Some("p3".to_string()), Some(String::new())),
            (None, Some("B".to_string())),
        ];
        assert_eq!(DbPlayerMarkersQuery::provided_markers(rows), vec![("p1".to_string(), "A".to_string())]);
    }
}
