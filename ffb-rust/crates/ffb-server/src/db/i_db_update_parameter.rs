/// 1:1 translation of com.fumbbl.ffb.server.db.IDbUpdateParameter.
///
/// Java's `executeUpdate(FantasyFootballServer)` runs the parameter's statement on the update
/// factory's connection (`getDbUpdateStatement(server).execute(this)`); here the connection is
/// passed in (the `DbUpdateFactory` owns it, as Java's) and the statement runs asynchronously.
/// `getDbUpdateStatement` has no counterpart: each parameter knows its statement.
use std::future::Future;
use std::pin::Pin;

use mysql_async::{Conn, Error as DbError};

/// The future `execute_update` returns.
pub type DbUpdateFuture<'a> = Pin<Box<dyn Future<Output = Result<(), DbError>> + Send + 'a>>;

pub trait IDbUpdateParameter: Send {
    fn get_updated_rows(&self) -> i32;
    fn execute_update<'a>(&'a mut self, conn: &'a mut Conn) -> DbUpdateFuture<'a>;
}

/// Implements the trait for a parameter whose `execute(&mut self, &mut Conn)` runs its
/// statement and stores the affected rows (`DefaultDbUpdateParameter.executeUpdate` :14-16).
#[macro_export]
macro_rules! impl_db_update_parameter {
    ($t:ty) => {
        impl $crate::db::i_db_update_parameter::IDbUpdateParameter for $t {
            fn get_updated_rows(&self) -> i32 {
                <$t>::get_updated_rows(self)
            }
            fn execute_update<'a>(
                &'a mut self,
                conn: &'a mut mysql_async::Conn,
            ) -> $crate::db::i_db_update_parameter::DbUpdateFuture<'a> {
                Box::pin(async move { self.execute(conn).await.map(|_| ()) })
            }
        }
    };
}
