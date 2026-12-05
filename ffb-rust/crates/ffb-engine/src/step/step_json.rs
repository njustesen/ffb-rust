//! FINISH_BACKLOG R5.4: value conversions for `Step::json_fields`, so each step writes its keys
//! with the values Java's `IServerJsonOption` writes.

use serde_json::Value;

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
}
