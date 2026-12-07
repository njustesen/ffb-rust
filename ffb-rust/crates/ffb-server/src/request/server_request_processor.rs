/// 1:1 translation of com.fumbbl.ffb.server.request.ServerRequestProcessor.
/// Processes ServerRequests from a queue.
///
/// Java runs this as a `Thread` blocking on a `LinkedBlockingQueue.take()`; here
/// [`ServerRequestProcessor::start`] runs the same loop on its own thread, parked while the
/// queue is empty and woken by `add`. `run()` drains what is queued now, without the retry
/// (tests).
///
/// `+ Send + Sync` on the trait object (added Phase ZZ) is not a Java concept — Java's
/// queue is read by a dedicated `Thread`, with no cross-thread `Send` requirement to
/// express. This crate's `MarkerContext` (`util/server_start_game.rs`) holds a
/// `&Arc<Mutex<ServerRequestProcessor>>`, and Phase ZZ's newly-`async`
/// `ServerCommandHandlerJoinApproved::handle_command` is reached from a `tokio::spawn`ed
/// task (`net::server_communication::dispatch_loop`), which requires every type held
/// across an `.await` — including this one, by reference — to be `Send`. All existing
/// `ServerRequest` implementors already store only `Send + Sync` data (see
/// `util/marker_loading_service.rs`'s `QueuedLoadPlayerMarkingsRequest` for an example), so
/// this bound is a compile-time-only tightening, not a behavior change.
pub struct ServerRequestProcessor {
    stopped: bool,
    queue: std::collections::VecDeque<Box<dyn super::server_request::ServerRequest + Send + Sync>>,
    /// The thread `start` runs the loop on (`take()` blocks there; `add` unparks it).
    worker: Option<std::thread::Thread>,
    /// Not Java: how many requests `add` accepted, so a caller can see a request was queued
    /// even when the started worker has already taken it off the queue.
    added: usize,
}

impl ServerRequestProcessor {
    pub fn new() -> Self {
        Self {
            stopped: false,
            queue: std::collections::VecDeque::new(),
            worker: None,
            added: 0,
        }
    }

    /// How many requests `add` accepted so far.
    pub fn added_count(&self) -> usize {
        self.added
    }

    /// Java `FantasyFootballServer.start` (:247-248) `new ServerRequestProcessor(this).start()`
    /// and `run()` (:41-53): until stopped, take the next request (waiting while there is
    /// none) and process it, retrying every second on error (`handleRequestInternal(request,
    /// true)`). The processor's lock is not held while a request runs.
    pub fn start(processor: &std::sync::Arc<std::sync::Mutex<Self>>) -> std::thread::JoinHandle<()> {
        let processor = std::sync::Arc::clone(processor);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("ServerRequestProcessor".into())
            .spawn(move || {
                processor.lock().unwrap().worker = Some(std::thread::current());
                let _ = ready_tx.send(());
                log::info!("Request Processor Started.");
                loop {
                    let request = {
                        let mut p = processor.lock().unwrap();
                        if p.stopped {
                            break;
                        }
                        p.queue.pop_front()
                    };
                    match request {
                        Some(request) => Self::handle_request_internal(request, true, &processor),
                        None => std::thread::park(),
                    }
                }
                log::info!("Request Processor Stopped.");
            })
            .expect("spawn the request processor thread");
        let _ = ready_rx.recv();
        handle
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    /// Enqueues a request for processing. Returns false if the processor is stopped.
    pub fn add(&mut self, request: Box<dyn super::server_request::ServerRequest + Send + Sync>) -> bool {
        if self.stopped {
            return false;
        }
        self.queue.push_back(request);
        self.added += 1;
        if let Some(worker) = &self.worker {
            worker.unpark();
        }
        true
    }

    /// Processes every request queued now, once each (no retry; `start` runs Java's loop).
    pub fn run(&mut self) -> Result<(), String> {
        while !self.stopped {
            match self.queue.pop_front() {
                Some(request) => {
                    Self::process_once(request.as_ref());
                }
                None => break,
            }
        }
        Ok(())
    }

    /// One attempt (Java :67-72 / :74-76): the error is logged.
    fn process_once(request: &(dyn super::server_request::ServerRequest + Send + Sync)) -> bool {
        match request.process() {
            Ok(()) => true,
            Err(err) => {
                log::error!("{}", request.get_request_url());
                log::error!("{err}");
                false
            }
        }
    }

    /// Java `handleRequestInternal(request, loopOnError)` (:64-84): with `loop_on_error`, a
    /// failed request is retried after a second until it goes through or the processor stops.
    fn handle_request_internal(
        request: Box<dyn super::server_request::ServerRequest + Send + Sync>,
        loop_on_error: bool,
        processor: &std::sync::Mutex<Self>,
    ) {
        loop {
            if Self::process_once(request.as_ref()) || !loop_on_error {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1000));
            if processor.lock().unwrap().stopped {
                return;
            }
        }
    }

    /// Java `shutdown` (:55-62): stop, then process what was queued once each.
    pub fn shutdown(&mut self) {
        self.stopped = true;
        while let Some(request) = self.queue.pop_front() {
            Self::process_once(request.as_ref());
        }
        if let Some(worker) = &self.worker {
            worker.unpark();
        }
    }
}

impl Default for ServerRequestProcessor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::server_request::ServerRequest;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct CountingRequest {
        request_url: String,
        counter: Arc<AtomicUsize>,
    }

    impl ServerRequest for CountingRequest {
        fn process(&self) -> Result<(), String> {
            self.counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn get_request_url(&self) -> &str {
            &self.request_url
        }

        fn set_request_url(&mut self, url: String) {
            self.request_url = url;
        }
    }

    #[test]
    fn add_enqueues_and_run_drains_all_requests() {
        let counter = Arc::new(AtomicUsize::new(0));
        let mut processor = ServerRequestProcessor::new();
        assert!(processor.add(Box::new(CountingRequest {
            request_url: String::new(),
            counter: counter.clone(),
        })));
        assert!(processor.add(Box::new(CountingRequest {
            request_url: String::new(),
            counter: counter.clone(),
        })));
        assert_eq!(processor.queue_len(), 2);
        processor.run().unwrap();
        assert_eq!(processor.queue_len(), 0);
        assert_eq!(counter.load(Ordering::SeqCst), 2);
    }

    /// Fails the first `fail_times` attempts, then succeeds.
    struct FlakyRequest {
        attempts: Arc<AtomicUsize>,
        fail_times: usize,
    }

    impl ServerRequest for FlakyRequest {
        fn process(&self) -> Result<(), String> {
            let n = self.attempts.fetch_add(1, Ordering::SeqCst);
            if n < self.fail_times { Err("down".into()) } else { Ok(()) }
        }
        fn get_request_url(&self) -> &str {
            ""
        }
        fn set_request_url(&mut self, _url: String) {}
    }

    fn wait_for(counter: &AtomicUsize, value: usize) {
        for _ in 0..300 {
            if counter.load(Ordering::SeqCst) >= value {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Java ServerRequestProcessor.run (:41-53): the started processor takes each request
    /// added later and processes it; handleRequestInternal(request, true) (:64-84) retries a
    /// failed request after a second until it goes through.
    #[test]
    fn the_started_processor_processes_added_requests_and_retries_failures() {
        let processor = Arc::new(std::sync::Mutex::new(ServerRequestProcessor::new()));
        let handle = ServerRequestProcessor::start(&processor);
        let counter = Arc::new(AtomicUsize::new(0));
        processor.lock().unwrap().add(Box::new(CountingRequest { request_url: String::new(), counter: counter.clone() }));
        wait_for(&counter, 1);
        assert_eq!(counter.load(Ordering::SeqCst), 1);

        let attempts = Arc::new(AtomicUsize::new(0));
        processor.lock().unwrap().add(Box::new(FlakyRequest { attempts: attempts.clone(), fail_times: 1 }));
        wait_for(&attempts, 2);
        assert_eq!(attempts.load(Ordering::SeqCst), 2, "retried once after the failure");

        processor.lock().unwrap().shutdown();
        handle.join().unwrap();
    }

    #[test]
    fn add_after_shutdown_is_rejected() {
        let mut processor = ServerRequestProcessor::new();
        processor.shutdown();
        assert!(processor.is_stopped());
        let counter = Arc::new(AtomicUsize::new(0));
        let accepted = processor.add(Box::new(CountingRequest {
            request_url: String::new(),
            counter,
        }));
        assert!(!accepted);
    }

    #[test]
    fn shutdown_drains_pending_requests() {
        let counter = Arc::new(AtomicUsize::new(0));
        let mut processor = ServerRequestProcessor::new();
        processor.add(Box::new(CountingRequest {
            request_url: String::new(),
            counter: counter.clone(),
        }));
        processor.shutdown();
        assert_eq!(counter.load(Ordering::SeqCst), 1);
        assert_eq!(processor.queue_len(), 0);
    }
}
