/// 1:1 translation of `com.fumbbl.ffb.server.util.rng.EntropyServer`: listens on a port for one
/// entropy client and buffers what it sends in a ring buffer that server code pulls from
/// (`getEntropy`, blocking while empty). Java's `put` blocks while the buffer is full.
///
/// Java's two monitor objects (`lockEmpty`, `lockFull`) and its synchronized methods become one
/// mutex over the ring and two condition variables. Java never instantiates this class
/// (FantasyFootballServer feeds Fortuna from `ServerNetworkEntropyTask` only); it is ported so
/// the server has it, as Java does.
use std::io::Read;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

struct Ring {
    buffer: Vec<u8>,
    b_start: usize,
    b_end: usize,
    b_length: usize,
}

impl Ring {
    /// Java `isFull()`.
    fn is_full(&self) -> bool {
        (self.b_end + 1) % self.b_length == self.b_start
    }

    /// Java `availableSpace()`.
    fn available_space(&self) -> usize {
        if self.b_end == self.b_start {
            return self.b_length;
        }
        if self.b_end > self.b_start {
            return self.b_length - (self.b_end - self.b_start) - 1;
        }
        self.b_start - self.b_end
    }
}

struct Shared {
    ring: Mutex<Ring>,
    /// Java `lockEmpty`: waited on by `get`, notified by `put` and `stopServer`.
    not_empty: Condvar,
    /// Java `lockFull`: waited on by `put`, notified by `get`.
    not_full: Condvar,
    run_control: AtomicBool,
    connected: AtomicBool,
}

pub struct EntropyServer {
    port: u16,
    shared: Arc<Shared>,
}

impl EntropyServer {
    /// Java `EntropyServer(int port, int bufferSize)`.
    pub fn new(port: u16, buffer_size: usize) -> Self {
        Self {
            port,
            shared: Arc::new(Shared {
                ring: Mutex::new(Ring { buffer: vec![0u8; buffer_size], b_start: 0, b_end: 0, b_length: buffer_size }),
                not_empty: Condvar::new(),
                not_full: Condvar::new(),
                run_control: AtomicBool::new(false),
                connected: AtomicBool::new(false),
            }),
        }
    }

    pub fn get_port(&self) -> u16 {
        self.port
    }

    /// Java `startServer()`: runControl = true, then `run()` on a new thread. Does not block.
    pub fn start_server(&self) {
        self.shared.run_control.store(true, Ordering::SeqCst);
        let port = self.port;
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || Self::run(port, &shared));
    }

    /// Java `stopServer()`: runControl = false and wake the threads waiting for data.
    pub fn stop_server(&self) {
        self.shared.run_control.store(false, Ordering::SeqCst);
        self.shared.not_empty.notify_all();
    }

    /// Java `isConnected()`.
    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::SeqCst)
    }

    /// Java `put(byte[] buf, int length)`: wait while full, then copy at most the free space.
    fn put(shared: &Shared, buf: &[u8], length: usize) {
        let mut ring = shared.ring.lock().unwrap();
        while ring.is_full() {
            ring = shared.not_full.wait(ring).unwrap();
        }
        let length = length.min(ring.available_space()).min(buf.len());
        for &byte in &buf[..length] {
            let end = ring.b_end;
            ring.buffer[end] = byte;
            ring.b_end = (end + 1) % ring.b_length;
        }
        shared.not_empty.notify_all();
    }

    /// Java `get()`: wait while empty, then take one byte and wake a waiting `put`.
    fn get(shared: &Shared) -> u8 {
        let mut ring = shared.ring.lock().unwrap();
        while ring.b_start == ring.b_end {
            ring = shared.not_empty.wait(ring).unwrap();
        }
        let b = ring.buffer[ring.b_start];
        ring.b_start = (ring.b_start + 1) % ring.b_length;
        shared.not_full.notify_one();
        b
    }

    /// Java `run()`: while running, listen on the port (1 s accept timeout so a stop is seen),
    /// read the client's bytes (1 s read timeout) into the ring, and on an I/O error mark the
    /// client disconnected, wait a second and listen again. Java keeps reading after the client
    /// closes (`Socket.isConnected()` stays true, `read` returns -1); here end of stream goes back
    /// to accepting, which is the same wait without the spin.
    fn run(port: u16, shared: &Shared) {
        let mut entropy_buffer = vec![0u8; shared.ring.lock().unwrap().b_length];
        while shared.run_control.load(Ordering::SeqCst) {
            let listener = match TcpListener::bind(("0.0.0.0", port)) {
                Ok(l) => l,
                Err(e) => {
                    println!("{e}");
                    println!("Entropy client disconnected");
                    shared.connected.store(false, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }
            };
            let _ = listener.set_nonblocking(true);
            while shared.run_control.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        let _ = socket.set_nonblocking(false);
                        let _ = socket.set_read_timeout(Some(Duration::from_millis(1000)));
                        println!("Entropy client connected");
                        while shared.run_control.load(Ordering::SeqCst) {
                            shared.connected.store(true, Ordering::SeqCst);
                            match socket.read(&mut entropy_buffer) {
                                Ok(0) => break,
                                Ok(bytes) => Self::put(shared, &entropy_buffer, bytes),
                                Err(e) if matches!(e.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                                Err(_) => break,
                            }
                        }
                    }
                    // The accept timeout: go back to waiting for a connection.
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        }
        shared.connected.store(false, Ordering::SeqCst);
    }

    /// Java `hasEnoughEntropy()`: the buffer is not empty.
    pub fn has_enough_entropy(&self) -> bool {
        let ring = self.shared.ring.lock().unwrap();
        ring.b_end != ring.b_start
    }

    /// Java `getEntropy()`.
    pub fn get_entropy(&self) -> u8 {
        Self::get(&self.shared)
    }
}

impl Default for EntropyServer {
    fn default() -> Self {
        Self::new(0, 4096)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EntropyServer.java :37-45 and :72-74.
    #[test]
    fn a_new_server_is_empty_and_not_connected() {
        let server = EntropyServer::new(9999, 1024);
        assert!(!server.is_connected());
        assert!(!server.has_enough_entropy());
        assert_eq!(server.get_port(), 9999);
    }

    /// :84-128: bytes put in come out in order; the buffer then reads empty.
    #[test]
    fn bytes_come_out_in_the_order_they_went_in() {
        let server = EntropyServer::new(0, 8);
        EntropyServer::put(&server.shared, &[1, 2, 3], 3);
        assert!(server.has_enough_entropy());
        assert_eq!([server.get_entropy(), server.get_entropy(), server.get_entropy()], [1, 2, 3]);
        assert!(!server.has_enough_entropy());
    }

    /// :97-100 and :136-144: a put is cut to the free space (one slot stays empty once data is in).
    #[test]
    fn a_put_is_cut_to_the_free_space() {
        let server = EntropyServer::new(0, 4);
        EntropyServer::put(&server.shared, &[1, 2], 2);
        assert_eq!(server.shared.ring.lock().unwrap().available_space(), 1);
        EntropyServer::put(&server.shared, &[3, 4, 5], 3);
        assert!(server.shared.ring.lock().unwrap().is_full());
        let out: Vec<u8> = (0..3).map(|_| server.get_entropy()).collect();
        assert_eq!(out, vec![1, 2, 3]);
    }

    /// :112-128: a get waits for data that a later put delivers.
    #[test]
    fn a_get_waits_for_the_next_put() {
        let server = EntropyServer::new(0, 8);
        let shared = Arc::clone(&server.shared);
        let reader = std::thread::spawn(move || EntropyServer::get(&shared));
        std::thread::sleep(Duration::from_millis(50));
        EntropyServer::put(&server.shared, &[42], 1);
        assert_eq!(reader.join().unwrap(), 42);
    }
}
