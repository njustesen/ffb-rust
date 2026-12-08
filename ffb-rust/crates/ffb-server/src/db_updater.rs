/// 1:1 translation of `com.fumbbl.ffb.server.DbUpdater`: the queue of database transactions the
/// server hands off and a runner that executes them one at a time until stopped; `shutdown`
/// stops it and executes whatever is still queued.
///
/// Java's `LinkedBlockingQueue.take()` becomes a mutex-guarded queue with a `Notify`, and the
/// runner is an async loop over the crate's `DbTransaction::execute_update`. (The engine crate
/// held a placeholder copy with a `todo!()` runner and a fake transaction type; R4.6.)
/// The server's DB writes (`GameCache::queue_db_update`, delete game, user settings) run inline
/// on their async task instead of through this queue (R5.4f, closed): the same updates in the
/// same order per caller, without Java's hand-off thread.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::db::db_transaction::DbTransaction;
use crate::db::db_update_factory::DbUpdateFactory;

pub struct DbUpdater {
    stopped: AtomicBool,
    update_queue: Mutex<VecDeque<DbTransaction>>,
    available: tokio::sync::Notify,
}

impl DbUpdater {
    pub fn new() -> Self {
        Self {
            stopped: AtomicBool::new(false),
            update_queue: Mutex::new(VecDeque::new()),
            available: tokio::sync::Notify::new(),
        }
    }

    /// Java `add(DbTransaction)`: refused once stopped, else queued.
    pub fn add(&self, db_transaction: DbTransaction) -> bool {
        if self.stopped.load(Ordering::SeqCst) {
            return false;
        }
        self.update_queue.lock().unwrap().push_back(db_transaction);
        self.available.notify_one();
        true
    }

    /// Java `run()`: while not stopped, take the next transaction and execute it.
    pub async fn run(&self, update_factory: &mut DbUpdateFactory) {
        while !self.stopped.load(Ordering::SeqCst) {
            let update = self.take().await;
            Self::handle_update_internal(update, update_factory).await;
        }
    }

    /// Java `fUpdateQueue.take()`; `None` when woken by a stop with nothing queued (Java's
    /// interrupted take continues with a null transaction).
    async fn take(&self) -> Option<DbTransaction> {
        loop {
            if let Some(update) = self.update_queue.lock().unwrap().pop_front() {
                return Some(update);
            }
            if self.stopped.load(Ordering::SeqCst) {
                return None;
            }
            self.available.notified().await;
        }
    }

    /// Java `handleUpdateInternal(DbTransaction)`.
    async fn handle_update_internal(update: Option<DbTransaction>, update_factory: &mut DbUpdateFactory) {
        let Some(mut update) = update else { return };
        if let Err(e) = update.execute_update(update_factory).await {
            log::warn!("db update failed: {e}");
        }
    }

    /// Java `shutdown()`: stop, then drain the queue and execute every transaction left.
    pub async fn shutdown(&self, update_factory: &mut DbUpdateFactory) {
        self.stopped.store(true, Ordering::SeqCst);
        self.available.notify_waiters();
        let updates: Vec<DbTransaction> = self.update_queue.lock().unwrap().drain(..).collect();
        for update in updates {
            Self::handle_update_internal(Some(update), update_factory).await;
        }
    }

    pub fn queue_size(&self) -> usize {
        self.update_queue.lock().unwrap().len()
    }
}

impl Default for DbUpdater {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::db_connection_manager::DbConnectionManager;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    /// DbUpdater.java :25-30.
    #[test]
    fn a_transaction_is_queued_until_stopped() {
        let updater = DbUpdater::new();
        assert!(updater.add(DbTransaction::new()));
        assert_eq!(updater.queue_size(), 1);
        let mut factory = DbUpdateFactory::new(DbConnectionManager::new());
        runtime().block_on(updater.shutdown(&mut factory));
        assert_eq!(updater.queue_size(), 0, "shutdown executes what was queued");
        assert!(!updater.add(DbTransaction::new()), "refused once stopped");
    }

    /// :32-47 and :57-64: the runner executes queued transactions and ends after a shutdown.
    #[test]
    fn the_runner_drains_the_queue_and_ends_on_shutdown() {
        let rt = runtime();
        let updater = DbUpdater::new();
        updater.add(DbTransaction::new());
        updater.add(DbTransaction::new());
        rt.block_on(async {
            let mut run_factory = DbUpdateFactory::new(DbConnectionManager::new());
            let mut stop_factory = DbUpdateFactory::new(DbConnectionManager::new());
            let run = updater.run(&mut run_factory);
            let stop = async {
                while updater.queue_size() > 0 {
                    tokio::task::yield_now().await;
                }
                updater.shutdown(&mut stop_factory).await;
            };
            tokio::join!(run, stop);
        });
        assert_eq!(updater.queue_size(), 0);
    }
}
