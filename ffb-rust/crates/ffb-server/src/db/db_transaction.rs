/// 1:1 translation of com.fumbbl.ffb.server.db.DbTransaction.
///
/// Java's `executeUpdate(FantasyFootballServer)` reaches `server.getDbUpdateFactory()` for
/// commit/rollback and the server's log for a failure; this takes the `DbUpdateFactory`, whose
/// connection manager carries the log. Java's per-statement ERROR lines print the JDBC driver's
/// `PreparedStatement.toString()`, driver text with no counterpart here; the exception and the
/// "*** DbTransaction Content ***" header are written.
use super::db_update_factory::DbUpdateFactory;

pub struct DbTransaction {
    updated_rows: i32,
    db_update_parameters: Vec<Box<dyn super::i_db_update_parameter::IDbUpdateParameter>>,
}

impl DbTransaction {
    pub fn new() -> Self {
        Self {
            updated_rows: 0,
            db_update_parameters: Vec::new(),
        }
    }

    pub fn add(&mut self, parameter: Box<dyn super::i_db_update_parameter::IDbUpdateParameter>) {
        self.db_update_parameters.push(parameter);
    }

    pub fn size(&self) -> usize {
        self.db_update_parameters.len()
    }

    pub fn get_updated_rows(&self) -> i32 {
        self.updated_rows
    }

    pub async fn execute_update(
        &mut self,
        update_factory: &mut DbUpdateFactory,
    ) -> Result<(), String> {
        self.updated_rows = 0;
        let mut do_commit = true;

        for parameter in self.db_update_parameters.iter_mut() {
            match parameter.execute_update() {
                Ok(()) => {
                    self.updated_rows += parameter.get_updated_rows();
                }
                Err(err) => {
                    do_commit = false;
                    // Java :54-56: the exception, then the content header, at ERROR.
                    if let Some(log) = &update_factory.get_db_connection_manager().debug_log {
                        use ffb_engine::i_server_log_level::IServerLogLevel;
                        log.log_with_out_game_id(IServerLogLevel::ERROR, &err);
                        log.log_with_out_game_id(IServerLogLevel::ERROR, "*** DbTransaction Content ***");
                    }
                    break;
                }
            }
        }

        let finished = if do_commit {
            update_factory.commit().await
        } else {
            self.updated_rows = 0;
            update_factory.rollback().await
        };
        if let Err(e) = finished {
            // Java :75-77: a failed commit / rollback is logged.
            if let Some(log) = &update_factory.get_db_connection_manager().debug_log {
                log.log_with_out_game_id(ffb_engine::i_server_log_level::IServerLogLevel::ERROR, &e.to_string());
            }
            return Err(e.to_string());
        }

        Ok(())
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
    use crate::db::i_db_update_parameter::IDbUpdateParameter;

    struct OkParameter;
    impl IDbUpdateParameter for OkParameter {
        fn get_updated_rows(&self) -> i32 {
            1
        }
        fn execute_update(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    struct FailingParameter;
    impl IDbUpdateParameter for FailingParameter {
        fn get_updated_rows(&self) -> i32 {
            0
        }
        fn execute_update(&mut self) -> Result<(), String> {
            Err("boom".to_string())
        }
    }

    #[test]
    fn add_increases_size() {
        let mut t = DbTransaction::new();
        t.add(Box::new(OkParameter));
        assert_eq!(t.size(), 1);
    }

    #[test]
    fn execute_update_commits_and_accumulates_rows_on_success() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut t = DbTransaction::new();
        t.add(Box::new(OkParameter));
        t.add(Box::new(OkParameter));
        let mut factory = DbUpdateFactory::new(DbConnectionManager::new());
        let result = rt.block_on(t.execute_update(&mut factory));
        assert!(result.is_ok());
        assert_eq!(t.get_updated_rows(), 2);
    }

    #[test]
    fn execute_update_rolls_back_and_zeroes_rows_on_failure() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut t = DbTransaction::new();
        t.add(Box::new(OkParameter));
        t.add(Box::new(FailingParameter));
        let mut factory = DbUpdateFactory::new(DbConnectionManager::new());
        let result = rt.block_on(t.execute_update(&mut factory));
        assert!(result.is_ok());
        assert_eq!(t.get_updated_rows(), 0);
    }
}
