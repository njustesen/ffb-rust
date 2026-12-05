//! The read/write semantics of Java's `com.fumbbl.ffb.json.*Option` classes and `UtilJson`
//! (minimal-json), for the 1:1 `init_from` / `to_json_value` ports of the model classes (BACKLOG §O).
//!
//! Where Java would THROW (a primitive assigned from a missing `Boolean`, `asBoolean()` on JSON
//! null, `asInt()` on a string ...) these return `Err`, so a Rust load never silently diverges.

use serde_json::{Map, Value};

pub type JsonObject = Map<String, Value>;

/// `UtilJson.toJsonObject(JsonValue)`: not an object -> IllegalArgumentException.
pub fn to_json_object(value: &Value) -> Result<&JsonObject, String> {
    value.as_object().ok_or_else(|| "JsonValue is not an object.".to_string())
}

/// `JsonAbstractOption.isDefinedIn`: the key is present (a JSON `null` value counts as defined).
pub fn is_defined_in(obj: &JsonObject, key: &str) -> bool {
    obj.contains_key(key)
}

/// minimal-json `JsonValue.asBoolean()`.
fn as_boolean(key: &str, value: &Value) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| format!("{key}: asBoolean on {value}"))
}

/// minimal-json `JsonValue.asInt()`.
fn as_int(key: &str, value: &Value) -> Result<i32, String> {
    value
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("{key}: asInt on {value}"))
}

/// `JsonBooleanOption.getFrom` assigned to a primitive `boolean` field: a missing key is a
/// `null` Boolean and unboxing it throws.
pub fn get_boolean(obj: &JsonObject, key: &str) -> Result<bool, String> {
    match obj.get(key) {
        Some(v) => as_boolean(key, v),
        None => Err(format!("{key}: missing (null Boolean unboxed)")),
    }
}

/// `JsonBooleanOption.getFrom` -> `Boolean` (null when the key is absent).
pub fn get_boolean_object(obj: &JsonObject, key: &str) -> Result<Option<bool>, String> {
    obj.get(key).map(|v| as_boolean(key, v)).transpose()
}

/// `JsonIntOption.getFrom`: absent or JSON null -> 0.
pub fn get_int(obj: &JsonObject, key: &str) -> Result<i32, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(v) => as_int(key, v),
    }
}

/// `JsonLongOption.getFrom`: absent or JSON null -> 0, else `asLong()` (a non-integral or
/// non-number value throws).
pub fn get_long(obj: &JsonObject, key: &str) -> Result<i64, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(v) => v.as_i64().ok_or_else(|| format!("{key}: asLong on {v}")),
    }
}

/// `JsonDateOption.getFrom` = `UtilJson.toDate(getValueFrom(..))`: an ABSENT key passes a Java null
/// to `toDate`, whose `pValue.isNull()` throws; JSON null or a non-string -> null; a string is
/// parsed with the zone-less `yyyy-MM-dd'T'HH:mm:ss.SSS` and written back with the same format.
///
/// The Rust model keeps the STRING (BACKLOG §O O1 log: parse + format round-trips the replay's
/// string, except inside a DST gap of the JVM default zone). Only the exact canonical form with
/// in-range fields is accepted; anything Java's LENIENT `SimpleDateFormat` would normalise (or
/// reject -> null) is an `Err`, so a divergence can never be silent.
pub fn get_date(obj: &JsonObject, key: &str) -> Result<Option<String>, String> {
    match obj.get(key) {
        None => Err(format!("{key}: missing (UtilJson.toDate(null) NPE)")),
        Some(Value::String(s)) => {
            if is_canonical_timestamp(s) {
                Ok(Some(s.clone()))
            } else {
                Err(format!("{key}: timestamp {s:?} is not in the canonical yyyy-MM-dd'T'HH:mm:ss.SSS form"))
            }
        }
        Some(_) => Ok(None),
    }
}

/// The canonical `yyyy-MM-dd'T'HH:mm:ss.SSS` text of a UTC instant in epoch milliseconds (what
/// `UtilJson` writes for a `new Date()`; the server runs in UTC).
pub fn format_date_millis(millis: i64) -> String {
    let (days, ms) = (millis.div_euclid(86_400_000), millis.rem_euclid(86_400_000));
    // H. Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// Java `Date.getTime()` of a canonical `yyyy-MM-dd'T'HH:mm:ss.SSS` UTC timestamp (the inverse of
/// `format_date_millis`); `None` for any other text.
pub fn parse_date_millis(s: &str) -> Option<i64> {
    if !is_canonical_timestamp(s) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (hh, mi, ss, ms) = (n(11..13)?, n(14..16)?, n(17..19)?, n(20..23)?);
    // H. Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000 + hh * 3_600_000 + mi * 60_000 + ss * 1000 + ms)
}

/// `yyyy-MM-dd'T'HH:mm:ss.SSS`, ASCII digits, every field in its calendar range (so the lenient
/// Java parse does not roll it over).
fn is_canonical_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 23 {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        b[r.clone()].iter().all(u8::is_ascii_digit).then(|| s[r].parse().ok()).flatten()
    };
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'.' {
        return false;
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second), Some(_milli)) = (
        digits(0..4),
        digits(5..7),
        digits(8..10),
        digits(11..13),
        digits(14..16),
        digits(17..19),
        digits(20..23),
    ) else {
        return false;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year >= 1 && (1..=days_in_month).contains(&day) && hour < 24 && minute < 60 && second < 60
}

/// `JsonStringOption.getFrom`: absent or JSON null -> null.
pub fn get_string(obj: &JsonObject, key: &str) -> Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(v) => Err(format!("{key}: asString on {v}")),
    }
}

/// `UtilJson.toPlayerState` (via `JsonPlayerStateOption.getFrom`): absent or null -> null, else
/// `new PlayerState(asInt())`.
pub fn get_player_state_id(obj: &JsonObject, key: &str) -> Result<Option<i32>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => as_int(key, v).map(Some),
    }
}

/// `UtilJson.toEnumWithName(factory, value)`: absent or null -> null, else
/// `factory.forName(asString())` (which may itself be null for an unknown name).
pub fn get_enum_name<'a>(obj: &'a JsonObject, key: &str) -> Result<Option<&'a str>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(v) => Err(format!("{key}: asString on {v}")),
    }
}

/// `JsonArrayOption.getFrom`: absent or null -> null.
pub fn get_array<'a>(obj: &'a JsonObject, key: &str) -> Result<Option<&'a Vec<Value>>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) => Ok(Some(a)),
        Some(v) => Err(format!("{key}: asArray on {v}")),
    }
}

/// `JsonStringArrayOption.getFrom`: absent or JSON null -> null; a JSON null element -> a null
/// String; any other non-string element throws (`asString`).
pub fn get_string_array(obj: &JsonObject, key: &str) -> Result<Option<Vec<Option<String>>>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| match v {
                Value::Null => Ok(None),
                Value::String(s) => Ok(Some(s.clone())),
                other => Err(format!("{key}: asString on {other}")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(v) => Err(format!("{key}: asArray on {v}")),
    }
}

/// Java `String.equalsIgnoreCase` (`regionMatches(true, ..)`): per character, equal, or equal
/// after `Character.toUpperCase`, or equal after `toLowerCase(toUpperCase(..))`. Java's
/// `Character` mappings are the SIMPLE (one char) case mappings; a char whose Rust full mapping
/// is not a single char keeps itself, as its simple mapping does.
pub fn java_equals_ignore_case(a: &str, b: &str) -> bool {
    fn upper(c: char) -> char {
        let mut it = c.to_uppercase();
        match (it.next(), it.next()) {
            (Some(u), None) => u,
            _ => c,
        }
    }
    fn lower(c: char) -> char {
        let mut it = c.to_lowercase();
        match (it.next(), it.next()) {
            (Some(l), None) => l,
            _ => c,
        }
    }
    if a.encode_utf16().count() != b.encode_utf16().count() {
        return false;
    }
    a.chars().zip(b.chars()).all(|(x, y)| {
        if x == y {
            return true;
        }
        let (ux, uy) = (upper(x), upper(y));
        ux == uy || lower(ux) == lower(uy)
    })
}

/// `JsonFieldCoordinateOption.getFrom` = `UtilJson.toFieldCoordinate`: absent or null -> null; an
/// array of exactly two ints -> the coordinate; anything else throws.
pub fn get_field_coordinate(obj: &JsonObject, key: &str) -> Result<Option<crate::types::FieldCoordinate>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) if a.len() == 2 => {
            Ok(Some(crate::types::FieldCoordinate::new(as_int(key, &a[0])?, as_int(key, &a[1])?)))
        }
        Some(v) => Err(format!("{key}: JsonValue is not a valid FieldCoordinate object: {v}")),
    }
}

/// `UtilJson.toJsonValue(FieldCoordinate)`: null -> JSON null, else `[x, y]`.
pub fn field_coordinate_or_null(coordinate: Option<crate::types::FieldCoordinate>) -> Value {
    coordinate.map_or(Value::Null, |c| Value::Array(vec![Value::from(c.x), Value::from(c.y)]))
}

/// `JsonObjectOption.getFrom`: absent or null -> null; not an object -> `asObject` throws.
pub fn get_object<'a>(obj: &'a JsonObject, key: &str) -> Result<Option<&'a JsonObject>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(o)) => Ok(Some(o)),
        Some(v) => Err(format!("{key}: asObject on {v}")),
    }
}

/// `UtilJson.toPlayerState`, as a Rust `PlayerState` (whose id is unsigned: a negative id `Err`s).
pub fn get_player_state(obj: &JsonObject, key: &str) -> Result<Option<crate::enums::PlayerState>, String> {
    get_player_state_id(obj, key)?
        .map(|id| u32::try_from(id).map(crate::enums::PlayerState).map_err(|_| format!("{key}: player state {id}")))
        .transpose()
}

/// `JsonValue.valueOf(String)` / `UtilJson.toJsonValue(INamedObject)`: null -> JSON null.
pub fn string_or_null(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |s| Value::String(s.to_string()))
}

/// `UtilJson.toJsonValue(PlayerState)`: null -> JSON null, else the id.
pub fn player_state_or_null(id: Option<i32>) -> Value {
    id.map_or(Value::Null, Value::from)
}

/// `JsonArrayOption.getFrom`: absent or JSON null -> a NEW EMPTY array (not null!); a non-array
/// throws (`asArray`). Contrast `get_array`, which keeps absent/null as `None`.
pub fn get_json_array_option(obj: &JsonObject, key: &str) -> Result<Vec<Value>, String> {
    Ok(get_array(obj, key)?.cloned().unwrap_or_default())
}

/// `JsonIntArrayOption.getFrom`: absent or JSON null -> null; every element `asInt()` (throws on
/// a non-int, incl. JSON null).
pub fn get_int_array(obj: &JsonObject, key: &str) -> Result<Option<Vec<i32>>, String> {
    match get_array(obj, key)? {
        None => Ok(None),
        Some(a) => a.iter().map(|v| as_int(key, v)).collect::<Result<Vec<_>, _>>().map(Some),
    }
}

/// `JsonIntArrayOption.addTo` value: null -> JSON null, else `[ints]`.
pub fn int_array_or_null(values: Option<&[i32]>) -> Value {
    values.map_or(Value::Null, |a| Value::Array(a.iter().map(|&i| Value::from(i)).collect()))
}

/// `JsonBooleanArrayOption.getFrom`: `getValueFrom(..).asArray()` with no null check -- absent
/// (NPE) or JSON null (`asArray` throws) is an error; every element `asBoolean()`.
pub fn get_boolean_array(obj: &JsonObject, key: &str) -> Result<Vec<bool>, String> {
    match obj.get(key) {
        Some(Value::Array(a)) => a.iter().map(|v| as_boolean(key, v)).collect(),
        Some(v) => Err(format!("{key}: asArray on {v}")),
        None => Err(format!("{key}: NullPointerException (missing boolean array)")),
    }
}

/// `JsonBooleanArrayOption.addTo` value: null -> JSON null, else `[booleans]`.
pub fn boolean_array_or_null(values: Option<&[bool]>) -> Value {
    values.map_or(Value::Null, |a| Value::Array(a.iter().map(|&b| Value::Bool(b)).collect()))
}

/// `JsonStringArrayOption.addTo` value: null -> JSON null, else the strings (a null element ->
/// JSON null).
pub fn string_array_or_null(values: Option<&[Option<String>]>) -> Value {
    values.map_or(Value::Null, |a| Value::Array(a.iter().map(|s| string_or_null(s.as_deref())).collect()))
}

/// `JsonStringArrayOption.addTo` of a non-null collection of non-null strings.
pub fn string_array(values: &[String]) -> Value {
    Value::Array(values.iter().map(|s| Value::String(s.clone())).collect())
}

/// `StringTool.isProvided(Object)`: non-null and `toString().length() > 0`.
pub fn is_provided(value: Option<&str>) -> bool {
    value.is_some_and(|s| !s.is_empty())
}

/// `JsonIntegerMapOption.getFrom`: a NEW map (Java `HashMap`); filled only when the value is a
/// JSON object, each member `asInt()` (throws on a non-int). Absent, null or a non-object value ->
/// empty. Returned in input member order; the Java map is a HashMap (its `addTo` order is the
/// HashMap's, irrelevant under canonical key sorting). A duplicate member name: later wins.
pub fn get_integer_map(obj: &JsonObject, key: &str) -> Result<Vec<(String, i32)>, String> {
    let mut out: Vec<(String, i32)> = Vec::new();
    if let Some(Value::Object(o)) = obj.get(key) {
        for (name, v) in o {
            let value = as_int(key, v)?;
            match out.iter_mut().find(|(n, _)| n == name) {
                Some(e) => e.1 = value,
                None => out.push((name.clone(), value)),
            }
        }
    }
    Ok(out)
}

/// `JsonIntegerMapOption.addTo`: `{name: int}` (always an object, possibly empty).
pub fn integer_map(map: &[(String, i32)]) -> Value {
    Value::Object(map.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect())
}

/// `JsonStringMapOption.getFrom`: a NEW map, filled only when the value is a JSON object; each
/// member read as `JsonStringOption` (absent/null -> null, a non-string throws `asString`) and
/// kept only if `StringTool.isProvided`, else mapped to null.
pub fn get_string_map(obj: &JsonObject, key: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    if let Some(Value::Object(o)) = obj.get(key) {
        for name in o.keys() {
            let value = get_string(o, name)?.filter(|s| is_provided(Some(s)));
            match out.iter_mut().find(|(n, _)| n == name) {
                Some(e) => e.1 = value,
                None => out.push((name.clone(), value)),
            }
        }
    }
    Ok(out)
}

/// `JsonStringMapOption.addTo`: `{name: string|null}` (always an object, possibly empty).
pub fn string_map(map: &[(String, Option<String>)]) -> Value {
    Value::Object(map.iter().map(|(k, v)| (k.clone(), string_or_null(v.as_deref()))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn format_date_millis_is_canonical_utc() {
        assert_eq!(format_date_millis(0), "1970-01-01T00:00:00.000");
        assert_eq!(format_date_millis(951_782_400_123), "2000-02-29T00:00:00.123");
        assert_eq!(format_date_millis(1_795_453_448_027), "2026-11-23T17:04:08.027");
        assert!(is_canonical_timestamp(&format_date_millis(1_795_453_448_027)));
    }

    #[test]
    fn parse_date_millis_inverts_format_date_millis() {
        for millis in [0, 951_782_400_123, 1_795_453_448_027, -86_400_001] {
            assert_eq!(parse_date_millis(&format_date_millis(millis)), Some(millis));
        }
        assert_eq!(parse_date_millis("2023-02-29T00:00:00.000"), None);
        assert_eq!(parse_date_millis("x"), None);
    }

    #[test]
    fn get_long_and_get_date_follow_the_java_options() {
        let o = json!({"n": 12345678901i64, "z": null, "s": "x",
            "d": "2024-02-29T23:59:59.999", "bad": "2023-02-29T00:00:00.000", "short": "2024-01-01T00:00:00.5",
            "num": 5, "dn": null});
        let o = o.as_object().unwrap();
        assert_eq!(get_long(o, "n"), Ok(12345678901));
        assert_eq!(get_long(o, "z"), Ok(0));
        assert_eq!(get_long(o, "missing"), Ok(0));
        assert!(get_long(o, "s").is_err());
        assert_eq!(get_date(o, "d"), Ok(Some("2024-02-29T23:59:59.999".into())));
        assert_eq!(get_date(o, "dn"), Ok(None), "JSON null -> null");
        assert_eq!(get_date(o, "num"), Ok(None), "a non-string -> null");
        assert!(get_date(o, "missing").is_err(), "toDate(null) NPE");
        assert!(get_date(o, "bad").is_err(), "lenient roll-over is not modelled");
        assert!(get_date(o, "short").is_err());
    }

    fn obj(v: Value) -> JsonObject {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn option_semantics_match_java() {
        let o = obj(json!({ "b": true, "n": null, "i": 7, "s": "x" }));
        assert_eq!(get_boolean(&o, "b"), Ok(true));
        assert!(get_boolean(&o, "missing").is_err()); // null Boolean unboxed -> NPE
        assert!(get_boolean(&o, "n").is_err()); // asBoolean on JSON null throws
        assert_eq!(get_boolean_object(&o, "missing"), Ok(None));
        assert!(is_defined_in(&o, "n")); // JsonValue.NULL is a non-null reference
        assert_eq!(get_int(&o, "missing"), Ok(0));
        assert_eq!(get_int(&o, "n"), Ok(0));
        assert_eq!(get_int(&o, "i"), Ok(7));
        assert!(get_int(&o, "s").is_err());
        assert_eq!(get_string(&o, "n"), Ok(None));
        assert_eq!(get_string(&o, "s"), Ok(Some("x".to_string())));
        assert_eq!(get_player_state_id(&o, "i"), Ok(Some(7)));
    }

    #[test]
    fn field_coordinate_and_object_semantics_match_java() {
        use crate::types::FieldCoordinate;
        let o = obj(json!({ "c": [3, 4], "n": null, "bad": [1], "s": "x", "o": { "k": 1 } }));
        assert_eq!(get_field_coordinate(&o, "c"), Ok(Some(FieldCoordinate::new(3, 4))));
        assert_eq!(get_field_coordinate(&o, "n"), Ok(None));
        assert_eq!(get_field_coordinate(&o, "missing"), Ok(None));
        assert!(get_field_coordinate(&o, "bad").is_err()); // size != 2 -> IllegalArgumentException
        assert!(get_field_coordinate(&o, "s").is_err());
        assert_eq!(field_coordinate_or_null(Some(FieldCoordinate::new(3, 4))), json!([3, 4]));
        assert_eq!(field_coordinate_or_null(None), Value::Null);
        assert!(get_object(&o, "o").unwrap().is_some());
        assert_eq!(get_object(&o, "n"), Ok(None));
        assert!(get_object(&o, "s").is_err());
    }

    #[test]
    fn string_array_and_ignore_case_match_java() {
        let o = obj(json!({ "a": ["x", null], "n": null, "bad": [1] }));
        assert_eq!(get_string_array(&o, "a"), Ok(Some(vec![Some("x".to_string()), None])));
        assert_eq!(get_string_array(&o, "n"), Ok(None));
        assert_eq!(get_string_array(&o, "missing"), Ok(None));
        assert!(get_string_array(&o, "bad").is_err());
        assert!(java_equals_ignore_case("Iron Man", "iron MAN"));
        assert!(!java_equals_ignore_case("Iron Man", "Iron Ma"));
        // Java: Character.toUpperCase('ſ') == 'S', so the long s matches 's'.
        assert!(java_equals_ignore_case("\u{17f}", "s"));
    }
}
