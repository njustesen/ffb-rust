//! 1:1 translation of com.fumbbl.ffb.server.util.rng.EntropyPool: a SHA-256 digest fed byte by
//! byte; `getEntropy` returns the digest and (as `MessageDigest.digest()` does) resets it.
use sha2::{Digest, Sha256};

pub struct EntropyPool {
    /// Java: `digest` (`MessageDigest.getInstance("SHA-256")`).
    digest: Sha256,
    /// Java: `byteCount`.
    byte_count: usize,
}

impl EntropyPool {
    pub fn new() -> Self {
        Self { digest: Sha256::new(), byte_count: 0 }
    }

    /// Java: `digest.update(data); byteCount++`.
    pub fn add_entropy(&mut self, data: u8) {
        self.digest.update([data]);
        self.byte_count += 1;
    }

    /// Java: `byteCount = 0; return digest.digest();` (the digest resets itself).
    pub fn get_entropy(&mut self) -> Vec<u8> {
        self.byte_count = 0;
        self.digest.finalize_reset().to_vec()
    }

    /// Java: `byteCount >= 32`.
    pub fn has_enough_entropy(&self) -> bool {
        self.byte_count >= 32
    }

    pub fn byte_count(&self) -> usize {
        self.byte_count
    }
}

impl Default for EntropyPool {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn test_not_enough_entropy_initially() {
        let pool = EntropyPool::new();
        assert!(!pool.has_enough_entropy());
        assert_eq!(pool.byte_count(), 0);
    }

    #[test]
    fn test_add_entropy_increments_count() {
        let mut pool = EntropyPool::new();
        for b in 0u8..32 {
            pool.add_entropy(b);
        }
        assert!(pool.has_enough_entropy());
        assert_eq!(pool.byte_count(), 32);
    }

    /// Values printed by Java's EntropyPool (bytes 0..31, then getEntropy twice): the second
    /// digest is SHA-256 of nothing because `MessageDigest.digest()` resets.
    #[test]
    fn digest_and_reset_match_java() {
        let mut pool = EntropyPool::new();
        for b in 0u8..32 {
            pool.add_entropy(b);
        }
        assert_eq!(hex(&pool.get_entropy()), "630dcd2966c4336691125448bbb25b4ff412a49c732db2c8abc1b8581bd710dd");
        assert_eq!(pool.byte_count(), 0);
        assert_eq!(hex(&pool.get_entropy()), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }
}
