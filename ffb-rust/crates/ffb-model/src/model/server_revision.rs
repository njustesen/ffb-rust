//! Which upstream Java server the engine behaves as (backlog §U1.3; design: review 2026-12-13
//! section 4, `docs/PARITY_REVIEW_2026-12-13.md`).
//!
//! FUMBBL's server changed while the replays we follow were played, and the Java engine this port
//! copies is one point in that history: upstream christerk/ffb `1888d612` (2026-03-31, 3.2.0, see
//! `docs/UPSTREAM_MERGE.md`). Each behaviour-changing upstream commit ported after it becomes ONE
//! switch in [`SWITCHES`], in upstream's commit order, and its Rust code keeps the old branch:
//!
//! ```ignore
//! if game.server_revision.is_on(sw::SOME_CHANGE) { /* the newer Java */ } else { /* 3.2.0 */ }
//! ```
//!
//! A revision turns on every switch up to a point in time, so N switches give N + 1 profiles,
//! never 2^N. Parity is claimed only at an **oracle point**, an upstream commit we hold a Java jar
//! for (3.2.0 = the cert24 jar; later the merged head).
//!
//! Like [`JavaDefectFixes`](crate::model::java_defect_fixes::JavaDefectFixes) the revision lives on
//! `Game`, is `serde(default)` and is not part of the state hash. The default is the NEWEST merged
//! upstream (what the Rust server runs); a tape or a parity run against an older oracle names it.

/// One behaviour change of upstream, ported as a switch. Its doc in the table names the Java
/// class and lines on both sides of the commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// Short name, used in logs and `--server-revision` listings.
    pub name: &'static str,
    /// The upstream commit (full hash) that changed the behaviour.
    pub commit: &'static str,
    /// The commit's date, `YYYY-MM-DD` (upstream order is commit order; dates only resolve tags).
    pub date: &'static str,
}

/// The upstream commit our Java engine derives from (`docs/UPSTREAM_MERGE.md`, U1.1).
pub const BASE_COMMIT: &str = "1888d61294e7a0fe0efd3bf0154c413a2a91c6a7";
/// The base's version and date.
pub const BASE_VERSION: &str = "3.2.0";
pub const BASE_DATE: &str = "2026-03-31";

/// Every switch, oldest first. Index `i` is turned on by any revision with more than `i` switches.
/// Empty until U1.5 ports the first upstream behaviour change.
pub const SWITCHES: &[Switch] = &[];

/// The upstream server a game behaves as: the number of [`SWITCHES`] that are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ServerRevision {
    switches_on: u16,
}

impl Default for ServerRevision {
    /// The newest merged upstream, as the Rust server runs it.
    fn default() -> Self { Self::newest() }
}

impl ServerRevision {
    /// Every switch on: the newest upstream ported.
    pub fn newest() -> Self { Self { switches_on: SWITCHES.len() as u16 } }

    /// No switch on: the base, 3.2.0 (the cert24 oracle).
    pub fn base() -> Self { Self { switches_on: 0 } }

    /// The revision for a tag: `head` / `newest`, `base` / `3.2.0` / the base commit, a switch's
    /// commit (7 or more hex digits; that switch and every older one on), or a date `YYYY-MM-DD`
    /// (every switch committed on or before it). A date before the base, or an unknown tag, is an
    /// error: there is no backward switch yet, and a silent fallback would mismeasure.
    pub fn at(tag: &str) -> Result<Self, String> {
        let t = tag.trim();
        match t {
            "head" | "newest" => return Ok(Self::newest()),
            "base" | BASE_VERSION => return Ok(Self::base()),
            _ => {}
        }
        if is_date(t) {
            if t < BASE_DATE {
                return Err(format!("server revision {t}: before the base {BASE_VERSION} ({BASE_DATE}); no backward switch exists"));
            }
            return Ok(Self { switches_on: SWITCHES.iter().take_while(|s| s.date <= t).count() as u16 });
        }
        if t.len() >= 7 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            if BASE_COMMIT.starts_with(t) {
                return Ok(Self::base());
            }
            if let Some(i) = SWITCHES.iter().position(|s| s.commit.starts_with(t)) {
                return Ok(Self { switches_on: i as u16 + 1 });
            }
        }
        Err(format!("unknown server revision {t:?} (head, base, {BASE_VERSION}, a switch's commit, or YYYY-MM-DD)"))
    }

    /// Whether switch `index` (a position in [`SWITCHES`]) is on.
    pub fn is_on(self, index: usize) -> bool { index < self.switches_on as usize }

    /// How many switches are on.
    pub fn switches_on(self) -> usize { self.switches_on as usize }

    /// A tag that [`ServerRevision::at`] turns back into this revision.
    pub fn tag(self) -> String {
        match self.switches_on as usize {
            0 => BASE_VERSION.to_string(),
            n => SWITCHES[n - 1].commit[..12].to_string(),
        }
    }
}

fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_newest_and_with_no_switch_that_is_the_base() {
        assert_eq!(ServerRevision::default(), ServerRevision::newest());
        assert_eq!(ServerRevision::newest().switches_on(), SWITCHES.len());
        assert_eq!(ServerRevision::base().switches_on(), 0);
    }

    #[test]
    fn tags_resolve() {
        assert_eq!(ServerRevision::at("3.2.0"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("base"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("1888d612"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at(BASE_COMMIT), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("head"), Ok(ServerRevision::newest()));
        assert_eq!(ServerRevision::at(BASE_DATE), Ok(ServerRevision { switches_on: SWITCHES.iter().take_while(|s| s.date <= BASE_DATE).count() as u16 }));
        assert_eq!(ServerRevision::at("2026-12-13"), Ok(ServerRevision::newest()));
    }

    #[test]
    fn a_date_before_the_base_or_an_unknown_tag_is_refused() {
        assert!(ServerRevision::at("2025-11-01").is_err());
        assert!(ServerRevision::at("3.1.9").is_err());
        assert!(ServerRevision::at("deadbeef").is_err());
        assert!(ServerRevision::at("").is_err());
    }

    #[test]
    fn the_tag_round_trips() {
        for n in 0..=SWITCHES.len() {
            let r = ServerRevision { switches_on: n as u16 };
            assert_eq!(ServerRevision::at(&r.tag()), Ok(r));
        }
    }

    #[test]
    fn switches_are_in_time_order_with_full_hashes() {
        for w in SWITCHES.windows(2) {
            assert!(w[0].date <= w[1].date, "{} after {}", w[0].name, w[1].name);
        }
        for s in SWITCHES {
            assert!(is_date(s.date) && s.date >= BASE_DATE && s.commit.len() == 40, "{s:?}");
        }
    }

    #[test]
    fn a_missing_field_reads_as_the_newest() {
        let r: ServerRevision = serde_json::from_str("{}").unwrap();
        assert_eq!(r, ServerRevision::newest());
    }
}
