/// Port of `com.fumbbl.ffb.server.model.DropPlayerContext` and
/// `com.fumbbl.ffb.server.model.SteadyFootingContext`.
use std::sync::Arc;
use ffb_model::enums::ApothecaryMode;
use ffb_model::model::game::Game;
use crate::injury::InjuryResult;
use crate::step::framework::{DeferredCommand, StepParameter};

// ── VictimStateKey ────────────────────────────────────────────────────────────

/// Maps the Java `StepParameterKey` used as `victimStateKey` in `DropPlayerContext`.
/// Only the variants that carry a `PlayerState` value are listed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VictimStateKey {
    OldDefenderState,
    ThrownPlayerState,
    OldPlayerState,
    KickedPlayerState,
}

// ── DropPlayerContext ─────────────────────────────────────────────────────────

/// Port of `com.fumbbl.ffb.server.model.DropPlayerContext`.
///
/// Carries all information needed to decide how a player should be dropped after
/// an injury or pushback (requires armour break, end-turn trigger, apothecary mode, etc.).
/// Consumed by `StepHandleDropPlayerContext`.
#[derive(Debug, Clone)]
pub struct DropPlayerContext {
    /// Java: injuryResult
    pub injury_result: Option<Box<InjuryResult>>,
    /// Java: endTurn
    pub end_turn: bool,
    /// Java: eligibleForSafePairOfHands
    pub eligible_for_safe_pair_of_hands: bool,
    /// Java: requiresArmourBreak
    pub requires_armour_break: bool,
    /// Java: alreadyDropped
    pub already_dropped: bool,
    /// Java: modifiedInjuryEndsTurn
    pub modified_injury_ends_turn: bool,
    /// Java: endTurnWithoutKnockdown
    pub end_turn_without_knockdown: bool,
    /// Java: label — goto-label hint for StepHandleDropPlayerContext
    pub label: Option<String>,
    /// Java: playerId
    pub player_id: Option<String>,
    /// Java: apothecaryMode
    pub apothecary_mode: Option<ApothecaryMode>,
    /// Java: victimStateKey
    pub victim_state_key: Option<VictimStateKey>,
    /// Java: additionalVictimStateKeys
    pub additional_victim_state_keys: Vec<VictimStateKey>,
}

impl Default for DropPlayerContext {
    fn default() -> Self { Self::new() }
}

impl DropPlayerContext {
    pub fn new() -> Self {
        Self {
            injury_result: None,
            end_turn: false,
            eligible_for_safe_pair_of_hands: false,
            requires_armour_break: false,
            already_dropped: false,
            modified_injury_ends_turn: false,
            end_turn_without_knockdown: false,
            label: None,
            player_id: None,
            apothecary_mode: None,
            victim_state_key: None,
            additional_victim_state_keys: Vec::new(),
        }
    }

    /// Mirrors the Java builder shorthand used by most callers:
    /// `DropPlayerContextBuilder.builder().injuryResult(...).playerId(...).apothecaryMode(...).eligibleForSafePairOfHands(true).build()`
    pub fn with_injury(
        injury_result: InjuryResult,
        player_id: String,
        apothecary_mode: ApothecaryMode,
        eligible_for_safe_pair_of_hands: bool,
    ) -> Self {
        Self {
            injury_result: Some(Box::new(injury_result)),
            player_id: Some(player_id),
            apothecary_mode: Some(apothecary_mode),
            eligible_for_safe_pair_of_hands,
            ..Self::new()
        }
    }
}

// ── SteadyFootingContext ──────────────────────────────────────────────────────

/// Port of `com.fumbbl.ffb.server.model.SteadyFootingContext`.
///
/// Holds one of three inner types (mirrors Java's three-constructor pattern):
/// - `DropPlayer` — most common; carries a full `DropPlayerContext`
/// - `InjuryResult` — when only the result (not the drop decision) is needed
/// - `InjuryTypeName` — when only the injury type is available (stored as class name string)
///
/// On a Steady Footing failure the context is forwarded to the next step via
/// `DROP_PLAYER_CONTEXT`, `INJURY_RESULT`, or `INJURY_TYPE` parameters respectively.
/// On success the context is discarded (the fall is cancelled).
#[derive(Clone)]
pub struct SteadyFootingContext {
    /// The wrapped payload (one of three variants).
    pub inner: SteadyFootingInner,
    /// Java: `List<DeferredCommand> deferredCommands` — commands executed when Steady Footing fails.
    /// E.g. `HitPlayerTurnOverCommand`, `DropPlayerCommand`.
    /// `Arc` is used (rather than `Box`) so that `SteadyFootingContext` can remain `Clone`.
    pub deferred_commands: Vec<Arc<dyn DeferredCommand>>,
}

impl std::fmt::Debug for SteadyFootingContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteadyFootingContext")
            .field("inner", &self.inner)
            .field("deferred_commands_count", &self.deferred_commands.len())
            .finish()
    }
}

/// Discriminated payload inside `SteadyFootingContext`.
#[derive(Debug, Clone)]
pub enum SteadyFootingInner {
    DropPlayer(Box<DropPlayerContext>),
    InjuryResult(Box<InjuryResult>),
    /// Java: InjuryTypeServer<?> — stored as class name string (mirrors StepParameter::InjuryTypeName).
    InjuryTypeName(String),
}

impl SteadyFootingContext {
    pub fn from_drop_player(ctx: DropPlayerContext) -> Self {
        Self { inner: SteadyFootingInner::DropPlayer(Box::new(ctx)), deferred_commands: Vec::new() }
    }

    /// Java: `new SteadyFootingContext(dropPlayerContext, deferredCommands)` — drop-player
    /// context with deferred commands (e.g. Animal Savagery's end-turn `StandingUpCommand` /
    /// `AnimalSavageryCancelActionCommand` / `AnimalSavageryControlCommand` chain).
    pub fn from_drop_player_with_commands(ctx: DropPlayerContext, commands: Vec<Arc<dyn DeferredCommand>>) -> Self {
        Self { inner: SteadyFootingInner::DropPlayer(Box::new(ctx)), deferred_commands: commands }
    }

    pub fn from_injury_result(result: InjuryResult) -> Self {
        Self { inner: SteadyFootingInner::InjuryResult(Box::new(result)), deferred_commands: Vec::new() }
    }

    /// Java: `new SteadyFootingContext(injuryResult, commands)` — injury result with deferred commands.
    pub fn from_injury_result_with_commands(result: InjuryResult, commands: Vec<Arc<dyn DeferredCommand>>) -> Self {
        Self { inner: SteadyFootingInner::InjuryResult(Box::new(result)), deferred_commands: commands }
    }

    pub fn from_injury_type_name(name: String) -> Self {
        Self { inner: SteadyFootingInner::InjuryTypeName(name), deferred_commands: Vec::new() }
    }

    /// Executes all deferred commands and returns the resulting parameters.
    /// Java: `context.getDeferredCommands().forEach(cmd -> cmd.execute(step))`
    pub fn execute_deferred_commands(&self, game: &mut Game, rng: &mut ffb_model::util::rng::GameRng) -> Vec<StepParameter> {
        let mut params = Vec::new();
        for cmd in &self.deferred_commands {
            params.extend(cmd.execute(game, rng));
        }
        params
    }

    /// Java: `getApothecaryMode()` — delegates to whichever inner holds the mode.
    pub fn get_apothecary_mode(&self) -> ApothecaryMode {
        match &self.inner {
            SteadyFootingInner::DropPlayer(ctx) => {
                ctx.apothecary_mode.unwrap_or(ApothecaryMode::Attacker)
            }
            SteadyFootingInner::InjuryResult(r) => {
                r.injury_context().get_apothecary_mode()
            }
            SteadyFootingInner::InjuryTypeName(_) => ApothecaryMode::Attacker,
        }
    }

    /// Java: derives `playerId` from whichever inner holds it.
    pub fn get_player_id(&self) -> Option<&str> {
        match &self.inner {
            SteadyFootingInner::DropPlayer(ctx) => ctx.player_id.as_deref(),
            SteadyFootingInner::InjuryResult(r) => r.injury_context().defender_id.as_deref(),
            SteadyFootingInner::InjuryTypeName(_) => None, // resolved from acting player at runtime
        }
    }

    pub fn drop_player_context(&self) -> Option<&DropPlayerContext> {
        match &self.inner {
            SteadyFootingInner::DropPlayer(ctx) => Some(ctx),
            _ => None,
        }
    }

    pub fn injury_result(&self) -> Option<&InjuryResult> {
        match &self.inner {
            SteadyFootingInner::InjuryResult(r) => Some(r),
            _ => None,
        }
    }

    pub fn injury_type_name(&self) -> Option<&str> {
        match &self.inner {
            SteadyFootingInner::InjuryTypeName(n) => Some(n),
            _ => None,
        }
    }
}

// ── JSON (FINISH_BACKLOG R5.4: StepSteadyFooting's STEADY_FOOTING_CONTEXT) ──────────────────────

impl VictimStateKey {
    /// Java `StepParameterKey.name()`.
    pub fn java_name(self) -> &'static str {
        match self {
            VictimStateKey::OldDefenderState => "OLD_DEFENDER_STATE",
            VictimStateKey::ThrownPlayerState => "THROWN_PLAYER_STATE",
            VictimStateKey::OldPlayerState => "OLD_PLAYER_STATE",
            VictimStateKey::KickedPlayerState => "KICKED_PLAYER_STATE",
        }
    }

    /// Java `StepParameterKey.valueOf(name)` restricted to the keys Rust models.
    pub fn from_java_name(name: &str) -> Option<Self> {
        [VictimStateKey::OldDefenderState, VictimStateKey::ThrownPlayerState,
         VictimStateKey::OldPlayerState, VictimStateKey::KickedPlayerState]
            .into_iter().find(|k| k.java_name() == name)
    }
}

impl DropPlayerContext {
    /// Java `DropPlayerContext.toJsonValue` (:179-200).
    pub fn to_json_value(&self, rules: ffb_model::enums::Rules) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("injuryResult".into(),
            self.injury_result.as_ref().map(|r| r.to_json_value(rules)).unwrap_or(serde_json::Value::Null));
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("apothecaryMode".into(), self.apothecary_mode.map(|m| m.name()).into());
        obj.insert("label".into(), crate::step::step_json::opt_label(self.label.as_deref()));
        obj.insert("eligibleForSafePairOfHands".into(), self.eligible_for_safe_pair_of_hands.into());
        obj.insert("requiresArmourBreak".into(), self.requires_armour_break.into());
        obj.insert("alreadyDropped".into(), self.already_dropped.into());
        if let Some(key) = self.victim_state_key {
            obj.insert("stepParameterKey".into(), key.java_name().into());
        }
        obj.insert("modifiedInjuryEndsTurn".into(), self.modified_injury_ends_turn.into());
        obj.insert("endTurnWithoutKnockdown".into(), self.end_turn_without_knockdown.into());
        if !self.additional_victim_state_keys.is_empty() {
            obj.insert("stepParameterKeys".into(), serde_json::Value::Array(
                self.additional_victim_state_keys.iter().map(|k| k.java_name().into()).collect()));
        }
        serde_json::Value::Object(obj)
    }

    /// Java `DropPlayerContext.initFrom` (:149-176).
    pub fn from_json(rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) -> Self {
        let j = crate::step::step_json::JsonIn(obj);
        DropPlayerContext {
            injury_result: obj.get("injuryResult").and_then(|v| InjuryResult::from_json(rules, v)).map(Box::new),
            end_turn: j.bool("endTurn"),
            eligible_for_safe_pair_of_hands: j.bool("eligibleForSafePairOfHands"),
            requires_armour_break: j.bool("requiresArmourBreak"),
            already_dropped: j.bool("alreadyDropped"),
            modified_injury_ends_turn: j.bool("modifiedInjuryEndsTurn"),
            end_turn_without_knockdown: j.bool("endTurnWithoutKnockdown"),
            label: j.opt_label("label"),
            player_id: j.opt_str("playerId"),
            apothecary_mode: j.opt_str("apothecaryMode").and_then(|m| ApothecaryMode::for_name_loaded(&m)),
            victim_state_key: j.opt_str("stepParameterKey").and_then(|k| VictimStateKey::from_java_name(&k)),
            additional_victim_state_keys: j.strings("stepParameterKeys").unwrap_or_default().iter()
                .filter_map(|k| VictimStateKey::from_java_name(k)).collect(),
        }
    }
}

/// Java `DeferredCommandId.getName()` (the enum constant name).
pub fn deferred_command_java_name(id: crate::step::framework::DeferredCommandId) -> &'static str {
    use crate::step::framework::DeferredCommandId as D;
    match id {
        D::AnimalSavageryCancelAction => "ANIMAL_SAVAGERY_CANCEL_ACTION",
        D::AnimalSavageryControl => "ANIMAL_SAVAGERY_CONTROL",
        D::DropPlayer => "DROP_PLAYER",
        D::DropPlayerFromBomb => "DROP_PLAYER_FROM_BOMB",
        D::HitPlayerTurnOver | D::HitPlayer => "HIT_PLAYER",
        D::RightStuff => "RIGHT_STUFF",
        D::StandUp => "STAND_UP",
    }
}

/// A deferred command read back from Java's step JSON whose state the JSON does not carry.
/// Java's `DeferredCommandFactory.forId` builds such a command with its no-arg constructor
/// (all fields null/false); the Rust commands with state (DropPlayer, DropPlayerFromBomb,
/// RightStuff) have no such empty form, so the id is kept and executing it does nothing.
/// R5.4c gap: Java would run the command on its null fields.
pub struct DeferredCommandFromJson(pub crate::step::framework::DeferredCommandId);

impl DeferredCommand for DeferredCommandFromJson {
    fn id(&self) -> crate::step::framework::DeferredCommandId { self.0 }
    fn execute(&self, _game: &mut Game, _rng: &mut ffb_model::util::rng::GameRng) -> Vec<StepParameter> {
        Vec::new()
    }
}

/// Java `DeferredCommandFactory.forName` (`forId` over the no-arg constructors).
pub(crate) fn deferred_command_for_java_name(name: &str) -> Option<Arc<dyn DeferredCommand>> {
    use crate::step::bb2025::command::*;
    use crate::step::framework::DeferredCommandId as D;
    Some(match name {
        "ANIMAL_SAVAGERY_CANCEL_ACTION" => Arc::new(AnimalSavageryCancelActionCommand),
        "ANIMAL_SAVAGERY_CONTROL" => Arc::new(AnimalSavageryControlCommand),
        "HIT_PLAYER" => Arc::new(HitPlayerTurnOverCommand),
        "STAND_UP" => Arc::new(StandingUpCommand),
        "DROP_PLAYER" => Arc::new(DeferredCommandFromJson(D::DropPlayer)),
        "DROP_PLAYER_FROM_BOMB" => Arc::new(DeferredCommandFromJson(D::DropPlayerFromBomb)),
        "RIGHT_STUFF" => Arc::new(DeferredCommandFromJson(D::RightStuff)),
        _ => return None,
    })
}

impl SteadyFootingContext {
    /// Java `SteadyFootingContext.toJsonValue` (:113-128): DEFERRED_COMMANDS (each command's id
    /// name), DROP_PLAYER_CONTEXT / INJURY_RESULT / INJURY_TYPE_SERVER ("injuryType") for
    /// whichever is set.
    pub fn to_json_value(&self, rules: ffb_model::enums::Rules) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("deferredCommands".into(), serde_json::Value::Array(
            self.deferred_commands.iter().map(|c| deferred_command_java_name(c.id()).into()).collect()));
        match &self.inner {
            SteadyFootingInner::DropPlayer(ctx) => {
                obj.insert("dropPlayerContext".into(), ctx.to_json_value(rules));
            }
            SteadyFootingInner::InjuryResult(r) => {
                obj.insert("injuryResult".into(), r.to_json_value(rules));
            }
            SteadyFootingInner::InjuryTypeName(n) => {
                obj.insert("injuryType".into(), crate::step::step_json::injury_type(Some(n)));
            }
        }
        serde_json::Value::Object(obj)
    }

    /// Java `SteadyFootingContext.initFrom` (:90-110). None when the JSON names none of the
    /// three payloads (Rust's context always holds one).
    pub fn from_json(rules: ffb_model::enums::Rules, value: &serde_json::Value) -> Option<Self> {
        let obj = value.as_object()?;
        let deferred_commands = obj.get("deferredCommands").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|c| c.as_str().and_then(deferred_command_for_java_name)).collect())
            .unwrap_or_default();
        let j = crate::step::step_json::JsonIn(obj);
        let inner = if let Some(ctx) = obj.get("dropPlayerContext").and_then(|v| v.as_object()) {
            SteadyFootingInner::DropPlayer(Box::new(DropPlayerContext::from_json(rules, ctx)))
        } else if let Some(r) = obj.get("injuryResult").and_then(|v| InjuryResult::from_json(rules, v)) {
            SteadyFootingInner::InjuryResult(Box::new(r))
        } else {
            SteadyFootingInner::InjuryTypeName(j.injury_type("injuryType")?)
        };
        Some(SteadyFootingContext { inner, deferred_commands })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_player_context_defaults_all_false() {
        let ctx = DropPlayerContext::new();
        assert!(!ctx.end_turn);
        assert!(!ctx.requires_armour_break);
        assert!(!ctx.already_dropped);
        assert!(ctx.player_id.is_none());
    }

    #[test]
    fn drop_player_context_with_injury_sets_fields() {
        let injury = InjuryResult::new(ApothecaryMode::Attacker);
        let ctx = DropPlayerContext::with_injury(injury, "p1".into(), ApothecaryMode::Attacker, true);
        assert_eq!(ctx.player_id.as_deref(), Some("p1"));
        assert_eq!(ctx.apothecary_mode, Some(ApothecaryMode::Attacker));
        assert!(ctx.eligible_for_safe_pair_of_hands);
    }

    #[test]
    fn steady_footing_from_injury_type_name_round_trips() {
        let ctx = SteadyFootingContext::from_injury_type_name("InjuryTypeCrowd".into());
        assert_eq!(ctx.injury_type_name(), Some("InjuryTypeCrowd"));
        assert!(ctx.drop_player_context().is_none());
        assert!(ctx.injury_result().is_none());
    }

    #[test]
    fn steady_footing_from_drop_player_returns_context() {
        let dpc = DropPlayerContext { player_id: Some("p2".into()), ..Default::default() };
        let ctx = SteadyFootingContext::from_drop_player(dpc);
        assert_eq!(ctx.get_player_id(), Some("p2"));
        assert!(ctx.drop_player_context().is_some());
    }
    #[test]
    fn steady_footing_from_drop_player_with_commands_stores_both() {
        let dpc = DropPlayerContext { player_id: Some("p3".into()), ..Default::default() };
        let ctx = SteadyFootingContext::from_drop_player_with_commands(dpc, vec![]);
        assert_eq!(ctx.get_player_id(), Some("p3"));
        assert!(ctx.deferred_commands.is_empty());
    }

    #[test]
    fn steady_footing_from_drop_player_context_stores_context() {
        let ctx_drop = DropPlayerContext::new();
        let sfctx = SteadyFootingContext::from_drop_player(ctx_drop);
        assert!(sfctx.drop_player_context().is_some());
        assert!(sfctx.injury_type_name().is_none());
    }
}
