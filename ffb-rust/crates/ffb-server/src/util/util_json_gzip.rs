//! Java `com.fumbbl.ffb.json.UtilJson.gzip` / `gunzip` (:115-158): the game state the server
//! stores in `ffb_games_serialized` is the gzip of its JSON text (UTF-8), and comes back by
//! gunzip + parse (FINISH_BACKLOG R5.4f).

use std::io::{Read, Write};

/// Java `UtilJson.gzip(JsonValue)`: `new byte[0]` for null, else the GZIP stream of
/// `jsonValue.toString()` in UTF-8.
pub fn gzip(json: Option<&serde_json::Value>) -> Result<Vec<u8>, String> {
    let Some(json) = json else { return Ok(Vec::new()) };
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(json.to_string().as_bytes()).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

/// Java `UtilJson.gunzip(byte[])`: null for a missing or empty array, else the JSON read from
/// the GZIP stream (UTF-8).
pub fn gunzip(gzipped: &[u8]) -> Result<Option<serde_json::Value>, String> {
    if gzipped.is_empty() {
        return Ok(None);
    }
    let mut text = String::new();
    flate2::read::GzDecoder::new(gzipped).read_to_string(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map(Some).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java UtilJson.gzip(null) is an empty array; gunzip of an empty array is null (:116-118,
    /// :152-154).
    #[test]
    fn null_and_empty_are_symmetric() {
        assert!(gzip(None).unwrap().is_empty());
        assert_eq!(gunzip(&[]).unwrap(), None);
    }

    /// The blob is a GZIP stream (magic 1f 8b) of the JSON text, and reads back to the value.
    #[test]
    fn json_round_trips_through_gzip() {
        let json = serde_json::json!({ "gameStatus": "active", "game": { "half": 2, "name": "Grüße" } });
        let blob = gzip(Some(&json)).unwrap();
        assert_eq!(&blob[..2], &[0x1f, 0x8b]);
        assert_eq!(gunzip(&blob).unwrap(), Some(json));
    }
}
