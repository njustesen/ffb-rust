//! 1:1 translation of com.fumbbl.ffb.PasswordChallenge: the FUMBBL challenge / response.
//! `R = MD5(OPAD + MD5(IPAD + CHL))` with `OPAD` / `IPAD` the MD5 of the password xored with
//! 0x5c / 0x36, hex encoded. Java takes MD5 from `MessageDigest`; no MD5 crate is available to
//! this workspace, so the digest (RFC 1321) is written out below.

/// Java `PasswordChallenge` (a class of static methods).
pub struct PasswordChallenge;

impl PasswordChallenge {
    /// Java `fromHexString`: two hex digits per byte, `Character.digit` (-1 for a non-digit, as
    /// Java computes with it). `None` where Java's `charAt(i + 1)` runs past an odd-length string.
    pub fn from_hex_string(hex: &str) -> Option<Vec<u8>> {
        let chars: Vec<char> = hex.chars().collect();
        let len = chars.len();
        let mut data = Vec::with_capacity(len / 2);
        let mut i = 0;
        while i < len {
            let hi = Self::digit(*chars.get(i)?);
            let lo = Self::digit(*chars.get(i + 1)?);
            data.push(((hi << 4) + lo) as u8);
            i += 2;
        }
        Some(data)
    }

    /// Java `Character.digit(c, 16)`.
    fn digit(c: char) -> i32 {
        c.to_digit(16).map(|d| d as i32).unwrap_or(-1)
    }

    /// Java `toHexString`: two lower-case hex digits per byte.
    pub fn to_hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Java `concat`.
    pub fn concat(a: &[u8], b: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(a.len() + b.len());
        out.extend_from_slice(a);
        out.extend_from_slice(b);
        out
    }

    /// Java `xor(bytes, mask)` (an empty array for none).
    pub fn xor(bytes: &[u8], mask: u8) -> Vec<u8> {
        bytes.iter().map(|b| b ^ mask).collect()
    }

    /// Java `md5Encode`: `MessageDigest.getInstance("MD5").digest(bytes)`.
    pub fn md5_encode(bytes: &[u8]) -> [u8; 16] {
        md5(bytes)
    }

    /// Java `createResponse(challenge, md5EncodedPassword)`: the keyed response to a provided
    /// challenge, else the hex of the encoded password itself.
    pub fn create_response(challenge: &str, md5_encoded_password: &[u8]) -> Option<String> {
        if challenge.is_empty() {
            return Some(Self::to_hex_string(md5_encoded_password));
        }
        let challenge = Self::from_hex_string(challenge)?;
        let opad = Self::xor(md5_encoded_password, 0x5c);
        let ipad = Self::xor(md5_encoded_password, 0x36);
        let inner = Self::md5_encode(&Self::concat(&ipad, &challenge));
        Some(Self::to_hex_string(&Self::md5_encode(&Self::concat(&opad, &inner))))
    }
}

/// MD5 (RFC 1321).
fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    // K[i] = floor(|sin(i + 1)| * 2^32).
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_md5(s: &str) -> String {
        PasswordChallenge::to_hex_string(&PasswordChallenge::md5_encode(s.as_bytes()))
    }

    /// RFC 1321 appendix A.5 test suite.
    #[test]
    fn md5_matches_rfc1321() {
        assert_eq!(hex_md5(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex_md5("a"), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(hex_md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hex_md5("message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
        assert_eq!(hex_md5("abcdefghijklmnopqrstuvwxyz"), "c3fcd3d76192e4007dfb496cca67e13b");
        assert_eq!(
            hex_md5("12345678901234567890123456789012345678901234567890123456789012345678901234567890"),
            "57edf4a22be3c955ac49da2e2107b67a"
        );
    }

    /// Values printed by Java's own PasswordChallenge (scratch program on the ffb-ai jar).
    #[test]
    fn challenge_and_response_match_java() {
        assert_eq!(hex_md5("salt1000"), "335974e44ce1f1063c058caeca134b87");
        let pwd = PasswordChallenge::md5_encode(b"secret");
        assert_eq!(PasswordChallenge::to_hex_string(&pwd), "5ebe2294ecd0e0f08eab7690d2a6ee69");
        assert_eq!(PasswordChallenge::create_response("0a1b2c3d4e5f", &pwd).unwrap(), "cc7a424f69dd990404bd529958f3d465");
        assert_eq!(PasswordChallenge::create_response("", &pwd).unwrap(), "5ebe2294ecd0e0f08eab7690d2a6ee69");
        assert_eq!(PasswordChallenge::to_hex_string(&PasswordChallenge::from_hex_string("A0fF").unwrap()), "a0ff");
        assert!(PasswordChallenge::from_hex_string("abc").is_none(), "Java runs past an odd-length string");
    }
}
