/// 1:1 translation of `com.fumbbl.ffb.server.util.rng.NetworkEntropySource`: one entropy byte
/// from the clock, sampled before and after probing a set of network endpoints (the probes only
/// add timing jitter; their result is discarded, as in Java).
///
/// The earlier file wrapped an `EntropyServer` with a `todo!()` pipeline, which the Java class
/// never does (R4.6); `ServerNetworkEntropyTask` now feeds Fortuna from this type.
use std::time::{SystemTime, UNIX_EPOCH};

pub struct NetworkEntropySource {
    /// Java `Set<InetAddress> endpoints`: host names, each at most once.
    endpoints: Vec<String>,
}

impl NetworkEntropySource {
    /// Java: the constructor adds `InetAddress.getLocalHost()`.
    pub fn new() -> Self {
        let mut source = Self { endpoints: Vec::new() };
        source.add_endpoint("localhost");
        source
    }

    /// Java `addEndpoint(String)` / `addEndpoint(InetAddress)` (a set: no duplicates).
    pub fn add_endpoint(&mut self, addr: &str) {
        if !self.endpoints.iter().any(|e| e == addr) {
            self.endpoints.push(addr.to_string());
        }
    }

    pub fn endpoints(&self) -> &[String] {
        &self.endpoints
    }

    /// Java `getEntropy()`: `b |= currentTimeMillis & 0xff`, probe every endpoint
    /// (`isReachable(100)`, result ignored), `b |= currentTimeMillis & 0xff`.
    pub fn get_entropy(&self) -> u8 {
        let mut b: u8 = (current_time_millis() & 0xff) as u8;
        for endpoint in &self.endpoints {
            Self::probe_endpoint(endpoint);
        }
        b |= (current_time_millis() & 0xff) as u8;
        b
    }

    /// Java `hasEnoughEntropy()`: always true.
    pub fn has_enough_entropy(&self) -> bool {
        true
    }

    /// Java `InetAddress.isReachable(100)`: a best-effort probe whose only contribution is
    /// elapsed time. Kept a no-op so the server and the tests do no live network I/O (the
    /// project's convention, unchanged from the server task's earlier private copy).
    fn probe_endpoint(_endpoint: &str) {}
}

impl Default for NetworkEntropySource {
    fn default() -> Self {
        Self::new()
    }
}

fn current_time_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NetworkEntropySource.java :19-25: the local host is the first endpoint.
    #[test]
    fn the_local_host_is_an_endpoint_from_the_start() {
        let source = NetworkEntropySource::new();
        assert_eq!(source.endpoints(), ["localhost".to_string()]);
    }

    /// :31-37: endpoints form a set.
    #[test]
    fn an_endpoint_is_added_once() {
        let mut source = NetworkEntropySource::new();
        source.add_endpoint("slashdot.org");
        source.add_endpoint("slashdot.org");
        assert_eq!(source.endpoints().len(), 2);
    }

    /// :39-55 and :57-59.
    #[test]
    fn entropy_is_always_available() {
        let source = NetworkEntropySource::new();
        assert!(source.has_enough_entropy());
        let _ = source.get_entropy();
    }
}
