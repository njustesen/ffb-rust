use ffb_model::enums::{PassingDistance, Rules, SkillId, TurnMode};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::util_disturbing_presence::UtilDisturbingPresence;
use ffb_model::util::util_player::UtilPlayer;
use crate::modifiers::bb2016::pass_modifier_collection::PassModifierCollection as Bb2016Collection;
use crate::modifiers::mixed::pass_modifier_collection::PassModifierCollection as MixedCollection;
use crate::modifiers::modifier_type::ModifierType;
use crate::modifiers::pass_context::PassContext;
use crate::modifiers::pass_modifier::PassModifier;
use crate::modifiers::pass_modifier_collection::PassModifierCollection;

/// Edition-agnostic trait for a pass modifier collection.
trait PassCollection: Send + Sync {
    fn find_applicable<'a>(&'a self, ctx: &PassContext<'_>) -> Vec<&'a PassModifier>;
    fn get_modifiers(&self) -> &[PassModifier];
}

impl PassCollection for PassModifierCollection {
    fn find_applicable<'a>(&'a self, ctx: &PassContext<'_>) -> Vec<&'a PassModifier> {
        self.find_applicable(ctx)
    }
    fn get_modifiers(&self) -> &[PassModifier] { self.get_modifiers() }
}

impl PassCollection for Bb2016Collection {
    fn find_applicable<'a>(&'a self, ctx: &PassContext<'_>) -> Vec<&'a PassModifier> {
        self.find_applicable(ctx)
    }
    fn get_modifiers(&self) -> &[PassModifier] { self.get_modifiers() }
}

impl PassCollection for MixedCollection {
    fn find_applicable<'a>(&'a self, ctx: &PassContext<'_>) -> Vec<&'a PassModifier> {
        self.find_applicable(ctx)
    }
    fn get_modifiers(&self) -> &[PassModifier] { self.get_modifiers() }
}

/// 1:1 translation of com.fumbbl.ffb.factory.PassModifierFactory.
///
/// Holds the edition-specific PassModifierCollection and provides modifier
/// lookup. Unlike Java's generified factory, this Rust version holds the
/// collection directly rather than via a Scanner / DI framework.
pub struct PassModifierFactory {
    collection: Box<dyn PassCollection>,
}

impl PassModifierFactory {
    pub fn for_rules(rules: Rules) -> Self {
        let collection: Box<dyn PassCollection> = match rules {
            Rules::Bb2016 => Box::new(Bb2016Collection::new()),
            Rules::Bb2020 | Rules::Bb2025 | Rules::Common => Box::new(MixedCollection::new()),
        };
        Self { collection }
    }

    /// 1:1 translation of PassModifierFactory.forName.
    pub fn for_name(&self, name: &str) -> Option<&PassModifier> {
        self.collection.get_modifiers().iter().find(|m| m.get_name() == name)
    }

    /// 1:1 translation of GenerifiedModifierFactory.findModifiers for PassModifierFactory.
    ///
    /// Collects: REGULAR (predicate-filtered), TACKLEZONE (count-based),
    /// DISTURBING_PRESENCE (count-based). The skills' registered pass modifiers are
    /// `find_skill_modifiers`, the cards' `find_card_modifiers`.
    pub fn find_modifiers<'a>(&'a self, context: &PassContext<'_>) -> Vec<&'a PassModifier> {
        let mut result: Vec<&'a PassModifier> = self.collection.get_modifiers().iter()
            .filter(|m| m.get_type() == ModifierType::REGULAR && m.applies_to_context(context))
            .collect();

        // isAffectedByTackleZones: ttm OR player doesn't have ignoreTacklezonesWhenPassing
        let affected_by_tz = context.is_ttm()
            || !context.player.has_skill_property(NamedProperties::IGNORE_TACKLEZONES_WHEN_PASSING);

        if affected_by_tz {
            let count = Self::pass_modifiers(context) as i32;
            if count > 0 {
                if let Some(tz_mod) = self.collection.get_modifiers().iter()
                    .find(|m| m.get_type() == ModifierType::TACKLEZONE && m.get_modifier() == count)
                {
                    result.push(tz_mod);
                }
            }
        }

        // isAffectedByDisturbingPresence: always true for pass
        let dp_count = UtilDisturbingPresence::find_opposing_disturbing_presences(
            context.game, &context.player.id);
        if dp_count > 0 {
            if let Some(dp_mod) = self.collection.get_modifiers().iter()
                .find(|m| m.get_type() == ModifierType::DISTURBING_PRESENCE && m.get_modifier() == dp_count)
            {
                result.push(dp_mod);
            }
        }

        result
    }

    /// 1:1 translation of PassMechanic.passModifiers (BB2025/BB2020 logic).
    ///
    /// Count = adjacent tacklezone players. In DUMP_OFF mode, subtract one if the
    /// acting player is adjacent and standing up.
    fn pass_modifiers(context: &PassContext<'_>) -> usize {
        let game = context.game;
        let player_id = &context.player.id;
        let players = UtilPlayer::find_tacklezone_players(game, player_id);
        let mut zones = players.len();

        // Java `numberOfTacklezones` asks the EDITION's PassMechanic: bb2016's `passModifiers` is
        // plain `findTacklezones` -- no Dump-Off exemption for the standing-up blitzer. Applying
        // the bb2020/bb2025 rule to bb2016 dropped the blitzer's zone from a Dump-Off pass roll
        // (dark_elf bb2016 seeds 7/69 @0: java "2 Tacklezones" min 4, rust "1 Tacklezone" min 3).
        // U1.8: bb2025 PassMechanic.passModifiers drops the exemption from
        // DUMP_OFF_COUNTS_STOOD_UP_BLOCKER on (34f903640; u14head bb2025 PassMechanic.java:108-112);
        // the mechanic was switched but this copy was not (dark_elf_league vs dark_elf bb2025 seed
        // 1293514: java "2 Tacklezones" min 8, rust "1 Tacklezone" min 7). bb2020 keeps it.
        let exempt_stood_up_blocker = match game.rules {
            ffb_model::enums::Rules::Bb2016 => false,
            ffb_model::enums::Rules::Bb2025 => !game.server_revision
                .is_on(ffb_model::model::server_revision::sw::DUMP_OFF_COUNTS_STOOD_UP_BLOCKER),
            _ => true,
        };
        if game.turn_mode == TurnMode::DumpOff && exempt_stood_up_blocker {
            let ap = &game.acting_player;
            if let Some(ap_id) = ap.player_id.as_deref() {
                if ap.standing_up && players.iter().any(|id| id.as_str() == ap_id) {
                    zones = zones.saturating_sub(1);
                }
            }
        }

        zones
    }

    /// Card-based pass modifiers (Gromskull's Exploding Runes).
    /// Java: the card half of `GenerifiedModifierFactory.findModifiers`.
    pub fn find_card_modifiers(&self, context: &PassContext<'_>) -> Vec<PassModifier> {
        crate::modifiers::card_roll_modifiers::find_pass_card_modifiers(context)
    }

    /// Returns skill-based pass modifiers for the thrower.
    /// 1:1 translation of GenerifiedModifierFactory skill iteration for PassModifierFactory.
    ///
    /// Java: skills iterate their registered PassModifiers; applicable ones are included.
    pub fn find_skill_modifiers(&self, context: &PassContext<'_>) -> Vec<PassModifier> {
        let rules = context.game.rules;
        let player = context.player;
        let mut result = Vec::new();
        for skill_id in player.all_skill_ids() {
            match skill_id {
                SkillId::Accurate if rules == Rules::Bb2016 => {
                    // Java: bb2016.Accurate registers PassModifier("Accurate", -1, REGULAR).
                    result.push(PassModifier::new("Accurate", -1, ModifierType::REGULAR));
                }
                SkillId::Accurate => {
                    // Java: mixed.Accurate (bb2020/bb2025) registers PassModifier("Accurate", -1,
                    // REGULAR) with predicate: distance ∈ {QUICK_PASS, SHORT_PASS} && !isTtm.
                    // The mixed form was missing entirely — no bb2025 mirror roster carried
                    // Accurate until Cindy Piewhistle, whose Quick-Pass bomb rolled 3 and went
                    // INACCURATE in Rust while Java's (3 - 1 ≥ target) was ACCURATE
                    // (halfling seed 1 i=43).
                    if !context.ttm
                        && matches!(context.distance,
                            PassingDistance::QuickPass | PassingDistance::ShortPass)
                    {
                        result.push(PassModifier::new("Accurate", -1, ModifierType::REGULAR));
                    }
                }
                SkillId::Cannoneer => {
                    // Java: mixed.Cannoneer (bb2020/bb2025) registers PassModifier("Cannoneer",
                    // -1, REGULAR) with predicate: distance ∈ {LONG_PASS, LONG_BOMB} && !isTtm.
                    // Also previously missing (Zzharg carries it but never threw long in the
                    // mirror seeds).
                    if !context.ttm
                        && matches!(context.distance,
                            PassingDistance::LongPass | PassingDistance::LongBomb)
                    {
                        result.push(PassModifier::new("Cannoneer", -1, ModifierType::REGULAR));
                    }
                }
                SkillId::StrongArm if rules == Rules::Bb2016 => {
                    // Java: bb2016.StrongArm registers PassModifier("Strong Arm", -1, REGULAR)
                    // with predicate: distance != QUICK_PASS.
                    if context.distance != PassingDistance::QuickPass {
                        result.push(PassModifier::new("Strong Arm", -1, ModifierType::REGULAR));
                    }
                }
                SkillId::StrongArm => {
                    // Java: mixed.StrongArm (bb2020/bb2025) registers PassModifier("Strong Arm", -1,
                    // REGULAR) with predicate: context.isTtm(). Without this a Treeman throwing a
                    // team-mate got no -1, so a roll of 2 with one opposing tackle zone (net +1) Fumbled
                    // instead of Java's net-0 Inaccurate (halfling seed 3 i=31).
                    if context.ttm {
                        result.push(PassModifier::new("Strong Arm", -1, ModifierType::REGULAR));
                    }
                }
                SkillId::ThrowTeamMate if rules == Rules::Bb2016 => {
                    // Java: bb2016.ThrowTeamMate registers PassModifier("Throw Team-Mate", +1, REGULAR)
                    // with predicate: context.isTtm().
                    if context.ttm {
                        result.push(PassModifier::new("Throw Team-Mate", 1, ModifierType::REGULAR));
                    }
                }
                SkillId::Stunty if rules == Rules::Bb2016 => {
                    // Java: bb2016.Stunty registers PassModifier("Stunty", +1, REGULAR) — penalty.
                    result.push(PassModifier::new("Stunty", 1, ModifierType::REGULAR));
                }
                SkillId::NervesOfSteel => {
                    // Java: NervesOfSteel (bb2016 + mixed) registers a 0-value reporting marker
                    // PassModifier("Nerves of Steel", "0 tackle zones due to Nerves of Steel", 0,
                    // REGULAR) with isModifierIncluded() = true; the mixed form also requires
                    // `!context.isTtm()`. Catch/interception already carried their twins; the pass
                    // one was missing, so the report lost its rollModifiers entry (bretonnian
                    // bb2025 seed 1).
                    if rules == Rules::Bb2016 || !context.ttm {
                        result.push(PassModifier::with_report(
                            "Nerves of Steel", "0 tackle zones due to Nerves of Steel", 0,
                            ModifierType::REGULAR,
                        ));
                    }
                }
                _ => {}
            }
        }
        result
    }

    /// Compute the pass minimum roll from the thrower and applicable modifiers.
    /// 1:1 translation of PassMechanic.minimumRoll (BB2025): max(2, passing + distance + sum(modifiers)).
    pub fn minimum_roll(passing: i32, distance_modifier: i32, modifiers: &[&PassModifier]) -> Option<i32> {
        if passing <= 0 {
            return None; // Java returns Optional.empty() when no passing ability
        }
        let total: i32 = modifiers.iter().map(|m| m.get_modifier()).sum();
        Some((passing + distance_modifier + total).max(2))
    }
}

impl Default for PassModifierFactory {
    fn default() -> Self {
        Self::for_rules(Rules::Bb2025)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{Rules, SkillId, Weather, PS_STANDING, PlayerState, PlayerType, PlayerGender, PassingDistance};
    use ffb_model::model::{Game, Player, Team};
    use crate::modifiers::pass_context::PassContext;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "Human".into(),
            roster_id: "human".into(), coach: "c".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0,
            dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn make_game(rules: Rules, weather: Weather) -> Game {
        let mut g = Game::new(empty_team("home"), empty_team("away"), rules);
        g.field_model.weather = weather;
        g
    }

    fn minimal_player(id: &str, passing: i32) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    #[test]
    fn nice_weather_no_opponents_no_modifiers() {
        let mut g = make_game(Rules::Bb2025, Weather::Nice);
        g.team_home.players.push(minimal_player("h1", 4));
        g.field_model.set_player_coordinate("h1", ffb_model::types::FieldCoordinate::new(5, 5));
        g.field_model.set_player_state("h1", PlayerState(PS_STANDING));
        let p = g.team_home.players.first().unwrap();
        let factory = PassModifierFactory::for_rules(Rules::Bb2025);
        let ctx = PassContext::new(&g, p, PassingDistance::ShortPass, false);
        let mods = factory.find_modifiers(&ctx);
        assert!(!mods.iter().any(|m| m.get_name() == "Very Sunny"),
            "Nice weather should not trigger Very Sunny modifier");
        assert!(!mods.iter().any(|m| m.get_type() == ModifierType::TACKLEZONE),
            "No opponents means no tacklezone modifiers");
    }

    #[test]
    fn very_sunny_adds_regular_modifier() {
        let mut g = make_game(Rules::Bb2025, Weather::VerySunny);
        g.team_home.players.push(minimal_player("h1", 4));
        g.field_model.set_player_coordinate("h1", ffb_model::types::FieldCoordinate::new(5, 5));
        g.field_model.set_player_state("h1", PlayerState(PS_STANDING));
        let p = g.team_home.players.first().unwrap();
        let factory = PassModifierFactory::for_rules(Rules::Bb2025);
        let ctx = PassContext::new(&g, p, PassingDistance::ShortPass, false);
        let mods = factory.find_modifiers(&ctx);
        assert!(mods.iter().any(|m| m.get_name() == "Very Sunny"),
            "Very Sunny weather should add Very Sunny pass modifier");
    }

    #[test]
    fn minimum_roll_adds_passing_and_distance() {
        // passing=4, distance=0, no modifiers → max(2, 4) = 4
        assert_eq!(PassModifierFactory::minimum_roll(4, 0, &[]), Some(4));
    }

    #[test]
    fn minimum_roll_never_below_two() {
        assert_eq!(PassModifierFactory::minimum_roll(1, 0, &[]), Some(2));
    }

    #[test]
    fn minimum_roll_no_passing_ability_returns_none() {
        assert_eq!(PassModifierFactory::minimum_roll(0, 0, &[]), None);
    }

    #[test]
    fn for_name_returns_existing_modifier() {
        let factory = PassModifierFactory::for_rules(Rules::Bb2025);
        assert!(factory.for_name("Very Sunny").is_some());
        assert!(factory.for_name("1 Tacklezone").is_some());
        assert!(factory.for_name("NonExistent").is_none());
    }

    #[test]
    fn bb2016_has_blizzard_modifier() {
        let factory = PassModifierFactory::for_rules(Rules::Bb2016);
        assert!(factory.for_name("Blizzard").is_some(), "BB2016 should have Blizzard modifier");
    }

    fn player_with_skill(id: &str, skill_id: SkillId, passing: i32) -> Player {
        use ffb_model::model::SkillWithValue;
        let mut p = minimal_player(id, passing);
        p.starting_skills.push(SkillWithValue::new(skill_id));
        p
    }

    #[test]
    fn find_skill_modifiers_accurate_applies_in_bb2016() {
        let g = make_game(Rules::Bb2016, Weather::Nice);
        let p = player_with_skill("h1", SkillId::Accurate, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2016);
        let ctx = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        let mods = factory.find_skill_modifiers(&ctx);
        assert!(mods.iter().any(|m| m.get_name() == "Accurate"));
        assert_eq!(mods.iter().find(|m| m.get_name() == "Accurate").unwrap().get_modifier(), -1);
    }

    /// Java mixed.Accurate is @RulesCollection(BB2020, BB2025): -1 on QUICK/SHORT, never on
    /// TTM or longer distances. (An older test asserted Accurate was bb2016-only — wrong: it
    /// silently cost Cindy Piewhistle her Quick-Pass bomb accuracy, halfling seed 1 i=43.)
    #[test]
    fn find_skill_modifiers_accurate_mixed_short_distances_only() {
        let g = make_game(Rules::Bb2025, Weather::Nice);
        let p = player_with_skill("h1", SkillId::Accurate, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2025);
        let ctx = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        let mods = factory.find_skill_modifiers(&ctx);
        assert!(mods.iter().any(|m| m.get_name() == "Accurate" && m.get_modifier() == -1),
            "mixed Accurate applies to SHORT_PASS in BB2025");
        let ctx_long = PassContext::new(&g, &p, PassingDistance::LongPass, false);
        assert!(!factory.find_skill_modifiers(&ctx_long).iter().any(|m| m.get_name() == "Accurate"),
            "mixed Accurate does not apply to LONG_PASS");
        let ctx_ttm = PassContext::new(&g, &p, PassingDistance::QuickPass, true);
        assert!(!factory.find_skill_modifiers(&ctx_ttm).iter().any(|m| m.get_name() == "Accurate"),
            "mixed Accurate does not apply to TTM");
    }

    /// Java mixed.Cannoneer (BB2020/BB2025): -1 on LONG_PASS/LONG_BOMB, never on TTM.
    #[test]
    fn find_skill_modifiers_cannoneer_long_distances_only() {
        let g = make_game(Rules::Bb2025, Weather::Nice);
        let p = player_with_skill("h1", SkillId::Cannoneer, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2025);
        let ctx_long = PassContext::new(&g, &p, PassingDistance::LongBomb, false);
        assert!(factory.find_skill_modifiers(&ctx_long).iter()
            .any(|m| m.get_name() == "Cannoneer" && m.get_modifier() == -1));
        let ctx_short = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        assert!(!factory.find_skill_modifiers(&ctx_short).iter().any(|m| m.get_name() == "Cannoneer"));
    }

    #[test]
    fn find_skill_modifiers_strong_arm_no_quick_pass() {
        let g = make_game(Rules::Bb2016, Weather::Nice);
        let p = player_with_skill("h1", SkillId::StrongArm, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2016);
        let ctx_short = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        let ctx_quick = PassContext::new(&g, &p, PassingDistance::QuickPass, false);
        assert!(factory.find_skill_modifiers(&ctx_short).iter().any(|m| m.get_name() == "Strong Arm"));
        assert!(!factory.find_skill_modifiers(&ctx_quick).iter().any(|m| m.get_name() == "Strong Arm"),
            "Strong Arm should not apply on Quick Pass");
    }

    #[test]
    fn find_skill_modifiers_throw_team_mate_only_on_ttm() {
        let g = make_game(Rules::Bb2016, Weather::Nice);
        let p = player_with_skill("h1", SkillId::ThrowTeamMate, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2016);
        let ctx_ttm = PassContext::new(&g, &p, PassingDistance::ShortPass, true);
        let ctx_normal = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        assert!(factory.find_skill_modifiers(&ctx_ttm).iter().any(|m| m.get_name() == "Throw Team-Mate"));
        assert!(!factory.find_skill_modifiers(&ctx_normal).iter().any(|m| m.get_name() == "Throw Team-Mate"));
    }

    /// Java NervesOfSteel registers a 0-value pass marker (mixed: not on a team-mate throw).
    #[test]
    fn find_skill_modifiers_nerves_of_steel_marker() {
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let g = make_game(rules, Weather::Nice);
            let p = player_with_skill("h1", SkillId::NervesOfSteel, 4);
            let factory = PassModifierFactory::for_rules(rules);
            let ctx = PassContext::new(&g, &p, PassingDistance::LongPass, false);
            let nos = factory.find_skill_modifiers(&ctx).into_iter()
                .find(|m| m.get_name() == "Nerves of Steel").expect("NoS marker");
            assert_eq!(nos.get_modifier(), 0);
        }
        let g = make_game(Rules::Bb2025, Weather::Nice);
        let p = player_with_skill("h1", SkillId::NervesOfSteel, 4);
        let ttm = PassContext::new(&g, &p, PassingDistance::ShortPass, true);
        assert!(!PassModifierFactory::for_rules(Rules::Bb2025).find_skill_modifiers(&ttm).iter()
            .any(|m| m.get_name() == "Nerves of Steel"), "mixed NoS is not a TTM modifier");
    }

    /// U1.8: the pass roll's tacklezone modifier follows the edition's PassMechanic.passModifiers.
    /// bb2025 counts a blocker who stood up against the dump-off thrower from
    /// DUMP_OFF_COUNTS_STOOD_UP_BLOCKER on (34f903640; u14head bb2025 PassMechanic.java:108-112);
    /// 3.2.0 bb2025 and bb2020 (bb2020 PassMechanic, unchanged) discount it.
    #[test]
    fn the_dump_off_tacklezone_count_follows_the_revision() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::types::FieldCoordinate;
        for (rules, rev, want) in [(Rules::Bb2025, "base", "1 Tacklezone"), (Rules::Bb2025, "u14head", "2 Tacklezones"),
                                   (Rules::Bb2020, "u14head", "1 Tacklezone")] {
            let mut g = make_game(rules, Weather::Nice);
            g.server_revision = ServerRevision::at(rev).unwrap();
            g.team_home.players.push(minimal_player("h1", 4));
            g.team_away.players.push(minimal_player("a1", 4));
            g.team_away.players.push(minimal_player("a2", 4));
            for (id, x) in [("h1", 5), ("a1", 6), ("a2", 4)] {
                g.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 5));
                g.field_model.set_player_state(id, PlayerState(PS_STANDING));
            }
            g.turn_mode = TurnMode::DumpOff;
            g.acting_player.player_id = Some("a1".into());
            g.acting_player.standing_up = true;
            let p = g.team_home.players.first().unwrap();
            let ctx = PassContext::new(&g, p, PassingDistance::ShortPass, false);
            let tz: Vec<_> = PassModifierFactory::for_rules(rules).find_modifiers(&ctx).into_iter()
                .filter(|m| m.get_type() == ModifierType::TACKLEZONE).map(|m| m.get_name().to_string()).collect();
            assert_eq!(tz, vec![want.to_string()], "{rules:?} {rev}");
        }
    }

    #[test]
    fn find_skill_modifiers_stunty_penalty_in_bb2016() {
        let g = make_game(Rules::Bb2016, Weather::Nice);
        let p = player_with_skill("h1", SkillId::Stunty, 4);
        let factory = PassModifierFactory::for_rules(Rules::Bb2016);
        let ctx = PassContext::new(&g, &p, PassingDistance::ShortPass, false);
        let mods = factory.find_skill_modifiers(&ctx);
        let stunty = mods.iter().find(|m| m.get_name() == "Stunty");
        assert!(stunty.is_some(), "Stunty pass penalty should apply in BB2016");
        assert_eq!(stunty.unwrap().get_modifier(), 1, "Stunty is a penalty (+1)");
    }
}
