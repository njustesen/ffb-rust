//! FINISH_BACKLOG R5.4: value conversions for `Step::json_fields`, so each step writes its keys
//! with the values Java's `IServerJsonOption` writes.

use serde_json::Value;

/// R5.4e `Step::unsaved_json`: a Rust field (any serde value) under `key`.
pub fn unsaved_put<T: serde::Serialize>(obj: &mut serde_json::Map<String, Value>, key: &str, v: &T) {
    if let Ok(value) = serde_json::to_value(v) {
        obj.insert(key.into(), value);
    }
}

/// R5.4e `Step::init_unsaved_json`: the field `unsaved_put` wrote, if it reads back.
pub fn unsaved_get<T: serde::de::DeserializeOwned>(obj: &serde_json::Map<String, Value>, key: &str) -> Option<T> {
    obj.get(key).and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// A goto label as Java writes it: the IStepLabel value, `null` when unset (Rust keeps an unset
/// mandatory label as the empty string).
pub fn label(label: &str) -> Value {
    if label.is_empty() {
        Value::Null
    } else {
        crate::step::generator::sequence::labels::to_java(label).into()
    }
}

/// An optional goto label as Java writes it.
pub fn opt_label(label: Option<&str>) -> Value {
    label.map(self::label).unwrap_or(Value::Null)
}

/// A FieldCoordinate as Java writes it (`[x, y]`), `null` when unset.
pub fn coordinate(c: Option<ffb_model::types::FieldCoordinate>) -> Value {
    c.map(|c| c.to_json_value()).unwrap_or(Value::Null)
}

/// A FieldCoordinate array as Java writes it (`[[x, y], ...]`).
pub fn coordinates(cs: &[ffb_model::types::FieldCoordinate]) -> Value {
    Value::Array(cs.iter().map(|c| c.to_json_value()).collect())
}

/// A FieldCoordinateBounds as Java writes it (FieldCoordinateBounds.toJsonValue :157-162:
/// `{"topLeft": [x, y], "bottomRight": [x, y]}`).
pub fn bounds(b: &ffb_model::types::FieldCoordinateBounds) -> Value {
    serde_json::json!({ "topLeft": b.top_left.to_json_value(), "bottomRight": b.bottom_right.to_json_value() })
}

/// A player id -> FieldCoordinate map as Java writes it (`JsonFieldCoordinateMapOption`).
pub fn coordinate_map(m: &std::collections::HashMap<String, ffb_model::types::FieldCoordinate>) -> Value {
    Value::Object(m.iter().map(|(k, c)| (k.clone(), c.to_json_value())).collect())
}

/// A PlayerState as Java writes it (`getId()`, the int), `null` when unset.
pub fn player_state(s: Option<ffb_model::enums::PlayerState>) -> Value {
    s.map(|s| Value::from(s.0)).unwrap_or(Value::Null)
}

/// A string array (player ids) as Java writes it; `null` when Java's array is null.
pub fn strings(v: Option<&[String]>) -> Value {
    v.map(|v| Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect())).unwrap_or(Value::Null)
}

/// An int array that Java holds as null until it is filled (`JsonIntArrayOption`): Rust's empty
/// vector is written as null.
pub fn ints_or_null(v: &[i32]) -> Value {
    if v.is_empty() { Value::Null } else { Value::Array(v.iter().map(|i| Value::from(*i)).collect()) }
}

/// Each InjuryTypeServer class (`server/injury/injuryType/*.java`) with the `getName()` of the
/// injury type it wraps (`ffb-common/injury/*.java`, `super("name", ...)`).
const INJURY_TYPE_NAMES: &[(&str, &str)] = &[
    ("InjuryTypeBallAndChain", "ballAndChain"), ("InjuryTypeBitten", "bitten"),
    ("InjuryTypeBlock", "block"), ("InjuryTypeBlockProne", "blockProne"),
    ("InjuryTypeBlockProneForSpp", "blockProneForSpp"), ("InjuryTypeBlockStunned", "blockStunned"),
    ("InjuryTypeBlockStunnedForSpp", "blockStunnedForSpp"), ("InjuryTypeBomb", "bomb"),
    ("InjuryTypeBombWithModifier", "bomb"), ("InjuryTypeBombWithModifierForSpp", "bombForSpp"),
    ("InjuryTypeBreatheFire", "breatheFire"), ("InjuryTypeBreatheFireForSpp", "breatheFireForSpp"),
    ("InjuryTypeChainsaw", "chainsaw"), ("InjuryTypeChainsawForSpp", "chainsawForSpp"),
    ("InjuryTypeCrowdPush", "crowdpush"), ("InjuryTypeCrowdPushForSpp", "crowdpushForSpp"),
    ("InjuryTypeDropDodge", "dropDodge"), ("InjuryTypeDropDodgeForSpp", "dropDodgeForSpp"),
    ("InjuryTypeDropGFI", "dropGfi"), ("InjuryTypeDropJump", "dropLeap"),
    ("InjuryTypeEatPlayer", "eatPlayer"), ("InjuryTypeFireball", "fireball"),
    ("InjuryTypeFumbledKtm", "ktmFumbleInjury"), ("InjuryTypeFumbledKtmApoKo", "ktmFumbleApoKoInjury"),
    ("InjuryTypeKTMCrowd", "ktmCrowd"), ("InjuryTypeKTMInjury", "ktmInjury"),
    ("InjuryTypeKegHit", "kegHit"), ("InjuryTypeLightning", "lightning"),
    ("InjuryTypePilingOnArmour", "pilingOnArmor"), ("InjuryTypePilingOnInjury", "pilingOnInjury"),
    ("InjuryTypePilingOnKnockedOut", "pilingOnKnockedOut"),
    ("InjuryTypeProjectileVomit", "projectileVomit"), ("InjuryTypeQuickBite", "quickBite"),
    ("InjuryTypeSabotaged", "sabotaged"), ("InjuryTypeSaboteur", "saboteur"),
    ("InjuryTypeStab", "stab"), ("InjuryTypeStabForSpp", "stabForSpp"),
    ("InjuryTypeTTMHitPlayer", "ttmHitPlayer"), ("InjuryTypeTTMHitPlayerForSpp", "ttmHitPlayerForSpp"),
    ("InjuryTypeTTMLanding", "ttmLanding"), ("InjuryTypeThenIStartedBlastin", "startedBlastin"),
    ("InjuryTypeThrowARock", "throwARock"), ("InjuryTypeThrowARockStalling", "throwARock"),
    ("InjuryTypeTrapDoorFall", "trapdoorFall"), ("InjuryTypeTrapDoorFallForSpp", "trapdoorFallForSpp"),
];

/// An injury type as Java writes it (`INJURY_TYPE_SERVER`, `getName()`), from the server class
/// name Rust keeps; a name with no entry is written as it is, so the comparison shows it.
pub fn injury_type(class: Option<&str>) -> Value {
    match class {
        None => Value::Null,
        Some(c) => INJURY_TYPE_NAMES.iter().find(|(k, _)| *k == c).map(|(_, v)| *v).unwrap_or(c).into(),
    }
}

/// A pass result as Java writes it (`mechanics.PassResult.name()`: FUMBLE, SAVED_FUMBLE,
/// WILDLY_INACCURATE, INACCURATE, ACCURATE), from Rust's `PassOutcome` and the saved-fumble flag.
pub fn pass_result(outcome: Option<ffb_model::enums::PassOutcome>, saved_fumble: bool) -> Value {
    use ffb_model::enums::PassOutcome;
    match outcome {
        None => Value::Null,
        Some(PassOutcome::Fumble) if saved_fumble => "SAVED_FUMBLE".into(),
        Some(PassOutcome::Fumble) => "FUMBLE".into(),
        Some(PassOutcome::WildlyInaccurate) => "WILDLY_INACCURATE".into(),
        Some(PassOutcome::Inaccurate) => "INACCURATE".into(),
        Some(PassOutcome::Complete) => "ACCURATE".into(),
        Some(other) => other.name().into(),
    }
}

/// A Skill as Java writes it (`JsonEnumWithNameOption`: the edition's `getName()`), `null` when
/// unset.
pub fn skill(rules: ffb_model::enums::Rules, s: Option<ffb_model::enums::SkillId>) -> Value {
    s.and_then(|s| ffb_model::factory::skill_factory::SkillFactory::name_in(rules, s))
        .map(Value::from).unwrap_or(Value::Null)
}

// ── Reading Java's JSON back (Java `initFrom`, FINISH_BACKLOG R5.4c) ───────────────────────────

/// Read access to one step's Java JSON object, each getter the inverse of the writer above. A
/// missing key or a null reads as the type's empty value (Java's field after `initFrom` of a
/// null: null / false / 0), so a step's `init_json_fields` can assign every field it writes.
pub struct JsonIn<'a>(pub &'a serde_json::Map<String, Value>);

impl<'a> JsonIn<'a> {
    pub fn has(&self, key: &str) -> bool {
        self.0.get(key).map(|v| !v.is_null()).unwrap_or(false)
    }
    /// A goto label (IStepLabel value -> Rust label); "" when null.
    pub fn label(&self, key: &str) -> String {
        self.opt_label(key).unwrap_or_default()
    }
    pub fn opt_label(&self, key: &str) -> Option<String> {
        self.0.get(key).and_then(Value::as_str).map(crate::step::generator::sequence::labels::from_java)
    }
    pub fn opt_str(&self, key: &str) -> Option<String> {
        self.0.get(key).and_then(Value::as_str).map(str::to_string)
    }
    pub fn bool(&self, key: &str) -> bool {
        self.opt_bool(key).unwrap_or(false)
    }
    /// A Java `Boolean` (absent or null = None).
    pub fn opt_bool(&self, key: &str) -> Option<bool> {
        self.0.get(key).and_then(Value::as_bool)
    }
    pub fn i32(&self, key: &str) -> i32 {
        self.opt_i32(key).unwrap_or(0)
    }
    pub fn opt_i32(&self, key: &str) -> Option<i32> {
        self.0.get(key).and_then(Value::as_i64).map(|v| v as i32)
    }
    pub fn coordinate(&self, key: &str) -> Option<ffb_model::types::FieldCoordinate> {
        self.0.get(key).and_then(coordinate_from)
    }
    pub fn coordinates(&self, key: &str) -> Vec<ffb_model::types::FieldCoordinate> {
        self.0.get(key).and_then(Value::as_array)
            .map(|a| a.iter().filter_map(coordinate_from).collect()).unwrap_or_default()
    }
    pub fn player_state(&self, key: &str) -> Option<ffb_model::enums::PlayerState> {
        self.0.get(key).and_then(Value::as_u64).map(|v| ffb_model::enums::PlayerState(v as u32))
    }
    /// A string array; None when Java's array is null.
    pub fn strings(&self, key: &str) -> Option<Vec<String>> {
        self.0.get(key).and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
    }
    pub fn ints(&self, key: &str) -> Vec<i32> {
        self.0.get(key).and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_i64().map(|i| i as i32)).collect()).unwrap_or_default()
    }
    /// A skill under the edition's name (`SkillFactory`), None when null or unknown.
    pub fn skill(&self, rules: ffb_model::enums::Rules, key: &str) -> Option<ffb_model::enums::SkillId> {
        let name = self.0.get(key).and_then(Value::as_str)?;
        ffb_model::factory::skill_factory::SkillFactory::for_name_in(rules, name)
    }
    /// The injury-type server class name of a Java `getName()` (inverse of `injury_type`).
    pub fn injury_type(&self, key: &str) -> Option<String> {
        let name = self.0.get(key).and_then(Value::as_str)?;
        Some(INJURY_TYPE_NAMES.iter().find(|(_, v)| *v == name).map(|(k, _)| k.to_string())
            .unwrap_or_else(|| name.to_string()))
    }
    /// The three AbstractStepWithReRoll keys in the engine's spellings
    /// (`re_rolled_actions::engine_name`, `re_roll_sources::engine_name`). A constant the loading
    /// revision's `ReRolledActions` / `ReRollSources` does not have yet reads as null, as the
    /// factories of that jar give (3.2.0 AbstractStepWithReRoll.initFrom :144-152 over
    /// ReRolledActionFactory / ReRollSourceFactory.forName).
    pub fn re_roll(&self) -> (Option<String>, Option<String>, Option<String>) {
        use ffb_model::model::{re_roll_sources, re_rolled_actions};
        let loading = ffb_model::model::server_revision::loading_revision();
        let action = self.opt_str("reRolledAction")
            .filter(|a| re_rolled_actions::is_known_at(a, loading))
            .map(|a| re_rolled_actions::engine_name(&a).map(str::to_string).unwrap_or(a));
        let source = self.opt_str("reRollSource")
            .filter(|s| !re_roll_sources::is_upstream_source(s)
                || loading.is_on(ffb_model::model::server_revision::sw::EXPLICIT_TEAM_RE_ROLL_SOURCES))
            .map(|s| re_roll_sources::engine_name(&s));
        (action, source, self.opt_str("playerIdSingleUseReRoll"))
    }
}

fn coordinate_from(v: &Value) -> Option<ffb_model::types::FieldCoordinate> {
    let a = v.as_array()?;
    Some(ffb_model::types::FieldCoordinate::new(a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_java_values_and_unset_is_null() {
        assert_eq!(label("END_SELECTING"), Value::from("endSelecting"));
        assert_eq!(label(""), Value::Null);
        assert_eq!(opt_label(None), Value::Null);
        assert_eq!(opt_label(Some("RETRY_DODGE")), Value::from("dodgeAgain"));
    }

    /// `AbstractStepWithReRoll.initFrom` (:147-148) reads the re-rolled action and the re-roll
    /// source through the loading jar's factories: 3.2.0 `ReRolledActions.java:53-54` has no
    /// "Squig Rage" (§U1.5 SQUIG_RAGE) and `ReRollSources.java` no "Drive Bonus ReRoll" (§U1.5
    /// EXPLICIT_TEAM_RE_ROLL_SOURCES), so a step resumed by the 3.2.0 jar has neither.
    #[test]
    fn upstream_re_rolled_actions_and_sources_are_unknown_to_an_older_loading_revision() {
        use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};
        let json = serde_json::json!({"reRolledAction": "Squig Rage", "reRollSource": "Drive Bonus ReRoll",
                                      "playerIdSingleUseReRoll": null});
        let obj = json.as_object().unwrap();
        assert_eq!(JsonIn(obj).re_roll(), (None, None, None));
        let known = serde_json::json!({"reRolledAction": "Bloodlust", "reRollSource": "Team ReRoll"});
        assert_eq!(JsonIn(known.as_object().unwrap()).re_roll(), (Some("BLOOD_LUST".into()), Some("TRR".into()), None));
        let _head = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        assert_eq!(JsonIn(obj).re_roll(), (Some("SQUIG_RAGE".into()), Some("Drive Bonus ReRoll".into()), None));
    }
}
