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

/// Java `ReportIdFactory.forName`: the id whose name equals `name` ignoring case, among the ids
/// of the loading revision's `ReportId` (an upstream id is null to the 3.2.0 jar, and
/// `ReportList.initFrom` then fails on `forId(null)`).
pub fn report_id_for_name(name: &str) -> Option<ReportId> {
    report_id_for_name_at(name, crate::model::server_revision::loading_revision())
}

/// [`report_id_for_name`] of the Java server at `revision`.
pub fn report_id_for_name_at(name: &str, revision: crate::model::server_revision::ServerRevision) -> Option<ReportId> {
    ReportId::for_name(name)
        .or_else(|| REGISTERED.iter().copied().find(|id| id.get_name().eq_ignore_ascii_case(name)))
        .filter(|id| id.introduced_by().map_or(true, |s| revision.is_on(s)))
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
    // Java ReportSkillRoll.initFrom (:134-143) reads `rollModifiers` only through the report's
    // modifier factory (createRollModifierFactory, :146-171); a skill roll without one is read
    // with no modifiers, whatever the JSON carried. No subclass reads them itself.
    if SKILL_ROLLS_WITHOUT_MODIFIER_FACTORY.contains(&id) && json.get("rollModifiers").is_some() {
        let mut stripped = json.clone();
        if let Some(o) = stripped.as_object_mut() {
            o.remove("rollModifiers");
        }
        return construct(id, rules, &stripped).ok_or_else(|| format!("No constructor registered for reportId {}", id.get_name()));
    }
    // Upstream bb2025 ReportSquigRage (d97d0232f, §U1.5 SQUIG_RAGE) is not in the 3.2.0 jar the
    // generated table is scanned from; it is registered here by hand.
    if id == ReportId::SQUIG_RAGE && matches!(rules, Rules::Bb2025 | Rules::Common) {
        return Ok(Box::new(crate::report::bb2025::report_squig_rage::ReportSquigRage::from_json(json)));
    }
    // Upstream bb2025 ReportBretonnianPastriesRoll (§U1.5 BRETONNIAN_PASTRIES, @RulesCollection
    // BB2025) likewise.
    if id == ReportId::BRETONNIAN_PASTRIES_ROLL && matches!(rules, Rules::Bb2025 | Rules::Common) {
        return Ok(Box::new(
            crate::report::bb2025::report_bretonnian_pastries_roll::ReportBretonnianPastriesRoll::from_json(json)));
    }
    construct(id, rules, json).ok_or_else(|| format!("No constructor registered for reportId {}", id.get_name()))
}

/// The ReportSkillRoll subclasses whose id has no case in `createRollModifierFactory` (all 32
/// subclasses' `getId()` minus its 11 cases).
const SKILL_ROLLS_WITHOUT_MODIFIER_FACTORY: [ReportId; 21] = [
    ReportId::ALL_YOU_CAN_EAT, ReportId::ALWAYS_HUNGRY_ROLL, ReportId::ANIMOSITY_ROLL, ReportId::BALEFUL_HEX,
    ReportId::BLOOD_LUST_ROLL, ReportId::BREATHE_FIRE, ReportId::CATCH_OF_THE_DAY, ReportId::CHAINSAW_ROLL,
    ReportId::CHOMP_ROLL, ReportId::CONFUSION_ROLL, ReportId::DAUNTLESS_ROLL, ReportId::ESCAPE_ROLL,
    ReportId::FOUL_APPEARANCE_ROLL, ReportId::GETTING_EVEN_ROLL, ReportId::LOOK_INTO_MY_EYES_ROLL,
    ReportId::PROJECTILE_VOMIT, ReportId::REGENERATION_ROLL, ReportId::SABOTEUR_ROLL, ReportId::SAFE_THROW_ROLL,
    ReportId::STEADY_FOOTING_ROLL, ReportId::WEEPING_DAGGER_ROLL,
];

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
        // 164 at 3.2.0 + DWARFEN_WISDOM_ROLL (§U1.5, upstream 0909) + SQUIG_RAGE (§U1.5)
        // + BRETONNIAN_PASTRIES_ROLL (§U1.5)
        assert_eq!(ReportId::ALL.len(), 167);
        assert!(for_name(Rules::Bb2025, "NO_SUCH_REPORT", &serde_json::json!({})).is_err());
    }

    /// Java ReportSkillRoll.initFrom (:134-143): a skill roll with a modifier factory (dodge)
    /// reads its modifiers; one without (Dauntless) is read with none.
    #[test]
    fn skill_rolls_read_modifiers_only_through_a_modifier_factory() {
        let dauntless = serde_json::json!({"reportId": "dauntlessRoll", "playerId": "p", "successful": true,
            "roll": 5, "minimumRoll": 3, "reRolled": false, "rollModifiers": ["Something"], "strength": 3});
        let report = init_from(Rules::Bb2025, ReportId::DAUNTLESS_ROLL, &dauntless).unwrap();
        assert!(report.to_json().unwrap().get("rollModifiers").is_none_or(|m| m.as_array().is_some_and(|a| a.is_empty())));
        let dodge = serde_json::json!({"reportId": "dodgeRoll", "playerId": "p", "successful": true,
            "roll": 5, "minimumRoll": 3, "reRolled": false, "rollModifiers": ["1 Tackle Zone"]});
        let report = init_from(Rules::Bb2025, ReportId::DODGE_ROLL, &dodge).unwrap();
        assert_eq!(report.to_json().unwrap()["rollModifiers"], serde_json::json!(["1 Tackle Zone"]));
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

    /// `ReportList.initFrom` (:97-104) takes each id from the loading jar's ReportIdFactory: 3.2.0
    /// `ReportId.java:73` ends at SWOOP_DISTANCE_ROLL, so dwarfenWisdomRoll (DWARFEN_WISDOM),
    /// squigRage (SQUIG_RAGE) and bretonnianPastriesRoll (BRETONNIAN_PASTRIES) are null and the
    /// list fails there (`forId(null)`); the head decodes them.
    #[test]
    fn upstream_report_ids_are_unknown_to_an_older_loading_revision() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        for name in ["dwarfenWisdomRoll", "squigRage", "bretonnianPastriesRoll"] {
            assert_eq!(report_id_for_name(name), None, "{name}");
            let mut list = crate::report::report_list::ReportList::new();
            assert!(list.init_from(Rules::Bb2025, &serde_json::json!({"reports": [{"reportId": name}]})).is_err(), "{name}");
        }
        assert_eq!(report_id_for_name("swoopDistanceRoll"), Some(ReportId::SWOOP_DISTANCE_ROLL));
        let _head = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        assert_eq!(report_id_for_name("dwarfenWisdomRoll"), Some(ReportId::DWARFEN_WISDOM_ROLL));
        assert_eq!(report_id_for_name("squigRage"), Some(ReportId::SQUIG_RAGE));
        assert_eq!(report_id_for_name("bretonnianPastriesRoll"), Some(ReportId::BRETONNIAN_PASTRIES_ROLL));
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
