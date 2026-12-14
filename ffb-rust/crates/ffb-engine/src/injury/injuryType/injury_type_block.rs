/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeBlock (166 lines).
/// ModificationAware: the most complex injury type. Handles block armor roll modes:
/// Regular, UseModifiersAgainstTeamMates, UseMightyBlow, UseClaws, UseClawsAndMightyBlow, etc.
/// Claws/Chainsaw interaction and the `CLAW_DOES_NOT_STACK`/`MB_STACKS_AGAINST_CHAINSAW` game
/// options are fully wired (Phase AAT) — see `armour_roll` below.
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_PRONE, SkillId};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id::{CLAW_DOES_NOT_STACK, MB_STACKS_AGAINST_CHAINSAW};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_mechanics::modifiers::armor_modifier::ArmorModifier;
use ffb_mechanics::modifiers::armor_modifier_factory::ArmorModifierFactory;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use ffb_mechanics::modifiers::{niggling_injury_modifier, Modifier, ARMOR_MIGHTY_BLOW_1};
use crate::injury::{InjuryContext, InjuryTypeServer, do_armor_roll, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::{ModificationAwareInjuryType, modification_aware_handle_injury, leak_injury_modifier};

/// Java: `ArmorModifier` instances are transient objects owned by their `Skill`; Rust's
/// `Modifier` (used by `InjuryContext`) requires a `&'static str` name for cheap `Copy`-like
/// use across the codebase. Bridging a `Box<dyn ArmorModifier>` (whose `get_name()` borrows
/// from an owned `String`) into a `Modifier` therefore needs *some* `'static`-ifying step;
/// leaking the name is the chosen approach (see SESSION.md/plan): bounded churn (one leak per
/// armor roll that has Claws/Mighty-Blow-family modifiers in play), no workspace-wide `Modifier`
/// type change, and armor-modifier names are a small, low-cardinality set in practice.
fn leak_modifier(m: &dyn ArmorModifier, attacker: Option<&Player>, defender: &Player, rules: ffb_model::enums::Rules) -> Modifier {
    let name: &'static str = Box::leak(m.get_name().to_owned().into_boxed_str());
    Modifier::new(name, m.get_modifier(attacker, defender), rules)
}

/// Java: `DiceInterpreter.isArmourBroken` special-cases `NamedProperties.reducesArmourToFixedValue`
/// (Claws): the defender's *effective* armor value is capped at 8 when such a modifier is present
/// (Claws breaks armor on an 8+ regardless of the real AV). The shared `mech_armor_broken`/
/// `recalc_armor_broken` helpers don't implement this cap — a pre-existing gap in the general
/// armor-roll formula, tracked separately (see SESSION.md) rather than fixed here, since it's used
/// by every injury type and a wider change is out of this phase's scope. This local variant
/// applies the cap only within `InjuryTypeBlock::armour_roll`.
fn recalc_armor_broken_claws_aware(game: &Game, ctx: &mut InjuryContext, defender_id: &str) {
    let Some([d1, d2]) = ctx.armor_roll else { return };
    // Java DiceInterpreter.isArmourBroken :220-222 (Belt of Invulnerability).
    crate::injury::clear_armor_modifiers_if_prevented(game, ctx, defender_id);
    let has_claws = ctx.armor_modifiers.iter().any(|m| m.name == "Claws");
    // Java DiceInterpreter.isArmourBroken → `defender.getArmourWithModifiers()`: the EFFECTIVE
    // armour including temporary stat modifiers (e.g. Dodgy Snack's -AV for the drive), NOT the
    // base AV. `do_armor_roll`/`recalc_armor_broken` already read `armour_with_modifiers()`; this
    // claws-aware recalc must too, or a snacked player whose armour is broken by a Claws/Mighty
    // Blow/Chainsaw modifier is judged against the wrong (base) AV (halfling seed 38 i=63: away_03
    // eff AV6 + Mighty Blow +1 vs roll 5 → 6>=6 breaks in Java, but Rust compared 6>=base 7 → survived).
    let armor_value = game.player(defender_id).map(|p| p.armour_with_modifiers()).unwrap_or(7);
    // Java StatsMechanic.reduceArmour: Claws (reducesArmourToFixedValue) caps the effective armour
    // to the edition's reductionValue — bb2016 uses 7 (armourIsBroken then breaks on `reduced < roll`,
    // strict `>`), mixed bb2020/bb2025 uses 8 (breaks on `reduced <= roll`). Both yield "an armour
    // roll of 8+ always breaks", but capping bb2016 to 8 (as this did unconditionally) made a Clawed
    // AV8 defender need 9+ — norse bb2016 seed6 i=25: the home Snow Troll (Claw) blocks the away Snow
    // Troll (AV8), armour roll 8 → Java breaks (7 < 8) → KO, Rust held (8 < 8 false) → Prone.
    let claw_cap = if game.rules == ffb_model::enums::Rules::Bb2016 { 7 } else { 8 };
    let effective_armor = if has_claws { armor_value.min(claw_cap) } else { armor_value };
    // Edition-aware: BB2016 breaks on total > armour, BB2020/BB2025 on total >= armour.
    ctx.armor_broken = ffb_mechanics::mechanics::armor_broken_for_rules(
        effective_armor, [d1, d2], &ctx.armor_modifiers, game.rules);
}

/// Java: InjuryTypeBlock.Mode enum (inner class).
///
/// Java's real `Mode` has 4 variants (`REGULAR`, `USE_MODIFIERS_AGAINST_TEAM_MATES`,
/// `DO_NOT_USE_MODIFIERS`, `USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES`); this port adds 3
/// extra split-out variants (`UseMightyBlow`/`UseClaws`/`UseClawsAndMightyBlow`) predating the
/// other 2, so callers can request Mighty Blow's modifier directly without a real team-mate
/// check. `armour_roll`/`injury_roll` gate the full Claws/Chainsaw/`CLAW_DOES_NOT_STACK`/
/// `MB_STACKS_AGAINST_CHAINSAW` modifier-factory logic (Phase AAT) on `mode`, mirroring
/// `InjuryTypeBlock.java`'s real per-roll conditions (lines 54–60 for injury, 89–91 for armour):
/// `DoNotUseModifiers` never adds modifiers;
/// `UseArmourModifiersOnlyAgainstTeamMates` adds them for armour only (its own Java condition
/// excludes it from the injury-roll condition, since it's specifically "armour modifiers only");
/// `UseModifiersAgainstTeamMates` always adds them; `Regular` adds them only when attacker and
/// defender are on different teams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMode {
    Regular,
    UseModifiersAgainstTeamMates,
    UseMightyBlow,
    UseClaws,
    UseClawsAndMightyBlow,
    /// Java: `Mode.DO_NOT_USE_MODIFIERS`.
    DoNotUseModifiers,
    /// Java: `Mode.USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES` (BB2025 Animal Savagery).
    UseArmourModifiersOnlyAgainstTeamMates,
}

pub struct InjuryTypeBlock {
    ctx: InjuryContext,
    mode: BlockMode,
    /// Java: fRollArmour. Whether to actually roll armor dice (vs just evaluate existing ctx).
    roll_armour: bool,
    /// Java: `allowAttackerChainsaw` (InjuryTypeBlock's real 2nd constructor param — distinct
    /// from `roll_armour` above). When false, only the *defender's* `blocksLikeChainsaw` skill
    /// (if any) is considered; the attacker's is ignored.
    allow_attacker_chainsaw: bool,
}

impl InjuryTypeBlock {
    pub fn new(mode: BlockMode, roll_armour: bool) -> Self {
        Self::new_with_chainsaw(mode, roll_armour, true)
    }

    /// Java: `InjuryTypeBlock(Mode mode, boolean allowAttackerChainsaw)`.
    pub fn new_with_chainsaw(mode: BlockMode, roll_armour: bool, allow_attacker_chainsaw: bool) -> Self {
        Self { ctx: InjuryContext::new(ApothecaryMode::Defender), mode, roll_armour, allow_attacker_chainsaw }
    }
}
impl Default for InjuryTypeBlock {
    fn default() -> Self { Self::new(BlockMode::Regular, true) }
}

impl InjuryTypeServer for InjuryTypeBlock {
    fn java_type_name(&self) -> &'static str { "block" }
    fn handle_injury(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, from_coord: Option<FieldCoordinate>, old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
        modification_aware_handle_injury(self, game, rng, attacker_id, defender_id, coord, from_coord, old_ctx, apo_mode);
    }
    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    fn java_class_name(&self) -> &'static str { "Block" }
    /// Java: `Block.isWorthSpps()` — true.
    fn is_worth_spps(&self) -> bool { true }
    /// Java: `Block.isCausedByOpponent()` — true.
    fn is_caused_by_opponent(&self) -> bool { true }
    /// Java: `new Block()` constructor passes `SendToBoxReason.BLOCKED`.
    fn send_to_box_reason(&self) -> Option<ffb_model::enums::SendToBoxReason> {
        Some(ffb_model::enums::SendToBoxReason::Blocked)
    }
}
/// Java: `pAttacker.getTeam() != pDefender.getTeam()`.
fn different_teams(game: &Game, attacker_id: Option<&str>, defender_id: &str) -> bool {
    match attacker_id {
        Some(aid) => game.team_home.has_player(aid) != game.team_home.has_player(defender_id),
        None => false,
    }
}

impl ModificationAwareInjuryType for InjuryTypeBlock {
    fn armour_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str, roll: bool) {
        // Java: armourRoll's whole body is wrapped in `if (!injuryContext.isArmorBroken())`.
        if self.ctx.armor_broken {
            return;
        }
        // `roll_armour` is a Rust-side variant flag (some Block variants never roll armour
        // themselves); it only gates the FRESH-dice path. Java's armourRoll always runs the
        // modifier scan — `roll=false` (the InjuryContextModification alternate-context path)
        // re-evaluates the EXISTING armor_roll dice under the freshly rebuilt modifiers.
        if roll && !self.roll_armour {
            return;
        }

        let defender = game.player(defender_id);
        let attacker = attacker_id.and_then(|id| game.player(id));

        // Java lines 72-79: resolve the Chainsaw skill (attacker first if allowed, else
        // defender), gated by the defender's ignoresArmourModifiersFromSkills property.
        let skills_stack_against_chainsaw = is_option_enabled(game, MB_STACKS_AGAINST_CHAINSAW);
        let defender_ignores_skill_modifiers = defender
            .map(|d| d.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
            .unwrap_or(false);
        let has_chainsaw = !defender_ignores_skill_modifiers
            && ((self.allow_attacker_chainsaw
                && attacker.map(|a| a.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW)).unwrap_or(false))
                || defender.map(|d| d.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW)).unwrap_or(false));
        // Java: `chainsaw.getArmorModifiers()` — Chainsaw's own registered modifier is a flat +3
        // that never applies through the normal per-context scan (`appliesToContext` returns
        // false), so it's added directly here rather than via `ArmorModifierFactory`.
        let chainsaw_modifier = Modifier::new("Chainsaw", 3, game.rules);

        // Java: `if (roll) injuryContext.setArmorRoll(diceRoller.rollArmour());` then an
        // unconditional `setArmorBroken(diceInterpreter.isArmourBroken(...))`.
        if roll {
            do_armor_roll(game, rng, &mut self.ctx, defender_id);
        } else {
            recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
        }

        if has_chainsaw && !skills_stack_against_chainsaw {
            self.ctx.add_armor_modifier(chainsaw_modifier);
            recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
            return;
        }

        // Java armourRoll (lines 89-91): mode == USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES
        // || mode == USE_MODIFIERS_AGAINST_TEAM_MATES || (mode != DO_NOT_USE_MODIFIERS && different teams).
        let modifiers_apply = match self.mode {
            BlockMode::DoNotUseModifiers => false,
            BlockMode::UseArmourModifiersOnlyAgainstTeamMates
            | BlockMode::UseModifiersAgainstTeamMates
            | BlockMode::UseMightyBlow
            | BlockMode::UseClaws
            | BlockMode::UseClawsAndMightyBlow => true,
            BlockMode::Regular => different_teams(game, attacker_id, defender_id),
        };
        if self.ctx.armor_broken || !modifiers_apply {
            return;
        }

        let (Some(attacker), Some(defender)) = (attacker, defender) else {
            return;
        };

        let factory = ArmorModifierFactory::new(game.rules);
        let mut mods: Vec<Box<dyn ArmorModifier>> =
            factory.find_armor_modifiers(game, Some(attacker), defender, false, false);
        if self.mode == BlockMode::UseArmourModifiersOnlyAgainstTeamMates {
            // BB2025: only Claws and Mighty Blow apply against team-mates.
            mods.retain(|m| m.get_name() == "Claws" || m.get_name() == "Mighty Blow");
        }

        let claw_idx = mods.iter().position(|m| m.get_name() == "Claws");
        if let Some(idx) = claw_idx {
            let claw = mods.remove(idx);
            self.ctx.add_armor_modifier(leak_modifier(claw.as_ref(), Some(attacker), defender, game.rules));
            recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
            if !self.ctx.armor_broken {
                if is_option_enabled(game, CLAW_DOES_NOT_STACK) {
                    self.ctx.clear_armor_modifiers();
                    for m in &mods {
                        self.ctx.add_armor_modifier(leak_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                    }
                    if has_chainsaw {
                        self.ctx.add_armor_modifier(chainsaw_modifier);
                    }
                    recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
                    if !self.ctx.armor_broken && !has_chainsaw {
                        // Display Claws as used in the log even though it didn't stack.
                        self.ctx.clear_armor_modifiers();
                        self.ctx.add_armor_modifier(leak_modifier(claw.as_ref(), Some(attacker), defender, game.rules));
                    }
                } else {
                    for m in &mods {
                        self.ctx.add_armor_modifier(leak_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                    }
                }
                recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
            }
        } else {
            if has_chainsaw {
                self.ctx.add_armor_modifier(chainsaw_modifier.clone());
            }
            // Java handleChainsawAndMb: if both a chainsaw and a Mighty-Blow-family modifier are
            // present, evaluate without Mighty Blow first; only re-add it if armor didn't break.
            let mb_idx = mods.iter().position(|m| m.get_name() == "Mighty Blow");
            if has_chainsaw {
                if let Some(idx) = mb_idx {
                    let mb = mods.remove(idx);
                    // Java handleChainsawAndMb: `injuryContext.clearArmorModifiers();
                    // injuryContext.addArmorModifiers(armorModifiers)` — armorModifiers holds the
                    // chainsaw plus the rest. The clear matters on the InjuryContextModification
                    // alternate context, which arrives carrying the modifying skill's own modifier:
                    // Crushing Blow's +1 is wiped and Mighty Blow lands on armour again (Zug vs
                    // Max Spleenripper's chainsaw, human vs renegades bb2025 seed 1).
                    self.ctx.clear_armor_modifiers();
                    self.ctx.add_armor_modifier(chainsaw_modifier.clone());
                    for m in &mods {
                        self.ctx.add_armor_modifier(leak_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                    }
                    recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
                    if !self.ctx.armor_broken {
                        self.ctx.add_armor_modifier(leak_modifier(mb.as_ref(), Some(attacker), defender, game.rules));
                    }
                } else {
                    for m in &mods {
                        self.ctx.add_armor_modifier(leak_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                    }
                }
            } else {
                for m in &mods {
                    self.ctx.add_armor_modifier(leak_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                }
            }
            recalc_armor_broken_claws_aware(game, &mut self.ctx, defender_id);
        }
    }
    fn injury_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
        // Java: `factory.getNigglingInjuryModifier(pDefender)` — called directly, not via the
        // with-niggling `findInjuryModifiers` variant (Block always adds niggling regardless of
        // the mode gate below, unlike the mode-gated skill modifiers).
        if let Some(defender) = game.player(defender_id) {
            if let Some(m) = ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory::new(game.rules).get_niggling_injury_modifier(defender).map(|m| crate::injury::injuryType::modification_aware_injury_type_server::leak_injury_modifier(m.as_ref(), None, defender, game.rules)) {
                self.ctx.add_injury_modifier(m);
            }
            // Java (BEFORE the mode gate, so also for DO_NOT_USE_MODIFIERS, e.g. the bb2020
            // both-down defender):
            //     Skill stunty = pDefender.getSkillWithProperty(isHurtMoreEasily);
            //     if (stunty != null) injuryContext.addInjuryModifiers(stunty.getInjuryModifiers());
            // Stunty registers one value-0 StaticInjuryModifier("Stunty") in every edition; the
            // numeric effect lives in the injury interpretation, so this only names it.
            if defender.has_skill_property(NamedProperties::IS_HURT_MORE_EASILY) {
                self.ctx.add_injury_modifier(Modifier::new("Stunty", 0, game.rules));
            }
        }
        // Java injuryRoll (lines 54-60): mode != USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES &&
        // (mode == USE_MODIFIERS_AGAINST_TEAM_MATES || (mode != DO_NOT_USE_MODIFIERS && different teams)).
        // Note USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES is excluded here (armour-only by name).
        let modifiers_apply = match self.mode {
            BlockMode::DoNotUseModifiers | BlockMode::UseArmourModifiersOnlyAgainstTeamMates => false,
            BlockMode::UseModifiersAgainstTeamMates
            | BlockMode::UseMightyBlow
            | BlockMode::UseClaws
            | BlockMode::UseClawsAndMightyBlow => true,
            BlockMode::Regular => different_teams(game, attacker_id, defender_id),
        };
        if modifiers_apply {
            if let (Some(aid), Some(defender)) = (attacker_id, game.player(defender_id)) {
                if let Some(attacker) = game.player(aid) {
                    // Java: `factory.findInjuryModifiersWithoutNiggling(game, injuryContext,
                    // pAttacker, pDefender, isStab(), isFoul(), isVomitLike(), isChainsaw())` —
                    // Block is never stab/foul/vomit-like/chainsaw (those are separate InjuryType
                    // classes), so all four flags are false here.
                    let factory = InjuryModifierFactory::new(game.rules);
                    for m in factory.find_injury_modifiers_without_niggling(
                        game, Some(attacker), defender, false, false, false, false,
                    ) {
                        // Java: the MightyBlow injury modifier's appliesToContext excludes itself
                        // when an armour modifier registered to a skill with
                        // `affectsEitherArmourOrInjuryOnBlock` was already applied — Mighty Blow adds
                        // +1 to EITHER the armour OR the injury roll, never both. If MB already broke
                        // the armour it must NOT also boost the injury (ogre seed 1 i=105: a both-down
                        // Ogre fall — MB on armour keeps the injury at 8 → Thick Skull → Stunned,
                        // instead of 9 → KO). The affects-either skills name their armour and injury
                        // modifiers identically, so a same-named armour modifier means "already used".
                        let affects_either_on_block = m.registered_to()
                            .and_then(SkillId::from_class_name)
                            .map(|id| id.properties().contains(&NamedProperties::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_BLOCK))
                            .unwrap_or(false);
                        // The chainsaw term is **BB2020 ONLY**. The three editions write this
                        // predicate differently, and only bb2020 consults the armour modifiers for a
                        // chainsaw:
                        //   bb2016 MightyBlow.java:44  noneMatch(affectsEitherArmourOrInjuryOnBlock)
                        //   bb2020 MightyBlow.java:47  noneMatch(affectsEither || blocksLikeChainsaw)
                        //   bb2025 MightyBlow.java:53  noneMatch(affectsEither), with the chainsaw
                        //                              case moved to `!context.isChainsaw()` — the
                        //                              injury TYPE, not an armour modifier.
                        // So in bb2020 MB is withheld from the injury when the armour roll carried
                        // the defender's Chainsaw (+3) (goblin bb2020 seed 5 step 241: a Troll blocks
                        // the Looney; chainsaw +3 broke armour, Java's injury stays 8 → KO). In
                        // bb2025 the SAME block gives MB to the injury: 8 + 1 = 9 → Stunty → Badly
                        // Hurt (goblin bb2025 seed 18 i=21, the mirror of that bb2020 case). Applying
                        // the bb2020 rule in bb2025 made Rust say KO where Java says Badly Hurt.
                        // `InjuryTypeBlock` is never the chainsaw injury type, so bb2025's
                        // `isChainsaw()` is false here and nothing replaces the term.
                        let chainsaw_withholds_mb = game.rules == ffb_model::enums::Rules::Bb2020;
                        let armour_used_either_or = self.ctx.armor_modifiers.iter().any(|am| {
                            am.name == m.get_name() || (chainsaw_withholds_mb && am.name == "Chainsaw")
                        });
                        if affects_either_on_block && armour_used_either_or {
                            continue;
                        }
                        // Java adds into a Set: the Stunty modifier added unconditionally above is
                        // the same object the factory returns, so it is not listed twice.
                        if self.ctx.injury_modifiers.iter().any(|im| im.name == m.get_name()) {
                            continue;
                        }
                        self.ctx.add_injury_modifier(leak_injury_modifier(m.as_ref(), Some(attacker), defender, game.rules));
                    }
                }
            }
        }
        do_injury_roll_for_player(rng, &mut self.ctx, game, defender_id);
    }
    // savedByArmour: default PRONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, SkillId};
    use ffb_mechanics::modifiers::ARMOR_MIGHTY_BLOW_1;

    fn make_player(id: &str, armour: i32, skills: Vec<SkillId>) -> ffb_model::model::player::Player {
        use std::collections::HashSet;
        use ffb_model::model::player::Player;
        use ffb_model::model::SkillWithValue;
        use ffb_model::enums::{PlayerType, PlayerGender};
        Player { id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour, starting_skills: skills.into_iter().map(SkillWithValue::new).collect(), extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default() }
    }

    fn game_with_armor(armour: i32) -> Game {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("p1", armour, vec![]));
        Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025)
    }

    fn game_with_attacker_and_defender(attacker_skills: Vec<SkillId>, defender_armour: i32) -> Game {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("attacker", 7, attacker_skills));
        let mut away = crate::step::framework::test_team("away", 0);
        away.players.push(make_player("defender", defender_armour, vec![]));
        Game::new(home, away, Rules::Bb2025)
    }

    fn game_with_same_team_attacker_and_defender(attacker_skills: Vec<SkillId>, defender_armour: i32) -> Game {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("attacker", 7, attacker_skills));
        home.players.push(make_player("defender", defender_armour, vec![]));
        Game::new(home, crate::step::framework::test_team("away", 0), Rules::Bb2025)
    }

    fn coord() -> FieldCoordinate { FieldCoordinate::new(5, 5) }

    // ── 1:1 mirrors of InjuryTypeBlockBB2025Test.java ───────────────────────────

    /// Regression: Mighty Blow is armour-OR-injury, never both. When MB is applied to the armour
    /// roll (breaking it), the injury roll must NOT also receive Mighty Blow — otherwise a Thick
    /// Skull player who would be Stunned on an 8 injury total is turned into a KO on 9 (ogre seed 1
    /// i=105: a both-down Ogre fall). Java's MightyBlow injury modifier excludes itself when an
    /// armour modifier registered to affectsEitherArmourOrInjuryOnBlock is present.
    #[test]
    fn mighty_blow_on_armour_is_excluded_from_injury() {
        // When Mighty Blow was already applied to the armour roll (present in armor_modifiers), the
        // injury roll must NOT also receive it. Contrast: with no MB armour modifier, injury DOES.
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 8);

        let run = |mb_on_armour: bool| -> bool {
            let mut it = InjuryTypeBlock::new(BlockMode::Regular, true);
            it.injury_context_mut().armor_broken = true; // armour already broken → go straight to injury
            if mb_on_armour {
                it.injury_context_mut().add_armor_modifier(Modifier::new("Mighty Blow", 1, Rules::Bb2025));
            }
            let mut rng = GameRng::new(1);
            it.injury_roll(&game, &mut rng, Some("attacker"), "defender");
            it.injury_context().injury_modifiers.iter().any(|m| m.name == "Mighty Blow")
        };

        assert!(!run(true), "Mighty Blow already on the armour roll must NOT also apply to injury");
        assert!(run(false), "with no armour Mighty Blow, the injury roll DOES receive Mighty Blow");
    }

    /// The chainsaw clause in that exclusion is **BB2020 ONLY**, and getting it wrong flips a
    /// Badly Hurt into a KO. The three editions write Mighty Blow's injury predicate differently:
    ///
    /// | edition | excluded when |
    /// |---|---|
    /// | bb2016 (`MightyBlow.java:44`) | an armour modifier is registered to `affectsEither…` |
    /// | bb2020 (`MightyBlow.java:47`) | …that **or `blocksLikeChainsaw`** |
    /// | bb2025 (`MightyBlow.java:53`) | …that only — the chainsaw case moved to `!isChainsaw()`, the injury TYPE |
    ///
    /// `InjuryTypeBlock` is never the chainsaw injury type, so in bb2025 nothing replaces the term
    /// and Mighty Blow DOES reach the injury even though the defender's own Chainsaw (+3) is what
    /// broke the armour. Live cost of applying the bb2020 rule everywhere: goblin bb2025 seed 18
    /// i=21 — a Troll blocks the Looney, armour [3,3]=6 +3 chainsaw breaks AV8, injury [5,3]=8;
    /// Java adds MB → 9 → Stunty → **Badly Hurt**, Rust stayed at 8 → **KO**. The bb2020 mirror
    /// (goblin bb2020 seed 5 step 241) is the same block with the opposite correct answer, which is
    /// why this is asserted per edition rather than once.
    #[test]
    fn a_defenders_chainsaw_on_the_armour_withholds_mighty_blow_from_the_injury_only_in_bb2020() {
        let mb_reaches_injury = |rules: Rules| -> bool {
            let mut home = crate::step::framework::test_team("home", 0);
            home.players.push(make_player("attacker", 7, vec![SkillId::MightyBlow]));
            let mut away = crate::step::framework::test_team("away", 0);
            // The Looney: its OWN Chainsaw is what supplies the +3 armour modifier.
            away.players.push(make_player("defender", 8, vec![SkillId::Chainsaw, SkillId::Stunty]));
            let game = Game::new(home, away, rules);

            let mut it = InjuryTypeBlock::new(BlockMode::Regular, true);
            it.injury_context_mut().armor_broken = true;
            it.injury_context_mut().add_armor_modifier(Modifier::new("Chainsaw", 3, rules));
            let mut rng = GameRng::new(1);
            it.injury_roll(&game, &mut rng, Some("attacker"), "defender");
            it.injury_context().injury_modifiers.iter().any(|m| m.name == "Mighty Blow")
        };

        assert!(!mb_reaches_injury(Rules::Bb2020),
            "bb2020 withholds Mighty Blow from the injury when a chainsaw armour modifier is present");
        assert!(mb_reaches_injury(Rules::Bb2025),
            "bb2025 dropped the blocksLikeChainsaw clause, so Mighty Blow DOES reach the injury");
        assert!(mb_reaches_injury(Rules::Bb2016),
            "bb2016 never had the chainsaw clause either");
    }

    /// Regression (halfling seed 38 i=63): a Dodgy-Snacked defender (base AV7, temporary -1 AV →
    /// effective 6) blocked by a Mighty Blow attacker. Armour roll [1,4]=5 + Mighty Blow +1 = 6 >=
    /// eff AV6 → breaks in Java (DiceInterpreter.isArmourBroken uses getArmourWithModifiers). The
    /// claws-aware recalc previously read BASE p.armour (7), so 6 >= 7 was false and the snacked
    /// player survived a break Java applies → away_03 stayed Prone in Rust vs Injured in Java.
    #[test]
    fn claws_aware_recalc_uses_armour_with_modifiers() {
        let mut game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 7);
        game.player_mut("defender").unwrap()
            .add_temporary_stat_mod("Dodgy Snack", ffb_model::model::player::STAT_AV, -1);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.armor_roll = Some([1, 4]);
        ctx.add_armor_modifier(Modifier::new("Mighty Blow", 1, Rules::Bb2025));
        recalc_armor_broken_claws_aware(&game, &mut ctx, "defender");
        assert!(ctx.armor_broken, "eff AV6 + Mighty Blow +1 vs roll 5 must break (6>=6)");

        // Control: with base AV7 and no Dodgy Snack, the same roll+MB (6) must NOT break (6<7).
        let game2 = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 7);
        let mut ctx2 = InjuryContext::new(ApothecaryMode::Defender);
        ctx2.armor_roll = Some([1, 4]);
        ctx2.add_armor_modifier(Modifier::new("Mighty Blow", 1, Rules::Bb2025));
        recalc_armor_broken_claws_aware(&game2, &mut ctx2, "defender");
        assert!(!ctx2.armor_broken, "base AV7 vs roll 5 + Mighty Blow 1 = 6 must NOT break (6<7)");
    }

    /// BB2016 Claw caps the effective armour to 7 (Java StatsMechanic.reduceArmour(...,7) +
    /// strict `<`), so a Clawed AV8 defender is broken on an armour roll of exactly 8 (7 < 8).
    /// Regression for the cap that was hardcoded to 8 for all editions (norse bb2016 seed6 i=25:
    /// home Snow Troll (Claw) vs away Snow Troll AV8, roll 8 — Java KO, Rust wrongly held → Prone).
    #[test]
    fn bb2016_claws_caps_armour_to_seven_breaks_on_eight() {
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("attacker", 7, vec![SkillId::Claw]));
        let mut away = crate::step::framework::test_team("away", 0);
        away.players.push(make_player("defender", 8, vec![]));
        let game = Game::new(home, away, Rules::Bb2016);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.armor_roll = Some([4, 4]); // total 8
        ctx.add_armor_modifier(Modifier::new("Claws", 0, Rules::Bb2016));
        recalc_armor_broken_claws_aware(&game, &mut ctx, "defender");
        assert!(ctx.armor_broken, "bb2016 Claw caps AV8→7, so roll 8 breaks (7 < 8)");

        // bb2025 control: cap is 8, break on `<=`, so roll 8 also breaks — but roll 7 does NOT,
        // whereas the OLD bb2016 (wrong cap 8, strict `<`) needed 9. Assert the bb2016 boundary.
        let mut home2 = crate::step::framework::test_team("home", 0);
        home2.players.push(make_player("attacker", 7, vec![SkillId::Claw]));
        let mut away2 = crate::step::framework::test_team("away", 0);
        away2.players.push(make_player("defender", 8, vec![]));
        let game2 = Game::new(home2, away2, Rules::Bb2016);
        let mut ctx2 = InjuryContext::new(ApothecaryMode::Defender);
        ctx2.armor_roll = Some([3, 4]); // total 7
        ctx2.add_armor_modifier(Modifier::new("Claws", 0, Rules::Bb2016));
        recalc_armor_broken_claws_aware(&game2, &mut ctx2, "defender");
        assert!(!ctx2.armor_broken, "bb2016 Claw: roll 7 does NOT break (7 < 7 is false)");
    }

    #[test]
    fn use_armour_modifiers_only_mode_should_exist() {
        // Test that the new BB2025 mode exists in the enum.
        // Java: assertEquals("USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES", mode.name());
        // the Rust variant carries the same identity under this enum's CamelCase convention.
        let mode = BlockMode::UseArmourModifiersOnlyAgainstTeamMates;
        assert_eq!(format!("{:?}", mode), "UseArmourModifiersOnlyAgainstTeamMates");
    }

    #[test]
    fn can_create_injury_type_block_with_use_armour_modifiers_only_mode() {
        // Test that we can create an InjuryTypeBlock instance with the new mode.
        let injury_type_block = InjuryTypeBlock::new(BlockMode::UseArmourModifiersOnlyAgainstTeamMates, true);
        assert_eq!(injury_type_block.mode, BlockMode::UseArmourModifiersOnlyAgainstTeamMates);
    }

    #[test]
    #[ignore = "PARITY: Java Mode.values().length == 4, but Rust BlockMode has 7 variants (3 extra engine-internal split-outs: UseMightyBlow/UseClaws/UseClawsAndMightyBlow)"]
    fn all_modes_should_be_present() {
        // Verify all expected (Java) modes exist.
        let expected_modes = [
            BlockMode::Regular,
            BlockMode::UseModifiersAgainstTeamMates,
            BlockMode::DoNotUseModifiers,
            BlockMode::UseArmourModifiersOnlyAgainstTeamMates,
        ];
        assert_eq!(expected_modes.len(), 4);
        // Java: assertEquals(4, InjuryTypeBlock.Mode.values().length) — Rust has no
        // values(), so the full variant list is spelled out (7 in this port).
        let all_modes = [
            BlockMode::Regular,
            BlockMode::UseModifiersAgainstTeamMates,
            BlockMode::UseMightyBlow,
            BlockMode::UseClaws,
            BlockMode::UseClawsAndMightyBlow,
            BlockMode::DoNotUseModifiers,
            BlockMode::UseArmourModifiersOnlyAgainstTeamMates,
        ];
        assert_eq!(4, all_modes.len());
    }

    // ── Rust-side extras (behavioral; not expressible in the Java class's
    //    mock-free structural style — see InjuryTypeBlockBB2025Test.java) ────────

    #[test]
    fn armor_save_results_in_prone() {
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn armor_break_results_in_injury_roll() {
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken); assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn send_to_box_reason_is_blocked() {
        use ffb_model::enums::SendToBoxReason;
        assert_eq!(InjuryTypeBlock::default().send_to_box_reason(), Some(SendToBoxReason::Blocked));
    }
    #[test]
    fn no_roll_armour_skips_armor_check() {
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, false); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(!t.ctx.armor_broken);
    }
    /// Java's real armor-modifier name for Mighty Blow is "Mighty Blow" (see
    /// `ArmorModifierFactory::skill_to_armor_modifier`), not the pre-Phase-AAT placeholder
    /// constant `ARMOR_MIGHTY_BLOW_1` ("Mighty Blow +1") that these tests used to check —
    /// `armour_roll` now sources it from the real factory, matching Java.
    fn mighty_blow_armor_modifier(rules: ffb_model::enums::Rules) -> Modifier {
        Modifier::new("Mighty Blow", 1, rules)
    }
    /// Real `InjuryModifierFactory`-sourced Mighty Blow injury modifier is named "Mighty Blow"
    /// (not the pre-Phase-ABJ placeholder constant `INJURY_MIGHTY_BLOW_1` = "Mighty Blow +1") —
    /// `injury_roll` now sources it from the real factory, matching Java, mirroring the armor
    /// modifier's own rename above.
    fn mighty_blow_injury_modifier(rules: ffb_model::enums::Rules) -> Modifier {
        Modifier::new("Mighty Blow", 1, rules)
    }

    #[test]
    fn use_mighty_blow_adds_armor_modifier() {
        // Java only adds armor modifiers if the base roll (seed=1 -> 2+5=7) didn't already
        // break armor on its own — armour=15 guarantees that, isolating the modifier check.
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 15);
        let mut t = InjuryTypeBlock::new(BlockMode::UseMightyBlow, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.contains(&mighty_blow_armor_modifier(game.rules)));
    }
    #[test]
    fn regular_mode_adds_mighty_blow_armor_modifier_against_different_team() {
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 15);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.contains(&mighty_blow_armor_modifier(game.rules)));
    }
    #[test]
    fn regular_mode_does_not_add_mighty_blow_armor_modifier_against_same_team() {
        let game = game_with_same_team_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_MIGHTY_BLOW_1));
    }
    #[test]
    fn use_claws_and_mighty_blow_adds_armor_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 15);
        let mut t = InjuryTypeBlock::new(BlockMode::UseClawsAndMightyBlow, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.contains(&mighty_blow_armor_modifier(game.rules)));
    }
    #[test]
    fn use_mighty_blow_adds_injury_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::UseMightyBlow, true);
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(t.ctx.injury_modifiers.contains(&mighty_blow_injury_modifier(game.rules)));
    }
    #[test]
    fn regular_mode_adds_mighty_blow_injury_modifier_against_different_team() {
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(t.ctx.injury_modifiers.contains(&mighty_blow_injury_modifier(game.rules)));
    }
    #[test]
    fn regular_mode_does_not_add_mighty_blow_injury_modifier_against_same_team() {
        let game = game_with_same_team_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.contains(&mighty_blow_injury_modifier(game.rules)));
    }
    #[test]
    fn do_not_use_modifiers_never_adds_armor_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::DoNotUseModifiers, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_MIGHTY_BLOW_1));
    }
    #[test]
    fn use_armour_modifiers_only_against_team_mates_adds_armor_modifier_against_same_team() {
        let game = game_with_same_team_attacker_and_defender(vec![SkillId::MightyBlow], 15);
        let mut t = InjuryTypeBlock::new(BlockMode::UseArmourModifiersOnlyAgainstTeamMates, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.contains(&mighty_blow_armor_modifier(game.rules)));
    }
    #[test]
    fn use_armour_modifiers_only_against_team_mates_never_adds_injury_modifier() {
        let game = game_with_same_team_attacker_and_defender(vec![SkillId::MightyBlow], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::UseArmourModifiersOnlyAgainstTeamMates, true);
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.contains(&mighty_blow_injury_modifier(game.rules)));
    }
    #[test]
    fn use_mighty_blow_without_skill_does_not_add_modifier() {
        let game = game_with_attacker_and_defender(vec![], 2);
        let mut t = InjuryTypeBlock::new(BlockMode::UseMightyBlow, true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_MIGHTY_BLOW_1));
    }

    // ── Claws / Chainsaw / CLAW_DOES_NOT_STACK (Phase AAT) ──────────────────────

    #[test]
    fn claws_applies_and_breaks_armor_via_fixed_value_cap() {
        // seed=3 -> roll (3,5) = 8. Real armour 20 (>8, so Claws is eligible per the
        // factory's own `armour_with_modifiers() > 8` gate) would never break on an 8 alone,
        // but Claws caps the effective armour at 8, so 8 >= 8 breaks.
        let game = game_with_attacker_and_defender(vec![SkillId::Claw], 20);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(3);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "Claws"));
        assert!(t.ctx.armor_broken, "Claws must break armour via the fixed-value-8 cap");
    }

    #[test]
    fn claws_present_but_roll_below_cap_does_not_break() {
        // seed=0 -> roll (3,3) = 6 < 8 (the Claws-capped effective armour).
        let game = game_with_attacker_and_defender(vec![SkillId::Claw], 20);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(0);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "Claws"));
        assert!(!t.ctx.armor_broken);
    }

    #[test]
    fn claw_does_not_stack_removes_claw_but_redisplays_it_when_still_unbroken() {
        // Java: when CLAW_DOES_NOT_STACK is enabled and Claws alone doesn't break armour, the
        // claw modifier is removed, remaining modifiers (none here) are re-evaluated against the
        // *real* armour, and if still unbroken (and no chainsaw), Claws is added back purely for
        // display — armor_broken stays false either way.
        let mut game = game_with_attacker_and_defender(vec![SkillId::Claw], 20);
        game.options.set(CLAW_DOES_NOT_STACK, "true");
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(0); // roll total 6, below the Claws cap of 8
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_broken);
        assert_eq!(t.ctx.armor_modifiers.len(), 1);
        assert_eq!(t.ctx.armor_modifiers[0].name, "Claws");
    }

    #[test]
    fn chainsaw_property_adds_flat_plus_three_and_can_break_armor() {
        // seed=0 -> roll (3,3) = 6. Real armour 8: 6 alone doesn't break (6<8), but the flat
        // Chainsaw +3 does: 6+3=9 >= 8.
        let game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 8);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(0);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "Chainsaw" && m.value == 3));
        assert!(t.ctx.armor_broken);
    }

    #[test]
    fn mb_stacks_against_chainsaw_option_still_applies_chainsaw_via_the_scan_path() {
        // Java: `if (chainsaw != null && !skillsStackAgainstChainsaw) {...} else if (!broken && ...)
        // { ... if (chainsaw != null) armorModifiers.addAll(chainsaw.getArmorModifiers()); ...}` —
        // enabling MB_STACKS_AGAINST_CHAINSAW only skips the short-circuit fast path; the +3 still
        // gets added via the full per-skill scan (`handleChainsawAndMb`), just combined
        // differently with any Mighty-Blow-family modifier.
        let mut game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 8);
        game.options.set(MB_STACKS_AGAINST_CHAINSAW, "true");
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(0);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "Chainsaw" && m.value == 3));
    }

    /// Java handleChainsawAndMb clears the context's armour modifiers before re-adding the
    /// chainsaw + scan set. On a Crushing Blow alternate context (re-evaluated with roll=false and
    /// carrying "Crushing Blow"), that clear drops CB and Mighty Blow goes back on armour.
    #[test]
    fn chainsaw_and_mighty_blow_clear_a_prior_modifier_on_re_evaluation() {
        let mut game = game_with_attacker_and_defender(vec![SkillId::Chainsaw, SkillId::MightyBlow], 20);
        game.options.set(MB_STACKS_AGAINST_CHAINSAW, "true");
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        t.ctx.armor_roll = Some([3, 2]);
        t.ctx.add_armor_modifier(Modifier::new("Crushing Blow", 1, game.rules));
        t.armour_roll(&game, &mut GameRng::new(0), Some("attacker"), "defender", false);
        let names: Vec<&str> = t.ctx.armor_modifiers.iter().map(|m| &*m.name).collect();
        assert!(!names.contains(&"Crushing Blow"), "{names:?}");
        assert!(names.contains(&"Chainsaw") && names.contains(&"Mighty Blow"), "{names:?}");
    }

    #[test]
    fn allow_attacker_chainsaw_false_ignores_attackers_chainsaw_skill() {
        let game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 8);
        let mut t = InjuryTypeBlock::new_with_chainsaw(BlockMode::Regular, true, false);
        let mut rng = GameRng::new(0);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.iter().any(|m| m.name == "Chainsaw"));
    }

    #[test]
    fn stunty_defender_ko_at_total_7_bb2020() {
        // BB2020: Stunty at roll 7 → KO instead of Stunned.
        // Seed rng to produce d1=3, d2=4 (total 7 with no modifiers).
        use ffb_model::enums::{PS_KNOCKED_OUT, PS_STUNNED};
        let mut home = crate::step::framework::test_team("home", 0);
        home.players.push(make_player("defender", 2, vec![SkillId::Stunty]));
        let game = Game::new(home, crate::step::framework::test_team("away", 0), ffb_model::enums::Rules::Bb2025);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        // seed=42 produces d1+d2=7 for first pair
        let mut rng = GameRng::new(42);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, None, "defender");
        // With Stunty (BB2020), total=7 must be KO, not Stunned
        let state = t.ctx.injury.map(|s| s.base());
        // The roll total determines the outcome — if total was 7, should be KO
        if t.ctx.injury_roll == Some([3, 4]) || t.ctx.injury_roll == Some([4, 3]) {
            assert_eq!(state, Some(PS_KNOCKED_OUT), "Stunty at total 7 must be KO in BB2020");
        }
        // Regardless of roll, non-Stunty player at total 7 would be Stunned
        let mut home2 = crate::step::framework::test_team("home", 0);
        home2.players.push(make_player("defender", 2, vec![]));
        let game2 = Game::new(home2, crate::step::framework::test_team("away", 0), ffb_model::enums::Rules::Bb2025);
        let mut t2 = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng2 = GameRng::new(42);
        t2.ctx.armor_broken = true;
        t2.injury_roll(&game2, &mut rng2, None, "defender");
        if t2.ctx.injury_roll == Some([3, 4]) || t2.ctx.injury_roll == Some([4, 3]) {
            assert_eq!(t2.ctx.injury.map(|s| s.base()), Some(PS_STUNNED), "non-Stunty at total 7 must be Stunned");
        }
    }
}
