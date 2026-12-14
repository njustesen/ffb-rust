/// Translation of com.fumbbl.ffb.server.injury.modification.InjuryContextModification<T>.
///
/// Java: abstract generic class with default pipeline in modifyArmour() / modifyInjury().
/// Rust: trait with default method implementations; each concrete type overrides the hooks
/// it needs. The generic type parameter T (params) is replaced by ModificationParams
/// passed directly — OldPro stores its extra state as struct fields.
use ffb_model::enums::SkillId;
use ffb_model::enums::PlayerAction;
use ffb_model::model::SkillUse;
use ffb_model::injury::context::InjuryModification;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::injury::InjuryContext;
use crate::injury::modification::ModificationParams;
use crate::mechanic::roll_mechanic_for;
use ffb_mechanics::modifiers::Modifier;

fn defender_is_dwarf(game: &Game, defender_id: &str) -> bool {
    game.player(defender_id).map(|p| p.keywords.iter().any(|k| k.eq_ignore_ascii_case("dwarf"))).unwrap_or(false)
}

/// Java: `getSkill().getArmorModifiers()` for the skills whose behaviours register an
/// InjuryContextModification (the skill classes' `registerModifier(new StaticArmourModifier(..))` /
/// `VariableArmourModifier`). The Rust default `applyArmourModification` was a no-op, so every
/// ADD_ARMOUR_MODIFIER special (Crushing Blow, Ram, Slayer, Ghostly Flames, Dwarfen Scourge) re-
/// evaluated the armour without its +N and never fired (star tier: Mighty Zug, bb2020).
pub(crate) fn skill_armour_modifiers(skill: SkillId, game: &Game, defender_id: &str) -> Vec<Modifier> {
    let r = game.rules;
    match skill {
        SkillId::CrushingBlow => vec![Modifier::new("Crushing Blow", 1, r)],
        SkillId::Ram => vec![Modifier::new("Ram", 1, r)],
        SkillId::Slayer => vec![Modifier::new("Slayer", 1, r)],
        SkillId::GhostlyFlames => vec![Modifier::new("Ghostly Flames", 4, r)],
        SkillId::DwarfenScourge =>
            vec![Modifier::new("DwarfenScourge", if defender_is_dwarf(game, defender_id) { 2 } else { 1 }, r)],
        SkillId::DwarvenScourge =>
            vec![Modifier::new("DwarvenScourge", if defender_is_dwarf(game, defender_id) { 2 } else { 1 }, r)],
        _ => vec![],
    }
}

/// Java: `getSkill().getInjuryModifiers()` for the same skills (StaticInjuryModifierAttacker /
/// VariableInjuryModifierAttacker). Both Scourge classes name their injury modifier
/// "DwarfenScourge".
pub(crate) fn skill_injury_modifiers(skill: SkillId, game: &Game, defender_id: &str) -> Vec<Modifier> {
    let r = game.rules;
    match skill {
        SkillId::Ram => vec![Modifier::new("Ram", 1, r)],
        SkillId::Slayer => vec![Modifier::new("Slayer", 1, r)],
        SkillId::BrutalBlock => vec![Modifier::new("Brutal Block", 1, r)],
        SkillId::ToxinConnoisseur => vec![Modifier::new("Toxin Connoisseur", 1, r)],
        SkillId::DwarfenScourge | SkillId::DwarvenScourge =>
            vec![Modifier::new("DwarfenScourge", if defender_is_dwarf(game, defender_id) { 2 } else { 1 }, r)],
        _ => vec![],
    }
}

/// Java: IInjuryContextModification interface + InjuryContextModification abstract class.
pub trait InjuryContextModification: Send + Sync {
    // ── Identifying information ──────────────────────────────────────────────

    /// Java: skillUse() — which SkillUse enum value this modification represents.
    fn skill_use(&self) -> SkillUse;

    /// Java: validInjuryTypes — Set<Class<? extends InjuryType>>.
    /// Returns the Java simple class names this modification applies to.
    fn valid_types(&self) -> &'static [&'static str];

    /// Java: requiresConditionalReRollSkill() — default false; OldPro returns true.
    fn requires_conditional_re_roll_skill(&self) -> bool { false }

    /// Upstream IInjuryContextModification.appliesToDefender() (0909, §U1.5 DWARFEN_GRIT):
    /// default false; only DwarfenGritModification is true, so at 3.2.0 every modification is
    /// the attacker's and the filters on it are no-ops.
    fn applies_to_defender(&self) -> bool { false }

    /// Java: isValidType(InjuryType) — check if the injury type is in validInjuryTypes.
    fn is_valid_type(&self, injury_type_name: &str) -> bool {
        self.valid_types().contains(&injury_type_name)
    }

    // ── Skill identity ───────────────────────────────────────────────────────

    /// Java: getSkill() / setSkill() — the skill that owns this modification.
    /// Stored as numeric ID to avoid lifetime complexity.
    fn skill_id(&self) -> Option<SkillId>;
    fn set_skill_id(&mut self, id: SkillId);

    // ── Armour modification pipeline ─────────────────────────────────────────

    /// Java: modifyArmour(GameState, InjuryContext, InjuryType) → bool.
    ///
    /// Full pipeline: check ignoresArmourModifiersFromSkills, check
    /// allowedForAttackerAndDefenderTeams, call tryArmourRollModification,
    /// then modifyArmourInternal. On success: set modification + used_skill on the
    /// copy, store it as modified_injury_context.
    fn modify_armour(
        &self,
        game: &Game,
        rng: &mut GameRng,
        injury_ctx: &mut InjuryContext,
        injury_type_name: &'static str,
    ) -> bool {
        let defender_id = match injury_ctx.defender_id.as_deref() {
            Some(id) => id.to_owned(),
            None => return false,
        };
        // Java :35 `context(injuryContext)`: the existing modified context, else a new one.
        let (new_ctx, reused) = context(injury_ctx, self.skill_use());
        let mut params = ModificationParams::new(game, rng, new_ctx, injury_type_name);
        // Java :40-43: !ignoresArmourModifiersFromSkills && allowed... && try... && internal.
        if !self.defender_ignores_armour_modifications(game, &defender_id)
            && self.allowed_for_attacker_and_defender_teams(game, injury_ctx)
            && self.try_armour_roll_modification(&params)
            && self.modify_armour_internal(&mut params)
        {
            params.new_context.set_modification(InjuryModification::ARMOUR);
            if let Some(id) = self.skill_id() {
                params.new_context.set_used_skill_id(id);
            }
            injury_ctx.modified_injury_context = Some(Box::new(params.new_context));
            return true;
        }
        // Java worked on the existing modified context in place; it stays on the injury context.
        if reused {
            injury_ctx.modified_injury_context = Some(Box::new(params.new_context));
        }
        false
    }

    /// Java: tryArmourRollModification(T params) — gate check; default false.
    fn try_armour_roll_modification(&self, params: &ModificationParams) -> bool { false }

    /// Java: modifyArmourInternal(T params) — applies prepareArmourParams, checks
    /// armourModificationCantHelp, then applyArmourModification.
    fn modify_armour_internal(&self, params: &mut ModificationParams) -> bool {
        self.prepare_armour_params(params);
        // Re-evaluate armor_broken after prepare step.
        let defender_id = params.new_context.defender_id.clone().unwrap_or_default();
        recalc_armor_broken_for_params(params, &defender_id);

        if self.armour_modification_cant_help(params) {
            return false;
        }

        params.new_context.clear_armor_modifiers();
        self.apply_armour_modification(params);
        recalc_armor_broken_for_params(params, &defender_id);
        true
    }

    /// Java: prepareArmourParams(T params) — default calls applyArmourModification.
    fn prepare_armour_params(&self, params: &mut ModificationParams) {
        self.apply_armour_modification(params);
    }

    /// Java: armourModificationCantHelp(T params) — default: can't help if armor NOT broken.
    fn armour_modification_cant_help(&self, params: &ModificationParams) -> bool {
        !params.new_context.armor_broken
    }

    /// Java: applyArmourModification(T params) — default: add skill's armor modifiers.
    fn apply_armour_modification(&self, params: &mut ModificationParams) {
        // Java: params.getNewContext().addArmorModifiers(skill.getArmorModifiers())
        if let Some(skill) = self.skill_id() {
            let defender = params.new_context.defender_id.clone().unwrap_or_default();
            let mods = skill_armour_modifiers(skill, params.game, &defender);
            params.new_context.add_armor_modifiers(mods);
        }
    }

    // ── Injury modification pipeline ─────────────────────────────────────────

    /// Java: modifyInjury(GameState, InjuryContext, InjuryType) → bool.
    fn modify_injury(
        &self,
        game: &Game,
        rng: &mut GameRng,
        injury_ctx: &mut InjuryContext,
        injury_type_name: &'static str,
    ) -> bool {
        if !self.try_injury_modification(game, injury_ctx, injury_type_name) {
            return false;
        }
        // Java :87 `context(injuryContext)`: the existing modified context, else a new one.
        let (mut new_ctx, reused) = context(injury_ctx, self.skill_use());
        if self.allowed_for_attacker_and_defender_teams(game, injury_ctx)
            && self.modify_injury_internal(game, rng, &mut new_ctx)
        {
            new_ctx.set_modification(InjuryModification::INJURY);
            if let Some(id) = self.skill_id() {
                new_ctx.set_used_skill_id(id);
            }
            injury_ctx.modified_injury_context = Some(Box::new(new_ctx));
            return true;
        }
        if reused {
            injury_ctx.modified_injury_context = Some(Box::new(new_ctx));
        }
        false
    }

    /// Java: tryInjuryModification(Game, InjuryContext, InjuryType) — gate; default false.
    fn try_injury_modification(&self, game: &Game, ctx: &InjuryContext, injury_type_name: &str) -> bool { false }

    /// Java: modifyInjuryInternal(ModifiedInjuryContext, GameState) — default: add
    /// skill's injury modifiers and re-interpret the roll.
    fn modify_injury_internal(&self, game: &Game, _rng: &mut GameRng, ctx: &mut InjuryContext) -> bool {
        // Java: injuryContext.addInjuryModifiers(getSkill().getInjuryModifiers()) -- this was
        // missing, so the re-interpretation saw the same roll and could never change the injury.
        // Concrete types that RE_ROLL_INJURY override this entirely.
        if let Some(skill) = self.skill_id() {
            let defender = ctx.defender_id.clone().unwrap_or_default();
            ctx.add_injury_modifiers(skill_injury_modifiers(skill, game, &defender));
        }
        let old_injury = ctx.injury;
        let new_injury = self.interpret_injury(game, ctx);
        if old_injury != new_injury {
            ctx.injury = new_injury;
            return true;
        }
        false
    }

    // ── Shared helpers ───────────────────────────────────────────────────────

    /// Java: allowedForAttackerAndDefenderTeams — default: differentTeams.
    fn allowed_for_attacker_and_defender_teams(&self, game: &Game, ctx: &InjuryContext) -> bool {
        self.different_teams(game, ctx)
    }

    /// Java: differentTeams — attacker is null OR attacker.team != defender.team.
    fn different_teams(&self, game: &Game, ctx: &InjuryContext) -> bool {
        let attacker_team = ctx.attacker_id.as_deref()
            .and_then(|id| game.player_team_id(id));
        let defender_team = ctx.defender_id.as_deref()
            .and_then(|id| game.player_team_id(id));
        attacker_team.is_none() || attacker_team != defender_team
    }

    /// Java: interpretInjury(GameState, InjuryContext) — re-run roll mechanic on context.
    fn interpret_injury(&self, game: &Game, ctx: &mut InjuryContext) -> Option<ffb_model::enums::PlayerState> {
        let mechanic = roll_mechanic_for(game.rules);
        mechanic.interpret_injury_roll(game, ctx)
    }

    /// Java: UtilCards.hasUnusedSkillWithProperty(defender, ignoresArmourModifiersFromSkills).
    /// Stub: always false until UtilCards is fully ported.
    fn defender_ignores_armour_modifications(&self, game: &Game, defender_id: &str) -> bool {
        game.player(defender_id).map(|p| p.has_unused_skill_with_property(
            ffb_model::model::property::named_properties::NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
            .unwrap_or(false)
    }

    /// Helper: is the acting player blitzing and in the attacker role?
    fn acting_player_is_blitzing_attacker(&self, game: &Game, ctx: &InjuryContext) -> bool {
        let acting_id = game.acting_player.player_id.as_deref();
        let attacker_id = ctx.attacker_id.as_deref();
        if acting_id.is_none() || acting_id != attacker_id {
            return false;
        }
        game.acting_player.player_action == Some(PlayerAction::Blitz)
    }

    /// Helper: acting player has tacklezones.
    fn acting_player_has_tacklezones(&self, game: &Game) -> bool {
        game.acting_player.player_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .map(|s| s.has_tacklezones())
            .unwrap_or(false)
    }
}

// ── Free helpers ─────────────────────────────────────────────────────────────

/// Java `InjuryContextModification.context(InjuryContext)` (:152-157): the injury context's
/// modified context when it has one (taken out; `true`), else `newContext` (`false`).
pub fn context(injury_ctx: &mut InjuryContext, skill_use: SkillUse) -> (InjuryContext, bool) {
    match injury_ctx.modified_injury_context.take() {
        Some(existing) => (*existing, true),
        None => (clone_for_modification(injury_ctx, skill_use), false),
    }
}

/// Clone the base InjuryContext into a new context for modification,
/// setting the skill_use field (Java: newContext.setSkillUse(skillUse())).
pub fn clone_for_modification(base: &InjuryContext, skill_use: SkillUse) -> InjuryContext {
    let mut ctx = base.clone();
    ctx.modified_injury_context = None; // ModifiedInjuryContext never nests further
    // Java `newContext(injuryContext)` copies the injury type, the three modifier sets, attacker,
    // defender, position, armour roll and state, injury roll, injury and the apothecary fields.
    // The casualty roll, the serious injury and their Decay twins are NOT copied: the new
    // context has them only if its own interpretation rolls them. Cloned, a Savage Mauling
    // re-roll that turned a casualty into a stun still reported the first casualty roll
    // (halfling + Grak v khemri + Wilhelm Chaney bb2025 seed 8).
    ctx.casualty_roll = None;
    ctx.casualty_roll_decay = None;
    ctx.serious_injury = None;
    ctx.serious_injury_decay = None;
    ctx.injury_decay = None;
    ctx.original_serious_injury = None;
    ctx.set_skill_use_modification(skill_use);
    ctx
}

/// Recalculate armor_broken for the new_context in a ModificationParams.
/// Java: DiceInterpreter.isArmourBroken(gameState, context) inside modifyArmourInternal.
fn recalc_armor_broken_for_params(params: &mut ModificationParams, defender_id: &str) {
    // The same evaluation as the armour roll itself: `defender.getArmourWithModifiers()` and the
    // edition's rule. This read the BASE armour, so against a defender whose armour is modified
    // (a stat injury, a prayer, a snack) Crushing Blow was judged no help where Java offers it
    // and rolls the alternate injury (bretonnian + Mighty Zug v renegades bb2025 seed 10).
    crate::injury::recalc_armor_broken(params.game, &mut params.new_context, defender_id);
}

#[cfg(test)]
mod armour_with_modifiers_tests {
    use super::*;
    use ffb_model::enums::{ApothecaryMode, Rules};
    use crate::step::framework::test_team;

    /// Java `InjuryContextModification.newContext`: armour roll, injury roll and injury are
    /// copied, the casualty roll and the serious injury are not.
    #[test]
    fn the_new_context_carries_no_casualty_roll() {
        let mut base = InjuryContext::new(ApothecaryMode::Defender);
        base.defender_id = Some("d".into());
        base.armor_roll = Some([5, 4]);
        base.armor_broken = true;
        base.injury_roll = Some([6, 6]);
        base.casualty_roll = Some([6, 6]);
        base.casualty_roll_decay = Some([1, 1]);
        let ctx = clone_for_modification(&base, SkillUse::RE_ROLL_INJURY);
        assert_eq!(ctx.armor_roll, Some([5, 4]));
        assert!(ctx.armor_broken);
        assert_eq!(ctx.injury_roll, Some([6, 6]));
        assert_eq!(ctx.defender_id.as_deref(), Some("d"));
        assert_eq!(ctx.casualty_roll, None);
        assert_eq!(ctx.casualty_roll_decay, None);
        assert!(ctx.serious_injury.is_none() && ctx.serious_injury_decay.is_none());
    }

    /// Java context(:152-157): an injury context that already holds a modified context is
    /// modified further, not replaced by a fresh copy of the base (newContext only when none).
    #[test]
    fn context_reuses_the_existing_modified_context() {
        let mut base = InjuryContext::new(ApothecaryMode::Defender);
        base.defender_id = Some("d".into());
        base.injury_roll = Some([2, 2]);
        let mut alternate = base.clone();
        alternate.injury_roll = Some([6, 5]);
        base.modified_injury_context = Some(Box::new(alternate));
        let (ctx, reused) = context(&mut base, SkillUse::RE_ROLL_INJURY);
        assert!(reused);
        assert_eq!(ctx.injury_roll, Some([6, 5]));
        assert!(base.modified_injury_context.is_none(), "taken out while it is worked on");
        let (fresh, reused) = context(&mut base, SkillUse::RE_ROLL_INJURY);
        assert!(!reused);
        assert_eq!(fresh.injury_roll, Some([2, 2]));
    }

    /// Java modifyInjury(:85-97): a failed modification of a reused context leaves it on the
    /// injury context (Java worked on that object in place).
    #[test]
    fn a_failed_injury_modification_keeps_the_existing_modified_context() {
        struct Gate;
        impl InjuryContextModification for Gate {
            fn skill_use(&self) -> SkillUse { SkillUse::RE_ROLL_INJURY }
            fn valid_types(&self) -> &'static [&'static str] { &["Block"] }
            fn skill_id(&self) -> Option<SkillId> { None }
            fn set_skill_id(&mut self, _id: SkillId) {}
            fn try_injury_modification(&self, _g: &Game, _c: &InjuryContext, _t: &str) -> bool { true }
            // Same team: allowedForAttackerAndDefenderTeams fails.
            fn allowed_for_attacker_and_defender_teams(&self, _g: &Game, _c: &InjuryContext) -> bool { false }
        }
        let game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut base = InjuryContext::new(ApothecaryMode::Defender);
        base.defender_id = Some("d".into());
        let mut alternate = base.clone();
        alternate.injury_roll = Some([6, 5]);
        base.modified_injury_context = Some(Box::new(alternate));
        assert!(!Gate.modify_injury(&game, &mut GameRng::new(0), &mut base, "Block"));
        assert_eq!(base.modified_injury_context.as_ref().and_then(|c| c.injury_roll), Some([6, 5]));
    }

    /// Java modifyArmourInternal: `params.getDiceInterpreter().isArmourBroken(gameState, newContext)`
    /// reads `getArmourWithModifiers()`.
    #[test]
    fn the_recheck_reads_the_modified_armour() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "d".into(), armour: 9, ..Default::default()
        });
        // Armour lowered by one for the drive: 9 on the sheet, 8 with modifiers.
        game.player_mut("d").unwrap().add_temporary_stat_mod("test", ffb_model::model::player::STAT_AV, -1);
        assert_eq!(game.player("d").unwrap().armour_with_modifiers(), 8);
        let mut rng = GameRng::new(1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("d".into());
        // 7 + Crushing Blow = 8: breaks the modified armour, not the 9 on the sheet.
        ctx.armor_roll = Some([4, 3]);
        let mut params = ModificationParams::new(&game, &mut rng, ctx, "Block");
        recalc_armor_broken_for_params(&mut params, "d");
        let bare = params.new_context.armor_broken;
        params.new_context.add_armor_modifiers(vec![Modifier::new("Crushing Blow", 1, Rules::Bb2025)]);
        recalc_armor_broken_for_params(&mut params, "d");
        assert!(!bare && params.new_context.armor_broken);
    }
}
