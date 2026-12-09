/// The part of the AWS S3 client Java's `UtilBackup.loadFromS3` (:132-155) uses: a profile's
/// credentials (`ProfileCredentialsProvider`) and one signed `GetObject` of a bucket key, read to
/// the end. The request is signed with AWS Signature Version 4, as the Java SDK signs it.
use sha2::{Digest, Sha256};

/// The SHA-256 of an empty body (`x-amz-content-sha256` of a GET).
pub const EMPTY_PAYLOAD_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A profile's keys from the AWS shared credentials file.
#[derive(Debug, Clone, PartialEq)]
pub struct AwsCredentials {
    pub access_key_id: String,
    pub secret_access_key: String,
    pub session_token: Option<String>,
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut block_key = [0u8; BLOCK];
    if key.len() > BLOCK {
        block_key[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(block_key.iter().map(|b| b ^ 0x36).collect::<Vec<u8>>());
    inner.update(message);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(block_key.iter().map(|b| b ^ 0x5c).collect::<Vec<u8>>());
    outer.update(inner_hash);
    outer.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SigV4 URI encoding of an S3 key path: every byte but the unreserved ones and '/'.
fn uri_encode_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The `Authorization` header of a SigV4-signed S3 GET of `path` (leading '/') on `host`, with
/// the request's headers (lower-case names; `host`, `x-amz-content-sha256` and `x-amz-date` among
/// them) and `amz_date` as `yyyyMMdd'T'HHmmss'Z'`.
pub fn authorization_for_get(
    credentials: &AwsCredentials,
    region: &str,
    path: &str,
    headers: &[(String, String)],
    amz_date: &str,
) -> String {
    let mut sorted: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())).collect();
    sorted.sort();
    let canonical_headers: String = sorted.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_headers = sorted.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(";");
    let payload_hash = sorted.iter().find(|(k, _)| k == "x-amz-content-sha256")
        .map(|(_, v)| v.clone()).unwrap_or_else(|| EMPTY_PAYLOAD_SHA256.to_string());
    let canonical_request = format!("GET\n{}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}", uri_encode_path(path));
    let day = &amz_date[..8];
    let scope = format!("{day}/{region}/s3/aws4_request");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", hex(&Sha256::digest(canonical_request.as_bytes())));
    let k_date = hmac_sha256(format!("AWS4{}", credentials.secret_access_key).as_bytes(), day.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}", credentials.access_key_id)
}

/// `ProfileCredentialsProvider(profile)`: the `[profile]` section of the shared credentials file
/// (`AWS_SHARED_CREDENTIALS_FILE`, else `~/.aws/credentials`).
pub fn profile_credentials(profile: &str) -> Result<AwsCredentials, String> {
    let path = match std::env::var("AWS_SHARED_CREDENTIALS_FILE") {
        Ok(p) if !p.is_empty() => std::path::PathBuf::from(p),
        _ => {
            let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"))
                .map_err(|_| "no home directory for the AWS credentials file".to_string())?;
            std::path::Path::new(&home).join(".aws").join("credentials")
        }
    };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_profile(&text, profile).ok_or_else(|| format!("No AWS profile named '{profile}'"))
}

/// The keys of one `[profile]` section of a shared credentials file.
pub fn parse_profile(text: &str, profile: &str) -> Option<AwsCredentials> {
    let mut in_section = false;
    let (mut access, mut secret, mut token) = (None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line[1..line.len() - 1].trim() == profile;
            continue;
        }
        if !in_section || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().to_string();
            match k.trim().to_ascii_lowercase().as_str() {
                "aws_access_key_id" => access = Some(v),
                "aws_secret_access_key" => secret = Some(v),
                "aws_session_token" => token = Some(v),
                _ => {}
            }
        }
    }
    Some(AwsCredentials { access_key_id: access?, secret_access_key: secret?, session_token: token })
}

/// `s3.getObject(bucket, key)` read to the end: the object's bytes.
pub async fn get_object(credentials: &AwsCredentials, region: &str, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
    let host = format!("{bucket}.s3.{region}.amazonaws.com");
    let path = format!("/{}", key.trim_start_matches('/'));
    let amz_date = chrono_free_amz_date(std::time::SystemTime::now());
    let mut headers = vec![
        ("host".to_string(), host.clone()),
        ("x-amz-content-sha256".to_string(), EMPTY_PAYLOAD_SHA256.to_string()),
        ("x-amz-date".to_string(), amz_date.clone()),
    ];
    if let Some(token) = &credentials.session_token {
        headers.push(("x-amz-security-token".to_string(), token.clone()));
    }
    let authorization = authorization_for_get(credentials, region, &path, &headers, &amz_date);
    let mut request = reqwest::Client::new().get(format!("https://{host}{}", uri_encode_path(&path)));
    for (k, v) in headers.iter().filter(|(k, _)| k != "host") {
        request = request.header(k.as_str(), v.as_str());
    }
    let response = request.header("authorization", authorization).send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let body = response.bytes().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("S3 GetObject {bucket}/{key}: HTTP {status}: {}", String::from_utf8_lossy(&body)));
    }
    Ok(body.to_vec())
}

/// `yyyyMMdd'T'HHmmss'Z'` of a UTC instant.
pub fn chrono_free_amz_date(time: std::time::SystemTime) -> String {
    let millis = time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    // `format_date_millis` writes yyyy-MM-dd'T'HH:mm:ss.SSS (UTC).
    let iso = ffb_model::util::java_json::format_date_millis(millis);
    format!("{}{}{}T{}{}{}Z", &iso[0..4], &iso[5..7], &iso[8..10], &iso[11..13], &iso[14..16], &iso[17..19])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 4231 test case 2 (HMAC-SHA-256).
    #[test]
    fn hmac_sha256_matches_rfc_4231() {
        assert_eq!(hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    /// The AWS SigV4 S3 documentation example "GET Object" (examplebucket, test.txt, Range).
    #[test]
    fn get_object_signature_matches_the_aws_example() {
        let credentials = AwsCredentials {
            access_key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            session_token: None,
        };
        let headers = vec![
            ("host".to_string(), "examplebucket.s3.amazonaws.com".to_string()),
            ("range".to_string(), "bytes=0-9".to_string()),
            ("x-amz-content-sha256".to_string(), EMPTY_PAYLOAD_SHA256.to_string()),
            ("x-amz-date".to_string(), "20130524T000000Z".to_string()),
        ];
        let auth = authorization_for_get(&credentials, "us-east-1", "/test.txt", &headers, "20130524T000000Z");
        assert_eq!(auth, "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, \
            SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, \
            Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41");
    }

    #[test]
    fn a_profile_section_is_read_from_the_credentials_file() {
        let text = "[default]\naws_access_key_id = A\naws_secret_access_key = B\n\n[backup]\naws_access_key_id=C\naws_secret_access_key=D\naws_session_token=T\n";
        assert_eq!(parse_profile(text, "backup"), Some(AwsCredentials {
            access_key_id: "C".into(), secret_access_key: "D".into(), session_token: Some("T".into()) }));
        assert_eq!(parse_profile(text, "default").unwrap().session_token, None);
        assert_eq!(parse_profile(text, "missing"), None);
    }

    #[test]
    fn the_amz_date_is_compact_utc() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_369_353_600_000);
        assert_eq!(chrono_free_amz_date(t), "20130524T000000Z");
    }
}
