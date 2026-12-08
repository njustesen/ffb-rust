/// 1:1 translation of com.fumbbl.ffb.server.db.query.DbAdminListByIdQuery.
use crate::admin::admin_list_entry::AdminListEntry;
use crate::db::db_statement_id::DbStatementId;
use mysql_async::{prelude::Queryable, Conn, Error as DbError, Row, Value};

pub const SQL: &str = "SELECT id, started, finished, last_updated, coach_home, team_home_id, \
    team_home_name, coach_away, team_away_id, team_away_name, half, turn, status, testing \
    FROM ffb_games_info WHERE id=?";

/// Java `prepare` (:39-58): `SQL`, plus " AND testing=false" when the server runs in FUMBBL mode.
pub fn sql(fumbbl_mode: bool) -> String {
    if fumbbl_mode { format!("{SQL} AND testing=false") } else { SQL.to_string() }
}

/// Java `ResultSet.getString` on a nullable VARCHAR: null for NULL. `Row::take::<String>` panics
/// on NULL, so the nullable columns are read as `Option<String>` (absent = the entry's default).
pub(crate) fn nullable_string(row: &mut Row, col: usize) -> String {
    row.take::<Option<String>, _>(col).flatten().unwrap_or_default()
}

/// Manual MySQL DATETIME/TIMESTAMP -> epoch-millis conversion. mysql_common is not
/// compiled with a chrono/time feature in this workspace, so `Value::Date` is decoded
/// by hand (Howard Hinnant's days_from_civil algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn value_to_millis(v: Value) -> Option<i64> {
    match v {
        Value::Date(y, mo, d, h, mi, s, micro) => {
            if y == 0 && mo == 0 && d == 0 {
                return None;
            }
            let days = days_from_civil(y as i64, mo as u32, d as u32);
            Some(
                days * 86_400_000
                    + (h as i64) * 3_600_000
                    + (mi as i64) * 60_000
                    + (s as i64) * 1_000
                    + (micro as i64) / 1000,
            )
        }
        _ => None,
    }
}

pub struct DbAdminListByIdQuery;

impl DbAdminListByIdQuery {
    pub fn new() -> Self {
        Self
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::ADMIN_LIST_BY_ID_QUERY
    }

    /// prepare() is a JDBC artifact — mysql_async does not need it.
    // pub fn prepare(&mut self, conn: &mut Conn) { /* no-op */ }

    /// `fumbbl_mode`: Java `getServer().getMode() == ServerMode.FUMBBL` (the test games are
    /// left out of the admin list there).
    pub async fn execute(&self, conn: &mut Conn, game_id: i64, fumbbl_mode: bool) -> Result<Vec<AdminListEntry>, DbError> {
        conn.exec_map(sql(fumbbl_mode), (game_id,), |mut row: Row| {
            let mut col = 0usize;
            let game_id: i64 = row.take::<Option<i64>, _>(col).flatten().unwrap_or_default();
            col += 1;
            let started: Option<i64> = row.take::<Value, _>(col).and_then(value_to_millis);
            col += 1;
            let finished: Option<i64> = row.take::<Value, _>(col).and_then(value_to_millis);
            col += 1;
            let last_updated: Option<i64> = row.take::<Value, _>(col).and_then(value_to_millis);
            col += 1;
            let team_home_coach = nullable_string(&mut row, col);
            col += 1;
            let team_home_id = nullable_string(&mut row, col);
            col += 1;
            let team_home_name = nullable_string(&mut row, col);
            col += 1;
            let team_away_coach = nullable_string(&mut row, col);
            col += 1;
            let team_away_id = nullable_string(&mut row, col);
            col += 1;
            let team_away_name = nullable_string(&mut row, col);
            col += 1;
            let half: i32 = row.take::<Option<i32>, _>(col).flatten().unwrap_or_default();
            col += 1;
            let turn: i32 = row.take::<Option<i32>, _>(col).flatten().unwrap_or_default();
            col += 1;
            let status = nullable_string(&mut row, col);
            col += 1;
            let test_mode: bool = row.take::<Option<bool>, _>(col).flatten().unwrap_or_default();

            let mut entry = AdminListEntry::new(game_id);
            entry.started = started;
            entry.finished = finished;
            entry.last_updated = last_updated;
            entry.team_home_coach = team_home_coach;
            entry.team_home_id = team_home_id;
            entry.team_home_name = team_home_name;
            entry.team_away_coach = team_away_coach;
            entry.team_away_id = team_away_id;
            entry.team_away_name = team_away_name;
            entry.half = half;
            entry.turn = turn;
            // Java: `GameStatusFactory.forTypeString`; the entry writes the status's name.
            entry.status = ffb_model::enums::GameStatus::from_type_string(&status)
                .map(|s| s.name().to_string()).unwrap_or_default();
            entry.test_mode = test_mode;
            entry
        })
        .await
    }
}

impl Default for DbAdminListByIdQuery {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java DbAdminListByIdQuery.prepare :56-58: FUMBBL mode leaves the test games out.
    #[test]
    fn fumbbl_mode_excludes_test_games() {
        assert!(sql(true).ends_with("WHERE id=? AND testing=false"));
        assert!(sql(false).ends_with("WHERE id=?"));
    }

    #[test]
    fn value_to_millis_handles_zero_date() {
        assert_eq!(value_to_millis(Value::Date(0, 0, 0, 0, 0, 0, 0)), None);
    }

    #[test]
    fn value_to_millis_handles_epoch() {
        assert_eq!(value_to_millis(Value::Date(1970, 1, 1, 0, 0, 0, 0)), Some(0));
    }
}
