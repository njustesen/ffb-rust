/// 1:1 translation of com.fumbbl.ffb.server.db.DefaultDbUpdateParameter.
///
/// Java's abstract base: `executeUpdate` stores what `getDbUpdateStatement(server).execute(this)`
/// returns (:14-16) and `getUpdatedRows` reads it (:18-20). Rust has no abstract classes: the
/// concrete parameters hold their own `updated_rows`, set by their `execute(conn)`, and
/// `impl_db_update_parameter!` gives each the `IDbUpdateParameter` of this base. This struct is
/// the base's state for a parameter that wants to embed it.
pub struct DefaultDbUpdateParameter {
    updated_rows: i32,
}

impl DefaultDbUpdateParameter {
    pub fn new() -> Self {
        Self { updated_rows: 0 }
    }

    /// The `fUpdatedRows = ...execute(this)` assignment of `executeUpdate` (:15).
    pub fn set_updated_rows(&mut self, rows: i32) {
        self.updated_rows = rows;
    }

    /// Java `getUpdatedRows()` (:18-20).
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

    /// :14-20: the rows the statement returned are what getUpdatedRows reads; 0 before.
    #[test]
    fn updated_rows_are_what_execute_stored() {
        let mut p = DefaultDbUpdateParameter::new();
        assert_eq!(p.get_updated_rows(), 0);
        p.set_updated_rows(3);
        assert_eq!(p.get_updated_rows(), 3);
    }
}
