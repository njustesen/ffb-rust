/// 1:1 translation of com.fumbbl.ffb.server.db.insert.DbTeamSetupsInsert.
/// 35 placeholders: team_id, name, then 11 × (player_nr, x, y).
use crate::db::db_statement_id::DbStatementId;
use crate::db::insert::db_team_setups_insert_parameter::DbTeamSetupsInsertParameter;
use mysql_async::{prelude::Queryable, Conn, Error as DbError, Value};

pub const SQL: &str = "INSERT INTO ffb_team_setups VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)";

pub struct DbTeamSetupsInsert;

impl DbTeamSetupsInsert {
    pub fn new() -> Self {
        Self
    }

    pub fn get_id(&self) -> DbStatementId {
        DbStatementId::TEAM_SETUPS_INSERT
    }

    /// Java `fillDbStatement` (:44-55): team id, name, then for each of the parameter's eleven
    /// slots `setByte` of the player number, x and y (signed bytes; the parameter pads the
    /// unused slots with 0 / -1 / -1).
    pub fn bind_values(parameter: &DbTeamSetupsInsertParameter) -> Vec<Value> {
        let mut params: Vec<Value> = Vec::with_capacity(35);
        params.push(Value::from(parameter.get_team_id()));
        params.push(Value::from(parameter.get_name()));
        let (numbers, xs, ys) = (parameter.get_player_numbers(), parameter.get_x_coordinates(), parameter.get_y_coordinates());
        for i in 0..numbers.len() {
            params.push(Value::from(numbers[i]));
            params.push(Value::from(xs[i]));
            params.push(Value::from(ys[i]));
        }
        params
    }

    pub async fn execute(&self, conn: &mut Conn, parameter: &DbTeamSetupsInsertParameter) -> Result<u64, DbError> {
        conn.exec_drop(SQL, Self::bind_values(parameter)).await?;
        Ok(conn.affected_rows())
    }
}

impl Default for DbTeamSetupsInsert {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_has_35_placeholders() {
        assert_eq!(SQL.matches('?').count(), 35);
    }

    /// Java DbTeamSetupsInsertParameter :22-41 + DbTeamSetupsInsert :44-55: a two-player setup
    /// binds 35 values; the unused slots are 0, -1, -1 (signed), never NULL.
    #[test]
    fn a_short_setup_binds_eleven_padded_slots() {
        let p = DbTeamSetupsInsertParameter::new("t1".into(), "s".into(), &[3, 7],
            &[ffb_model::types::FieldCoordinate::new(12, 5), ffb_model::types::FieldCoordinate::new(10, 7)]);
        let binds = DbTeamSetupsInsert::bind_values(&p);
        assert_eq!(binds.len(), 35);
        assert_eq!(binds[2..5], [Value::Int(3), Value::Int(12), Value::Int(5)]);
        assert_eq!(binds[8..11], [Value::Int(0), Value::Int(-1), Value::Int(-1)]);
        assert_eq!(binds[32..35], [Value::Int(0), Value::Int(-1), Value::Int(-1)]);
    }
}
