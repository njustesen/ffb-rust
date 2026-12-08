/// 1:1 translation of com.fumbbl.ffb.server.db.query.DbGameListQueryOpenGamesByCoach.
use crate::db::db_statement_id::DbStatementId;
use mysql_async::{prelude::Queryable, Conn, Error as DbError, Row, Value};

pub const SQL: &str = "SELECT id, started, team_home_id, team_home_name, coach_home, \
    team_away_id, team_away_name, coach_away \
    FROM ffb_games_info \
    WHERE finished IS NULL AND (coach_home=? OR coach_away=?)";

/// The columns DbGameListQueryOpenGamesByCoach.execute() reads (:60-70); `to_game_list_entry`
/// is the `GameListEntry` Java fills from them.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenGameByCoachRow {
    pub game_id: i64,
    pub started: Option<i64>,
    pub team_home_id: String,
    pub team_home_name: String,
    pub team_home_coach: String,
    pub team_away_id: String,
    pub team_away_name: String,
    pub team_away_coach: String,
}

impl OpenGameByCoachRow {
    /// Java execute (:60-70): `setGameId`, `setStarted(getTimestamp)`, the six team columns.
    pub fn to_game_list_entry(&self) -> ffb_model::model::game_list_entry::GameListEntry {
        ffb_model::model::game_list_entry::GameListEntry {
            game_id: self.game_id,
            started: self.started.map(ffb_model::util::java_json::format_date_millis),
            team_home_id: Some(self.team_home_id.clone()),
            team_home_name: Some(self.team_home_name.clone()),
            team_home_coach: Some(self.team_home_coach.clone()),
            team_away_id: Some(self.team_away_id.clone()),
            team_away_name: Some(self.team_away_name.clone()),
            team_away_coach: Some(self.team_away_coach.clone()),
        }
    }
}

/// Manual MySQL DATETIME/TIMESTAMP -> epoch-millis conversion (mysql_common has no
/// chrono/time feature enabled in this workspace).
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

pub struct DbGameListQueryOpenGamesByCoach;

impl DbGameListQueryOpenGamesByCoach {
    pub fn new() -> Self {
        Self
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::GAME_LIST_QUERY_OPEN_GAMES_BY_COACH
    }

    /// prepare() is a JDBC artifact — mysql_async does not need it.
    // pub fn prepare(&mut self, conn: &mut Conn) { /* no-op */ }

    /// Returns nothing (mirrors Java's early-return) if `coach` is empty.
    pub async fn execute(&self, conn: &mut Conn, coach: &str) -> Result<Vec<OpenGameByCoachRow>, DbError> {
        if coach.is_empty() {
            return Ok(Vec::new());
        }
        conn.exec_map(SQL, (coach, coach), |mut row: Row| {
            let mut col = 0usize;
            let game_id: i64 = row.take::<Option<i64>, _>(col).flatten().unwrap_or_default();
            col += 1;
            let started: Option<i64> = row.take::<Value, _>(col).and_then(value_to_millis);
            col += 1;
            let team_home_id = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);
            col += 1;
            let team_home_name = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);
            col += 1;
            let team_home_coach = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);
            col += 1;
            let team_away_id = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);
            col += 1;
            let team_away_name = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);
            col += 1;
            let team_away_coach = crate::db::query::db_admin_list_by_id_query::nullable_string(&mut row, col);

            OpenGameByCoachRow {
                game_id,
                started,
                team_home_id,
                team_home_name,
                team_home_coach,
                team_away_id,
                team_away_name,
                team_away_coach,
            }
        })
        .await
    }
}

impl Default for DbGameListQueryOpenGamesByCoach {
    fn default() -> Self {
        Self::new()
    }
}
