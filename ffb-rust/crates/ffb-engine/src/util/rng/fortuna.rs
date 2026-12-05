//! 1:1 translation of com.fumbbl.ffb.server.util.rng.Fortuna: AES in counter mode over a
//! 16-byte nonce, rekeyed from 32 SHA-256 entropy pools. The server's die source; a pluggable
//! delegate (`IDiceRoller`) replaces it for deterministic runs, as in Java.
use crate::util::rng::aes::Aes;
use crate::util::rng::entropy_pool::EntropyPool;

/// Java: `NUMBER_OF_POOLS`.
const NUMBER_OF_POOLS: usize = 32;
/// Java: `MAX_REKEY_DELAY_MS`.
const MAX_REKEY_DELAY_MS: i64 = 1000;

/// Java: `Fortuna.IDiceRoller`, the pluggable RNG for deterministic and parity runs.
pub trait IDiceRoller: Send {
    fn get_die_roll(&mut self, sides: i32) -> i32;
    /// Java: `default int getCallCount() { return -1; }`.
    fn get_call_count(&self) -> i64 {
        -1
    }
}

pub struct Fortuna {
    delegate: Option<Box<dyn IDiceRoller>>,
    pools: Vec<EntropyPool>,
    current_pool: usize,
    pool_selector: u64,
    /// Java: `sKeySpec` + `cipher` (`Cipher.getInstance("AES")`, ECB / PKCS5).
    cipher: Option<Aes>,
    nonce: [u8; 16],
    random_data: Vec<u8>,
    byte_offset: usize,
    last_rekeying: i64,
    number_of_rekeyings: u64,
    number_of_bytes: u64,
}

/// Java's fixed starting nonce.
const NONCE: [u8; 16] = [
    0x4E, 0xC1, 0x37, 0xA4, 0x26, 0xDA, 0xBF, 0x8A,
    0xA0, 0xBE, 0xB8, 0xBC, 0x0C, 0x2B, 0x89, 0xD6,
];

/// Java's fixed starting key, mixed with the clock before use.
const KEY: [u8; 32] = [
    0x95, 0xA8, 0xEE, 0x8E, 0x89, 0x97, 0x9B, 0x9E,
    0xFD, 0xCB, 0xC6, 0xEB, 0x97, 0x97, 0x52, 0x8D,
    0x43, 0x2D, 0xC2, 0x60, 0x61, 0x55, 0x38, 0x18,
    0xEA, 0x63, 0x5E, 0xC5, 0xD5, 0xA7, 0x72, 0x7E,
];

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Java `Thread.currentThread().getId()`: Rust has no stable numeric thread id; the number in
/// `ThreadId(n)`'s debug form is the same kind of small per-process counter.
fn thread_id() -> u64 {
    let s = format!("{:?}", std::thread::current().id());
    s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)
}

impl Fortuna {
    /// Java `Fortuna()`: each key byte is xored with the clock's low byte and the thread id's,
    /// with "stuff that takes sort of random amounts of time" between bytes (a 10 ms sleep and
    /// `InetAddress.getLocalHost().isReachable(100)`, whose TCP fallback is a connect to the
    /// echo port with that timeout); then `seeded` runs on the mixed key.
    pub fn new() -> Self {
        let mut key = KEY;
        for k in key.iter_mut() {
            let b = (now_millis() & 0xff) as u8;
            *k ^= b ^ ((thread_id() & 0xff) as u8);
            std::thread::sleep(std::time::Duration::from_millis(10));
            if let Ok(addr) = "127.0.0.1:7".parse::<std::net::SocketAddr>() {
                let _ = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(100));
            }
        }
        Self::seeded(key)
    }

    /// The deterministic rest of Java's constructor, from the (mixed) key on:
    /// `rekeyGenerator(key); generateRandomData(); rekeyGenerator(randomData);
    /// generateRandomData();`.
    pub fn seeded(key: [u8; 32]) -> Self {
        let mut f = Self {
            delegate: None,
            pools: (0..NUMBER_OF_POOLS).map(|_| EntropyPool::new()).collect(),
            current_pool: NUMBER_OF_POOLS - 1,
            pool_selector: 1,
            cipher: None,
            nonce: NONCE,
            random_data: Vec::new(),
            byte_offset: 0,
            last_rekeying: 0,
            number_of_rekeyings: 0,
            number_of_bytes: 0,
        };
        f.rekey_generator(&key);
        f.generate_random_data();
        let data = f.random_data.clone();
        f.rekey_generator(&data);
        f.generate_random_data();
        f
    }

    /// Java: `setDelegate`.
    pub fn set_delegate(&mut self, delegate: Box<dyn IDiceRoller>) {
        self.delegate = Some(delegate);
    }

    /// Java: `getCallCount()`: the delegate's count, else -1.
    pub fn get_call_count(&self) -> i64 {
        match &self.delegate {
            Some(d) => d.get_call_count(),
            None => -1,
        }
    }

    /// Java: `displayStats()`.
    pub fn display_stats(&self) {
        println!("Rekeyings:         {}", self.number_of_rekeyings);
        println!("Bytes fetched:     {}", self.number_of_bytes);
        if self.number_of_rekeyings > 0 {
            println!("Bits per rekeying: {}", (8 * self.number_of_bytes) / self.number_of_rekeyings);
        }
    }

    pub fn get_rekeyings(&self) -> u64 {
        self.number_of_rekeyings
    }

    pub fn get_number_of_bytes(&self) -> u64 {
        self.number_of_bytes
    }

    /// The pool the next entropy byte goes to (Java `currentPool`, private there; read here
    /// so a caller's feed can be checked).
    pub fn current_pool(&self) -> usize {
        self.current_pool
    }

    /// Java: `getByte()`.
    pub fn get_byte(&mut self) -> i32 {
        self.number_of_bytes += 1;
        let result = self.random_data[self.byte_offset];
        self.byte_offset += 1;
        if self.byte_offset >= 16 {
            self.generate_random_data();
        }
        result as i32
    }

    /// Java: `getDieRoll(sides)`: the delegate's roll, else bytes rejected above the largest
    /// multiple of `sides` below 256.
    pub fn get_die_roll(&mut self, sides: i32) -> i32 {
        if let Some(d) = self.delegate.as_mut() {
            return d.get_die_roll(sides);
        }
        debug_assert!(sides < 256 && sides > 0);
        let mut result;
        loop {
            result = self.get_byte();
            if result < 256 - (256 % sides) {
                break;
            }
        }
        1 + (result % sides)
    }

    /// Java: `rekeyGenerator(newKey)`. A key length AES has no use for leaves the old cipher
    /// (Java prints the `InvalidKeyException` and goes on).
    pub fn rekey_generator(&mut self, new_key: &[u8]) {
        self.last_rekeying = now_millis();
        self.number_of_rekeyings += 1;
        match Aes::new(new_key) {
            Some(aes) => self.cipher = Some(aes),
            None => eprintln!("java.security.InvalidKeyException: Invalid AES key length: {} bytes", new_key.len()),
        }
    }

    /// Java: `generateRandomData()`: `randomData = cipher.doFinal(nonce)` (32 bytes: the
    /// nonce block and PKCS5's pad block), then the nonce counts up from its last byte.
    pub fn generate_random_data(&mut self) {
        if let Some(c) = &self.cipher {
            self.random_data = c.ecb_pkcs5_encrypt(&self.nonce);
            for i in (0..self.nonce.len()).rev() {
                self.nonce[i] = self.nonce[i].wrapping_add(1);
                if self.nonce[i] != 0 {
                    break;
                }
            }
            self.byte_offset = 0;
        }
    }

    /// Java: `addEntropy(data)`: into the current pool, cycling down; after a full cycle,
    /// pool 0 (with the pools `poolSelector` names xored in) rekeys once it has enough
    /// entropy and the last rekeying is over a second old.
    pub fn add_entropy(&mut self, data: u8) {
        self.add_entropy_at(data, now_millis());
    }

    fn add_entropy_at(&mut self, data: u8, now: i64) {
        self.pools[self.current_pool].add_entropy(data);
        if self.current_pool == 0 {
            self.current_pool = NUMBER_OF_POOLS - 1;
            if self.pools[0].has_enough_entropy() && now - self.last_rekeying > MAX_REKEY_DELAY_MS {
                let mut new_key = self.pools[0].get_entropy();
                for i in 1..NUMBER_OF_POOLS {
                    // Java `(poolSelector & (1 << i))` on an int: the shift wraps at 32.
                    if (self.pool_selector as i32) & (1i32 << (i as u32 % 32)) != 0 {
                        let entropy = self.pools[i].get_entropy();
                        for j in 0..entropy.len() {
                            new_key[j] ^= entropy[j];
                        }
                    }
                }
                self.rekey_generator(&new_key);
                self.pool_selector += 1;
            }
        } else {
            self.current_pool -= 1;
        }
    }
}

impl Default for Fortuna {
    fn default() -> Self {
        Self::new()
    }
}

/// The server-wide Fortuna as a game's die source: Java `DiceRoller.rollDice(int)` reads
/// `getGameState().getServer().getFortuna().getDieRoll(pType)`.
pub struct SharedFortuna(pub std::sync::Arc<std::sync::Mutex<Fortuna>>);

impl ffb_model::util::rng::DieSource for SharedFortuna {
    fn get_die_roll(&mut self, sides: i32) -> i32 {
        match self.0.lock() {
            Ok(mut f) => f.get_die_roll(sides),
            Err(poisoned) => poisoned.into_inner().get_die_roll(sides),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn csv(v: &[i32]) -> String {
        v.iter().map(|x| format!("{x},")).collect()
    }

    // Every expected value below was printed by Java's own Fortuna class (ffb-server
    // util/rng/Fortuna.java), with its nonce reset by reflection and the constructor's
    // deterministic tail (lines 93-96) replayed on the unmixed KEY.

    #[test]
    fn constructor_tail_matches_java() {
        let mut f = Fortuna::seeded(KEY);
        assert_eq!(f.get_rekeyings(), 2);
        assert_eq!(hex(&f.nonce), "4ec137a426dabf8aa0beb8bc0c2b89d8");
        let bytes: Vec<i32> = (0..40).map(|_| f.get_byte()).collect();
        assert_eq!(csv(&bytes), "93,204,150,16,50,107,92,25,230,180,67,27,45,47,120,2,161,87,102,234,67,47,90,131,172,207,92,93,159,99,157,32,173,221,238,7,248,96,126,112,");
        let d6: Vec<i32> = (0..30).map(|_| f.get_die_roll(6)).collect();
        assert_eq!(csv(&d6), "1,4,5,2,1,2,2,6,2,6,5,1,1,2,2,5,5,2,2,1,2,6,4,1,4,4,4,1,3,2,");
        let d26: Vec<i32> = (0..10).map(|_| f.get_die_roll(26)).collect();
        assert_eq!(csv(&d26), "13,17,20,26,6,13,10,6,6,6,");
        assert_eq!(f.get_number_of_bytes(), 80);
    }

    /// Java: the first `generateRandomData` on KEY gives 32 bytes (nonce block + pad block).
    #[test]
    fn first_random_data_is_both_blocks() {
        let mut f = Fortuna::seeded(KEY);
        f.nonce = NONCE;
        f.rekey_generator(&KEY);
        f.generate_random_data();
        assert_eq!(hex(&f.random_data), "2f9cfddbffcde6b9f37ef8e40d512cf4d21399e1ad5029a2eb9a94b3dd44405e");
    }

    /// Java: 32 x 32 entropy bytes (i & 0xff) with the last rekeying long ago rekey once;
    /// the buffered bytes run out first, then the new key's stream follows.
    #[test]
    fn add_entropy_rekeys_like_java() {
        let mut f = Fortuna::seeded(KEY);
        for _ in 0..80 {
            f.get_byte();
        }
        f.last_rekeying = 0;
        let before = f.get_rekeyings();
        for i in 0..32 * 32 {
            f.add_entropy_at((i & 0xff) as u8, i64::MAX / 2);
        }
        assert_eq!(f.get_rekeyings() - before, 1);
        let after: Vec<i32> = (0..20).map(|_| f.get_byte()).collect();
        assert_eq!(csv(&after), "26,79,244,82,144,90,18,147,195,92,158,207,222,143,134,170,87,78,136,72,");
    }

    #[test]
    fn no_rekey_within_a_second() {
        let mut f = Fortuna::seeded(KEY);
        let now = f.last_rekeying;
        let before = f.get_rekeyings();
        for i in 0..32 * 32 {
            f.add_entropy_at(i as u8, now + 10);
        }
        assert_eq!(f.get_rekeyings(), before);
    }

    struct Fixed(i32, i64);
    impl IDiceRoller for Fixed {
        fn get_die_roll(&mut self, _sides: i32) -> i32 {
            self.1 += 1;
            self.0
        }
        fn get_call_count(&self) -> i64 {
            self.1
        }
    }

    /// Java: `getDieRoll` and `getCallCount` go to the delegate once one is set.
    #[test]
    fn delegate_takes_over() {
        let mut f = Fortuna::seeded(KEY);
        assert_eq!(f.get_call_count(), -1);
        f.set_delegate(Box::new(Fixed(4, 0)));
        assert_eq!(f.get_die_roll(6), 4);
        assert_eq!(f.get_call_count(), 1);
        assert_eq!(f.get_number_of_bytes(), 0);
    }

    #[test]
    fn test_new_fortuna_has_pools() {
        let f = Fortuna::seeded(KEY);
        assert_eq!(f.pools.len(), NUMBER_OF_POOLS);
    }
}
