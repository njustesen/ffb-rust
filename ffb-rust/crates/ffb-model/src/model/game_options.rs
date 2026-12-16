use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use crate::factory::game_option_factory::GameOptionFactory;
use crate::option::game_option_id::GameOptionId as GameOptionEnum;
use crate::option::i_game_option::IGameOption;

/// Game option key (maps to Java's GameOptionId).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameOptionId(pub String);

impl GameOptionId {
    pub fn new(s: impl Into<String>) -> Self {
        GameOptionId(s.into())
    }
}

/// Java `GameOptions.XML_TAG`.
pub const XML_TAG: &str = "options";

impl crate::xml::i_xml_readable::IXmlReadable for GameOptions {
    /// Java `startXmlElement` (:162-167) + GameOptionFactory.fromXmlElement (:418-430): an
    /// `<option name=".." value=".."/>` adds that option (an unknown name adds nothing).
    fn start_xml_element(
        &mut self,
        _game: Option<&crate::model::game::Game>,
        tag: &str,
        atts: &crate::xml::util_xml::XmlAttributes,
    ) -> Option<Box<dyn crate::xml::i_xml_readable::IXmlReadable>> {
        use crate::xml::util_xml::get_string_attribute;
        if tag == "option" {
            let name = get_string_attribute(atts, "name").unwrap_or_default();
            if let Some(id) = GameOptionEnum::for_name_at(&name, crate::model::server_revision::loading_revision()) {
                let mut option = GameOptionFactory::new().create_game_option(id);
                if let (Some(o), Some(value)) = (option.as_mut(), get_string_attribute(atts, "value")) {
                    o.set_value(&value);
                }
                self.add_option(option);
            }
        }
        None
    }

    /// Java `endXmlElement` (:169-171).
    fn end_xml_element(&mut self, _game: Option<&crate::model::game::Game>, tag: &str, _value: &str) -> bool {
        tag == XML_TAG
    }

    fn as_any(&self) -> &dyn std::any::Any { self }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> { self }
}

/// All configuration options for a game (edition, house rules, etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameOptions {
    options: HashMap<String, String>,
}

/// Java `GameOptions.addToXml` (:150-156): `<options>` with each option's
/// `GameOptionAbstract.addToXml` (:51-57) -- `<option name=".." value=".."/>`. Java walks its
/// HashMap; here the ids go in sorted order.
impl crate::xml::i_xml_writeable::IXmlWriteable for GameOptions {
    fn add_to_xml(&self, handler: &mut crate::xml::util_xml::XmlWriter) {
        handler.start_element(XML_TAG, &[]);
        let mut keys: Vec<&String> = self.options.keys().collect();
        keys.sort();
        for key in keys {
            handler.add_empty_element("option", &[("name", key.clone()), ("value", self.options[key].clone())]);
        }
        handler.end_element(XML_TAG);
    }
}

impl GameOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Options holding only `rulesVersion` = `rules` (Java `Rules.name()`); none for `Common`.
    pub fn with_rules_version(rules: crate::enums::Rules) -> Self {
        use crate::enums::Rules;
        let mut options = Self::default();
        let name = match rules {
            Rules::Bb2016 => "BB2016",
            Rules::Bb2020 => "BB2020",
            Rules::Bb2025 => "BB2025",
            Rules::Common => return options,
        };
        options.set(GameOptionEnum::RULESVERSION.get_name(), name);
        options
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.options.insert(key.into(), value.into());
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.options.get(key).map(|s| s.as_str())
    }

    pub fn is_enabled(&self, key: &str) -> bool {
        matches!(self.get(key), Some("true") | Some("1") | Some("yes"))
    }

    pub fn get_int(&self, key: &str) -> Option<i32> {
        self.get(key)?.parse().ok()
    }

    /// Java: `GameOptions.getOptionWithDefault(GameOptionId pOptionId)`.
    ///
    /// Java stores fully materialized `IGameOption` instances in `fOptionById` and
    /// falls back to `fGameOptionFactory.createGameOption(pOptionId)` when the id was
    /// never explicitly added. This `GameOptions` stores raw key/value strings instead
    /// of `IGameOption` objects, so the equivalent here is: build the id's default
    /// `IGameOption` via `GameOptionFactory`, then overlay the stored string value (if
    /// any) on top of it — same net behaviour (stored value wins, default otherwise).
    pub fn get_option_with_default(&self, option_id: GameOptionEnum) -> Box<dyn IGameOption> {
        let factory = GameOptionFactory::new();
        let mut option = factory
            .create_game_option(option_id)
            .expect("every GameOptionId variant has a GameOptionFactory case");
        if let Some(stored) = self.get(option_id.get_name()) {
            option.set_value(stored);
        }
        option
    }

    /// Java: `GameOptions.addOption(IGameOption pOption)` -- store the option, then switch off
    /// the option it is mutually exclusive with (piling on armour/injury only, foul bonus
    /// in/outside a tacklezone). This struct stores each option as its `getValueAsString()`.
    pub fn add_option(&mut self, option: Option<Box<dyn IGameOption>>) {
        let Some(option) = option else { return };
        self.add_option_internal(option.as_ref());
        let exclusive = match GameOptionEnum::for_name(option.get_id()) {
            Some(GameOptionEnum::PILING_ON_ARMOR_ONLY) => Some(GameOptionEnum::PILING_ON_INJURY_ONLY),
            Some(GameOptionEnum::PILING_ON_INJURY_ONLY) => Some(GameOptionEnum::PILING_ON_ARMOR_ONLY),
            Some(GameOptionEnum::FOUL_BONUS) => Some(GameOptionEnum::FOUL_BONUS_OUTSIDE_TACKLEZONE),
            Some(GameOptionEnum::FOUL_BONUS_OUTSIDE_TACKLEZONE) => Some(GameOptionEnum::FOUL_BONUS),
            _ => None,
        };
        // ((GameOptionBoolean) pOption).isEnabled()
        if let Some(other_id) = exclusive {
            if option.get_value_as_string() == "true" {
                let mut other = self.get_option_with_default(other_id);
                if other.get_value_as_string() == "true" {
                    other.set_value("false");
                    self.add_option_internal(other.as_ref());
                }
            }
        }
    }

    /// Java: `addOptionInternal` -- `fOptionById.put(pOption.getId(), pOption)` (the model-change
    /// notification has no observer on this side).
    fn add_option_internal(&mut self, option: &dyn IGameOption) {
        self.options.insert(option.get_id().to_string(), option.get_value_as_string());
    }

    /// Java `getOptions()` filtered by `option.isChanged()` (GameOptionAbstract :34-36: the value
    /// is not the default), as `(id, getValueAsString())`, sorted by id (Java's map order is not
    /// state). Stored ids this engine does not know are left out, as Java creates no option for them.
    pub fn changed_options(&self) -> Vec<(String, String)> {
        let mut keys: Vec<&String> = self.options.keys().collect();
        keys.sort();
        keys.into_iter()
            .filter_map(|k| GameOptionEnum::for_name(k).map(|id| self.get_option_with_default(id)))
            .filter(|o| o.is_changed())
            .map(|o| (o.get_id().to_string(), o.get_value_as_string()))
            .collect()
    }

    /// Java `init(GameOptions other)` (:128-137): each of the other's options re-created by id
    /// with its value as string and added (`addOption`, so mutual exclusions apply). Java walks
    /// a HashMap; here the ids go in sorted order.
    pub fn init(&mut self, other: Option<&GameOptions>) {
        let Some(other) = other else { return };
        let factory = GameOptionFactory::new();
        let mut keys: Vec<&String> = other.options.keys().collect();
        keys.sort();
        for key in keys {
            let Some(id) = GameOptionEnum::for_name(key) else { continue };
            let mut option = factory.create_game_option(id);
            if let Some(o) = option.as_mut() {
                o.set_value(&other.options[key]);
            }
            self.add_option(option);
        }
    }

    /// The rules `Game.initializeRules()` picks from the `rulesVersion` option (`Rules.valueOf`);
    /// `Err` where `valueOf` would throw.
    pub fn rules_version(&self) -> Result<crate::enums::Rules, String> {
        use crate::enums::Rules;
        match self.get(GameOptionEnum::RULESVERSION.get_name()) {
            Some("BB2016") => Ok(Rules::Bb2016),
            Some("BB2020") => Ok(Rules::Bb2020),
            Some("BB2025") => Ok(Rules::Bb2025),
            other => Err(format!("rulesVersion {other:?} is not a game ruleset")),
        }
    }

    /// Java: `GameOptions.toJsonValue()` -- `{"gameOptionArray":[{"gameOptionId","gameOptionValue"}...]}`
    /// (`GameOptionAbstract.toJsonValue`). Java iterates a HashMap, so the array order is not
    /// model state; this one is sorted by id.
    pub fn to_json_value(&self) -> serde_json::Value {
        let mut keys: Vec<&String> = self.options.keys().collect();
        keys.sort();
        let option_array: Vec<serde_json::Value> = keys
            .into_iter()
            .map(|k| serde_json::json!({ "gameOptionId": k, "gameOptionValue": self.options[k] }))
            .collect();
        serde_json::json!({ "gameOptionArray": option_array })
    }

    /// Java: `GameOptions.initFrom(IFactorySource, JsonValue)` + `GameOptionFactory.fromJsonValue`:
    /// an id this engine does not know creates no option (`createGameOption(null)` = null, and
    /// `addOption(null)` is a no-op); a missing `rulesVersion` becomes BB2016.
    /// `Err` where Java would throw.
    pub fn init_from(&mut self, json: &serde_json::Value) -> Result<(), String> {
        let option_array = json
            .get("gameOptionArray")
            .and_then(|v| v.as_array())
            .ok_or("GameOptions.initFrom: gameOptionArray missing")?;
        let factory = GameOptionFactory::new();
        for element in option_array {
            // The id as the loading revision's GameOptionId knows it (an upstream id is unknown
            // to the 3.2.0 jar and dropped there).
            let loading = crate::model::server_revision::loading_revision();
            let id = element.get("gameOptionId").and_then(|v| v.as_str())
                .and_then(|n| GameOptionEnum::for_name_at(n, loading));
            let Some(id) = id else { continue };
            let mut option = factory.create_game_option(id);
            if let Some(opt) = option.as_mut() {
                match element.get("gameOptionValue") {
                    Some(serde_json::Value::String(s)) => opt.set_value(s),
                    None | Some(serde_json::Value::Null) => {
                        return Err(format!("GameOptions.initFrom: null value for {} (not supported)", id.get_name()))
                    }
                    Some(other) => return Err(format!("GameOptions.initFrom: non-string value {other}")),
                }
            }
            self.add_option(option);
        }
        if !self.options.contains_key(GameOptionEnum::RULESVERSION.get_name()) {
            let mut rules = factory.create_game_option(GameOptionEnum::RULESVERSION);
            if let Some(r) = rules.as_mut() {
                r.set_value("BB2016");
            }
            self.add_option(rules);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get() {
        let mut opts = GameOptions::new();
        opts.set("bribes", "true");
        assert_eq!(opts.get("bribes"), Some("true"));
        assert!(opts.is_enabled("bribes"));
        assert!(!opts.is_enabled("missing"));
    }

    #[test]
    fn get_option_with_default_returns_factory_default_when_unset() {
        let opts = GameOptions::new();
        let opt = opts.get_option_with_default(GameOptionEnum::TURNTIME);
        assert_eq!(opt.get_value_as_string(), "240");
    }

    #[test]
    fn get_option_with_default_returns_stored_value_when_set() {
        let mut opts = GameOptions::new();
        opts.set(GameOptionEnum::TURNTIME.get_name(), "120");
        let opt = opts.get_option_with_default(GameOptionEnum::TURNTIME);
        assert_eq!(opt.get_value_as_string(), "120");
    }

    #[test]
    fn get_option_with_default_boolean_uses_default_when_unset() {
        let opts = GameOptions::new();
        let opt = opts.get_option_with_default(GameOptionEnum::TEST_MODE);
        assert_eq!(opt.get_value_as_string(), "false");
    }

    #[test]
    fn serde_round_trip() {
        let mut opts = GameOptions::new();
        opts.set("maxRerolls", "4");
        let json = serde_json::to_string(&opts).unwrap();
        let back: GameOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(opts.get("maxRerolls"), back.get("maxRerolls"));
    }

    #[test]
    fn get_int_parses_valid_integer() {
        let mut opts = GameOptions::new();
        opts.set("maxRerolls", "6");
        assert_eq!(opts.get_int("maxRerolls"), Some(6));
    }

    #[test]
    fn get_int_returns_none_for_missing_key() {
        let opts = GameOptions::new();
        assert_eq!(opts.get_int("nonexistent"), None);
    }

    #[test]
    fn get_int_returns_none_for_non_numeric_value() {
        let mut opts = GameOptions::new();
        opts.set("rulesVersion", "BB2020");
        assert_eq!(opts.get_int("rulesVersion"), None);
    }

    #[test]
    fn is_enabled_false_for_explicit_false_string() {
        let mut opts = GameOptions::new();
        opts.set("extraTime", "false");
        assert!(!opts.is_enabled("extraTime"));
    }

    #[test]
    fn init_from_normalises_values_drops_unknown_ids_and_defaults_rules_version() {
        // Java: GameOptionBoolean.setValue("1") -> true, GameOptionInt "007" -> 7, an unknown id
        // creates no option, no rulesVersion -> BB2016.
        let json = serde_json::json!({ "gameOptionArray": [
            { "gameOptionId": "testMode", "gameOptionValue": "1" },
            { "gameOptionId": "turntime", "gameOptionValue": "007" },
            { "gameOptionId": "someNewerServerOption", "gameOptionValue": "x" },
        ]});
        let mut opts = GameOptions::new();
        opts.init_from(&json).unwrap();
        assert_eq!(opts.get("testMode"), Some("true"));
        assert_eq!(opts.get("turntime"), Some("7"));
        assert_eq!(opts.get("someNewerServerOption"), None);
        assert_eq!(opts.get("rulesVersion"), Some("BB2016"));
        let back = opts.to_json_value();
        assert_eq!(back["gameOptionArray"].as_array().unwrap().len(), 3);
    }

    /// 3.2.0 `GameOptionFactory.fromJsonValue` (`GameOptionFactory.java:406-409`) creates no
    /// option for an id its `GameOptionId` lacks (`timeoutAllowed`, `enableGettingEven`, ... are
    /// upstream), so a FUMBBL game loaded by the 3.2.0 jar does not carry them; a game loaded as of
    /// a revision that has them keeps them. R8.1 2026-12-15: every replay's state hash differed at
    /// sync 1 because Rust kept the four such ids the FUMBBL replays send.
    #[test]
    fn init_from_drops_option_ids_the_loading_revision_does_not_know() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        let json = serde_json::json!({ "gameOptionArray": [
            { "gameOptionId": "rulesVersion", "gameOptionValue": "BB2025" },
            { "gameOptionId": "turntime", "gameOptionValue": "240" },
            { "gameOptionId": "timeoutAllowed", "gameOptionValue": "true" },
            { "gameOptionId": "enableGettingEven", "gameOptionValue": "true" },
            { "gameOptionId": "inducementJosefBugmanMax", "gameOptionValue": "1" },
            { "gameOptionId": "inducementsAllowUnderdogSpending", "gameOptionValue": "true" },
            { "gameOptionId": "grabCancelsSidestepDuringBlitz", "gameOptionValue": "true" },
            { "gameOptionId": "carriedPlayerBouncesFromCarrier", "gameOptionValue": "true" },
            { "gameOptionId": "inducementBretonnianPastriesMax", "gameOptionValue": "5" },
        ]});
        let load = |rev: ServerRevision| {
            let _g = LoadingRevision::set(rev);
            let mut opts = GameOptions::new();
            opts.init_from(&json).unwrap();
            let mut ids: Vec<String> = opts.options.keys().cloned().collect();
            ids.sort();
            ids
        };
        assert_eq!(load(ServerRevision::base()), vec!["rulesVersion", "turntime"]);
        // 0909: every upstream id but Bretonnian Pastries (master 12-05).
        assert_eq!(load(ServerRevision::at("0909").unwrap()).len(), 8);
        assert_eq!(load(ServerRevision::newest()).len(), 9);
    }

    #[test]
    fn add_option_switches_off_the_mutually_exclusive_option() {
        // Java GameOptions.addOption: enabling foulBonus disables foulBonusOutsideTacklezone.
        let json = serde_json::json!({ "gameOptionArray": [
            { "gameOptionId": "foulBonusOutsideTacklezone", "gameOptionValue": "true" },
            { "gameOptionId": "foulBonus", "gameOptionValue": "true" },
            { "gameOptionId": "rulesVersion", "gameOptionValue": "BB2025" },
        ]});
        let mut opts = GameOptions::new();
        opts.init_from(&json).unwrap();
        assert_eq!(opts.get("foulBonus"), Some("true"));
        assert_eq!(opts.get("foulBonusOutsideTacklezone"), Some("false"));
        assert_eq!(opts.get("rulesVersion"), Some("BB2025"));
    }

    #[test]
    fn overwrite_key_returns_new_value() {
        let mut opts = GameOptions::new();
        opts.set("rerolls", "3");
        opts.set("rerolls", "5");
        assert_eq!(opts.get("rerolls"), Some("5"));
    }
}
