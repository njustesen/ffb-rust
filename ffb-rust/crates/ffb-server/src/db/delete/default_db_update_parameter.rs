/// 1:1 translation of com.fumbbl.ffb.server.db.delete.DefaultDbUpdateParameter.
///
/// Java's abstract base of the delete parameters: `executeUpdate` stores the rows the statement
/// returned (:16-18), `getUpdatedRows` reads them (:20-22), and two empty hooks (:24-30). As
/// with `db::DefaultDbUpdateParameter`, the concrete parameters hold their own rows and get
/// `IDbUpdateParameter` from `impl_db_update_parameter!`; this struct is the base's state.
pub struct DefaultDbUpdateParameter {
    updated_rows: i32,
}

impl DefaultDbUpdateParameter {
    pub fn new() -> Self {
        Self { updated_rows: 0 }
    }

    /// Java `doAfterCommit(server)` (:24-26): "implemented in subclasses if necessary".
    pub fn do_after_commit(&self) {}

    /// Java `doAfterRollback(server)` (:28-30).
    pub fn do_after_rollback(&self) {}

    /// The `fUpdatedRows = ...execute(this)` assignment of `executeUpdate` (:17).
    pub fn set_updated_rows(&mut self, rows: i32) {
        self.updated_rows = rows;
    }

    /// Java `getUpdatedRows()` (:20-22).
    pub fn get_updated_rows(&self) -> i32 {
        self.updated_rows
    }
}

impl Default for DefaultDbUpdateParameter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// :16-22: the stored rows are read back; the hooks do nothing.
    #[test]
    fn updated_rows_and_empty_hooks() {
        let mut p = DefaultDbUpdateParameter::new();
        p.do_after_commit();
        p.do_after_rollback();
        assert_eq!(p.get_updated_rows(), 0);
        p.set_updated_rows(2);
        assert_eq!(p.get_updated_rows(), 2);
    }
}
