/// 1:1 translation of `com.fumbbl.ffb.bb2020.InjuryDescription`.
#[derive(Debug, Clone, Default)]
pub struct InjuryDescription {
    /// Java: playerId
    pub player_id: Option<String>,
    /// Java: playerState (encoded as an integer key in Java)
    pub player_state: Option<i32>,
    /// Java: seriousInjury (encoded as a String key in Java)
    pub serious_injury: Option<String>,
    /// Java: apothecaryTypes (list of ApothecaryType names)
    pub apothecary_types: Vec<String>,
    /// Java: knockoutReserveInducement (§U1.5 BRETONNIAN_PASTRIES n381, 852ed6dec; u14head
    /// mixed/InjuryDescription.java:26) -- the inducement type name offered in the same dialog to
    /// move the Knocked Out player to the Reserves box, None if none is offered.
    pub knockout_reserve_inducement: Option<String>,
}

impl InjuryDescription {
    pub fn new() -> Self { Self::default() }

    pub fn with_all(
        player_id: impl Into<String>,
        player_state: i32,
        serious_injury: Option<String>,
        apothecary_types: Vec<String>,
    ) -> Self {
        Self {
            player_id: Some(player_id.into()),
            player_state: Some(player_state),
            serious_injury,
            apothecary_types,
            knockout_reserve_inducement: None,
        }
    }

    /// Java `InjuryDescription(playerId, playerState, seriousInjury, apothecaryTypes,
    /// knockoutReserveInducement)` (u14head mixed/InjuryDescription.java:42-46).
    pub fn with_knockout_reserve(
        player_id: impl Into<String>,
        player_state: i32,
        serious_injury: Option<String>,
        apothecary_types: Vec<String>,
        knockout_reserve_inducement: Option<String>,
    ) -> Self {
        Self {
            knockout_reserve_inducement,
            ..Self::with_all(player_id, player_state, serious_injury, apothecary_types)
        }
    }

    pub fn get_knockout_reserve_inducement(&self) -> Option<&str> { self.knockout_reserve_inducement.as_deref() }

    pub fn get_player_id(&self) -> Option<&str> { self.player_id.as_deref() }
    pub fn get_player_state(&self) -> Option<i32> { self.player_state }
    pub fn get_serious_injury(&self) -> Option<&str> { self.serious_injury.as_deref() }
    pub fn get_apothecary_types(&self) -> &[String] { &self.apothecary_types }

    /// Java `initFrom(IFactorySource, JsonValue)`. `serious_injury` keeps the `getName()` of the
    /// ruleset's injury (`SeriousInjuryFactory.forName`: unknown -> null); `apothecary_types` the
    /// `ApothecaryType` constant names (`valueOf`: unknown or null -> throws).
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as jj;
        let obj = jj::to_json_object(json)?;
        self.player_id = jj::get_string(obj, "playerId")?;
        self.player_state = jj::get_player_state_id(obj, "playerState")?;
        self.serious_injury = read_serious_injury(rules, obj, "seriousInjury")?;
        if jj::is_defined_in(obj, "apothecaryTypes") {
            self.apothecary_types.extend(read_apothecary_types(obj)?);
        }
        // u14head :88-90: `if (INDUCEMENT_TYPE.isDefinedIn(..)) knockoutReserveInducement = getFrom(..)`.
        if jj::is_defined_in(obj, "inducementType") {
            self.knockout_reserve_inducement = read_inducement_type(rules, obj)?;
        }
        Ok(())
    }

    /// Java `toJsonValue()`.
    pub fn to_json_value(&self) -> serde_json::Value {
        use crate::util::java_json as jj;
        let mut o = serde_json::Map::new();
        o.insert("playerId".into(), jj::string_or_null(self.player_id.as_deref()));
        o.insert("playerState".into(), jj::player_state_or_null(self.player_state));
        o.insert("seriousInjury".into(), jj::string_or_null(self.serious_injury.as_deref()));
        o.insert("apothecaryTypes".into(), jj::string_array(&self.apothecary_types));
        // u14head :74-76: written only when one is offered.
        if let Some(t) = &self.knockout_reserve_inducement {
            o.insert("inducementType".into(), serde_json::Value::from(t.as_str()));
        }
        serde_json::Value::Object(o)
    }
}

/// `(InducementType) INDUCEMENT_TYPE.getFrom(source, json)`: the edition factory's `forName`
/// (unknown -> null), kept as its canonical name.
pub fn read_inducement_type(
    rules: crate::enums::Rules,
    obj: &crate::util::java_json::JsonObject,
) -> Result<Option<String>, String> {
    Ok(crate::util::java_json::get_string(obj, "inducementType")?
        .and_then(|name| crate::factory::inducement_type_factory::for_name_in(rules, &name))
        .map(|t| t.id))
}

/// `(SeriousInjury) JsonEnumWithNameOption(SERIOUS_INJURY..).getFrom`: absent/null -> null, else
/// the ruleset factory's `forName` (exact; unknown -> null), kept as its `getName()`.
pub fn read_serious_injury(
    rules: crate::enums::Rules,
    obj: &crate::util::java_json::JsonObject,
    key: &str,
) -> Result<Option<String>, String> {
    use crate::factory::serious_injury_factory as sif;
    use crate::model::serious_injury::SeriousInjury;
    Ok(crate::util::java_json::get_enum_name(obj, key)?
        .and_then(|name| sif::for_name_in(rules, name))
        .map(|si| si.get_name().to_string()))
}

/// `Arrays.stream(APOTHECARY_TYPES.getFrom(..)).map(ApothecaryType::valueOf)` (the caller checks
/// `isDefinedIn`): a JSON-null array -> `Arrays.stream(null)` NPE, a null element or an unknown
/// name -> `valueOf` throws. Returns the constant names.
pub fn read_apothecary_types(obj: &crate::util::java_json::JsonObject) -> Result<Vec<String>, String> {
    use crate::enums::ApothecaryType;
    crate::util::java_json::get_string_array(obj, "apothecaryTypes")?
        .ok_or("apothecaryTypes: NullPointerException (Arrays.stream(null))")?
        .into_iter()
        .map(|name| {
            let name = name.ok_or("ApothecaryType.valueOf: Name is null")?;
            ApothecaryType::from_name(&name)
                .map(|t| t.name().to_string())
                .ok_or(format!("No enum constant ApothecaryType.{name}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_has_empty_fields() {
        let d = InjuryDescription::new();
        assert!(d.get_player_id().is_none());
        assert!(d.get_apothecary_types().is_empty());
    }

    #[test]
    fn with_all_sets_all_fields() {
        let d = InjuryDescription::with_all("p1", 2, Some("BADLY_HURT".into()), vec!["NORMAL".into()]);
        assert_eq!(d.get_player_id(), Some("p1"));
        assert_eq!(d.get_player_state(), Some(2));
        assert_eq!(d.get_serious_injury(), Some("BADLY_HURT"));
        assert_eq!(d.get_apothecary_types().len(), 1);
    }

    /// u14head DialogUseApothecaryParameterJsonTest.legacyInjuryDescriptionWithoutInducement-
    /// LoadsWithoutPastries / injuryDescriptionWithPastriesSurvivesJsonRoundTrip.
    #[test]
    fn the_knockout_reserve_inducement_is_optional_in_the_json() {
        use crate::enums::Rules;
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        let _loading = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        let reparse = |v: serde_json::Value| serde_json::from_str::<serde_json::Value>(&v.to_string()).unwrap();
        let legacy = InjuryDescription::with_all("player1", 4, None, vec!["WANDERING".into()]).to_json_value();
        assert!(legacy.get("inducementType").is_none());
        let mut loaded = InjuryDescription::new();
        loaded.init_from(Rules::Bb2025, &reparse(legacy)).unwrap();
        assert_eq!(loaded.get_player_id(), Some("player1"));
        assert_eq!(loaded.get_apothecary_types(), ["WANDERING".to_string()]);
        assert_eq!(loaded.get_knockout_reserve_inducement(), None);
        let with = InjuryDescription::with_knockout_reserve("player1", 4, None, vec![], Some("bretonnianPastries".into()));
        let mut loaded = InjuryDescription::new();
        loaded.init_from(Rules::Bb2025, &reparse(with.to_json_value())).unwrap();
        assert!(loaded.get_apothecary_types().is_empty());
        assert_eq!(loaded.get_knockout_reserve_inducement(), Some("bretonnianPastries"));
    }
}
