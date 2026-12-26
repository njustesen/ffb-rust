//! A game's options as the existing engine stores and reads them (P4): `GameOptions` (a map of
//! raw strings, the last write wins), `GameOptions::get_option_with_default` (the factory option
//! with the stored string set on it), `util_game_option::is_option_enabled` and
//! `get_int_option`. The factory defaults are `data25::OPTIONS`.

use crate::data25::{self, id, OPTIONS};
use crate::tables::{OptKind, OptionRow};
use std::borrow::Cow;

/// The stored options of a game: `Game::new` stores `rulesVersion` = BB2025, then each given
/// `(key, value)` is stored as it is (`GameOptions::set`). The strings are the caller's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options<'a> {
    stored: Vec<(&'a str, &'a str)>,
}

impl<'a> Options<'a> {
    /// `Game::new(.., Bb2025)` followed by `game.options.set(key, value)` for each pair.
    pub fn new(pairs: &[(&'a str, &'a str)]) -> Options<'a> {
        let mut o = Options { stored: Vec::with_capacity(pairs.len() + 1) };
        o.set(id::RULESVERSION, "BB2025");
        for (k, v) in pairs {
            o.set(k, v);
        }
        o
    }

    pub fn set(&mut self, key: &'a str, value: &'a str) {
        match self.stored.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = value,
            None => self.stored.push((key, value)),
        }
    }

    /// `GameOptions::get`: the stored string.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.stored.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    /// `GameOptions::is_enabled`: the stored string is "true", "1" or "yes".
    pub fn is_enabled(&self, key: &str) -> bool {
        matches!(self.get(key), Some("true") | Some("1") | Some("yes"))
    }

    /// `GameOptions::get_int`: the stored string as a number.
    pub fn get_int(&self, key: &str) -> Option<i32> {
        self.get(key)?.parse().ok()
    }

    /// `GameOptionId::for_name`: the option of that name, ignoring case.
    pub fn row(name: &str) -> Option<&'static OptionRow> {
        OPTIONS.iter().find(|r| r.name.len() == name.len() && r.name.eq_ignore_ascii_case(name))
    }

    /// `get_option_with_default(id).get_value_as_string()`: the factory option with the stored
    /// string (under the option's own name) set on it.
    pub fn with_default(&self, row: &OptionRow) -> Cow<'a, str> {
        match self.get(row.name) {
            None => Cow::Borrowed(row.default),
            Some(v) => match row.kind {
                // `GameOptionBoolean::set_value`.
                OptKind::Bool => Cow::Borrowed(match v {
                    "" | "0" => "false",
                    "1" => "true",
                    _ if v.eq_ignore_ascii_case("true") => "true",
                    _ => "false",
                }),
                // `GameOptionInt::set_value`.
                OptKind::Int => Cow::Owned((if v.is_empty() { 0 } else { v.parse::<i32>().unwrap_or(0) }).to_string()),
                OptKind::Text => Cow::Borrowed(v),
            },
        }
    }

    /// `util_game_option::is_option_enabled`.
    pub fn is_option_enabled(&self, name: &str) -> bool {
        match Options::row(name) {
            Some(row) => {
                if row.name == id::GRAB_CANCELS_SIDESTEP_DURING_BLITZ && self.get(name).is_none() && data25::GRAB_BLITZ_DEFAULT_ON {
                    return true;
                }
                matches!(&*self.with_default(row), "true" | "1" | "yes")
            }
            None => self.is_enabled(name),
        }
    }

    /// `util_game_option::get_int_option`.
    pub fn get_int_option(&self, name: &str) -> i32 {
        match Options::row(name) {
            Some(row) => self.with_default(row).parse().unwrap_or(0),
            None => self.get_int(name).unwrap_or(0),
        }
    }

    /// `get_option_with_default(id).get_value_as_string()` of an option by its id name.
    pub fn value_with_default(&self, name: &str) -> Option<Cow<'a, str>> {
        Options::row(name).map(|r| self.with_default(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `util_game_option.rs` tests: an unset option reads its factory default, a stored one its
    /// value; an unknown id reads 0 / disabled; a stored "false" beats a true default.
    #[test]
    fn options_read_as_the_engine_reads_them() {
        let o = Options::new(&[]);
        assert_eq!(o.get_int_option("maxPlayersOnField"), 11);
        assert_eq!(o.get_int_option("noSuchOption"), 0);
        assert!(!o.is_option_enabled("testMode"));
        assert!(o.is_option_enabled(id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION));
        let o = Options::new(&[("testMode", "true"), (id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION, "false"), ("turntime", "007")]);
        assert!(o.is_option_enabled("testMode"));
        assert!(!o.is_option_enabled(id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION));
        assert_eq!(o.get_int_option("turntime"), 7);
        assert_eq!(o.get("rulesVersion"), Some("BB2025"));
    }
}
