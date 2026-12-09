/// 1:1 translation of com.fumbbl.ffb.server.db.update.DbGamesInfoUpdateParameter.
use mysql_async::{prelude::Queryable, Conn, Error as DbError, Value};

use super::db_games_info_update::SQL;

pub struct DbGamesInfoUpdateParameter {
    pub id: i64,
    pub scheduled: Option<i64>,
    pub started: Option<i64>,
    pub finished: Option<i64>,
    pub coach_home: String,
    pub team_home_id: String,
    pub team_home_name: String,
    pub coach_away: String,
    pub team_away_id: String,
    pub team_away_name: String,
    pub half: i8,
    pub turn: i8,
    pub home_playing: bool,
    pub status: String,
    pub testing: bool,
    pub admin_mode: bool,
    updated_rows: i32,
}

impl DbGamesInfoUpdateParameter {
    pub fn new(id: i64) -> Self {
        Self {
            id,
            scheduled: None,
            started: None,
            finished: None,
            coach_home: String::new(),
            team_home_id: String::new(),
            team_home_name: String::new(),
            coach_away: String::new(),
            team_away_id: String::new(),
            team_away_name: String::new(),
            half: 0,
            turn: 0,
            home_playing: false,
            status: String::new(),
            testing: false,
            admin_mode: false,
            updated_rows: 0,
        }
    }

    pub fn get_id(&self) -> i64 {
        self.id
    }

    pub fn get_updated_rows(&self) -> i32 {
        self.updated_rows
    }

    /// Java `DbGamesInfoUpdateParameter(GameState)` (:35-58): every column from the game. The
    /// dates are the game's (Timestamp of `getTime()`), the turn is the lower of the two teams'
    /// turn numbers, the status the GameState's type string.
    pub fn from_game(game: &ffb_model::model::game::Game) -> Self {
        use ffb_model::util::java_json::parse_date_millis;
        let date = |d: &Option<String>| d.as_deref().and_then(parse_date_millis);
        let mut p = Self::new(game.id as i64);
        p.scheduled = date(&game.scheduled);
        p.started = date(&game.started);
        p.finished = date(&game.finished);
        p.coach_home = game.team_home.coach.clone();
        p.team_home_id = game.team_home.id.clone();
        p.team_home_name = game.team_home.name.clone();
        p.coach_away = game.team_away.coach.clone();
        p.team_away_id = game.team_away.id.clone();
        p.team_away_name = game.team_away.name.clone();
        p.half = game.half as i8;
        p.turn = game.turn_data_home.turn_nr.min(game.turn_data_away.turn_nr) as i8;
        p.home_playing = game.home_playing;
        p.status = game.status.type_string().to_string();
        p.testing = game.testing;
        p.admin_mode = game.admin_mode;
        p
    }

    /// Java `DbGamesInfoUpdate.fillDbStatement` (:66-83): the binds in SQL column order; the
    /// three dates via `setTimestamp` (a DATETIME or NULL), not as integers.
    pub fn bind_values(&self) -> Vec<Value> {
        use crate::db::query::db_games_info_insert_query::opt_millis_to_value;
        // Java :42-47: a team's coach / id / name is null until set (the Rust model's ""), and
        // `setString(i, null)` binds NULL -- as DbGamesInfoInsertQuery does.
        let text = |s: &String| if s.is_empty() { Value::NULL } else { s.clone().into() };
        vec![
            opt_millis_to_value(self.scheduled),
            opt_millis_to_value(self.started),
            opt_millis_to_value(self.finished),
            text(&self.coach_home),
            text(&self.team_home_id),
            text(&self.team_home_name),
            text(&self.coach_away),
            text(&self.team_away_id),
            text(&self.team_away_name),
            self.half.into(),
            self.turn.into(),
            self.home_playing.into(),
            self.status.clone().into(),
            self.testing.into(),
            self.admin_mode.into(),
            self.id.into(),
        ]
    }

    /// Async execute: runs the UPDATE against the live connection.
    /// Replaces the JDBC execute_update() pattern from DefaultDbUpdateParameter.
    pub async fn execute(&mut self, conn: &mut Conn) -> Result<u64, DbError> {
        conn.exec_drop(SQL, self.bind_values()).await?;
        let rows = conn.affected_rows();
        self.updated_rows = rows as i32;
        Ok(rows)
    }

    // execute_update() was the JDBC path via DbTransaction — not applicable in mysql_async.
    // Use execute(&mut conn) instead.
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java DbGamesInfoUpdateParameter :38-49: the dates come from the game and the turn is
    /// `Math.min(home, away)`; fillDbStatement binds the dates as timestamps (DATETIME values).
    #[test]
    fn from_game_takes_the_dates_and_the_lower_turn() {
        use ffb_model::enums::Rules;
        use ffb_model::model::{game::Game, team::Team};
        let mut g = Game::new(Team::default(), Team::default(), Rules::Bb2025);
        g.started = Some(ffb_model::util::java_json::format_date_millis(86_400_000));
        g.turn_data_home.turn_nr = 5;
        g.turn_data_away.turn_nr = 4;
        let p = DbGamesInfoUpdateParameter::from_game(&g);
        assert_eq!(p.started, Some(86_400_000));
        assert_eq!(p.scheduled, None);
        assert_eq!(p.turn, 4);
        let binds = p.bind_values();
        assert_eq!(binds[0], Value::NULL);
        assert_eq!(binds[1], Value::Date(1970, 1, 2, 0, 0, 0, 0));
    }

    /// Java :42-47 + setString(null): a team not set yet binds NULL coach / id / name.
    #[test]
    fn an_unset_team_binds_null() {
        let mut p = DbGamesInfoUpdateParameter::new(1);
        p.coach_home = "Kalimar".into();
        let values = p.bind_values();
        assert_eq!(values[3], Value::from("Kalimar"));
        assert_eq!(values[4], Value::NULL);
        assert_eq!(values[6], Value::NULL);
    }

    #[test]
    fn default_fields() {
        let p = DbGamesInfoUpdateParameter::new(1);
        assert_eq!(p.scheduled, None);
        assert_eq!(p.started, None);
        assert_eq!(p.finished, None);
        assert_eq!(p.coach_home, "");
        assert_eq!(p.half, 0);
        assert_eq!(p.turn, 0);
        assert!(!p.home_playing);
        assert!(!p.testing);
        assert!(!p.admin_mode);
    }

}

// IDbUpdateParameter (Java DefaultDbUpdateParameter.executeUpdate :14-16) over execute().
crate::impl_db_update_parameter!(DbGamesInfoUpdateParameter);
