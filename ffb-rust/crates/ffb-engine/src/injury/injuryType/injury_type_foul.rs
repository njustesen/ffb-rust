/// Translation of com.fumbbl.ffb.server.injury.injuryType.InjuryTypeFoul.
/// ModificationAware: foul armor roll (foul-assist + blatant-foul modifiers) + injury roll.
/// savedByArmour -> PRONE (default). isFoul=true, isStab=false.
use ffb_model::enums::{ApothecaryMode, PlayerState, PS_PRONE, SendToBoxReason, SkillId};
use ffb_model::model::property::NamedProperties;
use ffb_model::option::game_option_id;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use ffb_model::model::game::Game;
use ffb_mechanics::modifiers::{foul_assist_armor_modifier, ARMOR_CHAINSAW_3, ARMOR_FOUL};
use ffb_mechanics::mechanics::armor_broken_for_rules;
use ffb_mechanics::modifiers::injury_modifier_factory::InjuryModifierFactory;
use crate::injury::{InjuryContext, InjuryTypeServer, do_armor_roll, do_injury_roll_for_player};
use crate::injury::injuryType::modification_aware_injury_type_server::{ModificationAwareInjuryType, modification_aware_handle_injury, leak_injury_modifier, leak_armor_modifier};
use ffb_mechanics::modifiers::armor_modifier_factory::ArmorModifierFactory;

pub struct InjuryTypeFoul { ctx: InjuryContext, use_chainsaw: bool }
impl InjuryTypeFoul {
    pub fn new() -> Self { Self { ctx: InjuryContext::new(ApothecaryMode::Defender), use_chainsaw: false } }
    pub fn new_with_chainsaw(use_chainsaw: bool) -> Self { Self { ctx: InjuryContext::new(ApothecaryMode::Defender), use_chainsaw } }
}
impl Default for InjuryTypeFoul { fn default() -> Self { Self::new() } }

impl InjuryTypeServer for InjuryTypeFoul {
    // Java `InjuryTypeFoul(useChainsaw)`: `super(useChainsaw ? new FoulWithChainsaw() : new Foul())`
    // — `FoulWithChainsaw` names itself "foulWithChainsaw" and is its own class in every
    // modification's valid-type set (goblin bb2016 seed 59 @0: report injuryType "foul" vs Java's
    // "foulWithChainsaw").
    fn java_type_name(&self) -> &'static str { if self.use_chainsaw { "foulWithChainsaw" } else { "foul" } }
    fn java_class_name(&self) -> &'static str { if self.use_chainsaw { "FoulWithChainsaw" } else { "Foul" } }
    fn handle_injury(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str,
        coord: FieldCoordinate, from_coord: Option<FieldCoordinate>, old_ctx: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
        modification_aware_handle_injury(self, game, rng, attacker_id, defender_id, coord, from_coord, old_ctx, apo_mode);
    }
    fn injury_context(&self) -> &InjuryContext { &self.ctx }
    fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
    /// Java: `Foul.shouldPlayFallSound()` — overridden to `false`.
    fn should_play_fall_sound(&self) -> bool { false }
    /// Java: `Foul()` constructor passes `SendToBoxReason.FOULED`.
    fn send_to_box_reason(&self) -> Option<SendToBoxReason> { Some(SendToBoxReason::Fouled) }
}
impl ModificationAwareInjuryType for InjuryTypeFoul {
    fn armour_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str, roll: bool) {
        foul_armour_roll(&mut self.ctx, self.use_chainsaw, game, rng, attacker_id, defender_id, roll);
    }
    fn injury_roll(&mut self, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
        foul_injury_roll(&mut self.ctx, game, rng, attacker_id, defender_id);
    }
    // savedByArmour: default PRONE
}

/// Java `InjuryTypeFoul.armourRoll`. `InjuryTypeFoulForSpp` is the same Java code line for line
/// (only the injury type differs), so both Rust types share this body.
pub(crate) fn foul_armour_roll(ctx: &mut InjuryContext, use_chainsaw: bool, game: &Game, rng: &mut GameRng,
attacker_id: Option<&str>, defender_id: &str, roll: bool) {
    // Java: `if (game.isActive(foulBreaksArmourWithoutRoll)) setArmorBroken(true);
    //        if (!injuryContext.isArmorBroken()) { roll; chainsaw; getFoulAssist; ... }`
    // EVERY armour modifier (chainsaw, the foul assists, IHS's marker, the Foul bonus) lives
    // inside that guard. Rust added the assists first, so a Blatant-Foul (no armour roll)
    // report carried "1 Offensive Assist" that Java never adds (goblin bb2025 seed 67 @1.0).
    if game.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL) {
        ctx.armor_broken = true;
    }
    if ctx.armor_broken {
        return;
    }
    // Add foul-assist armor modifier based on net offensive - defensive assists
    // Java `ArmorModifierFactory.getFoulAssist`: when the DEFENDER has an unused
    // `ignoresArmourModifiersFromSkills` skill (Iron Hard Skin), the whole foul-assist set —
    // positive, NEGATIVE, and the Foul static bonus — is replaced by that skill's own modifiers
    // (IHS registers one marker whose appliesToContext is `false`, i.e. nothing applies).
    // Rust applied the assists unconditionally, so a chaos-dwarf Blocker with two defensive
    // assists took armour 10-2=8 < AV10 (held) where Java's 10 >= 10 broke and stunned him
    // (chaos_dwarf bb2020 seed 12 i=99, bb2025 seed 51; JFOUL: `assists=-2 mods=Iron Hard
    // Skin/ broken=true`).
    let defender_ignores_skill_armor_mods = game.player(defender_id)
        .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
        .unwrap_or(false);
    if defender_ignores_skill_armor_mods
        && !ctx.armor_modifiers.iter().any(|m| m.name == "Iron Hard Skin")
    {
        // Java getFoulAssist returns IHS's own value-0 modifier, which NAMES the skill in the
        // report (dark_elf_vs_chaos_dwarf bb2025 seed 3 foul). The armour total is unchanged.
        ctx.add_armor_modifier(ffb_mechanics::modifiers::Modifier::new(
            "Iron Hard Skin", 0, game.rules));
    }
    if let Some(aid) = attacker_id {
        let off = UtilPlayer::find_offensive_foul_assists(game, aid, defender_id) as i32;
        let def = UtilPlayer::find_defensive_foul_assists(game, aid, defender_id) as i32;
        let net = off - def;
        if !defender_ignores_skill_armor_mods {
            if let Some(m) = foul_assist_armor_modifier(net) {
                ctx.add_armor_modifier(m);
            }
        }
        if std::env::var_os("FFB_TRACE").is_some() {
            // `RFOUL`: the assist arithmetic feeding the armour roll.
            eprintln!("RFOUL att={aid} def={defender_id} off={off} def_assists={def} net={net} mods={:?}",
                ctx.armor_modifiers.iter().map(|m| (m.name.clone(), m.value)).collect::<Vec<_>>());
        }
        // Add "Foul" blatant-foul modifier if option enabled or attacker has no tackle zones
        if !defender_ignores_skill_armor_mods
            && (game.options.is_enabled(game_option_id::FOUL_BONUS)
                || (game.options.is_enabled(game_option_id::FOUL_BONUS_OUTSIDE_TACKLEZONE)
                    && UtilPlayer::find_tacklezones(game, aid) < 1))
        {
            ctx.add_armor_modifier(ARMOR_FOUL);
        }
    }
    // Java: if (game.isActive(foulBreaksArmourWithoutRoll)) { setArmorBroken(true); }
    //       if (!isArmorBroken()) { rollArmour(); ... setArmorBroken(interpreter.isArmourBroken(...)); }
    if game.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL) {
        ctx.armor_broken = true;
    }
    if !ctx.armor_broken {
        // Java: if (useChainsaw) — chainsaw foul adds +3 unless defender has IronHardSkin
        if use_chainsaw {
            let defender_ignores = game.player(defender_id)
                .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS))
                .unwrap_or(false);
            if !defender_ignores {
                if let Some(aid) = attacker_id {
                    if game.player(aid)
                        .map(|p| p.has_skill_property(NamedProperties::BLOCKS_LIKE_CHAINSAW))
                        .unwrap_or(false)
                    {
                        ctx.add_armor_modifier(ARMOR_CHAINSAW_3);
                    }
                }
            }
        }
        // Java InjuryTypeFoul.armourRoll rolls with the foul-assist (+chainsaw) modifiers and
        // checks `isArmourBroken` FIRST; only `if (!injuryContext.isArmorBroken())` does it then
        // add the general skill-based armour modifiers (Dirty Player) and re-check.
        // roll=false (InjuryContextModification alternate path) re-evaluates the EXISTING dice.
        if roll {
            do_armor_roll(game, rng, ctx, defender_id);
        } else {
            crate::injury::recalc_armor_broken(game, ctx, defender_id);
        }
        // Java `InjuryTypeFoul.armourRoll:75-91`, ported in full. Only when the base roll did
        // NOT break armour does Java add the general skill-based armour modifiers and re-check.
        // The chief one on a foul is Dirty Player (registered to
        // affectsEitherArmourOrInjuryOnFoul); if it is spent here it is mutually excluded from
        // the injury roll (see injury_roll), and if the base roll already broke armour it is
        // left free to boost the injury roll instead. (dwarf seed 60: base 7 < AV8 -> DP breaks
        // armour, injury 8 stays Thick-Skull Stunned. seed 8: base roll already breaks AV -> DP
        // boosts the injury roll.) Dirty Player's VALUE comes from the factory, which reads the
        // attacker's own skill value in bb2020/bb2025 and a static +1 in bb2016 — the dwarf
        // Deathroller's "Dirty Player (2)" is +2 (`JAVA_AVBROKE ... modTotal=2 broken=true`).
        //
        // This replaces a hand-rolled Dirty-Player-only special case that also duplicated the
        // factory's value logic; the general form additionally covers every other armour
        // modifier Java would apply on a foul.
        if !ctx.armor_broken {
            let defender = game.player(defender_id);
            if let Some(defender) = defender {
                let attacker = attacker_id.and_then(|aid| game.player(aid));
                let factory = ArmorModifierFactory::new(game.rules);
                let mut modifiers =
                    factory.find_armor_modifiers(game, attacker, defender, false, true);

                // Java holds back a single "sneaky pair" modifier
                // (affectsEitherArmourOrInjuryWithPartner) for a SECOND pass, so it is only
                // spent if the others were not enough to break armour. The sole owner is the
                // bb2025 special skill `ASneakyPair`, which no drafted roster has — this branch
                // is fidelity, not something the parity suites currently reach.
                let sneaky_idx = modifiers.iter().position(|m| {
                    m.is_registered_to_skill_with_property(
                        NamedProperties::AFFECTS_EITHER_ARMOUR_OR_INJURY_WITH_PARTNER,
                    )
                });
                let sneaky = sneaky_idx.map(|i| modifiers.remove(i));

                let av = defender.armour_with_modifiers();
                for m in modifiers {
                    // Java's armour-modifier collection is a Set of the skills' registered
                    // modifier objects: Iron Hard Skin's marker, already added via
                    // getFoulAssist above, is the same object and collapses (elf_vs_chaos_dwarf
                    // bb2020 seed 3 reported it twice).
                    if ctx.armor_modifiers.iter().any(|x| x.name == m.get_name()) {
                        continue;
                    }
                    ctx.add_armor_modifier(leak_armor_modifier(
                        m.as_ref(),
                        attacker,
                        defender,
                        game.rules,
                    ));
                }
                if let Some(roll) = ctx.armor_roll {
                    ctx.armor_broken = armor_broken_for_rules(
                        av, roll, &ctx.armor_modifiers, game.rules);
                }

                if !ctx.armor_broken {
                    if let Some(sneaky) = sneaky {
                        ctx.add_armor_modifier(leak_armor_modifier(
                            sneaky.as_ref(), attacker, defender, game.rules));
                        if let Some(roll) = ctx.armor_roll {
                            ctx.armor_broken = armor_broken_for_rules(
                                av, roll, &ctx.armor_modifiers, game.rules);
                        }
                    }
                }
            }
        }
    }
}

/// Java `InjuryTypeFoul.injuryRoll` (shared with `InjuryTypeFoulForSpp`, identical in Java).
pub(crate) fn foul_injury_roll(ctx: &mut InjuryContext, game: &Game, rng: &mut GameRng, attacker_id: Option<&str>, defender_id: &str) {
    // Java: `factory.findInjuryModifiers(game, injuryContext, pAttacker, pDefender, isStab(),
    // isFoul(), isVomitLike())` — includes niggling internally (unlike Block's
    // `findInjuryModifiersWithoutNiggling`), so no separate niggling call here. Foul is never
    // stab/vomit-like (separate InjuryType classes), isFoul=true.
    if let Some(defender) = game.player(defender_id) {
        let attacker = attacker_id.and_then(|aid| game.player(aid));
        let factory = InjuryModifierFactory::new(game.rules);
        // Java DirtyPlayer injury modifier `appliesToContext`: applies only if the armour
        // modifiers contain nothing registered to affectsEitherArmourOrInjuryOnFoul. Our only
        // such modifier is Dirty Player's armour +1 — if it was spent on the armour roll, exclude
        // the Dirty Player injury +1 (mutual exclusion).
        // Match by NAME, not by exact constant: the armour-side modifier now carries the
        // attacker's own Dirty Player value (ARMOR_DIRTY_PLAYER_2 for the dwarf Deathroller),
        // so an equality test against the +1 constant would miss it and let Dirty Player boost
        // BOTH rolls, which is exactly what the mutual exclusion forbids.
        let dirty_player_on_armour = ctx
            .armor_modifiers
            .iter()
            .any(|m| m.name.starts_with("Dirty Player"));
        for m in factory.find_injury_modifiers(game, attacker, defender, false, true, false) {
            let leaked = leak_injury_modifier(m.as_ref(), attacker, defender, game.rules);
            if dirty_player_on_armour && leaked.name == "Dirty Player" {
                continue;
            }
            if sneaky_pair_spent_on_armour(ctx) && leaked.name == "A Sneaky Pair" {
                continue;
            }
            ctx.add_injury_modifier(leaked);
        }
    }
    do_injury_roll_for_player(rng, ctx, game, defender_id);
}

/// Java `ASneakyPair` injury modifier `appliesToContext`, last conjunct:
/// `Arrays.stream(context.getInjuryContext().getArmorModifiers()).noneMatch(mod ->
/// mod.isRegisteredToSkillWithProperty(affectsEitherArmourOrInjuryWithPartner))`. The +1 goes on
/// the armour roll or on the injury roll, never on both. A Sneaky Pair is the only skill with
/// that property, and the context keeps modifiers by name.
pub(crate) fn sneaky_pair_spent_on_armour(ctx: &InjuryContext) -> bool {
    ctx.armor_modifiers.iter().any(|m| m.name == "A Sneaky Pair")
}

#[cfg(test)]
mod tests {
    /// Java `ArmorModifierFactory.getFoulAssist`: a defender with an unused
    /// `ignoresArmourModifiersFromSkills` skill (Iron Hard Skin) replaces the whole foul-assist
    /// set with the skill's own no-op marker — assists (positive AND negative) never apply
    /// (chaos_dwarf bb2020 seed 12 i=99: two defensive assists must NOT save the Blocker).
    #[test]
    fn iron_hard_skin_ignores_foul_assist_modifiers() {
        use ffb_model::enums::{Rules, SkillId, PlayerState, PS_PRONE, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2020,
        );
        let mk = |id: &str, skills: Vec<SkillId>| ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "p".into(),
            movement: 5, strength: 3, agility: 3, passing: 3, armour: 10,
            starting_skills: skills.into_iter()
                .map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            ..Default::default()
        };
        game.team_home.players.push(mk("att", vec![]));
        game.team_away.players.push(mk("vic", vec![SkillId::IronHardSkin]));
        game.team_away.players.push(mk("da1", vec![]));
        game.team_away.players.push(mk("da2", vec![]));
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(14, 5));
        game.field_model.set_player_coordinate("vic", FieldCoordinate::new(13, 5));
        game.field_model.set_player_coordinate("da1", FieldCoordinate::new(14, 6));
        game.field_model.set_player_coordinate("da2", FieldCoordinate::new(14, 4));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("vic", PlayerState::new(PS_PRONE));
        game.field_model.set_player_state("da1", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("da2", PlayerState::new(PS_STANDING));
        let mut it = InjuryTypeFoul::new();
        // Two defensive assists exist; with IHS on the victim none may be added.
        it.armour_roll(&game, &mut ffb_model::util::rng::GameRng::new(0), Some("att"), "vic", true);
        assert!(it.ctx.armor_modifiers.iter().all(|m| !m.name.contains("Assist")),
            "IHS must suppress the foul-assist modifiers, negative included");
        // ...and the skill's own value-0 modifier takes their place, naming it in the report.
        assert!(it.ctx.armor_modifiers.iter().any(|m| m.name == "Iron Hard Skin" && m.value == 0));

        // Without IHS the -2 applies.
        let mut game2 = game.clone();
        game2.team_away.players[0].starting_skills.clear();
        let mut it2 = InjuryTypeFoul::new();
        it2.armour_roll(&game2, &mut ffb_model::util::rng::GameRng::new(0), Some("att"), "vic", true);
        assert!(it2.ctx.armor_modifiers.iter().any(|m| m.name.contains("Defensive")),
            "without IHS the defensive assists still apply");
    }

    use super::*;
    use ffb_model::enums::{Rules, SkillId};
    use ffb_mechanics::modifiers::{ARMOR_DIRTY_PLAYER_1, ARMOR_DIRTY_PLAYER_2, Modifier};

    /// Real `InjuryModifierFactory`-sourced Dirty Player injury modifier is named "Dirty Player"
    /// (not the pre-Phase-ABJ placeholder constant `INJURY_DIRTY_PLAYER_1` = "Dirty Player +1")
    /// — `injury_roll` now sources it from the real factory, matching Java.
    fn dirty_player_injury_modifier(rules: Rules) -> Modifier {
        Modifier::new("Dirty Player", 1, rules)
    }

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

    fn coord() -> FieldCoordinate { FieldCoordinate::new(5, 5) }

    #[test]
    fn armor_save_results_in_prone() {
        let mut t = InjuryTypeFoul::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(13), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert_eq!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn should_play_fall_sound_is_false() {
        assert!(!InjuryTypeFoul::new().should_play_fall_sound());
    }
    #[test]
    fn send_to_box_reason_is_fouled() {
        use ffb_model::enums::SendToBoxReason;
        assert_eq!(InjuryTypeFoul::new().send_to_box_reason(), Some(SendToBoxReason::Fouled));
    }
    #[test]
    fn armor_break_results_in_injury_roll() {
        let mut t = InjuryTypeFoul::new(); let mut rng = GameRng::new(1);
        t.handle_injury(&game_with_armor(2), &mut rng, None, "p1", coord(), None, None, ApothecaryMode::Defender);
        assert!(t.ctx.armor_broken); assert_ne!(t.ctx.injury.map(|s| s.base()), Some(PS_PRONE));
    }
    #[test]
    fn dirty_player_adds_armor_modifier() {
        // AV 13 is never broken by the base 2d6 roll, so Java's `if (!isArmorBroken())` gate lets
        // Dirty Player's armour modifier be applied. (With a low AV the base roll already breaks
        // armour and Dirty Player is instead reserved for the injury roll — see
        // dirty_player_on_armour_excludes_injury_modifier.)
        let game = game_with_attacker_and_defender(vec![SkillId::DirtyPlayer], 13);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        // The modifier now comes from ArmorModifierFactory, so it carries Java's own name
        // ("Dirty Player", per JAVA_AVBROKE `mods=Dirty Player`) rather than the local
        // "Dirty Player +1" constant. Assert name + value, not constant identity.
        let dp = t.ctx.armor_modifiers.iter().find(|m| m.name == "Dirty Player");
        assert!(dp.is_some(), "Dirty Player must be applied to the armour roll");
        assert_eq!(dp.unwrap().value, 1);
    }
    /// Java `InjuryTypeFoul.armourRoll:78-91` holds the "sneaky pair" modifier
    /// (affectsEitherArmourOrInjuryWithPartner) OUT of the first pass and only spends it in a
    /// second pass if the other modifiers were not enough to break armour. Before the general
    /// port this file applied a Dirty-Player-only special case, so ASneakyPair could never apply
    /// at all. It is a bb2025 special skill on no drafted roster, hence untestable via parity —
    /// these two cases pin the ordering directly.
    fn sneaky_pair_game(defender_armour: i32) -> Game {
        use ffb_model::types::FieldCoordinate;
        let mut home = crate::step::framework::test_team("home", 0);
        // The modifier is read off the ATTACKER's own skills, and partner_marks_defender then
        // requires more than one adjacent same-team player to also have it.
        home.players.push(make_player("attacker", 7, vec![SkillId::DirtyPlayer, SkillId::ASneakyPair]));
        home.players.push(make_player("mate1", 7, vec![SkillId::ASneakyPair]));
        home.players.push(make_player("mate2", 7, vec![SkillId::ASneakyPair]));
        let mut away = crate::step::framework::test_team("away", 0);
        away.players.push(make_player("defender", defender_armour, vec![]));
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.field_model.set_player_coordinate("defender", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("attacker", FieldCoordinate::new(4, 4));
        game.field_model.set_player_coordinate("mate1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_coordinate("mate2", FieldCoordinate::new(5, 6));
        // partner_marks_defender counts only adjacent players WITH tackle zones, so the partners
        // must be standing and active or the sneaky-pair modifier is never produced at all.
        for id in ["attacker", "mate1", "mate2", "defender"] {
            game.field_model.set_player_state(
                id,
                ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true),
            );
        }
        game
    }

    /// The hold-back itself: a 9 against AV10 breaks with Dirty Player's +1 in the first pass, so
    /// A Sneaky Pair must never be added. Before the armour factory tagged its modifiers with
    /// their skill, `is_registered_to_skill_with_property` was always false and A Sneaky Pair went
    /// on in the first pass alongside Dirty Player (the AV13 test above cannot tell the difference).
    #[test]
    fn sneaky_pair_not_spent_when_the_first_pass_breaks_armour() {
        let game = sneaky_pair_game(10);
        let mut seed = 0u64;
        loop {
            let mut probe = GameRng::new(seed);
            if probe.d6() + probe.d6() == 9 { break; }
            seed += 1;
            assert!(seed < 10_000);
        }
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(seed);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_broken);
        let names: Vec<&str> = t.ctx.armor_modifiers.iter().map(|m| m.name).collect();
        assert_eq!(names, vec!["Dirty Player"], "got {names:?}");
    }

    #[test]
    fn sneaky_pair_is_held_back_and_spent_only_on_the_second_pass() {
        // AV high enough that Dirty Player alone cannot break it, so the second pass must run.
        let game = sneaky_pair_game(13);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        let names: Vec<&str> = t.ctx.armor_modifiers.iter().map(|m| m.name).collect();
        // Dirty Player goes on in the first pass; A Sneaky Pair is held back and only added by the
        // second pass, so it must appear AFTER it. Before the general port it never appeared at all.
        assert_eq!(names, vec!["Dirty Player", "A Sneaky Pair"],
            "sneaky pair must be spent last, only after the first pass failed to break armour");
    }

    /// Java `ASneakyPair`: the injury +1 applies only if no armour modifier of the skill was
    /// spent (amazon + Dribl and Drull v high_elf bb2025 seed 9: Rust added it to both rolls).
    #[test]
    fn sneaky_pair_goes_on_the_armour_roll_or_on_the_injury_roll() {
        let game = sneaky_pair_game(13);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.iter().any(|m| m.name == "A Sneaky Pair"));
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.iter().any(|m| m.name == "A Sneaky Pair"),
            "spent on armour, so not on injury: {:?}", t.ctx.injury_modifiers.iter().map(|m| m.name).collect::<Vec<_>>());

        // Not spent on armour (the first pass broke it): the injury roll gets it.
        let game = sneaky_pair_game(2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.iter().any(|m| m.name == "A Sneaky Pair"));
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(t.ctx.injury_modifiers.iter().any(|m| m.name == "A Sneaky Pair"));
    }

    #[test]
    fn sneaky_pair_is_not_spent_when_the_first_pass_already_broke_armour() {
        // AV 2: the base roll breaks armour outright, so neither pass runs and no skill is spent.
        let game = sneaky_pair_game(2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_broken);
        let names: Vec<&str> = t.ctx.armor_modifiers.iter().map(|m| m.name).collect();
        assert!(!names.iter().any(|n| n.contains("Sneaky")),
            "a sneaky-pair modifier must not be spent once armour is already broken, got {names:?}");
    }

    #[test]
    fn dirty_player_not_added_to_armor_when_base_roll_breaks() {
        // AV 2 is always broken by the base roll; Java does NOT then apply Dirty Player to armour
        // (the `if (!isArmorBroken())` gate) — it is left free for the injury roll.
        let game = game_with_attacker_and_defender(vec![SkillId::DirtyPlayer], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_broken);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_DIRTY_PLAYER_1));
    }
    #[test]
    fn dirty_player_on_armour_excludes_injury_modifier() {
        // Mutual exclusion: when Dirty Player's +1 was spent on the armour roll it must NOT also
        // boost the injury roll (Java DirtyPlayer injury modifier `noneMatch(affectsEither...Foul)`).
        let game = game_with_attacker_and_defender(vec![SkillId::DirtyPlayer], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.ctx.add_armor_modifier(ARMOR_DIRTY_PLAYER_1);
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.contains(&dirty_player_injury_modifier(game.rules)));
    }
    /// Java registers Dirty Player as a `VariableArmourModifier` (`bb2020/DirtyPlayer.java:32`),
    /// so the armour bonus is the attacker's OWN skill value — the dwarf Deathroller's
    /// "Dirty Player (2)" is +2, not +1. A hardcoded +1 left a foul armour roll of 7 against AV9
    /// unbroken where Java reports `modTotal=2 broken=true`. bb2020 only: bb2016 and bb2025
    /// register a StaticArmourModifier(+1) (`bb2025/DirtyPlayer.java:29`).
    #[test]
    fn dirty_player_armour_bonus_is_the_attackers_own_skill_value() {
        use ffb_model::model::SkillWithValue;
        let mut game = game_with_attacker_and_defender(vec![], 13);
        game.rules = Rules::Bb2020;
        let att = game.team_home.players.last_mut().unwrap();
        att.starting_skills.push(SkillWithValue {
            skill_id: SkillId::DirtyPlayer,
            value: Some("2".into()),
        });
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        let dp = t.ctx.armor_modifiers.iter().find(|m| m.name.starts_with("Dirty Player"));
        assert_eq!(dp.map(|m| m.value), Some(2),
            "the bonus must be the attacker's own Dirty Player value, not a hardcoded 1");
    }

    /// The mutual exclusion must key off the modifier NAME, not the +1 constant: with a Dirty
    /// Player (2) attacker the armour list holds ARMOR_DIRTY_PLAYER_2, and an equality test
    /// against the +1 constant would miss it and let Dirty Player boost both rolls.
    #[test]
    fn dirty_player_two_on_armour_still_excludes_the_injury_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::DirtyPlayer], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.ctx.add_armor_modifier(ARMOR_DIRTY_PLAYER_2);
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.contains(&dirty_player_injury_modifier(game.rules)));
    }

    #[test]
    fn no_dirty_player_no_armor_modifier() {
        let game = game_with_attacker_and_defender(vec![], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_DIRTY_PLAYER_1));
    }
    #[test]
    fn dirty_player_adds_injury_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::DirtyPlayer], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(t.ctx.injury_modifiers.contains(&dirty_player_injury_modifier(game.rules)));
    }
    #[test]
    fn no_dirty_player_no_injury_modifier() {
        let game = game_with_attacker_and_defender(vec![], 2);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.ctx.armor_broken = true;
        t.injury_roll(&game, &mut rng, Some("attacker"), "defender");
        assert!(!t.ctx.injury_modifiers.contains(&dirty_player_injury_modifier(game.rules)));
    }
    // NOTE (test equalization): no_attacker_id_no_dirty_player_modifier pruned — the
    // None-attacker path is a Rust Option-guard; Java's armourRoll derefs the attacker
    // unconditionally in UtilPlayer.findFoulAssists (a foul always has an attacker), so
    // there is no faithful Java twin.
    #[test]
    fn blatant_foul_card_sets_armor_broken() {
        let mut game = game_with_armor(13);
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        game.turn_data_home.inducement_set.activate_card("Blatant Foul");
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, None, "p1", true);
        assert!(t.ctx.armor_broken);
    }
    #[test]
    fn no_blatant_foul_card_no_forced_armor_broken() {
        let game = game_with_armor(13);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, None, "p1", true);
        // armour 13 ensures the roll never breaks it
        assert!(!t.ctx.armor_broken);
    }
    #[test]
    fn chainsaw_foul_adds_chainsaw_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 2);
        let mut t = InjuryTypeFoul::new_with_chainsaw(true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(t.ctx.armor_modifiers.contains(&ARMOR_CHAINSAW_3));
    }
    #[test]
    fn chainsaw_foul_no_chainsaw_on_attacker_no_modifier() {
        let game = game_with_attacker_and_defender(vec![], 2);
        let mut t = InjuryTypeFoul::new_with_chainsaw(true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_CHAINSAW_3));
    }
    #[test]
    fn non_chainsaw_foul_no_chainsaw_modifier() {
        let game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 2);
        let mut t = InjuryTypeFoul::new(); // use_chainsaw = false
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_CHAINSAW_3));
    }
    #[test]
    fn iron_hard_skin_defender_blocks_chainsaw_modifier() {
        let mut game = game_with_attacker_and_defender(vec![SkillId::Chainsaw], 2);
        // Give defender IronHardSkin (has IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS property)
        use ffb_model::model::SkillWithValue;
        game.team_away.players[0].extra_skills.push(SkillWithValue::new(SkillId::IronHardSkin));
        let mut t = InjuryTypeFoul::new_with_chainsaw(true);
        let mut rng = GameRng::new(1);
        t.armour_roll(&game, &mut rng, Some("attacker"), "defender", true);
        assert!(!t.ctx.armor_modifiers.contains(&ARMOR_CHAINSAW_3));
    }
}
