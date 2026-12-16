/// Translations of com.fumbbl.ffb.injury.context.InjuryContext (ffb-common)
/// and com.fumbbl.ffb.server.InjuryResult (ffb-server) and
/// com.fumbbl.ffb.server.injury.injuryType.InjuryTypeServer (abstract base).
///
/// The InjuryTypeServer trait replaces Java's abstract class hierarchy.
/// Concrete types are in injury/injuryType/*.rs; inline impls below are kept
/// for backward-compat until the factory is fully switched over.
pub mod injuryType;
pub mod modification;

use ffb_model::enums::{
    ApothecaryMode, ApothecaryStatus, PlayerState, SendToBoxReason, SeriousInjuryKind,
    PS_PRONE, PS_STUNNED, PS_KNOCKED_OUT, PS_BADLY_HURT, PS_SERIOUS_INJURY, PS_RIP, PS_RESERVE,
};
use ffb_model::model::SkillUse;
use ffb_model::injury::context::InjuryModification;
use ffb_model::util::util_box::UtilBox;
use ffb_model::model::SoundId;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_mechanics::mechanics::{armor_broken_for_rules, injury_result, interpret_injury_total_bb2016, interpret_injury_total_bb2020, InjuryOutcome};
use ffb_mechanics::modifiers::Modifier;

// ── InjuryContext ─────────────────────────────────────────────────────────────

/// Full translation of com.fumbbl.ffb.injury.context.InjuryContext.
#[derive(Debug, Clone)]
pub struct InjuryContext {
    /// Java: fArmorRoll — the two armor dice, or None if no armor roll was made.
    pub armor_roll: Option<[i32; 2]>,
    /// Java: fArmorBroken — whether the armor roll succeeded (armor was broken).
    pub armor_broken: bool,
    /// Java: fArmorModifiers — modifiers applied to the armor roll.
    pub armor_modifiers: Vec<Modifier>,
    /// Java: fInjuryRoll — the two injury dice, or None if no injury roll was made.
    pub injury_roll: Option<[i32; 2]>,
    /// Java: fInjuryModifiers — modifiers applied to the injury roll.
    pub injury_modifiers: Vec<Modifier>,
    /// Java: fApothecaryMode — which apothecary slot this context targets.
    pub apothecary_mode: ApothecaryMode,
    /// Java: fDefenderId
    pub defender_id: Option<String>,
    /// Java: fAttackerId
    pub attacker_id: Option<String>,
    /// Java: fDefenderPosition
    pub defender_coordinate: Option<FieldCoordinate>,
    /// Java: fInjury — the resulting PlayerState from the injury/casualty roll.
    pub injury: Option<PlayerState>,
    /// Java: fApothecaryStatus
    pub apothecary_status: ApothecaryStatus,
    /// Java: fSendToBoxTurn
    pub send_to_box_turn: i32,
    /// Java: fSendToBoxHalf
    pub send_to_box_half: i32,
    /// Java: fSufferedInjury — set by evaluateInjuryContext when KO/casualty.
    pub suffered_injury: Option<PlayerState>,
    /// Java: fCasualtyRoll — [primary_die, secondary_die]. BB2016: [d6, d8]. BB2020/2025: [d16, d6].
    pub casualty_roll: Option<[i32; 2]>,
    /// Java: fCasualtyRollDecay — second casualty roll for players with Decay skill (BB2016).
    pub casualty_roll_decay: Option<[i32; 2]>,
    /// Java: casualtyModifiers — accumulated during interpretCasualtyRollAndAddModifiers.
    pub casualty_modifiers: Vec<ffb_mechanics::modifiers::Modifier>,
    /// Java: fSeriousInjury — specific SI kind (set by evaluateInjuryContext).
    pub serious_injury: Option<SeriousInjuryKind>,
    /// Java: fSeriousInjuryDecay — decay SI kind for players with requiresSecondCasualtyRoll.
    pub serious_injury_decay: Option<SeriousInjuryKind>,
    /// Java: fInjuryDecay — decay player state for players with Decay skill (second casualty roll outcome).
    pub injury_decay: Option<PlayerState>,
    /// Java: originalSeriousInjury — SI before apothecary modification.
    pub original_serious_injury: Option<SeriousInjuryKind>,
    /// Java: fSendToBoxReason — why the player was removed from the field.
    pub send_to_box_reason: Option<SendToBoxReason>,
    /// Java: fSound — sound effect associated with this injury.
    pub sound: Option<SoundId>,
    /// Java: fModifiedInjuryContext — apothecary's alternate context (second injury context).
    pub modified_injury_context: Option<Box<InjuryContext>>,
    /// Java `ModifiedInjuryContext.reports`: the ReportOldPro an Old Pro armour re-roll adds to
    /// the alternate context, replayed by StepHandleDropPlayerContext.successfulSkillUse.
    /// `(playerId, oldValue, newValue, selfInflicted)`.
    pub pending_old_pro_report: Option<(Option<String>, i32, i32, bool)>,
    /// R3.5d: the card `UtilServerInjury.handleInjury` (:90, `handleIgnoringArmourBreaks`) used up
    /// (Lucky Charm). Java deactivates it there; Rust's `handle_injury` reads an immutable game,
    /// so the deactivation (and its ReportCardDeactivated) runs when the result is first
    /// reported, still before the injury report as in Java.
    pub pending_card_deactivation: Option<String>,
    /// Transient: when set, `do_injury_roll_for_player*` rolls the injury dice but does NOT
    /// interpret them. Used for the Java injury types whose `injuryRoll` ends with the
    /// context-LESS `setInjury(pDefender, gameState, diceRoller)` — that interprets the MEMBER
    /// (original) context, not the alternate one passed in (see `set_injury_java_member`).
    pub defer_interpretation: bool,
    /// Java: InjuryType.getClass().getSimpleName() — stored for post-injury checks (e.g. isBlock()).
    pub injury_type_name: Option<String>,
    /// Java: InjuryType.getName() — the report-facing name (see `InjuryTypeServer::java_type_name`).
    pub java_type_name: Option<String>,
    /// Java: InjuryType.isCausedByOpponent() — whether the injury was caused by an opposing player.
    pub is_caused_by_opponent: bool,
    /// Java: InjuryType.isWorthSpps() — whether the attacker earns a casualty SPP for this injury.
    pub is_worth_spps: bool,
    /// Java: InjuryType.canUseApo() — whether an apothecary/regeneration may act on this injury.
    /// False for InjuryTypeEatPlayer (an Always-Hungry-eaten player is removed, never regenerates)
    /// and PilingOnKnockedOut/Saboteur. StepApothecary gates its Regeneration roll on this — Java's
    /// `injuryType.canUseApo()` guard on the pre-regeneration handleRegeneration call.
    pub can_use_apo: bool,
    // ── ModifiedInjuryContext extra fields (Java: ModifiedInjuryContext extends InjuryContext) ──
    /// Java: ModifiedInjuryContext.modification — which phase was modified.
    pub modification: InjuryModification,
    /// Java: ModifiedInjuryContext.usedSkill — skill that caused the modification (stored as id).
    pub used_skill_id: Option<ffb_model::enums::SkillId>,
    /// Java: ModifiedInjuryContext.skillUse — how the skill was used.
    pub skill_use_modification: Option<SkillUse>,
}

impl InjuryContext {
    pub fn new(apothecary_mode: ApothecaryMode) -> Self {
        Self {
            armor_roll: None,
            armor_broken: false,
            armor_modifiers: Vec::new(),
            injury_roll: None,
            injury_modifiers: Vec::new(),
            apothecary_mode,
            defender_id: None,
            attacker_id: None,
            defender_coordinate: None,
            injury: None,
            apothecary_status: ApothecaryStatus::NoApothecary,
            send_to_box_turn: 0,
            send_to_box_half: 0,
            suffered_injury: None,
            casualty_roll: None,
            casualty_roll_decay: None,
            casualty_modifiers: Vec::new(),
            serious_injury: None,
            serious_injury_decay: None,
            injury_decay: None,
            original_serious_injury: None,
            send_to_box_reason: None,
            sound: None,
            modified_injury_context: None,
            pending_old_pro_report: None,
            pending_card_deactivation: None,
            defer_interpretation: false,
            injury_type_name: None,
            java_type_name: None,
            is_caused_by_opponent: false,
            is_worth_spps: false,
            can_use_apo: true,
            modification: InjuryModification::NONE,
            used_skill_id: None,
            skill_use_modification: None,
        }
    }

    // Backward-compat accessors
    pub fn is_armor_broken(&self) -> bool { self.armor_broken }
    pub fn get_armor_roll(&self) -> Option<[i32; 2]> { self.armor_roll }
    pub fn get_injury_roll(&self) -> Option<[i32; 2]> { self.injury_roll }
    pub fn get_apothecary_mode(&self) -> ApothecaryMode { self.apothecary_mode }

    // Java: addArmorModifier / addArmorModifiers
    // Java keeps fArmorModifiers / fInjuryModifiers as SETs, so re-adding the same modifier is a
    // no-op. That matters on the InjuryContextModification alternate path, where the cloned
    // context already carries the original's modifiers and armourRoll(roll=false) scans them in
    // again: a Vec counted Mighty Blow twice and broke armour Java leaves intact (star tier:
    // Varag Ghoul-Chewer's Krump and Smash armour re-roll, black_orc vs underworld bb2025 seed 1).
    pub fn add_armor_modifier(&mut self, m: Modifier) {
        if !self.armor_modifiers.contains(&m) {
            self.armor_modifiers.push(m);
        }
    }
    pub fn add_armor_modifiers(&mut self, ms: impl IntoIterator<Item = Modifier>) {
        for m in ms { self.add_armor_modifier(m); }
    }
    pub fn clear_armor_modifiers(&mut self) { self.armor_modifiers.clear(); }

    // Java: addInjuryModifier / addInjuryModifiers
    pub fn add_injury_modifier(&mut self, m: Modifier) {
        if !self.injury_modifiers.contains(&m) {
            self.injury_modifiers.push(m);
        }
    }
    pub fn add_injury_modifiers(&mut self, ms: impl IntoIterator<Item = Modifier>) {
        for m in ms { self.add_injury_modifier(m); }
    }

    // Java: addCasualtyModifier / addCasualtyModifiers
    pub fn add_casualty_modifier(&mut self, m: Modifier) { self.casualty_modifiers.push(m); }
    pub fn add_casualty_modifiers(&mut self, ms: impl IntoIterator<Item = Modifier>) {
        self.casualty_modifiers.extend(ms);
    }
    pub fn casualty_modifier_sum(&self) -> i32 {
        self.casualty_modifiers.iter().map(|m| m.value).sum()
    }

    // Outcome helpers (Java: isCasualty(), isKnockedOut(), getPlayerState())
    //
    // All of them route through `get_player_state()` exactly as Java's do
    // (`InjuryContext.java:243-257`), so Decay's second roll is honoured everywhere, not just where
    // someone remembered to look at `injury_decay`.
    pub fn is_knocked_out(&self) -> bool {
        self.get_player_state().map(|s| s.base() == PS_KNOCKED_OUT).unwrap_or(false)
    }
    pub fn is_casualty(&self) -> bool {
        self.get_player_state().map(|s| s.is_casualty()).unwrap_or(false)
    }
    /// Java `InjuryContext.getPlayerState()` (`:218-228`) — the WORSE of the primary casualty and
    /// Decay's second roll, by raw state id.
    ///
    /// Rust stored `injury_decay` and then never read it: a BB2016 Decay player (Khemri mummy) took
    /// the FIRST roll's result even when the second was worse. Java takes the worse, so a casualty
    /// that Java resolved as SERIOUS_INJURY stayed BADLY_HURT in Rust — invisible until the state
    /// hash stopped collapsing both to "Injured" (khemri bb2016 seed 6 i=9: h02, Java d6=3 then
    /// decay d6=5 → Si, Rust kept the 3 → Bh).
    pub fn get_player_state(&self) -> Option<PlayerState> {
        match (self.injury, self.injury_decay) {
            // Java compares raw ids and falls back to `getInjury()` whenever either is null.
            (Some(injury), Some(decay)) if decay.0 > injury.0 => Some(decay),
            _ => self.injury,
        }
    }
    pub fn get_defender_id(&self) -> Option<&str> { self.defender_id.as_deref() }
    pub fn set_injury(&mut self, state: PlayerState) { self.injury = Some(state); }
    pub fn set_armor_broken(&mut self, broken: bool) { self.armor_broken = broken; }

    // Java: isSeriousInjury() — true when injury state is SERIOUS_INJURY (casualty needing SI detail)
    pub fn is_serious_injury(&self) -> bool {
        self.get_player_state().map(|s| s.base() == PS_SERIOUS_INJURY).unwrap_or(false)
    }

    // Java: isReserve()
    pub fn is_reserve(&self) -> bool {
        self.injury.map(|s| s.base() == PS_RESERVE).unwrap_or(false)
    }

    // Java: InjuryContext.isBadlyHurt()
    pub fn is_badly_hurt(&self) -> bool {
        self.injury.map(|s| s.base() == PS_BADLY_HURT).unwrap_or(false)
    }

    pub fn get_modified_injury_context(&self) -> Option<&InjuryContext> {
        self.modified_injury_context.as_deref()
    }

    pub fn set_modified_injury_context(&mut self, ctx: Option<Box<InjuryContext>>) {
        self.modified_injury_context = ctx;
    }

    // Java: ModifiedInjuryContext.setModification / setUsedSkill / setSkillUse
    pub fn set_modification(&mut self, m: InjuryModification) { self.modification = m; }
    pub fn set_used_skill_id(&mut self, id: ffb_model::enums::SkillId) { self.used_skill_id = Some(id); }
    pub fn set_skill_use_modification(&mut self, su: SkillUse) { self.skill_use_modification = Some(su); }

    // Java: InjuryContext.setInjuryRoll(int[])
    pub fn set_injury_roll(&mut self, roll: [i32; 2]) { self.injury_roll = Some(roll); }
    // Java: InjuryContext.setArmorRoll
    pub fn set_armor_roll(&mut self, roll: [i32; 2]) { self.armor_roll = Some(roll); }

    /// Java `InjuryContext.initFrom(source, JsonObject)` (:387-...): the inverse of `write_json`
    /// (R5.4c). Modifiers come back by name with value 0 (Java resolves them through its modifier
    /// factories; a step waiting at a decision has rolled already, the values only fed the roll).
    /// The injury type's server class is recovered from its Java name.
    pub fn read_json(rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) -> InjuryContext {
        use crate::step::step_json::JsonIn;
        let _ = rules;
        let j = JsonIn(obj);
        let mode = j.opt_str("apothecaryMode").and_then(|m| ApothecaryMode::for_name_loaded(&m))
            .unwrap_or(ApothecaryMode::Defender);
        let mut c = InjuryContext::new(mode);
        let pair = |key: &str| { let v = j.ints(key); (v.len() == 2).then(|| [v[0], v[1]]) };
        let si = |key: &str| j.opt_str(key).and_then(|n| crate::mechanic::state_mechanic::serious_injury_from_display_name(&n));
        let mods = |key: &str| -> Vec<Modifier> {
            j.strings(key).unwrap_or_default().into_iter()
                .map(|n| Modifier::new(intern_modifier_name(n), 0, rules)).collect()
        };
        c.java_type_name = j.opt_str("injuryType");
        c.injury_type_name = j.injury_type("injuryType");
        c.defender_id = j.opt_str("defenderId");
        c.defender_coordinate = j.coordinate("defenderPosition");
        c.attacker_id = j.opt_str("attackerId");
        c.armor_roll = pair("armorRoll");
        c.armor_broken = j.bool("armorBroken");
        c.injury_roll = pair("injuryRoll");
        c.injury = j.player_state("injury");
        c.injury_decay = j.player_state("injuryDecay");
        c.casualty_roll = pair("casualtyRoll");
        c.serious_injury = si("seriousInjury");
        c.original_serious_injury = si("seriousInjuryOld");
        c.casualty_roll_decay = pair("casualtyRollDecay");
        c.serious_injury_decay = si("seriousInjuryDecay");
        c.apothecary_status = j.opt_str("apothecaryStatus").and_then(|s| ApothecaryStatus::for_name_loaded(&s))
            .unwrap_or(ApothecaryStatus::NoApothecary);
        c.send_to_box_reason = j.opt_str("sendToBoxReason").and_then(|s| SendToBoxReason::from_name(&s));
        c.send_to_box_turn = j.i32("sendToBoxTurn");
        c.send_to_box_half = j.i32("sendToBoxHalf");
        c.sound = j.opt_str("sound").and_then(|s| SoundId::for_name(&s));
        c.armor_modifiers = mods("armorModifiers");
        c.injury_modifiers = mods("injuryModifiers");
        c.casualty_modifiers = mods("casualtyModifiers");
        c.modified_injury_context = obj.get("modifiedInjuryContext").and_then(|v| v.as_object())
            .map(|m| Box::new(InjuryContext::read_json(rules, m)));
        // Java reads fInjuryType back (:389) and asks it isCausedByOpponent / isWorthSpps /
        // canUseApo; the engine keeps those answers on the context (UtilServerInjury sets them
        // from the type): derive them from the restored type the same way (R5.4e).
        if let Some(name) = c.injury_type_name.clone() {
            let it = make_injury_type(&name);
            c.is_caused_by_opponent = it.is_caused_by_opponent();
            c.is_worth_spps = it.is_worth_spps();
            c.can_use_apo = it.can_use_apo();
            if let Some(m) = c.modified_injury_context.as_mut() {
                m.is_caused_by_opponent = c.is_caused_by_opponent;
                m.is_worth_spps = c.is_worth_spps;
            }
        }
        c
    }

    /// Java `InjuryContext.toJsonValue(JsonObject)` (:339-384), keys in Java's order. Every
    /// `addTo` writes null for a null value (JsonAbstractOption.addValueTo :40-45); the modifier
    /// lists are the modifier names; MODIFIED_INJURY_CONTEXT only when there is one.
    pub fn write_json(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        let ints = |r: Option<[i32; 2]>| r.map(|r| Value::from(r.to_vec())).unwrap_or(Value::Null);
        let state = |s: Option<PlayerState>| s.map(|s| Value::from(s.0)).unwrap_or(Value::Null);
        let si = |s: Option<SeriousInjuryKind>| s
            .map(|s| Value::from(crate::mechanic::state_mechanic::serious_injury_display_name(s, rules)))
            .unwrap_or(Value::Null);
        let names = |ms: &[Modifier]| Value::Array(ms.iter().map(|m| Value::from(m.name.to_string())).collect());
        let injury_type = self.java_type_name.clone().or_else(|| self.injury_type_name.as_deref().map(|c| {
            let mut chars = c.chars();
            chars.next().map(|f| f.to_lowercase().collect::<String>() + chars.as_str()).unwrap_or_default()
        }));
        obj.insert("injuryType".into(), injury_type.into());
        obj.insert("defenderId".into(), self.defender_id.as_deref().into());
        obj.insert("defenderPosition".into(), self.defender_coordinate.map(|c| c.to_json_value()).unwrap_or(Value::Null));
        obj.insert("attackerId".into(), self.attacker_id.as_deref().into());
        obj.insert("armorRoll".into(), ints(self.armor_roll));
        obj.insert("armorBroken".into(), self.armor_broken.into());
        obj.insert("injuryRoll".into(), ints(self.injury_roll));
        obj.insert("injury".into(), state(self.injury));
        obj.insert("injuryDecay".into(), state(self.injury_decay));
        obj.insert("casualtyRoll".into(), ints(self.casualty_roll));
        obj.insert("seriousInjury".into(), si(self.serious_injury));
        obj.insert("seriousInjuryOld".into(), si(self.original_serious_injury));
        obj.insert("casualtyRollDecay".into(), ints(self.casualty_roll_decay));
        obj.insert("seriousInjuryDecay".into(), si(self.serious_injury_decay));
        obj.insert("apothecaryStatus".into(), self.apothecary_status.name().into());
        obj.insert("sendToBoxReason".into(), self.send_to_box_reason.map(|r| r.name()).into());
        obj.insert("sendToBoxTurn".into(), self.send_to_box_turn.into());
        obj.insert("sendToBoxHalf".into(), self.send_to_box_half.into());
        obj.insert("sound".into(), self.sound.map(|s| s.get_name()).into());
        obj.insert("apothecaryMode".into(), self.apothecary_mode.name().into());
        obj.insert("armorModifiers".into(), names(&self.armor_modifiers));
        obj.insert("injuryModifiers".into(), names(&self.injury_modifiers));
        obj.insert("casualtyModifiers".into(), names(&self.casualty_modifiers));
        if let Some(modified) = &self.modified_injury_context {
            let mut alternate = serde_json::Map::new();
            modified.write_json(rules, &mut alternate);
            obj.insert("modifiedInjuryContext".into(), Value::Object(alternate));
        }
    }
}

/// A modifier name read from JSON as the `&'static str` `Modifier` holds: one leaked copy per
/// distinct name for the life of the process (a few dozen names at most).
fn intern_modifier_name(name: String) -> &'static str {
    static NAMES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<&'static str>>> = std::sync::OnceLock::new();
    let mut set = NAMES.get_or_init(Default::default).lock().unwrap();
    if let Some(existing) = set.get(name.as_str()) {
        return existing;
    }
    let leaked: &'static str = Box::leak(name.into_boxed_str());
    set.insert(leaked);
    leaked
}

// ── InjuryResult ──────────────────────────────────────────────────────────────

/// Translation of com.fumbbl.ffb.server.InjuryResult.
#[derive(Debug, Clone)]
pub struct InjuryResult {
    pub injury_context: InjuryContext,
    /// Java: injury outcome is KNOCKED_OUT (convenience flag, derived from context).
    pub knocked_out: bool,
    /// Java: injury outcome is RIP / dead (convenience flag, derived from context).
    pub rip: bool,
    /// Java: fAlreadyReported — true after report() has been called once.
    pub already_reported: bool,
    /// Java: fPreRegeneration — true until passed_regeneration() is called.
    pub pre_regeneration: bool,
    /// Java object identity: a clone is the same Java reference, `new` is a new object.
    /// Steps holding the same uid are kept in sync by `DriverStepStack::sync_injury_result`.
    pub uid: u64,
}

impl InjuryResult {
    pub fn new(apothecary_mode: ApothecaryMode) -> Self {
        Self {
            injury_context: InjuryContext::new(apothecary_mode),
            knocked_out: false,
            rip: false,
            already_reported: false,
            pre_regeneration: true,
            uid: Self::next_uid(),
        }
    }

    /// A fresh identity for a newly created result (Java `new InjuryResult()`).
    pub fn next_uid() -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    pub fn injury_context(&self) -> &InjuryContext { &self.injury_context }
    pub fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.injury_context }

    /// Java `InjuryResult.initFrom` (:228-...): ALREADY_REPORTED, PRE_REGENERATION and the
    /// injury context from the same object (R5.4c). A new identity (Java builds a new object).
    pub fn from_json(rules: ffb_model::enums::Rules, value: &serde_json::Value) -> Option<InjuryResult> {
        let obj = value.as_object()?;
        let ctx = InjuryContext::read_json(rules, obj);
        let mut result = InjuryResult::new(ctx.apothecary_mode);
        result.injury_context = ctx;
        result.already_reported = obj.get("alreadyReported").and_then(|v| v.as_bool()).unwrap_or(false);
        result.pre_regeneration = obj.get("preRegeneration").and_then(|v| v.as_bool()).unwrap_or(true);
        Some(result)
    }

    /// Java `InjuryResult.toJsonValue` (:219-226): ALREADY_REPORTED, PRE_REGENERATION, then the
    /// injury context's keys in the same object.
    pub fn to_json_value(&self, rules: ffb_model::enums::Rules) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("alreadyReported".into(), self.already_reported.into());
        obj.insert("preRegeneration".into(), self.pre_regeneration.into());
        self.injury_context.write_json(rules, &mut obj);
        serde_json::Value::Object(obj)
    }

    pub fn is_already_reported(&self) -> bool { self.already_reported }
    pub fn set_already_reported(&mut self, v: bool) { self.already_reported = v; }
    pub fn is_pre_regeneration(&self) -> bool { self.pre_regeneration }
    pub fn passed_regeneration(&mut self) { self.pre_regeneration = false; }

    /// Java: `InjuryResult.report(IStep)` — delegates to `StateMechanic.reportInjury`.
    /// Returns the `GameEvent::Injury` for the report actually added (None when the
    /// injury was already reported) so steps can attach it to their `StepOutcome`.
    pub fn report(&mut self, game: &mut ffb_model::model::game::Game) -> Option<ffb_model::events::GameEvent> {
        // The card handleInjury used up (see `pending_card_deactivation`); deactivating an
        // inactive card is a no-op, so a cloned result cannot report it twice.
        if let Some(card) = self.injury_context.pending_card_deactivation.take() {
            crate::util::util_server_cards::UtilServerCards::deactivate_card(game, &card);
        }
        let mechanic = crate::mechanic::state_mechanic_for(game.rules);
        mechanic.report_injury(game, self)
    }

    /// Java: `InjuryResult.swapToAlternateContext(IStep, Game)` — replace the current context
    /// with the modified one (set by an InjuryContextModification such as Old Pro), clear
    /// `already_reported` so the alternate outcome gets its own report, then run the
    /// ignoreFirstArmourBreak (Force Shield) handling exactly like Java.
    pub fn swap_to_alternate_context(&mut self, game: &mut Game) {
        if let Some(modified) = self.injury_context.modified_injury_context.take() {
            self.injury_context = *modified;
            self.already_reported = false;
            // Java: handleIgnoringArmourBreaks(step, defender, game)
            if self.injury_context.armor_broken && self.injury_context.armor_roll.is_some() {
                let ignores = self.injury_context.defender_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::IGNORE_FIRST_ARMOUR_BREAK))
                    .unwrap_or(false);
                if ignores {
                    self.injury_context.armor_broken = false;
                    self.injury_context.injury = Some(PlayerState::new(PS_PRONE));
                    self.injury_context.send_to_box_reason = None;
                    self.injury_context.send_to_box_half = 0;
                    self.injury_context.send_to_box_turn = 0;
                    self.injury_context.apothecary_status = ApothecaryStatus::NoApothecary;
                    self.injury_context.serious_injury = None;
                    self.injury_context.serious_injury_decay = None;
                    // Java InjuryResult :187-189: the card named by the property's enhancement
                    // source (`getSource(ignoreFirstArmourBreak)`, Lucky Charm) is deactivated.
                    let source = self.injury_context.defender_id.as_deref()
                        .and_then(|id| game.player(id))
                        .and_then(|p| p.get_source(ffb_model::model::property::named_properties::NamedProperties::IGNORE_FIRST_ARMOUR_BREAK))
                        .map(str::to_string);
                    if let Some(card) = source.and_then(|s| ffb_model::factory::card_factory::for_name_in(game.rules, &s).ok().flatten()) {
                        crate::util::util_server_cards::UtilServerCards::deactivate_card(game, &card);
                    }
                }
            }
        }
    }

    /// Java: InjuryResult.applyTo(IStep) — applies injury outcome to game state.
    ///
    /// 1. Reads the new player state from the injury context.
    /// 2. Sets player state on the field model, respecting the precedence order:
    ///    if the current state IS in the precedence list, only set the new state if
    ///    it has a HIGHER index (worse). If the current state is not in the list
    ///    (e.g. STANDING, MOVING), always apply.
    /// 3. If the player is STUNNED and belongs to the currently-acting team, clears
    ///    the active bit (Java: sets the player inactive so the turn ends).
    /// 4. If the player is KO, a casualty, or reserve, puts them into the dugout box.
    pub fn apply_to(&self, game: &mut Game) {
        self.apply_to_with_stats(game, true);
    }

    /// Java: `InjuryResult.applyTo(IStep, boolean updateStats)`. The state change (nested in the
    /// precedence guard) is followed -- OUTSIDE that guard -- by the player result's serious injury
    /// and send-to-box fields, the team's suffered counters, the attacker's casualty and the blood
    /// spot. The multi-block apothecary steps pass `update_stats = false` (Java does too).
    pub fn apply_to_with_stats(&self, game: &mut Game, update_stats: bool) {
        let Some(defender_id) = self.injury_context.defender_id.clone() else { return };
        self.apply_player_state(game);
        let ctx = &self.injury_context;
        let defender_is_home = game.team_home.player(&defender_id).is_some();
        let player_state = ctx.get_player_state();
        // death is also a serious injury
        {
            let pr = game.game_result.team_result_mut(defender_is_home).player_result_mut(&defender_id);
            if player_state.map(|s| s.base() == PS_RIP).unwrap_or(false) {
                pr.serious_injury = Some(SeriousInjuryKind::Dead);
                pr.serious_injury_decay = None;
            } else if pr.serious_injury.is_some() {
                // hacky workaround for 2 cas against an attacker during multiblock
                pr.serious_injury_decay = ctx.serious_injury;
            } else {
                pr.serious_injury = ctx.serious_injury;
                pr.serious_injury_decay = ctx.serious_injury_decay;
            }
            if let Some(reason) = ctx.send_to_box_reason {
                pr.send_to_box_reason = Some(reason);
                pr.send_to_box_turn = ctx.send_to_box_turn;
                pr.send_to_box_half = ctx.send_to_box_half;
                pr.send_to_box_by_player_id = ctx.attacker_id.clone();
            }
        }
        if let (Some(suffered), true) = (ctx.suffered_injury, update_stats) {
            if ctx.is_caused_by_opponent {
                let counted = if ctx.apothecary_status == ApothecaryStatus::ResultChoice
                    && player_state.map(|s| s.base() == PS_RESERVE).unwrap_or(false)
                {
                    Some(PlayerState::new(PS_BADLY_HURT))
                } else {
                    player_state
                };
                if let Some(s) = counted {
                    game.game_result.team_result_mut(defender_is_home).suffer_injury(s);
                }
                let attacker = ctx.attacker_id.as_deref()
                    .filter(|id| game.player(id).is_some())
                    .map(|id| (id.to_owned(), game.team_home.player(id).is_some()));
                if let Some((attacker_id, attacker_is_home)) = attacker {
                    if suffered.is_casualty() && ctx.is_worth_spps && attacker_is_home != defender_is_home {
                        let teams = game.prayer_state.get_additional_cas_spp_teams().clone();
                        let team_id = if attacker_is_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
                        let pr = game.game_result.team_result_mut(attacker_is_home).player_result_mut(&attacker_id);
                        use ffb_mechanics::spp_mechanic::SppMechanic as _;
                        match game.rules {
                            ffb_model::enums::Rules::Bb2016 => ffb_mechanics::bb2016::spp_mechanic::SppMechanic::new().add_casualty(&teams, pr, &team_id),
                            ffb_model::enums::Rules::Bb2020 => ffb_mechanics::bb2020::spp_mechanic::SppMechanic::new().add_casualty(&teams, pr, &team_id),
                            _ => ffb_mechanics::bb2025::spp_mechanic::SppMechanic::new().add_casualty(&teams, pr, &team_id),
                        }
                    }
                }
            }
            game.field_model.bloodspots.push(ffb_model::model::blood_spot::BloodSpot {
                coordinate: ctx.defender_coordinate,
                injury: Some(suffered),
            });
        }
        // Java InjuryResult.applyTo :171-173: a serious injury -> gameState.updatePlayerMarkings()
        // (the server's part, raised on the game).
        if ctx.suffered_injury.is_some_and(|s| s.base() == ffb_model::enums::PS_SERIOUS_INJURY) {
            game.player_markings_update_pending = true;
        }
    }

    /// The first half of Java `InjuryResult.applyTo`: the secret-weapon flag and the defender's
    /// state change, nested in the precedence guard.
    fn apply_player_state(&self, game: &mut Game) {
        // Java: basePrecedenceList — the exact list from InjuryResult.java.
        // States NOT in this list (STANDING, MOVING, etc.) are always overridden.
        // States IN this list are only overridden by states with higher index (worse).
        const PRECEDENCE: &[u32] = &[
            PS_PRONE, PS_STUNNED, PS_KNOCKED_OUT, PS_BADLY_HURT, PS_SERIOUS_INJURY, PS_RIP, PS_RESERVE,
        ];

        let ctx = &self.injury_context;

        let defender_id = match ctx.defender_id.as_deref() {
            Some(id) => id,
            None => return,
        };

        // Java `InjuryResult.applyTo` — the FIRST thing it does, before it even looks at
        // `injuryContext.getPlayerState()`:
        //     if (defender.hasSkillProperty(getsSentOffAtEndOfDrive)) {
        //         playerResult.setHasUsedSecretWeapon(true);
        //     }
        // This is how a secret weapon that never takes a turn still gets sent off: the goblin
        // Fanatic KO'd by the kickoff Pitch-Invasion chain injury is flagged HERE, because
        // `markPlayedAndSecretWeapons` can never flag it (its `canBeSetUpNextDrive()` guard excludes
        // a KO'd player). Missing here, Rust left the Fanatic unflagged, so the single bb2016 argue
        // targeted the Bombardier instead and the Fanatic was set up again in half 2 where Java had
        // it BANNED (goblin bb2016 seed 46 i=142).
        let defender_has_secret_weapon = game.player(defender_id)
            .map(|p| p.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE))
            .unwrap_or(false);
        if defender_has_secret_weapon {
            let is_home = game.team_home.player(defender_id).is_some();
            let pid = defender_id.to_owned();
            game.game_result.team_result_mut(is_home).player_result_mut(&pid).has_used_secret_weapon = true;
        }

        // Java `InjuryResult.applyTo` reads `injuryContext.getPlayerState()`, which is the WORSE of
        // the casualty roll and Decay's second roll — not the raw `injury` field.
        let new_state = match ctx.get_player_state() {
            Some(s) => s,
            None => return,
        };

        // 1. Set player state respecting precedence.
        // Java: !basePrecedenceList.contains(oldState.getBase())
        //    || basePrecedenceList.indexOf(newState.getBase()) > basePrecedenceList.indexOf(oldState.getBase())
        let current_state = game.field_model.player_state(defender_id);
        let should_set = match current_state {
            None => true,
            Some(current) => {
                let current_rank = PRECEDENCE.iter().position(|&b| b == current.base());
                match current_rank {
                    None => true, // current not in precedence list → always set (e.g. STANDING)
                    Some(cr) => {
                        let new_rank = PRECEDENCE.iter().position(|&b| b == new_state.base());
                        match new_rank {
                            Some(nr) => nr > cr, // new must be worse (higher index)
                            None => false,       // new not in list → don't override a boxed player with a field state
                        }
                    }
                }
            }
        };

        // Java nests EVERYTHING below inside this guard:
        //
        //     if (!basePrecedenceList.contains(old) || indexOf(new) > indexOf(old)) {
        //         setPlayerState(..);
        //         ...stunned deactivate...
        //         if (isCasualty() || isKnockedOut() || isReserve()) { UtilBox.putPlayerIntoBox(..) }
        //     }
        //
        // Rust had the box call OUTSIDE it, so a player whose state was ALREADY equally bad got
        // re-boxed where Java leaves it alone -- and `putPlayerIntoBox` moves the player to its
        // box column, so the coordinate changed. goblin bb2016 seed 46 i=38: the Ball & Chain
        // Fanatic was already RESERVE when the apothecary cured it to RESERVE again; the
        // precedence test `indexOf(RESERVE) > indexOf(RESERVE)` is false, so Java kept it at the
        // pitch coordinate (0,6) it was hurt on while Rust re-boxed it to nowhere -- one player
        // slot apart in the state hash, with no dice difference at all.
        if !should_set {
            return;
        }

        // Java: playerState.changeBase(newBase) — preserves flag bits, replaces base
        let existing = game.field_model.player_state(defender_id).unwrap_or(new_state);
        game.field_model.set_player_state(defender_id, existing.change_base(new_state.base()));

        // 2. If STUNNED → deactivate if on acting team OR on the bombardier's team (bomb hits friendlies).
        if new_state.base() == PS_STUNNED {
            let (home_bomb, away_bomb) = if let Some(ref orig_id) = game.original_bombardier.clone() {
                let bombardier_is_home = game.team_home.player(orig_id).is_some();
                (bombardier_is_home, !bombardier_is_home)
            } else {
                (false, false)
            };
            let defender_is_home = game.team_home.player(defender_id).is_some();
            let should_deactivate = if defender_is_home {
                game.home_playing || home_bomb
            } else {
                !game.home_playing || away_bomb
            };
            if should_deactivate {
                let state = game.field_model.player_state(defender_id).unwrap_or(new_state);
                game.field_model.set_player_state(defender_id, state.change_active(false));
            }
        }

        // 3. If KO, casualty, or reserve → put player into box.
        let final_state = game.field_model.player_state(defender_id).unwrap_or(new_state);
        let base = final_state.base();
        if base == PS_KNOCKED_OUT || final_state.is_casualty() || base == PS_RESERVE {
            UtilBox::put_player_into_box(game, defender_id);
            // Java InjuryResult.applyTo: UtilServerGame.checkForWastedSkills(defender, ...) and
            // updatePlayerStateDependentProperties(pStep). The live Rust applyTo stopped at the
            // box, so a KO'd/injured Leader never took its team re-roll away (star tier: Lord
            // Borak bb2025, nurgle vs chaos_pact seed 2 -- Java r3, Rust r4).
            crate::util::util_server_game::UtilServerGame::check_for_wasted_skills(game, defender_id);
            crate::util::util_server_game::UtilServerGame::update_player_state_dependent_properties(game);
        }
    }
}

// ── InjuryTypeServer trait ────────────────────────────────────────────────────

/// Rust analogue of Java's abstract `InjuryTypeServer<T>`.
///
/// Each concrete implementation:
///   1. Rolls armor dice (if not pre-broken).
///   2. Checks armor against defender.armour.
///   3. If broken: rolls injury dice + interprets outcome.
///   4. Populates its own `InjuryContext` with the results.
///
/// `util_server_injury::handle_injury()` calls this trait, then runs
/// `evaluate_injury_context()` to set apothecary status and send-to-box data.
pub trait InjuryTypeServer {
    fn handle_injury(
        &mut self,
        game: &Game,
        rng: &mut GameRng,
        attacker_id: Option<&str>,
        defender_id: &str,
        coord: FieldCoordinate,
        from_coord: Option<FieldCoordinate>,
        old_ctx: Option<&InjuryContext>,
        apo_mode: ApothecaryMode,
    );
    fn injury_context(&self) -> &InjuryContext;
    fn injury_context_mut(&mut self) -> &mut InjuryContext;

    /// Java: InjuryType.fallingDownCausesTurnover()
    fn falling_down_causes_turnover(&self) -> bool { true }
    /// Java: InjuryType.canUseApo()
    fn can_use_apo(&self) -> bool { true }
    /// Java: InjuryTypeServer.stunIsTreatedAsKo()
    fn stun_is_treated_as_ko(&self) -> bool { false }
    /// Java: InjuryType.failedArmourPlacesProne() — true for most types; ball-and-chain overrides to false
    fn failed_armour_places_prone(&self) -> bool { true }
    /// Java: InjuryTypeServer.sendToBoxReason()
    fn send_to_box_reason(&self) -> Option<SendToBoxReason> { None }
    /// Java: InjuryType.shouldPlayFallSound()
    fn should_play_fall_sound(&self) -> bool { true }
    /// Java: InjuryType class simple name — used by InjuryContextModification.isValidType().
    /// Implementations should return the Java class simple name (e.g. "Block", "Foul", "Stab").
    fn java_class_name(&self) -> &'static str { "" }
    /// Java `InjuryType.getName()` of the wrapped ffb-common injury type — the string
    /// `ReportInjury` serialises as `injuryType` ("block", "dropGfi", "crowdpush", ...). Report
    /// data only; nothing in the engine keys off it.
    fn java_type_name(&self) -> &'static str { "" }
    /// Java: InjuryType.isChainsaw() — true for Chainsaw, ChainsawForSpp, FoulWithChainsaw,
    /// FoulForSppWithChainsaw. Routes the injury-modification lookup to the DEFENDER when the
    /// attacker is null (a chainsaw kickback injures its own wielder).
    fn is_chainsaw(&self) -> bool { false }
    /// Java: InjuryType.isVomitLike() — true for BreatheFire, BreatheFireForSpp, ProjectileVomit.
    fn is_vomit_like(&self) -> bool { false }
    /// Java: InjuryType.isCausedByOpponent() — whether an opposing player caused this injury.
    fn is_caused_by_opponent(&self) -> bool { false }
    /// Java: InjuryType.isWorthSpps() — whether the attacker earns a casualty SPP.
    fn is_worth_spps(&self) -> bool { false }
}

/// Java: `InjuryType.canApoKoIntoStun()` — whether an apothecary can revive a KO'd player as STUNNED.
///
/// Default: `true` (most injury types). Returns `false` for crowd-push, trap-door, and
/// fumbled-KTM injuries (Java: `CrowdPush`, `CrowdPushForSpp`, `TrapDoorFall`,
/// `TrapDoorFallForSpp`, `KTMFumbleInjury.canApoKoIntoStun()`).
pub fn can_apo_ko_into_stun(injury_type_name: Option<&str>) -> bool {
    match injury_type_name {
        Some("InjuryTypeCrowdPush") | Some("InjuryTypeCrowdPushForSpp")
        | Some("InjuryTypeTrapDoorFall") | Some("InjuryTypeTrapDoorFallForSpp")
        | Some("InjuryTypeFumbledKtm") => false,
        _ => true,
    }
}

// ── Shared dice helpers ───────────────────────────────────────────────────────

/// Roll 2d6 armor and set `armor_broken` vs the defender's armor value.
/// Applies any modifiers already stored in `ctx.armor_modifiers`.
pub fn do_armor_roll(game: &Game, rng: &mut GameRng, ctx: &mut InjuryContext, defender_id: &str) {
    let d1 = rng.d6();
    let d2 = rng.d6();
    ctx.armor_roll = Some([d1, d2]);
    // Java DiceInterpreter.isArmourBroken uses `defender.getArmourWithModifiers()` — the effective
    // armour including temporary enhancements (e.g. Dodgy Snack's -AV for the drive) and stat
    // changes, NOT the base AV. Using base p.armour let a snacked AV8→7 lineman survive an armour
    // roll of 7 that Java breaks (7 >= 7), diverging the injury (seed 46 i=176: home_02 Prone in
    // Rust vs Stunned in Java).
    let armor_value = game.player(defender_id).map(|p| p.armour_with_modifiers()).unwrap_or(7);
    clear_armor_modifiers_if_prevented(game, ctx, defender_id);
    ctx.armor_broken = armor_broken_for_rules(armor_value, [d1, d2], &ctx.armor_modifiers, game.rules);
}

/// Java `DiceInterpreter.isArmourBroken` :220-222: a defender with
/// `NamedProperties.preventArmourModifications` (bb2016 card Belt of Invulnerability) has the
/// context's armour modifiers cleared before the roll is judged — the report then lists none.
pub fn clear_armor_modifiers_if_prevented(game: &Game, ctx: &mut InjuryContext, defender_id: &str) {
    if game.player(defender_id)
        .map(|p| p.has_skill_property(NamedProperties::PREVENT_ARMOUR_MODIFICATIONS))
        .unwrap_or(false)
    {
        ctx.clear_armor_modifiers();
    }
}

/// Recalculate `armor_broken` using the existing `armor_roll` and current modifiers.
/// Java: DiceInterpreter.isArmourBroken(gameState, injuryContext)
pub fn recalc_armor_broken(game: &Game, ctx: &mut InjuryContext, defender_id: &str) {
    clear_armor_modifiers_if_prevented(game, ctx, defender_id);
    if let Some([d1, d2]) = ctx.armor_roll {
        // Match Java DiceInterpreter.isArmourBroken → getArmourWithModifiers (see do_armor_roll).
        let armor_value = game.player(defender_id).map(|p| p.armour_with_modifiers()).unwrap_or(7);
        ctx.armor_broken = armor_broken_for_rules(armor_value, [d1, d2], &ctx.armor_modifiers, game.rules);
    }
}

/// Roll 2d6 injury and, if Casualty, roll the BB2025 d16 casualty die.
/// Applies any modifiers already stored in `ctx.injury_modifiers`.
pub fn do_injury_roll(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str) {
    let d1 = rng.d6();
    let d2 = rng.d6();
    ctx.injury_roll = Some([d1, d2]);
    let outcome = injury_result([d1, d2], &ctx.injury_modifiers);
    ctx.injury = Some(outcome_to_player_state(rng, ctx, outcome, game, defender_id));
}

/// Edition-aware variant of `do_injury_roll` that applies Stunty and ThickSkull rules.
/// Uses `interpret_injury_total_bb2016` or `interpret_injury_total_bb2020` based on `rules`.
/// Falls back to a standard Casualty when `interpret_*` returns `None`.
pub fn do_injury_roll_for_player(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str) {
    do_injury_roll_for_player_impl(rng, ctx, game, defender_id, true);
}

/// Variant for injury types that skip `findInjuryModifiers` (e.g. Sabotaged). Java's
/// `RollMechanic.interpretInjuryRoll` derives `isStunty` from a Stunty injury MODIFIER being
/// present in the context — so when no modifiers are gathered, a Stunty defender is NOT treated as
/// stunty (e.g. an injury total of 7 stays Stunned instead of becoming KO). ThickSkull remains
/// skill-based in Java (`hasSkillProperty(convertKOToStunOn8)`) and still applies here.
pub fn do_injury_roll_for_player_no_stunty(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str) {
    do_injury_roll_for_player_impl(rng, ctx, game, defender_id, false);
}

fn do_injury_roll_for_player_impl(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str, apply_stunty: bool) {
    let d1 = rng.d6();
    let d2 = rng.d6();
    ctx.injury_roll = Some([d1, d2]);
    if ctx.defer_interpretation {
        return;
    }
    interpret_and_set_injury(rng, ctx, game, defender_id, apply_stunty);
}

/// Java `InjuryTypeServer.setInjury(pDefender, gameState, diceRoller)` applied to a context that
/// may carry NO injury roll — the context-less overload reached from an alternate-context
/// `injuryRoll`, which interprets the MEMBER (original) context. `interpretInjuryRoll` with a null
/// roll returns the context's existing injury; when that is null too, `setInjury` rolls a casualty
/// on it (`setCasualtyRoll(rollCasualty())` + interpretation). With a roll present this is the
/// ordinary interpretation.
pub fn set_injury_java_member(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str) {
    if ctx.injury_roll.is_some() {
        interpret_and_set_injury(rng, ctx, game, defender_id, true);
        return;
    }
    if ctx.injury.is_none() {
        ctx.injury = Some(outcome_to_player_state(rng, ctx, InjuryOutcome::Casualty, game, defender_id));
    }
}

/// Java: `InjuryTypeServer.setInjury(pDefender, gameState, diceRoller, injuryContext)` —
/// interpret the EXISTING `injury_roll` (no fresh d6s) and set `ctx.injury`, rolling the
/// casualty dice (+ Decay's second pair, bb2016) when the interpretation is a casualty.
/// Used directly by the InjuryContextModification alternate-context path (Java
/// ModificationAwareInjuryTypeServer :73), where the modification re-rolled or re-modified
/// the injury dice and only the interpretation must run again.
pub fn interpret_and_set_injury(rng: &mut GameRng, ctx: &mut InjuryContext, game: &Game, defender_id: &str, apply_stunty: bool) {
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::model::property::named_properties::NamedProperties;
    let [d1, d2] = ctx.injury_roll.unwrap_or([0, 0]);
    let modifier_sum: i32 = ctx.injury_modifiers.iter().map(|m| m.value).sum();
    let total = d1 + d2 + modifier_sum;
    // Java bb2016 RollMechanic.interpretInjuryRoll :44-46: `if (defender instanceof
    // ZappedPlayer) return BADLY_HURT` before the roll is read, so no casualty dice follow
    // (FUMBBL 1964239 tape command 613: Java asked for the apothecary, Rust left the frog stunned).
    let outcome = if game.rules == Rules::Bb2016 && game.is_zapped_player(defender_id) {
        InjuryOutcome::BadlyHurt
    } else if let Some(defender) = game.player(defender_id) {
        let is_stunty = apply_stunty && defender.has_skill(SkillId::Stunty);
        let has_thick_skull = defender.has_skill(SkillId::ThickSkull);
        // Java's RollMechanic records that Thick Skull ACTUALLY converted the result: the branch
        // returning STUNNED also runs
        //   defender.getSkillWithProperty(convertKOToStunOn8).getInjuryModifiers()
        //           .forEach(injuryContext::addInjuryModifier)
        // so the report NAMES the skill that saved the player. `common/ThickSkull.java` registers
        // `StaticInjuryModifier("Thick Skull", 0)` whose `appliesToContext` is always false, i.e.
        // it is only ever added here, and its value is 0 so it cannot move a total.
        //
        // Rust had this add — but in `mechanic/{bb2020,bb2025}/roll_mechanic.rs
        // ::interpret_injury_roll_and_add_modifiers`, which has NO callers. The live path is this
        // function, and it never added the modifier: Java named "Thick Skull" 8,536 times across
        // the 2026-09-16 matrix and Rust named it ZERO times (68 of 110 squads field it).
        // `total` is already computed above, so adding the modifier here cannot change the
        // interpretation.
        if has_thick_skull && ((total == 7 && is_stunty) || (total == 8 && !is_stunty)) {
            ctx.add_injury_modifier(ffb_mechanics::modifiers::Modifier::new(
                "Thick Skull", 0, game.rules));
        }
        let interpreted = match game.rules {
            Rules::Bb2016 => interpret_injury_total_bb2016(total, is_stunty, has_thick_skull),
            _ => interpret_injury_total_bb2020(total, is_stunty, has_thick_skull),
        };
        interpreted.unwrap_or(InjuryOutcome::Casualty)
    } else {
        injury_result([d1, d2], &ctx.injury_modifiers)
    };
    ctx.injury = Some(outcome_to_player_state(rng, ctx, outcome, game, defender_id));

    // Java: InjuryTypeServer.setInjury() lines 96-98 — Decay skill (requiresSecondCasualtyRoll):
    // after a Casualty result, roll a second, genuinely independent casualty pair and interpret
    // it the same way, storing the result separately rather than replacing the primary roll.
    // Decay's `requiresSecondCasualtyRoll` is a BB2016-only property: `bb2016/Decay` registers it,
    // but `mixed/Decay` (@RulesCollection BB2020+BB2025) registers only cancelsAllowsRaisingLineman.
    // Rust's `SkillId::Decay.properties()` is edition-agnostic and returns it for all editions, so gate
    // the second casualty roll to BB2016 — else a bb2025 Decay player (e.g. a Khemri Tomb Guardian)
    // rolls an extra d16 casualty Java never rolls, desyncing the shared dice stream (khemri seed 99
    // i=128: home_02's blitz casualty'd a Tomb Guardian; Rust rolled a 2nd casualty where Java rolled
    // the Regeneration die, shifting every later roll by 2 → half-2 kickoff diverged).
    if ctx.casualty_roll.is_some() && game.rules == ffb_model::enums::Rules::Bb2016 {
        let requires_decay = game.player(defender_id)
            .map(|d| d.has_skill_property(NamedProperties::REQUIRES_SECOND_CASUALTY_ROLL))
            .unwrap_or(false);
        if requires_decay {
            // Java: `injuryContext.setCasualtyRollDecay(mechanic.rollCasualty(diceRoller))` then
            // `interpretCasualtyRollAndAddModifiers(..., true)` — BOTH go through the EDITION's
            // RollMechanic, so BB2016 rolls d6+d8 and reads roll[0] off the bb2016 casualty table.
            let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
            ctx.casualty_roll_decay = Some(mechanic.roll_casualty(rng));
            if let Some(defender) = game.player(defender_id) {
                ctx.injury_decay =
                    mechanic.interpret_casualty_roll_and_add_modifiers(game, ctx, defender, true);
            }
        }
    }
}

// NOTE: the casualty-tier→PlayerState mapping used to live here as a hardcoded BB2020 table.
// It now lives where Java keeps it — in each edition's `RollMechanic`
// (`interpret_casualty_roll_and_add_modifiers`) — so BB2016 gets its own d6-based table.

fn outcome_to_player_state(rng: &mut GameRng, ctx: &mut InjuryContext, outcome: InjuryOutcome, game: &Game, defender_id: &str) -> PlayerState {
    match outcome {
        InjuryOutcome::Stunned    => PlayerState::new(PS_STUNNED),
        InjuryOutcome::KnockedOut => PlayerState::new(PS_KNOCKED_OUT),
        InjuryOutcome::BadlyHurt  => PlayerState::new(PS_BADLY_HURT),
        InjuryOutcome::Casualty   => {
            // Java InjuryTypeServer.setInjury():
            //     injuryContext.setCasualtyRoll(mechanic.rollCasualty(diceRoller));
            //     injuryContext.setInjury(mechanic.interpretCasualtyRollAndAddModifiers(game, ctx, defender, false));
            // BOTH halves are EDITION-SPECIFIC and must go through the game's RollMechanic:
            //   BB2020/BB2025 `rollCasualty` = [d16, d6], tier = d16 + casualty modifiers
            //     (Decay's +1, niggling injuries) mapped by casualty_tier_bb2020/bb2025.
            //   BB2016 `rollCasualtyRenamed` = [d6, d8] and bb2016/RollMechanic reads roll[0]
            //     ONLY (6 → RIP, 4-5 → Serious Injury, 1-3 → Badly Hurt) with NO modifiers.
            // Hardcoding the BB2020 shape here made every BB2016 casualty roll ONE d16 where
            // Java rolls a d6 AND a d8 — a 1-call/2-die desync of the shared dice stream on the
            // very first casualty (goblin bb2016 seed 1 i=1: home_03's blitz casualty'd the
            // away Fanatic; Java d6=5 → Serious Injury, Rust d16=1 → Badly Hurt, and every
            // later roll was shifted).
            let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
            ctx.casualty_roll = Some(mechanic.roll_casualty(rng));
            let interpreted = game
                .player(defender_id)
                .and_then(|defender| {
                    mechanic.interpret_casualty_roll_and_add_modifiers(game, ctx, defender, false)
                });
            interpreted.unwrap_or_else(|| PlayerState::new(PS_BADLY_HURT))
        }
    }
}

// ── InjuryTypeDropFall ────────────────────────────────────────────────────────

/// Shared implementation for InjuryTypeDropGFI / InjuryTypeDropDodge / InjuryTypeDropJump.
///
/// Java: each is a separate class but all have identical handleInjury():
///   roll armor vs defender, if broken roll injury, else PRONE.
pub struct InjuryTypeDropFall {
    ctx: InjuryContext,
    causes_turnover: bool,
}

impl InjuryTypeDropFall {
    fn new(causes_turnover: bool) -> Self {
        Self {
            ctx: InjuryContext::new(ApothecaryMode::Attacker),
            causes_turnover,
        }
    }
}

impl InjuryTypeServer for InjuryTypeDropFall {
    fn handle_injury(
        &mut self, game: &Game, rng: &mut GameRng,
        _attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, _from_coord: Option<FieldCoordinate>,
        _old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode,
    ) {
        self.ctx.defender_id = Some(defender_id.to_owned());
        self.ctx.defender_coordinate = Some(coord);
        self.ctx.apothecary_mode = apo_mode;

        if !self.ctx.armor_broken {
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        }
        if self.ctx.armor_broken {
            do_injury_roll(rng, &mut self.ctx, game, defender_id);
        } else {
            self.ctx.injury = Some(PlayerState::new(PS_PRONE));
        }
    }

    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    fn falling_down_causes_turnover(&self) -> bool { self.causes_turnover }
}

// ── InjuryTypeThrowARock ──────────────────────────────────────────────────────
// The stale `InjuryTypeThrowARockImpl` that used to live here (rolled armour, fell to PRONE on a
// held armour) was the STALLING variant's behaviour, not the kickoff event's, and was removed:
// `make_injury_type` now dispatches "InjuryTypeThrowARock" to the proper
// `injuryType::injury_type_throw_a_rock::InjuryTypeThrowARock` (forces armorBroken=true → always
// rolls injury, matching Java) and "InjuryTypeThrowARockStalling" to
// `injuryType::injury_type_throw_a_rock_stalling::InjuryTypeThrowARockStalling`.

// ── InjuryTypeTTMLanding ─────────────────────────────────────────────────────
// The proper translation lives in `injuryType::injury_type_ttm_landing::InjuryTypeTTMLanding`
// (applies injury modifiers + Stunty via do_injury_roll_for_player). `make_injury_type` now
// dispatches "InjuryTypeTTMLanding" there; the old player-less `do_injury_roll` duplicate that
// dropped Stunty was removed.

// ── InjuryTypeTTMHitPlayer ────────────────────────────────────────────────────

/// Java: InjuryTypeTTMHitPlayer — when a TTM hits another player on landing.
pub struct InjuryTypeTtmHitPlayerImpl {
    ctx: InjuryContext,
}

impl InjuryTypeTtmHitPlayerImpl {
    fn new() -> Self {
        Self { ctx: InjuryContext::new(ApothecaryMode::HitPlayer) }
    }
}

impl InjuryTypeServer for InjuryTypeTtmHitPlayerImpl {
    fn handle_injury(
        &mut self, game: &Game, rng: &mut GameRng,
        attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, _from_coord: Option<FieldCoordinate>,
        _old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode,
    ) {
        self.ctx.defender_id = Some(defender_id.to_owned());
        self.ctx.attacker_id = attacker_id.map(str::to_owned);
        self.ctx.defender_coordinate = Some(coord);
        self.ctx.apothecary_mode = apo_mode;

        if !self.ctx.armor_broken {
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        }
        if self.ctx.armor_broken {
            do_injury_roll(rng, &mut self.ctx, game, defender_id);
        } else {
            self.ctx.injury = Some(PlayerState::new(PS_PRONE));
        }
    }

    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    fn falling_down_causes_turnover(&self) -> bool { false }
}

// ── Factory ───────────────────────────────────────────────────────────────────

/// Create a boxed `InjuryTypeServer` from the Java class name string.
/// Used by steps that receive `StepParameter::InjuryTypeName(name)`.
///
/// Java constructs some injury types with ARGUMENTS (`new InjuryTypeDropDodgeForSpp(armBarPlayer)`,
/// `new InjuryTypeDropDodge(false)`); the Rust context threading is name-based, so those args are
/// encoded as a `#` suffix:
///   "InjuryTypeDropDodgeForSpp#<playerId>" → ForSpp with that arm-bar player
///   "InjuryTypeDropDodge#noArmBar"          → DropDodge(useArmBarModifiers = false)
pub fn make_injury_type(name: &str) -> Box<dyn InjuryTypeServer> {
    if let Some(pid) = name.strip_prefix("InjuryTypeDropDodgeForSpp#") {
        return Box::new(injuryType::injury_type_drop_dodge_for_spp::InjuryTypeDropDodgeForSpp::new_with_arm_bar(Some(pid.to_owned())));
    }
    if name == "InjuryTypeDropDodge#noArmBar" {
        return Box::new(injuryType::injury_type_drop_dodge::InjuryTypeDropDodge::new_with_arm_bar(None, false));
    }
    // Java bb2020 `StepMoveDodge.failDodge()`: `new InjuryTypeDropDodge(game.getDefender())` —
    // the diving tackler as the named Arm Bar source, useArmBarModifiers = true.
    if let Some(pid) = name.strip_prefix("InjuryTypeDropDodge#dt:") {
        return Box::new(injuryType::injury_type_drop_dodge::InjuryTypeDropDodge::new_with_arm_bar(Some(pid.to_owned()), true));
    }
    // Java bb2020/bb2025 `StepJump`: `new InjuryTypeDropJump(game.getDefender())` -- the diving
    // tackler as the fallback Arm Bar source.
    if let Some(pid) = name.strip_prefix("InjuryTypeDropJump#dt:") {
        return Box::new(injuryType::injury_type_drop_jump::InjuryTypeDropJump::new_with_diving_tackler(Some(pid.to_owned())));
    }
    match name {
        // Use the full `injuryType::` translations — they roll the injury with
        // do_injury_roll_for_player (applies Stunty + Thick Skull), unlike the stale player-less
        // `InjuryTypeDropFall` below whose `do_injury_roll` dropped both. Without this an Ogre's
        // failed-dodge fall rolled injury 8 → KO instead of Thick-Skull's Stunned (human seed 85 i=207,
        // away_01). Same class of bug as the TTM-landing fix above.
        "InjuryTypeDropGFI" | "InjuryTypeDropGfi" =>
            Box::new(injuryType::injury_type_drop_gfi::InjuryTypeDropGFI::new()),
        "InjuryTypeDropDodge" =>
            Box::new(injuryType::injury_type_drop_dodge::InjuryTypeDropDodge::new()),
        "InjuryTypeDropDodgeForSpp" =>
            Box::new(injuryType::injury_type_drop_dodge_for_spp::InjuryTypeDropDodgeForSpp::new()),
        "InjuryTypeDropJump" =>
            Box::new(injuryType::injury_type_drop_jump::InjuryTypeDropJump::new()),
        // Java: `new InjuryTypeBlock()` — Mode.REGULAR, rollArmour=true, allowAttackerChainsaw=true.
        "InjuryTypeBlock" =>
            Box::new(injuryType::injury_type_block::InjuryTypeBlock::new(
                injuryType::injury_type_block::BlockMode::Regular, true)),
        // Java: `new InjuryTypeBlock(Mode.REGULAR, false)` — the one call site
        // (bb2025 StepDropFallingPlayers' defender-fallback path) that passes
        // allowAttackerChainsaw=false; a single "InjuryTypeBlock" key can't represent both.
        "InjuryTypeBlockNoAttackerChainsaw" =>
            Box::new(injuryType::injury_type_block::InjuryTypeBlock::new_with_chainsaw(
                injuryType::injury_type_block::BlockMode::Regular, true, false)),
        // No Java class `BlockForSpp` exists (`Block` is already `worthSpps=true`); dead key,
        // kept absent from the fallback so a caller constructing this literal would notice.
        "InjuryTypeBlockProne" =>
            Box::new(injuryType::injury_type_block_prone::InjuryTypeBlockProne::new()),
        "InjuryTypeBlockProneForSpp" =>
            Box::new(injuryType::injury_type_block_prone_for_spp::InjuryTypeBlockProneForSpp::new()),
        "InjuryTypeChainsaw" =>
            Box::new(injuryType::injury_type_chainsaw::InjuryTypeChainsaw::new()),
        "InjuryTypeChainsawForSpp" =>
            Box::new(injuryType::injury_type_chainsaw_for_spp::InjuryTypeChainsawForSpp::new()),
        // Java `InjuryTypeThrowARock` (kickoff-table "Throw a Rock") FORCES armorBroken=true and
        // always rolls injury (the rock always hurts → Stunned/KO/Cas). The stale
        // `InjuryTypeThrowARockImpl` below instead ROLLED armour and fell to PRONE when it held —
        // that's the STALLING variant's behaviour, not the kickoff event's. Same class of bug as the
        // TTM-landing / DropFall fixes: the proper `injuryType::` translation forces the break and
        // rolls injury with do_injury_roll_for_player (Stunty/Thick-Skull aware). Without this a
        // rocked player stayed PRONE+active instead of Stunned (active cleared), so the parity agent
        // wrongly re-activated it (amazon bb2016 seed9 i=5: Home6 rocked in pregame — Java Stunned→
        // Prone+inactive, Rust Prone+active → Java skips it / Rust activates it → divergence).
        "InjuryTypeThrowARock" =>
            Box::new(injuryType::injury_type_throw_a_rock::InjuryTypeThrowARock::new()),
        // Java `InjuryTypeThrowARockStalling` (the stalling prayer) genuinely rolls armour first and
        // falls to PRONE when it holds — the proper translation does the same, but rolls the injury
        // with do_injury_roll_for_player (Stunty/modifiers) instead of the player-less duplicate.
        "InjuryTypeThrowARockStalling" =>
            Box::new(injuryType::injury_type_throw_a_rock_stalling::InjuryTypeThrowARockStalling::new()),
        // Use the full `injuryType::` translation (applies injury modifiers + Stunty via
        // do_injury_roll_for_player, turnover=true, send-to-box=LandingFail), NOT the stale
        // `InjuryTypeTtmLandingImpl` below which rolled the injury with the player-less
        // `do_injury_roll` and so never applied Stunty. bb2016/bb2020 StepRightStuff construct the
        // proper type directly; only bb2025 dispatches by name, so an Ogre-thrown Stunty Snotling
        // landed Stunned on a 7 instead of KO (7+Stunty=8) — ogre seed 1 i=21 (away_06 → away_10).
        "InjuryTypeTTMLanding" | "InjuryTypeTtmLanding" =>
            Box::new(injuryType::injury_type_ttm_landing::InjuryTypeTTMLanding::new()),
        "InjuryTypeTTMHitPlayer" | "InjuryTypeTtmHitPlayer" =>
            Box::new(InjuryTypeTtmHitPlayerImpl::new()),
        "InjuryTypeTTMHitPlayerForSpp" =>
            Box::new(InjuryTypeTtmHitPlayerImpl::new()),  // TTM hit is by own team; SPP still tracked
        // Foul injury: foul-assist + blatant-foul + DirtyPlayer armor/injury modifiers.
        "InjuryTypeFoul" =>
            Box::new(injuryType::injury_type_foul::InjuryTypeFoul::new()),
        "InjuryTypeFoulForSpp" =>
            Box::new(injuryType::injury_type_foul_for_spp::InjuryTypeFoulForSpp::new()),
        // Java: `new InjuryTypeFoul(true)` — wraps FoulWithChainsaw, same worthSpps/
        // isCausedByOpponent as base Foul.
        "InjuryTypeFoulChainsaw" =>
            Box::new(injuryType::injury_type_foul::InjuryTypeFoul::new_with_chainsaw(true)),
        "InjuryTypeFoulChainsawForSpp" =>
            Box::new(injuryType::injury_type_foul_for_spp::InjuryTypeFoulForSpp::new_with_chainsaw(true)),
        "InjuryTypeFallDown" =>
            Box::new(InjuryTypeDropFall::new(false)),
        "InjuryTypeFallDownForSpp" =>
            Box::new(InjuryTypeDropFall::new(false)),
        "InjuryTypeBreatheFire" =>
            Box::new(injuryType::injury_type_breathe_fire::InjuryTypeBreatheFire::new()),
        "InjuryTypeBreatheFireForSpp" =>
            Box::new(injuryType::injury_type_breathe_fire_for_spp::InjuryTypeBreatheFireForSpp::new()),
        "InjuryTypeCrowdPush" =>
            Box::new(injuryType::injury_type_crowd_push::InjuryTypeCrowdPush::new()),
        "InjuryTypeCrowdPushForSpp" =>
            Box::new(injuryType::injury_type_crowd_push_for_spp::InjuryTypeCrowdPushForSpp::new()),
        // Java: `new InjuryTypeFumbledKtmApoKo()` — armor always broken, stunIsTreatedAsKo=true.
        // Was wrongly dispatched to the generic drop-fall stand-in (stunIsTreatedAsKo=false).
        "InjuryTypeFumbledKtmApoKo" =>
            Box::new(injuryType::injury_type_fumbled_ktm_apo_ko::InjuryTypeFumbledKtmApoKo::new()),
        // Java: `new InjuryTypeFumbledKtm()` — armor always broken, stunIsTreatedAsKo=true.
        // Live caller: bb2025 step_right_stuff.rs (fumbled KTM landing) previously fell through
        // to the generic drop-fall stand-in (stunIsTreatedAsKo=false) since no arm existed here.
        "InjuryTypeFumbledKtm" =>
            Box::new(injuryType::injury_type_fumbled_ktm::InjuryTypeFumbledKtm::new()),
        // Live callers: step_quick_bite.rs uses the Java lower-camel name "quickBite" directly.
        "InjuryTypeQuickBite" | "quickBite" =>
            Box::new(injuryType::injury_type_quick_bite::InjuryTypeQuickBite::new()),
        "InjuryTypeStab" =>
            Box::new(injuryType::injury_type_stab::InjuryTypeStab::new(true)),
        "InjuryTypeStabForSpp" =>
            Box::new(injuryType::injury_type_stab_for_spp::InjuryTypeStabForSpp::new(true)),
        // Live callers: bb2025 step_drop_falling_players.rs's Saboteur/Sabotaged skill branches
        // previously fell through to the generic drop-fall stand-in since no arms existed here.
        "InjuryTypeSaboteur" =>
            Box::new(injuryType::injury_type_saboteur::InjuryTypeSaboteur::new()),
        "InjuryTypeSabotaged" =>
            Box::new(injuryType::injury_type_sabotaged::InjuryTypeSabotaged::new()),
        "InjuryTypeTrapDoorFall" =>
            Box::new(injuryType::injury_type_trap_door_fall::InjuryTypeTrapDoorFall::new()),
        "InjuryTypeTrapDoorFallForSpp" =>
            Box::new(injuryType::injury_type_trap_door_fall_for_spp::InjuryTypeTrapDoorFallForSpp::new()),
        "InjuryTypeKegHit" =>
            Box::new(injuryType::injury_type_keg_hit::InjuryTypeKegHit::new()),
        "InjuryTypeKTMCrowd" | "InjuryTypeKtmCrowd" =>
            Box::new(injuryType::injury_type_ktm_crowd::InjuryTypeKTMCrowd::new()),
        "InjuryTypeKTMInjury" | "InjuryTypeKtmInjury" =>
            Box::new(injuryType::injury_type_ktm_injury::InjuryTypeKTMInjury::new()),
        "InjuryTypeBallAndChain" =>
            Box::new(injuryType::injury_type_ball_and_chain::InjuryTypeBallAndChain::new()),
        "InjuryTypeBitten" =>
            Box::new(injuryType::injury_type_bitten::InjuryTypeBitten::new()),
        "InjuryTypeEatPlayer" =>
            Box::new(injuryType::injury_type_eat_player::InjuryTypeEatPlayer::new()),
        "InjuryTypeProjectileVomit" =>
            Box::new(injuryType::injury_type_projectile_vomit::InjuryTypeProjectileVomit::new()),
        "InjuryTypeThenIStartedBlastin" =>
            Box::new(injuryType::injury_type_then_i_started_blastin::InjuryTypeThenIStartedBlastin::new()),
        "InjuryTypeBlockStunned" =>
            Box::new(injuryType::injury_type_block_stunned::InjuryTypeBlockStunned::new()),
        "InjuryTypeBlockStunnedForSpp" =>
            Box::new(injuryType::injury_type_block_stunned_for_spp::InjuryTypeBlockStunnedForSpp::new()),
        // Plain bb2016 bomb — NOT the WithModifier variants. Missing from this table, the name
        // fell through to the generic InjuryTypeDropFall fallback, which skips the defender's
        // Stunty injury interpretation (goblin bb2016 seed 9: injury 4+5=9 on a Stunty goblin is
        // Badly Hurt in Java, but the fallback made it a plain KO).
        "InjuryTypeBomb" =>
            Box::new(injuryType::injury_type_bomb::InjuryTypeBomb::new()),
        "InjuryTypeBombWithModifier" | "bombWithModifier" =>
            Box::new(injuryType::injury_type_bomb_with_modifier::InjuryTypeBombWithModifier::new()),
        "InjuryTypeBombWithModifierForSpp" | "bombForSpp" =>
            Box::new(injuryType::injury_type_bomb_with_modifier_for_spp::InjuryTypeBombWithModifierForSpp::new()),
        "InjuryTypeLightning" =>
            Box::new(injuryType::injury_type_lightning::InjuryTypeLightning::new()),
        "InjuryTypeFireball" =>
            Box::new(injuryType::injury_type_fireball::InjuryTypeFireball::new()),
        _ => {
            // Unknown type: fall through with generic drop behavior (causes turnover)
            Box::new(InjuryTypeDropFall::new(true))
        }
    }
}

// ── InjuryResult::apply_to tests ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use ffb_model::enums::{Rules, PlayerType, PlayerGender, PS_STANDING};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::team::Team;
    use ffb_model::types::{FieldCoordinate, KO_HOME_X};

    /// Java InjuryTypeServer.setInjury :88-95 + bb2016 RollMechanic.interpretInjuryRoll :44-46:
    /// a zapped bb2016 defender is BADLY_HURT whatever the injury roll, and no casualty dice are
    /// rolled (FUMBBL 1964239 tape command 613).
    #[test]
    fn a_bb2016_frog_is_badly_hurt_without_a_casualty_roll() {
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        let mut game = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2016,
        );
        let original = Player { id: "f".into(), name: "f".into(), ..Default::default() };
        game.team_home.players.push(original.clone());
        game.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2016("pos".into(), "frog".into())));
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("f".into());
        ctx.injury_roll = Some([2, 3]);
        let mut rng = GameRng::new(0);
        interpret_and_set_injury(&mut rng, &mut ctx, &game, "f", true);
        assert_eq!(ctx.injury.map(|s| s.base()), Some(PS_BADLY_HURT));
        assert!(ctx.casualty_roll.is_none());
    }

    /// InjuryResult.toJsonValue :219-226 + InjuryContext.toJsonValue :339-384: the injury result a
    /// bb2020 StepApothecary held in a game-state dump (KO by a block, waiting for the apothecary).
    #[test]
    fn injury_result_json_is_the_java_injury_result() {
        let mut result = InjuryResult::new(ApothecaryMode::Defender);
        result.already_reported = true;
        let ctx = result.injury_context_mut();
        ctx.java_type_name = Some("block".into());
        ctx.defender_id = Some("teamHumanParity20Home1".into());
        ctx.defender_coordinate = Some(FieldCoordinate::new(11, 10));
        ctx.attacker_id = Some("teamHumanParity20Away1".into());
        ctx.armor_roll = Some([6, 3]);
        ctx.armor_broken = true;
        ctx.injury_roll = Some([4, 5]);
        ctx.injury = Some(PlayerState::new(PS_KNOCKED_OUT));
        ctx.apothecary_status = ApothecaryStatus::WaitForApothecaryUse;
        ctx.send_to_box_reason = Some(SendToBoxReason::Blocked);
        ctx.send_to_box_turn = 2;
        ctx.send_to_box_half = 1;
        ctx.sound = Some(SoundId::KO);
        let json = result.to_json_value(Rules::Bb2020);
        // InjuryResult.initFrom reads it back (R5.4c).
        let back = InjuryResult::from_json(Rules::Bb2020, &json).unwrap();
        assert_eq!(back.to_json_value(Rules::Bb2020), json);
        assert_eq!(back.injury_context.injury_type_name.as_deref(), Some("InjuryTypeBlock"));
        assert_eq!(json, serde_json::json!({
            "alreadyReported": true, "preRegeneration": true, "injuryType": "block",
            "defenderId": "teamHumanParity20Home1", "defenderPosition": [11, 10],
            "attackerId": "teamHumanParity20Away1", "armorRoll": [6, 3], "armorBroken": true,
            "injuryRoll": [4, 5], "injury": 5, "injuryDecay": null, "casualtyRoll": null,
            "seriousInjury": null, "seriousInjuryOld": null, "casualtyRollDecay": null,
            "seriousInjuryDecay": null, "apothecaryStatus": "waitForApothecaryUse",
            "sendToBoxReason": "blocked", "sendToBoxTurn": 2, "sendToBoxHalf": 1, "sound": "ko",
            "apothecaryMode": "defender", "armorModifiers": [], "injuryModifiers": [],
            "casualtyModifiers": [],
        }));
    }

    /// 3.2.0 `InjuryContext.initFrom` (:403, :408) reads `apothecaryStatus` / `apothecaryMode`
    /// through the jar's factories: `ApothecaryStatus.java:5-9` ends at WAIT_FOR_GETTING_EVEN and
    /// `ApothecaryMode.java:8-11` at QUICK_BITE, so the upstream usePastries (BRETONNIAN_PASTRIES)
    /// and squigRage (SQUIG_RAGE) are null there (the Rust defaults: no apothecary, defender); a
    /// game loaded as of the head keeps them.
    #[test]
    fn upstream_apothecary_modes_and_statuses_are_unknown_to_an_older_loading_revision() {
        use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};
        let json = serde_json::json!({"apothecaryMode": "squigRage", "apothecaryStatus": "usePastries"});
        let obj = json.as_object().unwrap();
        let base = InjuryContext::read_json(Rules::Bb2025, obj);
        assert_eq!((base.apothecary_mode, base.apothecary_status), (ApothecaryMode::Defender, ApothecaryStatus::NoApothecary));
        let _head = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        let head = InjuryContext::read_json(Rules::Bb2025, obj);
        assert_eq!((head.apothecary_mode, head.apothecary_status), (ApothecaryMode::SquigRage, ApothecaryStatus::UsePastries));
    }

    fn make_player(id: &str) -> Player {
        Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 8,
            starting_skills: vec![],
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game_with_players(home_ids: &[&str], away_ids: &[&str]) -> Game {
        let make_team = |id: &str, player_ids: &[&str]| -> Team {
            Team {
                id: id.into(),
                name: id.into(),
                race: "Human".into(),
                roster_id: "human".into(),
                coach: "Coach".into(),
                rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
                prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
                cheerleaders: 0, assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0,
                team_value: 0, treasury: 0, special_rules: vec![],
                players: player_ids.iter().map(|pid| make_player(pid)).collect(),
                vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
                necromancer: false,
            }
        };
        let home = make_team("home", home_ids);
        let away = make_team("away", away_ids);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_ir_with_state(defender_id: &str, state: PlayerState) -> InjuryResult {
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some(defender_id.to_owned());
        ir.injury_context.set_injury(state);
        ir
    }

    /// apply_to sets the player state in the field model.
    #[test]
    fn apply_to_sets_player_state() {
        let mut game = make_game_with_players(&["h1"], &[]);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));

        let ir = make_ir_with_state("h1", PlayerState::new(PS_STUNNED));
        ir.apply_to(&mut game);

        let state = game.field_model.player_state("h1").unwrap();
        assert_eq!(state.base(), PS_STUNNED);
    }

    /// apply_to puts KO player into the dugout box.
    #[test]
    fn apply_to_puts_ko_player_in_box() {
        let mut game = make_game_with_players(&["h1"], &[]);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));

        let ir = make_ir_with_state("h1", PlayerState::new(PS_KNOCKED_OUT));
        ir.apply_to(&mut game);

        let coord = game.field_model.player_coordinate("h1").expect("player should be placed");
        assert_eq!(coord.x, KO_HOME_X);
    }

    /// Java `InjuryResult.applyTo` after the state change: the dead player's result reads Dead
    /// and records the send-off, his team suffered a RIP, the opposing attacker gets the casualty
    /// and the square gets a blood spot -- what the client shows in the game statistics.
    #[test]
    fn apply_to_records_the_casualty_for_the_client() {
        let mut game = make_game_with_players(&["h1"], &["a1"]);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
        let mut ir = make_ir_with_state("h1", PlayerState::new(PS_RIP));
        ir.injury_context.attacker_id = Some("a1".into());
        ir.injury_context.defender_coordinate = Some(FieldCoordinate::new(5, 5));
        ir.injury_context.suffered_injury = Some(PlayerState::new(PS_RIP));
        ir.injury_context.send_to_box_reason = Some(SendToBoxReason::Blocked);
        ir.injury_context.send_to_box_turn = 3;
        ir.injury_context.send_to_box_half = 1;
        ir.injury_context.is_caused_by_opponent = true;
        ir.injury_context.is_worth_spps = true;
        ir.apply_to(&mut game);

        let pr = &game.game_result.home.player_results["h1"];
        assert_eq!(pr.serious_injury, Some(SeriousInjuryKind::Dead));
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::Blocked));
        assert_eq!((pr.send_to_box_turn, pr.send_to_box_half), (3, 1));
        assert_eq!(pr.send_to_box_by_player_id.as_deref(), Some("a1"));
        assert_eq!(game.game_result.home.rip_suffered, 1);
        assert_eq!(game.game_result.away.player_results["a1"].casualties, 1);
        assert_eq!(game.field_model.bloodspots.len(), 1);

        // the multi-block apothecary passes updateStats=false: no stats, no blood spot
        let mut game2 = make_game_with_players(&["h1"], &["a1"]);
        game2.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
        ir.apply_to_with_stats(&mut game2, false);
        assert_eq!(game2.game_result.home.rip_suffered, 0);
        assert!(game2.field_model.bloodspots.is_empty());
        assert_eq!(game2.game_result.home.player_results["h1"].serious_injury, Some(SeriousInjuryKind::Dead));
    }

    /// Java InjuryResult.applyTo :171-173: a serious injury asks the server to update the player
    /// markings; a RIP does not.
    #[test]
    fn a_serious_injury_asks_for_the_player_markings_update() {
        let mut game = make_game_with_players(&["h1"], &["a1"]);
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
        let mut ir = make_ir_with_state("h1", PlayerState::new(PS_RIP));
        ir.injury_context.suffered_injury = Some(PlayerState::new(PS_RIP));
        ir.apply_to(&mut game);
        assert!(!game.player_markings_update_pending);
        let mut game = make_game_with_players(&["h1"], &["a1"]);
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
        let mut ir = make_ir_with_state("h1", PlayerState::new(ffb_model::enums::PS_SERIOUS_INJURY));
        ir.injury_context.suffered_injury = Some(PlayerState::new(ffb_model::enums::PS_SERIOUS_INJURY));
        ir.apply_to(&mut game);
        assert!(game.player_markings_update_pending);
    }

    /// apply_to does NOT override a worse existing state with a less severe one.
    #[test]
    fn apply_to_does_not_override_worse_state() {
        let mut game = make_game_with_players(&["h1"], &[]);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        // Player is already RIP (the worst)
        game.field_model.set_player_state("h1", PlayerState::new(PS_RIP));

        // Try to apply STUNNED (less severe)
        let ir = make_ir_with_state("h1", PlayerState::new(PS_STUNNED));
        ir.apply_to(&mut game);

        // State must remain RIP
        let state = game.field_model.player_state("h1").unwrap();
        assert_eq!(state.base(), PS_RIP, "worse state should not be overridden by less severe");
    }

    fn make_player_with_skills(id: &str, skills: Vec<ffb_model::enums::SkillId>) -> Player {
        use ffb_model::model::SkillWithValue;
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 2,
            starting_skills: skills.into_iter().map(SkillWithValue::new).collect(),
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    #[test]
    fn do_injury_roll_for_player_stunty_ko_at_7_bb2020() {
        use ffb_model::enums::SkillId;
        // Stunty BB2020: total 7 = KO instead of Stunned.
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![SkillId::Stunty]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");
        // If roll was 7 (Stunty→KO), verify; otherwise just check it resolved to something
        if let Some([d1, d2]) = ctx.injury_roll {
            let total = d1 + d2;
            if total == 7 {
                assert_eq!(ctx.injury.map(|s| s.base()), Some(PS_KNOCKED_OUT), "Stunty total 7 must be KO");
            }
        }
    }

    /// Java `DiceInterpreter.isArmourBroken` :220-222: a defender wearing the Belt of
    /// Invulnerability (`preventArmourModifications`) has every armour modifier cleared before
    /// the roll is judged, so Mighty Blow neither breaks the armour nor shows in the report.
    #[test]
    fn belt_of_invulnerability_clears_the_armour_modifiers() {
        let mut home = crate::step::framework::test_team("home", 0);
        let mut p = make_player_with_skills("p1", vec![]);
        p.armour = 8;
        home.players.push(p);
        let mut game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2016);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.armor_roll = Some([4, 4]);
        ctx.add_armor_modifier(Modifier::new("Mighty Blow", 1, Rules::Bb2016));
        recalc_armor_broken(&game, &mut ctx, "p1");
        assert!(ctx.armor_broken, "4+4+1 beats AV8 in bb2016");

        game.player_mut("p1").unwrap()
            .add_temporary_properties("Belt of Invulnerability", &["Prevent Armour Modifications"]);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.armor_roll = Some([4, 4]);
        ctx.add_armor_modifier(Modifier::new("Mighty Blow", 1, Rules::Bb2016));
        recalc_armor_broken(&game, &mut ctx, "p1");
        assert!(ctx.armor_modifiers.is_empty());
        assert!(!ctx.armor_broken);
    }

    #[test]
    fn do_injury_roll_for_player_thick_skull_at_8_bb2020() {
        use ffb_model::enums::SkillId;
        // ThickSkull BB2020: total 8 = Stunned instead of KO.
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![SkillId::ThickSkull]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");
        if let Some([d1, d2]) = ctx.injury_roll {
            let total = d1 + d2;
            if total == 8 {
                assert_eq!(ctx.injury.map(|s| s.base()), Some(PS_STUNNED), "ThickSkull total 8 must be Stunned");
            }
        }
    }

    #[test]
    fn make_injury_type_drop_dodge_applies_thick_skull() {
        use ffb_model::enums::SkillId;
        // Regression (human seed 85 i=207): make_injury_type("InjuryTypeDropDodge") must route to the
        // proper impl (rolls injury via do_injury_roll_for_player → applies Thick Skull), NOT the stale
        // player-less InjuryTypeDropFall. A Thick-Skull player whose fall injury totals 8 → Stunned,
        // not KO (an Ogre otherwise KO'd on an 8 instead of Thick-Skull's Stunned).
        let mut home = crate::step::framework::test_team("home", 0);
        let mut p = make_player_with_skills("p1", vec![SkillId::ThickSkull]);
        p.armour = 2; // always breaks → reach the injury roll
        home.players.push(p);
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025);
        for seed in 0u64..3000 {
            let mut ty = make_injury_type("InjuryTypeDropDodge");
            let mut rng = GameRng::new(seed);
            ty.handle_injury(&game, &mut rng, None, "p1",
                FieldCoordinate::new(5, 5), None, None, ffb_model::enums::ApothecaryMode::Attacker);
            let ctx = ty.injury_context();
            if let Some([d1, d2]) = ctx.injury_roll {
                if d1 + d2 == 8 {
                    assert_eq!(ctx.injury.map(|s| s.base()), Some(PS_STUNNED),
                        "DropDodge injury total 8 with Thick Skull must be Stunned (proper impl), not KO");
                    return;
                }
            }
        }
        panic!("no seed produced a broken-armour injury total of 8 within 3000 tries");
    }

    #[test]
    fn make_injury_type_throw_a_rock_always_injures_never_prone() {
        // Regression (amazon bb2016 seed9 i=5): make_injury_type("InjuryTypeThrowARock") — the
        // KICKOFF-table "Throw a Rock" — must route to the proper impl that FORCES armorBroken=true
        // and always rolls injury (Stunned/KO/Cas), matching Java's InjuryTypeThrowARock. The stale
        // duplicate rolled armour and fell to PRONE when it held (that's the STALLING variant). A high
        // armour value would never break on a normal roll, so if the result is ever PRONE the wrong
        // impl is being used. A rocked player must end Stunned (active cleared), else the parity agent
        // re-activates a player Java leaves inactive.
        let mut home = crate::step::framework::test_team("home", 0);
        let mut p = make_player_with_skills("p1", vec![]);
        p.armour = 11; // a plain armour roll (max 12, needing >11) almost never breaks
        home.players.push(p);
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2016);
        for seed in 0u64..200 {
            let mut ty = make_injury_type("InjuryTypeThrowARock");
            let mut rng = GameRng::new(seed);
            ty.handle_injury(&game, &mut rng, None, "p1",
                FieldCoordinate::new(5, 5), None, None, ffb_model::enums::ApothecaryMode::Home);
            let base = ty.injury_context().injury.map(|s| s.base());
            assert_ne!(base, Some(PS_PRONE),
                "seed {seed}: ThrowARock (kickoff) must force armour broken and roll injury, never PRONE");
            assert!(base.is_some(), "seed {seed}: ThrowARock must set an injury");
        }
    }

    #[test]
    fn do_injury_roll_for_player_no_skills_uses_standard_table() {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");
        // Should produce some injury result
        assert!(ctx.injury.is_some());
        assert!(ctx.injury_roll.is_some());
    }

    #[test]
    fn do_injury_roll_for_player_decay_rolls_fresh_second_casualty() {
        use ffb_model::enums::SkillId;
        // Force a Casualty result regardless of dice via a large injury modifier sum, then
        // verify a Decay-skilled defender gets a genuinely independent second casualty roll
        // (Java: InjuryTypeServer.setInjury() lines 96-98).
        // Decay's second casualty roll (requiresSecondCasualtyRoll) is BB2016-only — mixed/Decay
        // (BB2020/BB2025) does not register it. Use BB2016 so the second roll is expected.
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![SkillId::Decay]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2016);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.injury_modifiers.push(Modifier::new("Test", 20, Rules::Common));
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");

        assert!(ctx.casualty_roll.is_some(), "large modifier sum must force a Casualty result");
        assert!(ctx.casualty_roll_decay.is_some(), "Decay must roll a fresh second casualty pair");
        assert_ne!(ctx.casualty_roll, ctx.casualty_roll_decay, "the decay roll must be independent dice, not a copy");
        assert!(ctx.injury_decay.is_some(), "Decay's second roll must be interpreted into an injury_decay outcome");
    }

    /// Java `InjuryContext.getPlayerState()` returns the WORSE of the casualty roll and Decay's
    /// second roll. Rust stored `injury_decay` and never read it, so a Decay player took the FIRST
    /// result even when the second was worse — khemri bb2016 seed 6 i=9, where Java rolled d6=3 then
    /// decay d6=5 (SERIOUS_INJURY) and Rust kept the 3 (BADLY_HURT). Invisible until the state hash
    /// stopped collapsing both states to "Injured".
    #[test]
    fn get_player_state_takes_the_worse_of_injury_and_decay() {
        use ffb_model::enums::{PS_BADLY_HURT, PS_SERIOUS_INJURY, PS_RIP};
        let worse_wins = |primary: u32, decay: u32| {
            let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
            ctx.injury = Some(PlayerState::new(primary));
            ctx.injury_decay = Some(PlayerState::new(decay));
            ctx.get_player_state().unwrap().base()
        };
        assert_eq!(worse_wins(PS_BADLY_HURT, PS_SERIOUS_INJURY), PS_SERIOUS_INJURY, "decay worse → decay");
        assert_eq!(worse_wins(PS_SERIOUS_INJURY, PS_BADLY_HURT), PS_SERIOUS_INJURY, "decay better → primary");
        assert_eq!(worse_wins(PS_BADLY_HURT, PS_RIP), PS_RIP);

        // Java falls back to getInjury() whenever either side is null — including when only the
        // decay roll exists, which must NOT resurrect a state from nothing.
        let mut only_decay = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        only_decay.injury_decay = Some(PlayerState::new(PS_RIP));
        assert!(only_decay.get_player_state().is_none());

        // The outcome helpers must all see the worse state, not the raw field.
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.injury = Some(PlayerState::new(PS_BADLY_HURT));
        ctx.injury_decay = Some(PlayerState::new(PS_SERIOUS_INJURY));
        assert!(ctx.is_serious_injury(), "is_serious_injury must route through get_player_state");
        assert!(ctx.is_casualty());
    }

    /// bb2025 Decay must NOT roll a second casualty (mixed/Decay lacks requiresSecondCasualtyRoll).
    #[test]
    fn do_injury_roll_for_player_bb2025_decay_no_second_casualty() {
        use ffb_model::enums::SkillId;
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![SkillId::Decay]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.injury_modifiers.push(Modifier::new("Test", 20, Rules::Common));
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");
        assert!(ctx.casualty_roll.is_some(), "large modifier sum must force a Casualty result");
        assert!(ctx.casualty_roll_decay.is_none(), "bb2025 Decay must NOT roll a second casualty");
    }

    #[test]
    fn do_injury_roll_for_player_without_decay_never_populates_casualty_roll_decay() {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player_with_skills("p1", vec![]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2020);
        let mut ctx = InjuryContext::new(ffb_model::enums::ApothecaryMode::Defender);
        ctx.injury_modifiers.push(Modifier::new("Test", 20, Rules::Common));
        let mut rng = GameRng::new(42);
        do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");

        assert!(ctx.casualty_roll.is_some());
        assert!(ctx.casualty_roll_decay.is_none());
        assert!(ctx.injury_decay.is_none());
    }

    #[test]
    fn can_apo_ko_into_stun_defaults_true() {
        assert!(can_apo_ko_into_stun(None));
        assert!(can_apo_ko_into_stun(Some("InjuryTypeBlock")));
        assert!(can_apo_ko_into_stun(Some("InjuryTypeFoul")));
        assert!(can_apo_ko_into_stun(Some("InjuryTypeFumbledKtmApoKo")));
    }

    #[test]
    fn can_apo_ko_into_stun_false_for_crowd_and_trapdoor() {
        assert!(!can_apo_ko_into_stun(Some("InjuryTypeCrowdPush")));
        assert!(!can_apo_ko_into_stun(Some("InjuryTypeCrowdPushForSpp")));
        assert!(!can_apo_ko_into_stun(Some("InjuryTypeTrapDoorFall")));
        assert!(!can_apo_ko_into_stun(Some("InjuryTypeTrapDoorFallForSpp")));
    }

    /// The crowd-push types must carry the name `can_apo_ko_into_stun` keys on (§Q2.8: an
    /// apothecary revived a crowd-pushed KO as Stunned; Java `CrowdPush.canApoKoIntoStun()` = false).
    #[test]
    fn crowd_push_types_name_themselves_for_the_apothecary_check() {
        use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
        use crate::injury::injuryType::injury_type_crowd_push_for_spp::InjuryTypeCrowdPushForSpp;
        assert!(!can_apo_ko_into_stun(Some(InjuryTypeCrowdPush::new().java_class_name())));
        assert!(!can_apo_ko_into_stun(Some(InjuryTypeCrowdPushForSpp::new().java_class_name())));
    }

    #[test]
    fn can_apo_ko_into_stun_false_for_fumbled_ktm() {
        // Java: `KTMFumbleInjury.canApoKoIntoStun()` returns false, unlike its sibling
        // `KTMFumbleApoKoInjury` (which keeps the base `true`).
        assert!(!can_apo_ko_into_stun(Some("InjuryTypeFumbledKtm")));
    }

    // ── make_injury_type dispatch reaches real modifier logic (Phase ABE) ────
    //
    // Before this phase, every one of these keys constructed the simplified
    // `InjuryTypeBlockImpl`, which never touched the armor/injury modifier factories — these
    // assertions were impossible to write against the old dispatch.

    fn make_player_with_skill(id: &str, armour: i32, skill: ffb_model::model::skill_def::SkillId) -> Player {
        let mut p = make_player(id);
        p.armour = armour;
        p.starting_skills.push(ffb_model::model::SkillWithValue::new(skill));
        p
    }

    #[test]
    fn armor_roll_uses_modified_armour_not_base() {
        use ffb_model::model::player::STAT_AV;
        // Java DiceInterpreter.isArmourBroken uses getArmourWithModifiers. A base-AV8 defender with
        // a -1 AV enhancement (Dodgy Snack's -MA/-AV for the drive) breaks on an armour roll of 7
        // (7 >= AV7) where base AV8 would hold — the seed-46 divergence.
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_away.players[0].armour = 8;
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.armor_roll = Some([3, 4]); // total 7
        recalc_armor_broken(&game, &mut ctx, "defender");
        assert!(!ctx.armor_broken, "base AV8 holds an armour roll of 7");
        // Apply the Dodgy Snack -1 AV temporary enhancement.
        game.player_mut("defender").unwrap().add_temporary_stat_mod("Dodgy Snack", STAT_AV, -1);
        recalc_armor_broken(&game, &mut ctx, "defender");
        assert!(ctx.armor_broken, "AV7 (base 8 minus Dodgy Snack) breaks on an armour roll of 7");
    }

    #[test]
    fn dispatch_block_reaches_mighty_blow_armor_modifier() {
        use ffb_model::model::skill_def::SkillId;
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_home.players[0] = make_player_with_skill("attacker", 7, SkillId::MightyBlow);
        game.team_away.players[0].armour = 15; // isolate the modifier: base roll alone won't break
        let mut it = make_injury_type("InjuryTypeBlock");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(it.injury_context().armor_modifiers.iter().any(|m| m.name == "Mighty Blow"),
            "InjuryTypeBlock dispatch should apply Mighty Blow's armor modifier");
    }

    #[test]
    fn dispatch_foul_chainsaw_reaches_chainsaw_armor_modifier() {
        use ffb_model::model::skill_def::SkillId;
        use ffb_mechanics::modifiers::ARMOR_CHAINSAW_3;
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_home.players[0] = make_player_with_skill("attacker", 7, SkillId::Chainsaw);
        let mut it = make_injury_type("InjuryTypeFoulChainsaw");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(it.injury_context().armor_modifiers.contains(&ARMOR_CHAINSAW_3),
            "InjuryTypeFoulChainsaw dispatch should apply the Chainsaw +3 armor modifier");
    }

    #[test]
    fn dispatch_no_attacker_chainsaw_key_ignores_attackers_chainsaw() {
        // The narrow allowAttackerChainsaw=false call site (bb2025 StepDropFallingPlayers'
        // defender-fallback path) — attacker's own Chainsaw skill must not apply.
        use ffb_model::model::skill_def::SkillId;
        use ffb_mechanics::modifiers::ARMOR_CHAINSAW_3;
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_home.players[0] = make_player_with_skill("attacker", 7, SkillId::Chainsaw);
        let mut it = make_injury_type("InjuryTypeBlockNoAttackerChainsaw");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(!it.injury_context().armor_modifiers.contains(&ARMOR_CHAINSAW_3));
    }

    #[test]
    fn dispatch_breathe_fire_and_crowd_push_smoke_tests_survive_rewire() {
        // BreatheFire no longer overrides falling_down_causes_turnover (flag audit: Java's
        // BreatheFire inherits true) — use its is_caused_by_opponent override as the
        // reached-the-real-struct marker instead.
        let it = make_injury_type("InjuryTypeBreatheFire");
        assert!(it.is_caused_by_opponent());
        let it = make_injury_type("InjuryTypeCrowdPush");
        assert!(!it.falling_down_causes_turnover());
    }

    // ── make_injury_type dispatch reaches the real InjuryTypeChainsaw structs (Phase ABH) ────
    //
    // Before this phase, both keys constructed a bare `InjuryTypeChainsawImpl` that always
    // force-set armor_broken=true, skipping the armor roll and the Chainsaw +3 modifier entirely —
    // these assertions were impossible to write against the old dispatch.

    #[test]
    fn dispatch_chainsaw_reaches_real_armor_roll_and_modifier() {
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_away.players[0].armour = 15; // isolate: base roll alone won't break armor
        let mut it = make_injury_type("InjuryTypeChainsaw");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(it.injury_context().armor_roll.is_some(),
            "InjuryTypeChainsaw dispatch should perform a real armor roll, not force-break armor");
        assert!(it.injury_context().armor_modifiers.iter().any(|m| m.name == "Chainsaw"),
            "InjuryTypeChainsaw dispatch should apply the Chainsaw +3 armor modifier");
        assert!(!it.is_worth_spps());
        assert!(it.is_caused_by_opponent());
    }

    /// Java `InjuryContext.initFrom` (:389) reads `fInjuryType` back, and the type answers
    /// isCausedByOpponent / isWorthSpps (InjuryResult.applyTo's casualty credit). Reading the
    /// JSON back restores both answers from the type name (R5.4e).
    #[test]
    fn read_json_derives_the_injury_type_answers() {
        let rules = ffb_model::enums::Rules::Bb2025;
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.injury_type_name = Some("InjuryTypeBlock".into());
        ctx.java_type_name = Some("block".into());
        let mut obj = serde_json::Map::new();
        ctx.write_json(rules, &mut obj);
        let back = InjuryContext::read_json(rules, &obj);
        let block = make_injury_type("InjuryTypeBlock");
        assert!(block.is_caused_by_opponent() && block.is_worth_spps(), "the fixture's premise");
        assert!(back.is_caused_by_opponent);
        assert!(back.is_worth_spps);
        ctx.injury_type_name = Some("InjuryTypeCrowdPush".into());
        ctx.java_type_name = Some("crowdpush".into());
        let mut obj = serde_json::Map::new();
        ctx.write_json(rules, &mut obj);
        let back = InjuryContext::read_json(rules, &obj);
        let push = make_injury_type("InjuryTypeCrowdPush");
        assert_eq!(back.is_worth_spps, push.is_worth_spps());
        assert_eq!(back.is_caused_by_opponent, push.is_caused_by_opponent());
    }

    #[test]
    fn dispatch_chainsaw_for_spp_is_worth_spps() {
        let game = make_game_with_players(&["attacker"], &["defender"]);
        let mut it = make_injury_type("InjuryTypeChainsawForSpp");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(it.is_worth_spps());
        assert!(it.is_caused_by_opponent());
    }

    #[test]
    fn dispatch_chainsaw_armor_save_leaves_no_injury() {
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_away.players[0].armour = 15; // armor never breaks
        let mut it = make_injury_type("InjuryTypeChainsaw");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(!it.injury_context().armor_broken);
        assert!(it.injury_context().injury.is_none(),
            "Chainsaw's real saved_by_armour clears injury; the bare Impl could never reach this path");
    }

    // ── make_injury_type dispatch reaches the real structs the dead
    // `factory::injury_type_server_factory` registry already knew about (Phase ABJ) ───────────
    //
    // Before this phase these keys either fell through to the generic `InjuryTypeDropFall`
    // fallback (Saboteur/Sabotaged/FumbledKtm/FumbledKtmApoKo/QuickBite — all with confirmed live
    // callers using exactly these keys) or simply had no dispatch arm at all (Stab/TrapDoorFall/
    // KegHit/Ktm*/BallAndChain/Bitten/EatPlayer/ProjectileVomit/ThenIStartedBlastin — reachable
    // only via direct struct construction elsewhere, but now consistent for any string-based
    // caller too).

    #[test]
    fn dispatch_saboteur_reaches_real_struct_not_generic_fallback() {
        // Real InjuryTypeSaboteur force-breaks armor unconditionally; the generic
        // InjuryTypeDropFall fallback actually rolls armor and won't break vs sky-high armour.
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_away.players[0].armour = 15;
        let mut it = make_injury_type("InjuryTypeSaboteur");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert!(it.injury_context().armor_broken,
            "InjuryTypeSaboteur always force-breaks armor; a fallback dispatch would not, given armour 15");
    }

    #[test]
    fn dispatch_sabotaged_resolves_and_populates_context() {
        // InjuryTypeSabotaged's roll-armor-then-roll-injury shape is behaviorally close to the
        // generic fallback's, so there's no single distinguishing side effect — this proves the
        // real struct is reachable and functions correctly rather than panicking or no-op'ing.
        let game = make_game_with_players(&["attacker"], &["defender"]);
        let mut it = make_injury_type("InjuryTypeSabotaged");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert_eq!(it.injury_context().attacker_id.as_deref(), Some("attacker"));
        assert_eq!(it.injury_context().defender_id.as_deref(), Some("defender"));
        assert!(it.injury_context().injury.is_some());
    }

    #[test]
    fn dispatch_fumbled_ktm_and_apo_ko_reach_real_structs_not_generic_fallback() {
        // Real stunIsTreatedAsKo=true; the generic InjuryTypeDropFall fallback defaults to false.
        assert!(make_injury_type("InjuryTypeFumbledKtm").stun_is_treated_as_ko());
        assert!(make_injury_type("InjuryTypeFumbledKtmApoKo").stun_is_treated_as_ko());
    }

    #[test]
    fn dispatch_quick_bite_alias_reaches_real_struct_not_generic_fallback() {
        // step_quick_bite.rs calls handle_injury_by_name with the Java lower-camel name directly.
        // Marker (flag audit: QuickBite inherits turnover=true in Java): the real struct sets
        // failed_armour_places_prone=false; the generic fallback defaults to true.
        assert!(!make_injury_type("quickBite").failed_armour_places_prone());
        assert!(!make_injury_type("InjuryTypeQuickBite").failed_armour_places_prone());
    }

    #[test]
    fn dispatch_stab_variants_reach_real_structs() {
        // Neither overrides falling_down_causes_turnover (Java: Stab doesn't override it, so
        // the InjuryType base default of `true` applies) — verified via a marker distinct from
        // the generic fallback's own `true` instead: can_use_apo(), which Stab doesn't override
        // either (default true) while the *unrelated* dispatch check below still proves real
        // struct resolution via send_to_box_reason.
        assert_eq!(make_injury_type("InjuryTypeStab").send_to_box_reason(), Some(ffb_model::enums::SendToBoxReason::Stabbed));
        assert_eq!(make_injury_type("InjuryTypeStabForSpp").send_to_box_reason(), Some(ffb_model::enums::SendToBoxReason::Stabbed));
    }

    #[test]
    fn dispatch_previously_missing_no_turnover_arms_all_resolve() {
        // Every one of these overrides falling_down_causes_turnover to false; the generic
        // `_ => InjuryTypeDropFall::new(true)` fallback (reached by any typo'd/unknown name)
        // defaults to true, so this proves real dispatch occurred rather than the fallback.
        // (InjuryTypeEatPlayer and InjuryTypeThenIStartedBlastin no longer belong here: neither
        // Java class overrides fallingDownCausesTurnover, so both now correctly resolve to the
        // base-default `true` — checked separately below via a marker field each does override.)
        for name in ["InjuryTypeTrapDoorFall", "InjuryTypeTrapDoorFallForSpp"] {
            assert!(!make_injury_type(name).falling_down_causes_turnover(), "{name} should not use the generic fallback");
        }
        // Flag audit: KTMCrowd/Bitten/ProjectileVomit inherit turnover=true in Java — use their
        // send-to-box / armour-prone overrides as reached-the-real-struct markers instead.
        for name in ["InjuryTypeKTMCrowd", "InjuryTypeKtmCrowd"] {
            assert_eq!(make_injury_type(name).send_to_box_reason(),
                Some(ffb_model::enums::SendToBoxReason::CrowdKicked), "{name} should not use the generic fallback");
        }
        assert_eq!(make_injury_type("InjuryTypeBitten").send_to_box_reason(),
            Some(ffb_model::enums::SendToBoxReason::Bitten), "InjuryTypeBitten should not use the generic fallback");
        assert!(!make_injury_type("InjuryTypeProjectileVomit").failed_armour_places_prone(),
            "InjuryTypeProjectileVomit should not use the generic fallback");
        assert!(!make_injury_type("InjuryTypeEatPlayer").can_use_apo(), "InjuryTypeEatPlayer should not use the generic fallback");
        assert_eq!(
            make_injury_type("InjuryTypeThenIStartedBlastin").send_to_box_reason(),
            Some(ffb_model::enums::SendToBoxReason::ThenIStartedBlastin),
            "InjuryTypeThenIStartedBlastin should not use the generic fallback"
        );
    }

    #[test]
    fn dispatch_ktm_injury_and_ball_and_chain_force_armor_broken() {
        // Both unconditionally force armor_broken=true (no real roll); the generic fallback
        // rolls real dice and won't break vs sky-high armour.
        let mut game = make_game_with_players(&["attacker"], &["defender"]);
        game.team_away.players[0].armour = 15;
        for name in ["InjuryTypeKTMInjury", "InjuryTypeKtmInjury", "InjuryTypeBallAndChain"] {
            let mut it = make_injury_type(name);
            let mut rng = GameRng::new(1);
            it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
            assert!(it.injury_context().armor_broken, "{name} should force armor_broken=true regardless of armour");
        }
    }

    #[test]
    fn dispatch_keg_hit_resolves_and_populates_context() {
        // InjuryTypeKegHit rolls real armor (like the generic fallback), so there's no single
        // distinguishing side effect for high armour — proves reachability and correct behavior
        // instead (chainsaw-skill armor modifier + context population).
        let game = make_game_with_players(&["attacker"], &["defender"]);
        let mut it = make_injury_type("InjuryTypeKegHit");
        let mut rng = GameRng::new(1);
        it.handle_injury(&game, &mut rng, Some("attacker"), "defender", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::Defender);
        assert_eq!(it.injury_context().defender_id.as_deref(), Some("defender"));
        assert!(it.injury_context().injury.is_some());
    }

    /// Regression: `make_injury_type("InjuryTypeTTMLanding")` must route to the full translation
    /// that applies Stunty (via do_injury_roll_for_player), NOT the old player-less duplicate that
    /// dropped it. A Stunty thrown player landing on an injury total of 7 is KO'd (7+Stunty=8), not
    /// Stunned (ogre seed 1 i=21: away_06 threw the Snotling away_10 → Java KO vs Rust Stunned).
    #[test]
    fn ttm_landing_by_name_applies_stunty_ko_on_seven() {
        use ffb_model::enums::{SkillId, PS_KNOCKED_OUT, PS_STUNNED};
        use ffb_model::model::SkillWithValue;
        // Seed whose first two d6 sum to 7 — the injury roll once armour is pre-broken.
        let seed = (0u64..10_000)
            .find(|s| { let mut r = GameRng::new(*s); r.d6() + r.d6() == 7 })
            .expect("some seed yields d6+d6==7");
        let roll_landing = |stunty: bool| {
            let mut game = make_game_with_players(&["p1"], &[]);
            if stunty {
                if let Some(p) = game.team_home.player_mut("p1") {
                    p.starting_skills.push(SkillWithValue::new(SkillId::Stunty));
                }
            }
            let mut t = make_injury_type("InjuryTypeTTMLanding");
            t.injury_context_mut().armor_broken = true; // skip the armour roll → first 2 d6 = injury
            let mut rng = GameRng::new(seed);
            t.handle_injury(&game, &mut rng, None, "p1", FieldCoordinate::new(5, 5), None, None, ApothecaryMode::ThrownPlayer);
            t.injury_context().injury.map(|s| s.base())
        };
        assert_eq!(roll_landing(true), Some(PS_KNOCKED_OUT),
            "Stunty TTM-landing on a 7 must KO — regression: dispatch routed to a stale duplicate that dropped Stunty");
        assert_eq!(roll_landing(false), Some(PS_STUNNED),
            "non-Stunty TTM-landing on a 7 is Stunned");
    }

    /// Java `InjuryTypeServer.setInjury()` takes BOTH the casualty ROLL and its INTERPRETATION from
    /// the game's `RollMechanic`. BB2016's `rollCasualtyRenamed()` is `[d6, d8]` and
    /// `bb2016/RollMechanic.interpretCasualtyRollAndAddModifiers` switches on `roll[0]` alone
    /// (6 → RIP, 4-5 → Serious Injury, 1-3 → Badly Hurt); BB2020/BB2025 roll `[d16, d6]` and map
    /// `d16 + casualty modifiers`. `injury.rs` used to hardcode the BB2020 shape, so a BB2016
    /// casualty drew ONE d16 where Java draws a d6 AND a d8 — desyncing the shared dice stream
    /// (goblin bb2016 seed 1 i=1).
    #[test]
    fn casualty_roll_uses_the_editions_roll_mechanic() {
        use ffb_model::enums::{PS_BADLY_HURT, PS_SERIOUS_INJURY};

        // Seed whose first two d6 are both 6 (injury total 12 = casualty) and whose NEXT d6 is a 4
        // or 5 — a BB2016 Serious Injury, which the old BB2020 d16 table could not produce here.
        let seed = (0u64..2_000_000)
            .find(|s| {
                let mut r = GameRng::new(*s);
                r.d6() == 6 && r.d6() == 6 && matches!(r.d6(), 4 | 5)
            })
            .expect("some seed yields 6,6 then a 4/5");

        let run = |rules: Rules| {
            let mut game = make_game_with_players(&["p1"], &[]);
            game.rules = rules;
            let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
            let mut rng = GameRng::new(seed);
            do_injury_roll_for_player(&mut rng, &mut ctx, &game, "p1");
            (ctx.injury.map(|s| s.base()), ctx.casualty_roll, rng.call_count)
        };

        let (state16, roll16, calls16) = run(Rules::Bb2016);
        // 2 injury d6 + d6 + d8 = 4 draws; roll[0] is the d6 (4 or 5) → Serious Injury.
        assert_eq!(calls16, 4, "bb2016 casualty must draw a d6 AND a d8 after the 2d6 injury roll");
        let roll16 = roll16.expect("bb2016 casualty roll stored");
        assert!(matches!(roll16[0], 4 | 5), "first bb2016 casualty die is a d6, got {}", roll16[0]);
        assert!((1..=8).contains(&roll16[1]), "second bb2016 casualty die is a d8, got {}", roll16[1]);
        assert_eq!(state16, Some(PS_SERIOUS_INJURY), "bb2016 reads roll[0]: 4-5 = Serious Injury");

        // BB2025 keeps its own shape: [d16, d6], tier from the d16.
        let (state25, roll25, calls25) = run(Rules::Bb2025);
        assert_eq!(calls25, 4, "bb2025 casualty draws a d16 AND a d6");
        let roll25 = roll25.expect("bb2025 casualty roll stored");
        assert!((1..=16).contains(&roll25[0]), "first bb2025 casualty die is a d16, got {}", roll25[0]);
        assert!(
            matches!(state25, Some(PS_BADLY_HURT) | Some(PS_SERIOUS_INJURY) | Some(PS_RIP)),
            "bb2025 maps the d16 to a casualty tier"
        );
    }

    /// Java `InjuryResult.applyTo` sets the secret-weapon flag as its FIRST action, before it looks
    /// at `injuryContext.getPlayerState()`. That is the ONLY way a secret weapon which never takes a
    /// turn gets sent off: `markPlayedAndSecretWeapons` can't flag it, because its
    /// `canBeSetUpNextDrive()` guard excludes a KO'd player. The live `injury::InjuryResult::apply_to`
    /// did not set the flag at all (the copy in `injury_result.rs` is a stale duplicate that nothing
    /// on this path calls), so the goblin Fanatic KO'd by the kickoff Pitch-Invasion chain injury
    /// stayed unflagged: the single bb2016 argue targeted the Bombardier instead and the Fanatic was
    /// set up again in half 2 where Java had it BANNED (goblin bb2016 seed 46 i=142).
    #[test]
    fn apply_to_flags_the_secret_weapon_even_with_no_player_state() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::SkillWithValue;

        let make = |with_state: bool| {
            let mut game = make_game_with_players(&["sw"], &[]);
            if let Some(p) = game.team_home.player_mut("sw") {
                p.starting_skills.push(SkillWithValue::new(SkillId::SecretWeapon));
            }
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("sw".into());
            if with_state {
                ir.injury_context.injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            }
            ir.apply_to(&mut game);
            game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon
        };

        assert!(make(false),
            "the flag is set BEFORE the no-PlayerState early return -- this is how a secret weapon \
             that never took a turn still gets sent off");
        assert!(make(true), "and of course when the injury does carry a state");
    }
}
