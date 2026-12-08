/// 1:1 translation of com.fumbbl.ffb.server.net.ServerNetworkEntropyTask.
/// The Java constructor creates a `NetworkEntropySource` (whose own constructor adds the local
/// host) and adds three more endpoints.
use std::sync::{Arc, Mutex};
use ffb_engine::util::rng::fortuna::Fortuna;
use ffb_engine::util::rng::network_entropy_source::NetworkEntropySource;

pub struct ServerNetworkEntropyTask {
    network_entropy_source: NetworkEntropySource,
}

impl ServerNetworkEntropyTask {
    /// Java: `fNetworkEntropySource = new NetworkEntropySource();` then
    /// `addEndpoint("www.google.com")`, `addEndpoint("slashdot.org")`, `addEndpoint("192.168.0.18")`.
    pub fn new() -> Self {
        let mut network_entropy_source = NetworkEntropySource::new();
        network_entropy_source.add_endpoint("www.google.com");
        network_entropy_source.add_endpoint("slashdot.org");
        network_entropy_source.add_endpoint("192.168.0.18");
        Self { network_entropy_source }
    }

    pub fn endpoints(&self) -> &[String] {
        self.network_entropy_source.endpoints()
    }

    /// Java:
    /// ```java
    /// public void run() {
    ///     try {
    ///         if (fNetworkEntropySource.hasEnoughEntropy()) {
    ///             getServer().getFortuna().addEntropy(fNetworkEntropySource.getEntropy());
    ///         }
    ///     } catch (Exception anyException) { ... System.exit(99); }
    /// }
    /// ```
    pub fn run(&self, fortuna: &Arc<Mutex<Fortuna>>) {
        if self.network_entropy_source.has_enough_entropy() {
            // Java `Fortuna.addEntropy(byte)` picks the pool itself (it cycles through all 32).
            fortuna.lock().unwrap().add_entropy(self.network_entropy_source.get_entropy());
        }
    }
}

impl Default for ServerNetworkEntropyTask {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_feeds_fortuna() {
        let task = ServerNetworkEntropyTask::new();
        let fortuna = Arc::new(Mutex::new(Fortuna::seeded([0u8; 32])));
        task.run(&fortuna);
        // Fortuna has no public "byte count per pool" accessor; running once
        // more should not panic, which is the extent unit-testable without
        // reaching into Fortuna's private pool internals.
        task.run(&fortuna);
    }

    /// ServerNetworkEntropyTask.java :17-20: the source's local host plus the three endpoints.
    #[test]
    fn the_task_probes_the_local_host_and_three_endpoints() {
        let task = ServerNetworkEntropyTask::new();
        assert_eq!(task.endpoints(), ["localhost", "www.google.com", "slashdot.org", "192.168.0.18"]);
    }
}
