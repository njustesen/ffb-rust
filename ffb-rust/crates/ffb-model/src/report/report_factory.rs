//! 1:1 translation of `com.fumbbl.ffb.factory.ReportFactory`.
//!
//! Java registers, per game, the no-argument constructor of every report class `Scanner` finds for
//! the game's rules (`initialize`), and `forId` builds a fresh instance that the caller then fills
//! with `initFrom(source, jsonValue)` (`ReportList.initFrom`). A Rust report has no empty
//! constructor; its `from_json` is that `new X().initFrom(..)` pair, so `init_from` here takes the
//! JSON with the id. The edition table is `report_factory_table.rs`.

use crate::enums::Rules;
use crate::report::i_report::IReport;
use crate::report::report_factory_table::{construct, REGISTERED};
use crate::report::report_id::ReportId;

/// Java `ReportIdFactory.forName`: the id whose name equals `name` ignoring case.
pub fn report_id_for_name(name: &str) -> Option<ReportId> {
    ReportId::for_name(name).or_else(|| REGISTERED.iter().copied().find(|id| id.get_name().eq_ignore_ascii_case(name)))
}

/// Java `ReportFactory.forName(name)` (:22-24): `forId(ReportId.valueOf(name))` -- the enum
/// constant's NAME ("DODGE_ROLL", not the wire name); an unknown name is Java's
/// IllegalArgumentException, a known id without a class its "No constructor" exception.
pub fn for_name(rules: Rules, name: &str, json: &serde_json::Value) -> Result<Box<dyn IReport>, String> {
    let id = ReportId::value_of(name).ok_or_else(|| format!("No enum constant ReportId.{name}"))?;
    init_from(rules, id, json)
}

/// Java `ReportFactory.forId(id).initFrom(source, jsonValue)` for a game of `rules`.
/// Java throws `FantasyFootballException("No constructor registered for reportId ...")` when the
/// edition has no class for the id; that is the `Err`.
pub fn init_from(rules: Rules, id: ReportId, json: &serde_json::Value) -> Result<Box<dyn IReport>, String> {
    construct(id, rules, json).ok_or_else(|| format!("No constructor registered for reportId {}", id.get_name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = include_str!("java_report_fixtures.jsonl");

    /// Java ReportFactory.forName (:22-24) looks the id up by the constant's name
    /// (`ReportId.valueOf`): "JUMP_ROLL" (wire name "leapRoll"), not "leapRoll".
    #[test]
    fn for_name_takes_the_enum_constant_name() {
        assert_eq!(ReportId::value_of("JUMP_ROLL"), Some(ReportId::JUMP_ROLL));
        assert_eq!(ReportId::value_of("leapRoll"), None);
        assert_eq!(ReportId::ALL.len(), 164);
        assert!(for_name(Rules::Bb2025, "NO_SUCH_REPORT", &serde_json::json!({})).is_err());
    }

    fn rules(name: &str) -> Rules {
        match name {
            "bb2016" => Rules::Bb2016,
            "bb2020" => Rules::Bb2020,
            _ => Rules::Bb2025,
        }
    }

    /// The server's wire form: `IReport.toJsonValue()` without the keys Java leaves out (null).
    fn wire(v: serde_json::Value) -> serde_json::Value {
        match v {
            serde_json::Value::Object(o) => serde_json::Value::Object(o.into_iter().filter(|(_, v)| !v.is_null()).collect()),
            other => other,
        }
    }

    /// Java `ReportList.initFrom` + `toJsonValue` on report JSON Java itself wrote
    /// (`seed_*_java_reports.jsonl` of the parity runs, `scripts/gen_report_fixtures.py`): every
    /// example decodes to the class of its edition and encodes back to the same JSON.
    #[test]
    fn java_written_reports_decode_and_encode_back() {
        let mut failures = Vec::new();
        let mut checked = 0;
        for line in FIXTURES.lines().filter(|l| !l.trim().is_empty()) {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            let edition = rules(row["rules"].as_str().unwrap());
            let java = wire(row["report"].clone());
            let name = java["reportId"].as_str().unwrap();
            let id = report_id_for_name(name).unwrap_or_else(|| panic!("unknown reportId {name}"));
            match init_from(edition, id, &java) {
                Err(e) => failures.push(format!("{edition:?} {name}: {e}")),
                Ok(report) => {
                    assert_eq!(report.get_id(), id);
                    match report.to_json().map(wire) {
                        Some(rust) if rust == java => checked += 1,
                        Some(rust) => failures.push(format!("{edition:?} {name}:\n  java {java}\n  rust {rust}")),
                        None => failures.push(format!("{edition:?} {name}: no JSON form")),
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{} of {} differ:\n{}", failures.len(), checked + failures.len(), failures.join("\n"));
        assert!(checked > 250, "{checked}");
    }

    /// Java `ReportIdFactory.forName` ignores case.
    #[test]
    fn report_ids_resolve_ignoring_case() {
        assert_eq!(report_id_for_name("dodgeRoll"), Some(ReportId::DODGE_ROLL));
        assert_eq!(report_id_for_name("DODGEROLL"), Some(ReportId::DODGE_ROLL));
        assert_eq!(report_id_for_name("noSuchReport"), None);
    }

    /// `@RulesCollection`: one class per edition where Java has several (bb2016 vs mixed
    /// ReportDodgeRoll), none where the edition has none (bb2025 has no CARDS_BOUGHT).
    #[test]
    fn the_edition_picks_the_class() {
        let json = serde_json::json!({"reportId": "cardsBought", "teamId": "t", "nrOfCards": 1, "gold": 0});
        assert!(init_from(Rules::Bb2016, ReportId::CARDS_BOUGHT, &json).is_ok());
        let err = init_from(Rules::Bb2025, ReportId::CARDS_BOUGHT, &json).err().unwrap();
        assert_eq!(err, "No constructor registered for reportId cardsBought");
        let chomp = serde_json::json!({"reportId": "chompRoll"});
        assert!(init_from(Rules::Bb2020, ReportId::CHOMP_ROLL, &chomp).is_err());
    }
}
