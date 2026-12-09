/// 1:1 translation of com.fumbbl.ffb.server.db.DbTransaction.
///
/// Java's `executeUpdate(FantasyFootballServer)` runs every parameter on the update factory's
/// connection, then commits, or on the first SQLException logs it and rolls back. Here it takes
/// the `DbUpdateFactory` (which owns the connection, as Java's does, and whose connection
/// manager carries the server's log). Java's per-statement ERROR lines print the JDBC driver's
/// `PreparedStatement.toString()`, driver text with no counterpart here; the exception and the
/// "*** DbTransaction Content ***" header are written.
use super::db_update_factory::DbUpdateFactory;
use super::i_db_update_parameter::IDbUpdateParameter;
use super::i_db_update_parameter_list::IDbUpdateParameterList;

pub struct DbTransaction {
    updated_rows: i32,
    db_update_parameters: Vec<Box<dyn IDbUpdateParameter>>,
}

impl DbTransaction {
    pub fn new() -> Self {
        Self { updated_rows: 0, db_update_parameters: Vec::new() }
    }

    /// Java `add(IDbUpdateParameter)` (:25-29).
    pub fn add(&mut self, parameter: Box<dyn IDbUpdateParameter>) {
        self.db_update_parameters.push(parameter);
    }

    /// Java `add(IDbUpdateParameterList)` (:31-37): each of the list's parameters, in order.
    pub fn add_list(&mut self, list: &dyn IDbUpdateParameterList) {
        self.db_update_parameters.extend(list.get_parameters());
    }

    /// Java `size()` (:43-45).
    pub fn size(&self) -> usize {
        self.db_update_parameters.len()
    }

    /// Java `getUpdatedRows()` (:80-82).
    pub fn get_updated_rows(&self) -> i32 {
        self.updated_rows
    }

    /// Java `executeUpdate(server)` (:47-78). Without a connection (no database configured, or
    /// it cannot be opened) nothing runs and nothing is committed, as a Java statement on a
    /// failed connection throws before its update.
    pub async fn execute_update(&mut self, update_factory: &mut DbUpdateFactory) -> Result<(), String> {
        self.updated_rows = 0;
        let log_error = |factory: &DbUpdateFactory, text: &str| {
            if let Some(log) = &factory.get_db_connection_manager().debug_log {
                log.log_with_out_game_id(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, text);
            } else {
                log::error!("{text}");
            }
        };
        let mut do_commit = true;
        let mut failure = None;
        match update_factory.connection().await {
            Ok(Some(conn)) => {
                for parameter in self.db_update_parameters.iter_mut() {
                    match parameter.execute_update(conn).await {
                        Ok(()) => self.updated_rows += parameter.get_updated_rows(),
                        Err(err) => {
                            do_commit = false;
                            failure = Some(err.to_string());
                            break;
                        }
                    }
                }
            }
            Ok(None) => return Ok(()),
            Err(err) => {
                do_commit = false;
                failure = Some(err.to_string());
            }
        }
        if let Some(err) = &failure {
            // Java :54-56: the exception, then the content header, at ERROR.
            log_error(update_factory, err);
            log_error(update_factory, "*** DbTransaction Content ***");
        }
        let finished = if do_commit {
            update_factory.commit().await
        } else {
            self.updated_rows = 0;
            update_factory.rollback().await
        };
        if let Err(e) = finished {
            // Java :75-77: a failed commit / rollback is logged.
            log_error(update_factory, &e.to_string());
            return Err(e.to_string());
        }
        match failure {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

impl Default for DbTransaction {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::db_connection_manager::DbConnectionManager;
    use crate::db::delete::db_player_markers_delete_parameter::DbPlayerMarkersDeleteParameter;
    use crate::db::insert::db_player_markers_insert_parameter_list::DbPlayerMarkersInsertParameterList;

    #[test]
    fn add_increases_size() {
        let mut t = DbTransaction::new();
        t.add(Box::new(DbPlayerMarkersDeleteParameter::new("t1".into())));
        assert_eq!(t.size(), 1);
    }

    /// :31-37: a list adds each of its parameters (an empty list adds none).
    #[test]
    fn add_list_adds_each_parameter() {
        let mut t = DbTransaction::new();
        t.add_list(&DbPlayerMarkersInsertParameterList::new());
        assert_eq!(t.size(), 0);
    }

    /// Without a database nothing runs, nothing is counted and no error is raised.
    #[test]
    fn without_a_database_nothing_runs() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut t = DbTransaction::new();
        t.add(Box::new(DbPlayerMarkersDeleteParameter::new("t1".into())));
        let mut factory = DbUpdateFactory::new(DbConnectionManager::new());
        assert!(rt.block_on(t.execute_update(&mut factory)).is_ok());
        assert_eq!(t.get_updated_rows(), 0);
    }
}
