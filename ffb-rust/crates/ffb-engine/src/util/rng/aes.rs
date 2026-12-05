//! The block cipher behind Java's `Cipher.getInstance("AES")` as `Fortuna` uses it: AES
//! (FIPS-197) in ECB mode with PKCS5 padding, encryption only. Java gets it from the JCE; no
//! AES crate is available to this workspace, so the cipher itself is written out here. The
//! S-box is derived from its definition (multiplicative inverse in GF(2^8), then the affine
//! map) rather than typed in.

use std::sync::OnceLock;

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1B;
        }
        b >>= 1;
    }
    p
}

fn sbox() -> &'static [u8; 256] {
    static SBOX: OnceLock<[u8; 256]> = OnceLock::new();
    SBOX.get_or_init(|| {
        let mut s = [0u8; 256];
        for (x, slot) in s.iter_mut().enumerate() {
            // Inverse by search: 256 x 256 multiplications, once.
            let inv = if x == 0 { 0 } else { (1..=255u8).find(|&y| gf_mul(x as u8, y) == 1).unwrap_or(0) };
            let mut r = inv;
            let mut b = inv;
            for _ in 0..4 {
                b = b.rotate_left(1);
                r ^= b;
            }
            *slot = r ^ 0x63;
        }
        s
    })
}

/// An AES key schedule (128, 192 or 256 bit keys, as `SecretKeySpec(key, "AES")` accepts).
pub struct Aes {
    round_keys: Vec<[u8; 16]>,
}

impl Aes {
    /// `None` for a key length AES does not have (Java: `InvalidKeyException`).
    pub fn new(key: &[u8]) -> Option<Self> {
        let nk = match key.len() {
            16 | 24 | 32 => key.len() / 4,
            _ => return None,
        };
        let nr = nk + 6;
        let s = sbox();
        let total = 4 * (nr + 1);
        let mut w: Vec<[u8; 4]> = Vec::with_capacity(total);
        for i in 0..nk {
            w.push([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]);
        }
        let mut rcon = 1u8;
        for i in nk..total {
            let mut t = w[i - 1];
            if i % nk == 0 {
                t = [s[t[1] as usize] ^ rcon, s[t[2] as usize], s[t[3] as usize], s[t[0] as usize]];
                rcon = gf_mul(rcon, 2);
            } else if nk > 6 && i % nk == 4 {
                t = [s[t[0] as usize], s[t[1] as usize], s[t[2] as usize], s[t[3] as usize]];
            }
            let p = w[i - nk];
            w.push([p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]]);
        }
        let round_keys = w
            .chunks(4)
            .map(|c| {
                let mut k = [0u8; 16];
                for (j, word) in c.iter().enumerate() {
                    k[4 * j..4 * j + 4].copy_from_slice(word);
                }
                k
            })
            .collect();
        Some(Self { round_keys })
    }

    /// One 16-byte block, column-major state as FIPS-197.
    pub fn encrypt_block(&self, input: &[u8; 16]) -> [u8; 16] {
        let s = sbox();
        let nr = self.round_keys.len() - 1;
        let mut st = *input;
        xor(&mut st, &self.round_keys[0]);
        for round in 1..=nr {
            for b in st.iter_mut() {
                *b = s[*b as usize];
            }
            // ShiftRows: row r moves left by r; byte (row r, column c) sits at 4c + r.
            let old = st;
            for c in 0..4 {
                for r in 0..4 {
                    st[4 * c + r] = old[4 * ((c + r) % 4) + r];
                }
            }
            if round != nr {
                for c in 0..4 {
                    let a = [st[4 * c], st[4 * c + 1], st[4 * c + 2], st[4 * c + 3]];
                    st[4 * c] = gf_mul(a[0], 2) ^ gf_mul(a[1], 3) ^ a[2] ^ a[3];
                    st[4 * c + 1] = a[0] ^ gf_mul(a[1], 2) ^ gf_mul(a[2], 3) ^ a[3];
                    st[4 * c + 2] = a[0] ^ a[1] ^ gf_mul(a[2], 2) ^ gf_mul(a[3], 3);
                    st[4 * c + 3] = gf_mul(a[0], 3) ^ a[1] ^ a[2] ^ gf_mul(a[3], 2);
                }
            }
            xor(&mut st, &self.round_keys[round]);
        }
        st
    }

    /// `Cipher("AES")` = AES/ECB/PKCS5Padding `doFinal(data)`: the data padded to the next
    /// multiple of 16 with the pad length as every pad byte (a whole block of 0x10 when the
    /// data is already aligned), each block encrypted on its own.
    pub fn ecb_pkcs5_encrypt(&self, data: &[u8]) -> Vec<u8> {
        let pad = 16 - data.len() % 16;
        let mut padded = data.to_vec();
        padded.extend(std::iter::repeat(pad as u8).take(pad));
        let mut out = Vec::with_capacity(padded.len());
        for chunk in padded.chunks(16) {
            let mut block = [0u8; 16];
            block.copy_from_slice(chunk);
            out.extend_from_slice(&self.encrypt_block(&block));
        }
        out
    }
}

fn xor(st: &mut [u8; 16], k: &[u8; 16]) {
    for (a, b) in st.iter_mut().zip(k.iter()) {
        *a ^= b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn block(s: &str) -> [u8; 16] {
        let mut b = [0u8; 16];
        b.copy_from_slice(&hex(s));
        b
    }

    #[test]
    fn sbox_matches_fips197_corners() {
        let s = sbox();
        assert_eq!(s[0x00], 0x63);
        assert_eq!(s[0x01], 0x7C);
        assert_eq!(s[0x53], 0xED);
        assert_eq!(s[0xFF], 0x16);
    }

    /// FIPS-197 Appendix C.1 / C.2 / C.3 example vectors.
    #[test]
    fn fips197_appendix_c_vectors() {
        let pt = block("00112233445566778899aabbccddeeff");
        let cases = [
            ("000102030405060708090a0b0c0d0e0f", "69c4e0d86a7b0430d8cdb78070b4c55a"),
            ("000102030405060708090a0b0c0d0e0f1011121314151617", "dda97ca4864cdfe06eaf70a0ec0d7191"),
            ("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f", "8ea2b7ca516745bfeafc49904b496089"),
        ];
        for (key, ct) in cases {
            let aes = Aes::new(&hex(key)).unwrap();
            assert_eq!(aes.encrypt_block(&pt).to_vec(), hex(ct), "key {key}");
        }
    }

    #[test]
    fn other_key_lengths_are_refused() {
        assert!(Aes::new(&[0u8; 15]).is_none());
        assert!(Aes::new(&[0u8; 33]).is_none());
    }

    #[test]
    fn an_aligned_block_gets_a_whole_pad_block() {
        let aes = Aes::new(&[7u8; 32]).unwrap();
        let out = aes.ecb_pkcs5_encrypt(&[1u8; 16]);
        assert_eq!(out.len(), 32);
        assert_eq!(out[16..].to_vec(), aes.encrypt_block(&[16u8; 16]).to_vec());
    }
}
