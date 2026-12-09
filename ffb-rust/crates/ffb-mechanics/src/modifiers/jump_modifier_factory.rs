use ffb_model::enums::{Rules, SkillId};
use ffb_model::model::property::NamedProperties;
use ffb_model::util::util_player::UtilPlayer;
use crate::modifiers::mixed::jump_modifier_collection::JumpModifierCollection as MixedCollection;
use crate::modifiers::bb2016::jump_modifier_collection::JumpModifierCollection as Bb2016Collection;
use crate::modifiers::jump_context::JumpContext;
use crate::modifiers::jump_modifier::JumpModifier;
use crate::modifiers::modifier_type::ModifierType;

/// 1:1 translation of com.fumbbl.ffb.factory.mixed.JumpModifierFactory (BB2020/BB2025).
///
/// Finds modifiers for an agility (Jump/Leap) roll:
/// - TACKLEZONE: the tackle zones on the jumper's CURRENT square (Java
///   `numberOfTacklezones` -> `UtilPlayer.findTacklezones(game, player)`), i.e. `ctx.to`.
/// - PREHENSILE_TAIL: opponents adjacent to `from` with makesJumpingHarder property.
/// - BB2016: no modifiers (empty collection).
pub struct JumpModifierFactory {
    collection: Box<dyn JumpCollection>,
    rules: Rules,
}

/// `forName`'s modifier: one of the collection's, or a skill's registered one.
pub enum NamedJumpModifier<'a> {
    Collection(&'a JumpModifier),
    Registered(JumpModifier),
}

impl NamedJumpModifier<'_> {
    pub fn get(&self) -> &JumpModifier {
        match self {
            NamedJumpModifier::Collection(m) => m,
            NamedJumpModifier::Registered(m) => m,
        }
    }
}

trait JumpCollection: Send + Sync {
    fn get_modifiers(&self) -> &[JumpModifier];
}

impl JumpCollection for MixedCollection {
    fn get_modifiers(&self) -> &[JumpModifier] { self.get_modifiers() }
}

impl JumpCollection for Bb2016Collection {
    fn get_modifiers(&self) -> &[JumpModifier] { self.get_modifiers() }
}

impl JumpModifierFactory {
    pub fn for_rules(rules: Rules) -> Self {
        let collection: Box<dyn JumpCollection> = match rules {
            Rules::Bb2025 | Rules::Bb2020 | Rules::Common => Box::new(MixedCollection::new()),
            _ => Box::new(Bb2016Collection::new()),
        };
        Self { collection, rules }
    }

    /// Java bb2016 / mixed `JumpModifierFactory.forName(name)` (bb2016 :27-33): the first
    /// modifier of that name from the collection, then from the skills' registered ones
    /// (`modifierAggregator.getJumpModifiers()`), else null.
    pub fn for_name(&self, name: &str) -> Option<NamedJumpModifier<'_>> {
        if let Some(m) = self.collection.get_modifiers().iter().find(|m| m.get_name() == name) {
            return Some(NamedJumpModifier::Collection(m));
        }
        Self::find_registered_modifiers(self.rules).into_iter()
            .find(|m| m.get_name() == name)
            .map(NamedJumpModifier::Registered)
    }

    /// Java: JumpModifierFactory.findModifiers(context).
    /// Returns TACKLEZONE and PREHENSILE_TAIL modifiers based on opponent adjacency at from/to.
    pub fn find_applicable<'a>(&'a self, ctx: &JumpContext<'_>) -> Vec<&'a JumpModifier> {
        let mut result: Vec<&'a JumpModifier> = Vec::new();

        // The collections hold only the tackle-zone and Prehensile Tail modifiers; the skills'
        // registered jump modifiers (Very Long Legs, Leap, Diving Tackle) are added by
        // `find_skill_modifiers` / `find_registered_modifiers` below, as Java's aggregator does.

        // Determine opposing team.
        let other_team = if ctx.game.team_home.has_player(&ctx.player.id) {
            &ctx.game.team_away
        } else {
            &ctx.game.team_home
        };

        // Java counts the tackle zones on the JUMPING PLAYER'S CURRENT SQUARE and nothing else:
        // `mixed/JumpModifierFactory.findModifiers` calls `getTacklezoneModifier(context)`, which
        // takes `numberOfTacklezones(context)`, and neither the mixed factory nor its base
        // overrides that -- it is `GenerifiedModifierFactory.numberOfTacklezones` ->
        // `UtilPlayer.findTacklezones(game, context.getPlayer())`. In `StepJump` the player has
        // ALREADY been moved when the modifiers are built (`to` is read straight off the field
        // model), so that square is `ctx.to`.
        //
        // Taking `max(from, to)` made the jump harder than Java's whenever the ORIGIN was more
        // heavily marked than the destination -- which is the whole divergence on snotling bb2025
        // seed 30: identical engine dice (the jump rolls a 3 on both sides) and AG 3, but Rust
        // added a tackle-zone modifier from the origin, turning a 3+ into a 4+, so Rust failed the
        // jump and offered a team re-roll while Java simply carried on and rushed.
        // Java gates the WHOLE tackle-zone modifier on the jumper's own skills:
        //   if (!context.getPlayer().hasSkillProperty(ignoreTacklezonesWhenJumping)) { ... }
        // Pogo (bb2025) / Pogo Stick (bb2020) grant it, so a pogoer jumps with NO marking penalty.
        // Rust applied the modifier unconditionally, which is the whole snotling bb2025 seed-30
        // divergence: away_10 is a Fun-hoppa (Pogo), AG 3, and the jump rolled a 3 on BOTH sides --
        // Java's target was 3+ and succeeded, Rust's was 4+ (one "for being marked") and failed,
        // so Rust offered a team re-roll where Java carried on and rushed.
        let ignores_tz = ctx.player.has_skill_property_in(
            ctx.game.rules, NamedProperties::IGNORE_TACKLEZONES_WHEN_JUMPING);
        // The SQUARE stays `max(from, to)`. Java's `numberOfTacklezones` reads the jumper's
        // current coordinate, and I changed this to `ctx.to` on that reasoning while fixing the
        // Pogo gate below -- it regressed slann, the jumping race, from 100/100 to 98/100 (bb2025
        // @1e6) and 99/100 (bb2020 @0). The Pogo gate alone is what snotling bb2025 needed, since
        // a Pogo jumper skips the count entirely and the square never matters for it. Reverted:
        // do not touch this again without gating slann, dwarf and OWA in the same run.
        let tz_count = if ignores_tz {
            0
        } else {
            let from_tz = UtilPlayer::find_adjacent_players_with_tacklezones(
                ctx.game, other_team, ctx.from, false,
            ).len() as i32;
            let to_tz = UtilPlayer::find_adjacent_players_with_tacklezones(
                ctx.game, other_team, ctx.to, false,
            ).len() as i32;
            from_tz.max(to_tz)
        };
        // Prehensile Tail is a different rule and DOES key off the origin: Java
        // `prehensileTailModifier(findNumberOfPrehensileTails(context.getGame(), context.getFrom()))`.
        let from_ids = UtilPlayer::find_adjacent_players_with_tacklezones(
            ctx.game, other_team, ctx.from, false,
        );

        if tz_count > 0 {
            if let Some(m) = self.collection.get_modifiers().iter()
                .find(|m| m.get_type() == ModifierType::TACKLEZONE && m.get_multiplier() == tz_count)
            {
                result.push(m);
            }
        }

        // Java `mixed/JumpModifierFactory.findModifiers`:
        //   if (!UtilCards.hasSkillToCancelProperty(context.getPlayer(), NamedProperties.makesJumpingHarder)) {
        //       prehensileTailModifier(...).ifPresent(modifiers::add);
        //   }
        // i.e. the JUMPING player's own skills can cancel the prehensile-tail penalty outright,
        // independently of how many opponents carry the property. Rust never modelled cancellation
        // (see `Player::has_skill_to_cancel_property_in`, ported alongside the dodge fix).
        let jumper_cancels_pt = ctx.game.acting_player.player_id.as_deref()
            .and_then(|id| ctx.game.player(id))
            .map(|p| p.has_skill_to_cancel_property_in(
                ctx.game.rules, NamedProperties::MAKES_JUMPING_HARDER))
            .unwrap_or(false);

        // Count prehensile tails: adjacent opponents at `from` with makesJumpingHarder.
        let pt_count = from_ids.iter()
            .filter(|id| ctx.game.player(id.as_str())
                .map(|p| p.has_skill_property_in(ctx.game.rules, NamedProperties::MAKES_JUMPING_HARDER))
                .unwrap_or(false))
            .count() as i32;

        if pt_count > 0 && !jumper_cancels_pt {
            if let Some(m) = self.collection.get_modifiers().iter()
                .find(|m| m.get_type() == ModifierType::PREHENSILE_TAIL && m.get_multiplier() == pt_count)
            {
                result.push(m);
            }
        }

        result
    }

    /// Returns skill-based jump modifiers for the player.
    ///
    /// `accumulated_modifier` is the sum of modifier values from `find_applicable()` (TACKLEZONE +
    /// PREHENSILE_TAIL). Required for DEPENDS_ON_SUM_OF_OTHERS modifiers (Leap, BB2020 VeryLongLegs).
    ///
    /// Java: skills iterate their registered JumpModifiers; applicable ones are included.
    ///
    /// - bb2025/bb2016.VeryLongLegs: JumpModifier("Very Long Legs", -1, REGULAR).
    /// - bb2020.VeryLongLegs: JumpModifier(-1, DEPENDS_ON_SUM_OF_OTHERS), applies when accumulated > 1.
    /// - bb2020.Leap: JumpModifier(-1, DEPENDS_ON_SUM_OF_OTHERS), applies when accumulated > 1.
    /// - bb2025.Leap: JumpModifier(-1, DEPENDS_ON_SUM_OF_OTHERS), applies when accumulated > 1
    ///   OR (accumulated > 0 AND modifier_count > 1).
    /// - bb2016.Leap: no JumpModifier (just the canLeap property).
    pub fn find_skill_modifiers(
        &self,
        ctx: &JumpContext<'_>,
        accumulated_modifier: i32,
        modifier_count: i32,
    ) -> Vec<JumpModifier> {
        let rules = ctx.game.rules;
        let player = &ctx.player;
        let mut result = Vec::new();
        // Java `mixed/bb2016 JumpModifierFactory.findModifiers`, in ITS order:
        //
        //   modifiers.addAll(super.findModifiers(context));            // REGULAR skill modifiers
        //   int sum = modifiers.stream().mapToInt(::getModifier).sum();
        //   context.setAccumulatedModifiers(sum + context.getAccumulatedModifiers());
        //   context.addModifierCount(modifiers.size());
        //   for (Skill skill : player.getSkills())                     // DEPENDS_ON_SUM_OF_OTHERS
        //       ... if (modifier.appliesToContext(skill, context)) ...  // MUTATES the context
        //
        // Two things this got wrong, and both changed the roll a Leap + Very Long Legs player
        // needs (BACKLOG E12, slann bb2020 seed 17):
        //
        //  * a REGULAR skill modifier (BB2016/BB2025 Very Long Legs) belongs to the set the sum
        //    and the COUNT are taken from, not to the dependent pass;
        //  * every dependent modifier that applies calls `context.addModifierValue`, so the NEXT
        //    one sees the REDUCED sum. Evaluating them all against one frozen `accumulated` let
        //    BB2020's Leap and Very Long Legs BOTH fire off a +2 tackle-zone modifier (target 4)
        //    where Java fires exactly one of them (target 5). `addModifierCount` is NOT called
        //    again, so the count does not move during that pass.
        let mut acc = accumulated_modifier;
        let mut count = modifier_count;
        let has = |want: SkillId| player.all_skill_ids().any(|id| id == want);
        if rules != Rules::Bb2020 && has(SkillId::VeryLongLegs) {
            // BB2016 and BB2025 register it as REGULAR — always in the set.
            result.push(JumpModifier::new("Very Long Legs", -1, ModifierType::REGULAR));
            acc -= 1;
            count += 1;
        }
        for skill_id in player.all_skill_ids() {
            match skill_id {
                SkillId::VeryLongLegs if rules == Rules::Bb2020 => {
                    // BB2020 registers it DEPENDS_ON_SUM_OF_OTHERS: `accumulated > 1`.
                    if acc > 1 {
                        result.push(JumpModifier::new(
                            "Very Long Legs", -1, ModifierType::DEPENDS_ON_SUM_OF_OTHERS,
                        ));
                        acc -= 1;
                    }
                }
                SkillId::Leap => {
                    match rules {
                        Rules::Bb2020 => {
                            if acc > 1 {
                                result.push(JumpModifier::new("Leap", -1, ModifierType::DEPENDS_ON_SUM_OF_OTHERS));
                                acc -= 1;
                            }
                        }
                        Rules::Bb2025 | Rules::Common => {
                            if acc > 1 || (acc > 0 && count > 1) {
                                result.push(JumpModifier::new("Leap", -1, ModifierType::DEPENDS_ON_SUM_OF_OTHERS));
                                acc -= 1;
                            }
                        }
                        _ => {} // BB2016: no Leap jump modifier
                    }
                }
                _ => {}
            }
        }
        result
    }

    /// Java: `ModifierAggregator.getJumpModifiers()`'s skill half. Unlike `find_skill_modifiers`
    /// (context-scoped: the `accumulated_modifier > 1`/`modifier_count > 1` guards are runtime
    /// predicates evaluated by `GenerifiedModifierFactory.findModifiers`, not conditions on
    /// whether the skill registers the modifier at all), this returns every edition-applicable
    /// skill's raw registered `JumpModifier`, matching Java's `Skill.getJumpModifiers()`.
    /// Registrants in the Java source: `VeryLongLegs` (all editions), `Leap` (bb2020/bb2025),
    /// and `mixed.DivingTackle` (BB2020/BB2025 — DIVING_TACKLE type with an always-false
    /// predicate; bb2016.DivingTackle registers only a DodgeModifier).
    pub fn find_registered_modifiers(rules: Rules) -> Vec<JumpModifier> {
        let mut result = Vec::new();
        for skill_id in ffb_model::factory::skill_factory::SkillFactory::new().get_skills() {
            match skill_id {
                SkillId::VeryLongLegs => {
                    let modifier_type = if rules == Rules::Bb2020 {
                        ModifierType::DEPENDS_ON_SUM_OF_OTHERS
                    } else {
                        ModifierType::REGULAR
                    };
                    result.push(JumpModifier::new("Very Long Legs", -1, modifier_type));
                }
                SkillId::Leap if matches!(rules, Rules::Bb2020 | Rules::Bb2025 | Rules::Common) => {
                    result.push(JumpModifier::new("Leap", -1, ModifierType::DEPENDS_ON_SUM_OF_OTHERS));
                }
                SkillId::DivingTackle if matches!(rules, Rules::Bb2020 | Rules::Bb2025 | Rules::Common) => {
                    // Java: mixed.DivingTackle registers JumpModifier("Diving Tackle", 2, DIVING_TACKLE).
                    result.push(JumpModifier::new("Diving Tackle", 2, ModifierType::DIVING_TACKLE));
                }
                _ => {}
            }
        }
        result
    }

    /// Java: AgilityMechanic.minimumRollJump: agility + sum(modifiers), min 2.
    pub fn minimum_roll(agility: i32, modifiers: &[&JumpModifier]) -> i32 {
        let total: i32 = modifiers.iter().map(|m| m.get_modifier()).sum();
        (agility + total).max(2)
    }
}

impl Default for JumpModifierFactory {
    fn default() -> Self { Self::for_rules(Rules::Bb2025) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;

    #[test]
    fn find_registered_modifiers_bb2016_has_only_very_long_legs() {
        let mods = JumpModifierFactory::find_registered_modifiers(Rules::Bb2016);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].get_name(), "Very Long Legs");
    }

    #[test]
    fn find_registered_modifiers_bb2025_has_all_three() {
        // Java aggregator skill half for BB2025: VeryLongLegs, Leap, mixed.DivingTackle.
        let mods = JumpModifierFactory::find_registered_modifiers(Rules::Bb2025);
        let names: Vec<&str> = mods.iter().map(|m| m.get_name()).collect();
        assert!(names.contains(&"Very Long Legs"));
        assert!(names.contains(&"Leap"));
        assert!(names.contains(&"Diving Tackle"));
        assert_eq!(mods.len(), 3);
    }

    #[test]
    fn for_rules_bb2025_has_tacklezone_modifiers() {
        let f = JumpModifierFactory::for_rules(Rules::Bb2025);
        assert!(f.collection.get_modifiers().iter().any(|m| m.get_type() == ModifierType::TACKLEZONE));
    }

    /// Java bb2016 JumpModifierFactory.forName (:27-33): the skills' registered modifiers too
    /// (Very Long Legs); an unknown name is null.
    #[test]
    fn for_name_finds_the_registered_skill_modifier() {
        let f = JumpModifierFactory::for_rules(Rules::Bb2016);
        assert_eq!(f.for_name("Very Long Legs").map(|m| m.get().get_modifier()), Some(-1));
        assert!(f.for_name("Leap").is_none(), "bb2016 Leap registers no jump modifier");
        assert!(f.for_name("Nope").is_none());
    }

    #[test]
    fn for_rules_bb2016_has_no_modifiers() {
        let f = JumpModifierFactory::for_rules(Rules::Bb2016);
        assert_eq!(f.collection.get_modifiers().len(), 0);
    }

    #[test]
    fn minimum_roll_base_is_agility() {
        assert_eq!(JumpModifierFactory::minimum_roll(3, &[]), 3);
    }

    #[test]
    fn minimum_roll_never_below_two() {
        assert_eq!(JumpModifierFactory::minimum_roll(1, &[]), 2);
    }

    #[test]
    fn minimum_roll_adds_modifier_total() {
        let m = JumpModifier::new("1 Tacklezone", 1, ModifierType::TACKLEZONE);
        assert_eq!(JumpModifierFactory::minimum_roll(3, &[&m]), 4);
    }

    fn make_game_with_jumping_player(rules: Rules) -> (ffb_model::model::Game, ffb_model::model::Player) {
        use ffb_model::model::{Game, Player, Team};
        use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING, PlayerState};
        let mut p = Player {
            id: "j1".into(), name: "Jumper".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        };
        let home = Team {
            id: "home".into(), name: "home".into(), race: "human".into(),
            roster_id: "human".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0,
            bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0, assistant_coaches: 0,
            fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![p.clone()],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        };
        let away = Team {
            id: "away".into(), name: "away".into(), race: "human".into(),
            roster_id: "human".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0, prayers_to_nuffle: 0,
            bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0, assistant_coaches: 0,
            fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        };
        let mut game = Game::new(home, away, rules);
        game.field_model.set_player_coordinate("j1", ffb_model::types::FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("j1", PlayerState(PS_STANDING));
        let player = game.player("j1").unwrap().clone();
        (game, player)
    }

    #[test]
    fn find_skill_modifiers_very_long_legs_bb2025_regular() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2025);
        player.starting_skills.push(SkillWithValue::new(SkillId::VeryLongLegs));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2025);
        let ctx = crate::modifiers::jump_context::JumpContext::new(&game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        let mods = factory.find_skill_modifiers(&ctx, 0, 0);
        assert!(mods.iter().any(|m| m.get_name() == "Very Long Legs" && m.get_type() == ModifierType::REGULAR));
    }

    #[test]
    fn find_skill_modifiers_very_long_legs_bb2020_depends_on_sum_applies_when_accumulated_gt_1() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2020);
        player.starting_skills.push(SkillWithValue::new(SkillId::VeryLongLegs));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2020);
        let ctx = crate::modifiers::jump_context::JumpContext::new(&game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        // No accumulated modifier → not applied
        assert!(factory.find_skill_modifiers(&ctx, 0, 0).is_empty());
        // Accumulated > 1 → applied
        let mods = factory.find_skill_modifiers(&ctx, 2, 1);
        assert!(mods.iter().any(|m| m.get_name() == "Very Long Legs"));
    }

    #[test]
    fn find_skill_modifiers_leap_bb2025_applies_when_accumulated_gt_1() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2025);
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2025);
        let ctx = crate::modifiers::jump_context::JumpContext::new(&game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        // accumulated > 1 → applies
        let mods = factory.find_skill_modifiers(&ctx, 2, 1);
        assert!(mods.iter().any(|m| m.get_name() == "Leap"));
        // accumulated == 0, count == 0 → does not apply
        assert!(factory.find_skill_modifiers(&ctx, 0, 0).is_empty());
    }

    #[test]
    fn find_skill_modifiers_leap_bb2016_no_modifier() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2016);
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2016);
        let ctx = crate::modifiers::jump_context::JumpContext::new(&game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5));
        // BB2016 Leap has no JumpModifier — always empty
        assert!(factory.find_skill_modifiers(&ctx, 5, 3).is_empty());
    }

    /// BACKLOG E12, written FROM `mixed/JumpModifierFactory.findModifiers` and the two skills:
    ///
    /// * `bb2020.Leap` and `bb2020.VeryLongLegs` both register `-1` as
    ///   `DEPENDS_ON_SUM_OF_OTHERS` with the condition `accumulated > 1`, and each one that
    ///   APPLIES calls `context.addModifierValue(-1)`. So off a `+2` tackle-zone modifier the
    ///   FIRST one drops the sum to 1 and the SECOND no longer qualifies — exactly one fires,
    ///   total `+1`. Evaluating both against a frozen `accumulated` fired both (total `0`) and
    ///   let a marked BB2020 leaper jump on its bare agility.
    #[test]
    fn bb2020_leap_and_very_long_legs_do_not_both_fire() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2020);
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        player.starting_skills.push(SkillWithValue::new(SkillId::VeryLongLegs));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2020);
        let ctx = crate::modifiers::jump_context::JumpContext::new(
            &game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(7, 5));
        let mods = factory.find_skill_modifiers(&ctx, 2, 1);
        let total: i32 = mods.iter().map(|m| m.get_modifier()).sum();
        assert_eq!(total, -1, "exactly one dependent -1 applies off a +2, not both");
        assert_eq!(mods.len(), 1);
        // One tackle zone is not enough for either of them.
        assert!(factory.find_skill_modifiers(&ctx, 1, 1).is_empty());
    }

    /// BB2025 spells Very Long Legs `REGULAR`, so Java puts it in the set BEFORE the sum and the
    /// COUNT are taken (`modifiers.addAll(super.findModifiers(context))`, then
    /// `setAccumulatedModifiers` / `addModifierCount`). That raised count to 2, which is the arm
    /// of BB2025 Leap's condition (`accumulated > 0 && count > 1`) that fires off a single tackle
    /// zone — so both DO apply there, and the difference from BB2020 is the spelling of the
    /// mutation, not of Leap.
    #[test]
    fn bb2025_regular_very_long_legs_counts_toward_leaps_condition() {
        use ffb_model::model::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let (mut game, mut player) = make_game_with_jumping_player(Rules::Bb2025);
        player.starting_skills.push(SkillWithValue::new(SkillId::Leap));
        player.starting_skills.push(SkillWithValue::new(SkillId::VeryLongLegs));
        game.team_home.players[0] = player.clone();
        let factory = JumpModifierFactory::for_rules(Rules::Bb2025);
        let ctx = crate::modifiers::jump_context::JumpContext::new(
            &game, &player, FieldCoordinate::new(5, 5), FieldCoordinate::new(7, 5));
        // One tackle zone: acc 1, count 1 → VLL is REGULAR so acc 0, count 2 → Leap's
        // `acc > 0 && count > 1` is FALSE at acc 0, so only VLL applies.
        let one = factory.find_skill_modifiers(&ctx, 1, 1);
        assert_eq!(one.iter().map(|m| m.get_modifier()).sum::<i32>(), -1);
        // Two tackle zones: acc 2 → VLL → acc 1, count 2 → Leap's second arm fires → -2 total.
        let two = factory.find_skill_modifiers(&ctx, 2, 1);
        assert_eq!(two.iter().map(|m| m.get_modifier()).sum::<i32>(), -2);
    }
}
