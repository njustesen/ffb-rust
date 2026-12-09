/// 1:1 translation of com.fumbbl.ffb.server.db.insert.DbTeamSetupsInsertParameter.
use ffb_model::types::FieldCoordinate;
use mysql_async::{Conn, Error as DbError};

use super::db_team_setups_insert::DbTeamSetupsInsert;

pub struct DbTeamSetupsInsertParameter {
    team_id: String,
    name: String,
    player_numbers: [i8; 11],
    x_coordinates: [i8; 11],
    y_coordinates: [i8; 11],
    updated_rows: i32,
}

impl DbTeamSetupsInsertParameter {
    /// Java `DbTeamSetupsInsertParameter(TeamSetup)` (:22-41): eleven slots; slot i holds the
    /// setup's i-th player number and coordinate (cast to byte) while both arrays reach it,
    /// otherwise 0 / -1 / -1.
    pub fn new(team_id: String, name: String, player_numbers: &[i32], coordinates: &[FieldCoordinate]) -> Self {
        let mut numbers = [0i8; 11];
        let mut xs = [0i8; 11];
        let mut ys = [0i8; 11];
        for i in 0..11 {
            if i < player_numbers.len() && i < coordinates.len() {
                numbers[i] = player_numbers[i] as i8;
                xs[i] = coordinates[i].x as i8;
                ys[i] = coordinates[i].y as i8;
            } else {
                numbers[i] = 0;
                xs[i] = -1;
                ys[i] = -1;
            }
        }
        Self { team_id, name, player_numbers: numbers, x_coordinates: xs, y_coordinates: ys, updated_rows: 0 }
    }

    pub fn get_team_id(&self) -> &str {
        &self.team_id
    }

    pub fn get_name(&self) -> &str {
        &self.name
    }

    pub fn get_player_numbers(&self) -> &[i8] {
        &self.player_numbers
    }

    pub fn get_x_coordinates(&self) -> &[i8] {
        &self.x_coordinates
    }

    pub fn get_y_coordinates(&self) -> &[i8] {
        &self.y_coordinates
    }

    pub fn get_updated_rows(&self) -> i32 {
        self.updated_rows
    }

    /// Executes the INSERT statement (DbTeamSetupsInsert.fillDbStatement's binds).
    pub async fn execute(&mut self, conn: &mut Conn) -> Result<u64, DbError> {
        let rows = DbTeamSetupsInsert::new().execute(conn, self).await?;
        self.updated_rows = rows as i32;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_updated_rows_initial() {
        let p = DbTeamSetupsInsertParameter::new("t1".to_string(), "setup1".to_string(), &[], &[]);
        assert_eq!(p.get_updated_rows(), 0);
        assert_eq!(p.get_player_numbers(), &[0i8; 11]);
        assert_eq!(p.get_x_coordinates(), &[-1i8; 11]);
    }
}

// IDbUpdateParameter (Java DefaultDbUpdateParameter.executeUpdate :14-16) over execute().
crate::impl_db_update_parameter!(DbTeamSetupsInsertParameter);
