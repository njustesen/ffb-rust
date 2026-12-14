/// 1:1 translation of com.fumbbl.ffb.factory.SkillFactory.
///
/// Java used a classpath-scanning `Scanner<Skill>` to discover all subclasses of `Skill`
/// and register them by their `getName()` (lowercased) and their `Class<?>`.  Rust has
/// no runtime reflection, so we build a static `HashMap<String, SkillId>` at construction
/// time by iterating every known `SkillId` variant and inserting its Java class simple name.
///
/// The two lookup methods mirror the Java API:
/// * `for_name(name)`       – Java `forName(String)`: case-insensitive display-name lookup,
///                            with the same "Ball & Chain" / "Ball &amp; Chain" alias.
/// * `for_class_name(name)` – exact Java class simple-name lookup (used during JSON
///                            deserialization where the wire format carries the class name).
use std::collections::HashMap;

use crate::enums::{Rules, SkillId};
use crate::factory::ruleset_skill_names::RULESET_SKILL_NAMES;

/// All `SkillId` variants in declaration order.  Every new variant added to the enum
/// **must** also appear here so the factory map stays complete.
const ALL_SKILL_IDS: &[SkillId] = &[
    // ── Common (all editions) ───────────────────────────────────────────────
    SkillId::Block,
    SkillId::Catch,
    SkillId::Dauntless,
    SkillId::DisturbingPresence,
    SkillId::DivingCatch,
    SkillId::DumpOff,
    SkillId::ExtraArms,
    SkillId::Fend,
    SkillId::FoulAppearance,
    SkillId::HailMaryPass,
    SkillId::Horns,
    SkillId::JumpUp,
    SkillId::MovementIncrease,
    SkillId::Pass,
    SkillId::Sprint,
    SkillId::StandFirm,
    SkillId::StripBall,
    SkillId::SureHands,
    SkillId::Tackle,
    SkillId::Tentacles,
    SkillId::ThickSkull,
    SkillId::TwoHeads,
    SkillId::Wrestle,
    // ── BB2020 & BB2025 skills ──────────────────────────────────────────────
    SkillId::AnimalSavagery,
    SkillId::Animosity,
    SkillId::BallAndChain,
    SkillId::Bombardier,
    SkillId::BoneHead,
    SkillId::Brawler,
    SkillId::BreakTackle,
    SkillId::BreatheFire,
    SkillId::Chainsaw,
    SkillId::CloudBurster,
    SkillId::Defensive,
    SkillId::DirtyPlayer,
    SkillId::Fumblerooskie,
    SkillId::HitAndRun,
    SkillId::HypnoticGaze,
    SkillId::Leap,
    SkillId::MightyBlow,
    SkillId::MonstrousMouth,
    SkillId::NoHands,
    SkillId::PassingIncrease,
    SkillId::PileDriver,
    SkillId::PilingOn,
    SkillId::PogoStick,
    SkillId::ProjectileVomit,
    SkillId::ReallyStupid,
    SkillId::Regeneration,
    SkillId::RightStuff,
    SkillId::RunningPass,
    SkillId::Shadowing,
    SkillId::SideStep,
    SkillId::SneakyGit,
    SkillId::Stab,
    SkillId::StrengthIncrease,
    SkillId::SureFeet,
    SkillId::Swarming,
    SkillId::Swoop,
    SkillId::VeryLongLegs,
    // ── BB2020 special skills ───────────────────────────────────────────────
    SkillId::ASneakyPair,
    SkillId::BlastIt,
    SkillId::BrutalBlock,
    SkillId::BurstOfSpeed,
    SkillId::ConsummateProfessional,
    SkillId::DwarfenScourge,
    SkillId::ExcuseMeAreYouAZoat,
    SkillId::FrenziedRush,
    SkillId::GhostlyFlames,
    SkillId::Incorporeal,
    SkillId::LordOfChaos,
    SkillId::MasterAssassin,
    SkillId::MesmerizingDance,
    SkillId::PumpUpTheCrowd,
    SkillId::PutridRegurgitation,
    SkillId::TheBallista,
    SkillId::ThenIStartedBlastin,
    SkillId::TwoForOne,
    SkillId::WhirlingDervish,
    SkillId::WisdomOfTheWhiteDwarf,
    SkillId::Yoink,
    // ── Mixed (multiple editions) ──────────────────────────────────────────
    SkillId::ArmBar,
    SkillId::BalefulHex,
    SkillId::Cannoneer,
    SkillId::IronHardSkin,
    SkillId::LookIntoMyEyes,
    SkillId::MyBall,
    SkillId::PickMeUp,
    SkillId::SafePass,
    SkillId::SafePairOfHands,
    SkillId::Slayer,
    SkillId::ToxinConnoisseur,
    SkillId::UnchannelledFury,
    // ── BB2016-only skills ──────────────────────────────────────────────────
    SkillId::Accurate,
    SkillId::AlwaysHungry,
    SkillId::ArmourIncrease,
    SkillId::BloodLust,
    SkillId::Claw,
    SkillId::Decay,
    SkillId::Disposable,
    SkillId::DivingTackle,
    SkillId::FanFavourite,
    SkillId::Frenzy,
    SkillId::Grab,
    SkillId::Guard,
    SkillId::KickOffReturn,
    SkillId::KickTeamMate,
    SkillId::Loner,
    SkillId::MultipleBlock,
    SkillId::NervesOfSteel,
    SkillId::NurglesRot,
    SkillId::PassBlock,
    SkillId::PrehensileTail,
    SkillId::SafeThrow,
    SkillId::SecretWeapon,
    SkillId::Stakes,
    SkillId::StrongArm,
    SkillId::Stunty,
    SkillId::TakeRoot,
    SkillId::ThrowTeamMate,
    SkillId::Timmmber,
    SkillId::Titchy,
    SkillId::WeepingDagger,
    SkillId::WildAnimal,
    // ── BB2025-only skills ──────────────────────────────────────────────────
    SkillId::AgilityIncrease,
    SkillId::BigHand,
    SkillId::Bullseye,
    SkillId::Dodge,
    SkillId::EyeGouge,
    SkillId::Fumblerooski,
    SkillId::GiveAndGo,
    SkillId::Hatred,
    SkillId::Insignificant,
    SkillId::Juggernaut,
    SkillId::Kick,
    SkillId::Leader,
    SkillId::LethalFlight,
    SkillId::LoneFouler,
    SkillId::NoBall,
    SkillId::OnTheBall,
    SkillId::Pogo,
    SkillId::Pro,
    SkillId::Punt,
    SkillId::PutTheBootIn,
    SkillId::QuickFoul,
    SkillId::Saboteur,
    SkillId::Sidestep,
    SkillId::BlastinSolvesEverything,
    SkillId::DwarvenScourge,
    SkillId::KrumpAndSmash,
    SkillId::MesmerisingDance,
    SkillId::SlashingNails,
    SkillId::SteadyFooting,
    SkillId::TeamCaptain,
    SkillId::Taunt,
    SkillId::Unsteady,
    SkillId::ViolentInnovator,
    SkillId::WoodlandFury,
    SkillId::WorkingInTandem,
    // ── Mixed/special star player traits (BB2020 + BB2025) ────────────────────
    SkillId::AllYouCanEat,
    SkillId::BeerBarrelBash,
    SkillId::BlackInk,
    SkillId::BlindRage,
    SkillId::BoundingLeap,
    SkillId::BugmansXXXXXX,
    SkillId::CatchOfTheDay,
    SkillId::CrushingBlow,
    SkillId::Drunkard,
    SkillId::FuriousOutburst,
    SkillId::FuryOfTheBloodGod,
    SkillId::GoredByTheBull,
    SkillId::HalflingLuck,
    SkillId::IllBeBack,
    SkillId::Indomitable,
    SkillId::Kaboom,
    SkillId::KeenPlayer,
    SkillId::KickEmWhileTheyReDown,
    SkillId::MaximumCarnage,
    SkillId::OldPro,
    SkillId::PlagueRidden,
    SkillId::PrimalSavagery,
    SkillId::QuickBite,
    SkillId::RaidingParty,
    SkillId::Ram,
    SkillId::Reliable,
    SkillId::SavageBlow,
    SkillId::SavageMauling,
    SkillId::ShotToNothing,
    SkillId::SneakiestOfTheLot,
    SkillId::StarOfTheShow,
    SkillId::StrongPassingGame,
    SkillId::SwiftAsTheBreeze,
    SkillId::TastyMorsel,
    SkillId::TheFlashingBlade,
    SkillId::ThinkingMansTroll,
    SkillId::Treacherous,
    SkillId::Trickster,
    SkillId::UnstoppableMomentum,
    SkillId::ViciousVines,
    SkillId::WatchOut,
    // §U1.5 upstream skills (UPSTREAM_SKILL_NAMES)
    SkillId::IllCarryYou,
    SkillId::DwarfenGrit,
    SkillId::SquigRage,
    SkillId::SquigRestraint,
];

/// Skill classes upstream added after the 3.2.0 base (§U1.5): `(rules, Skill.getName(), id,
/// server_revision switch)`. Kept apart from the generated `RULESET_SKILL_NAMES` (which is the
/// 3.2.0 registry, `scripts/gen_ruleset_skill_names.py`).
pub const UPSTREAM_SKILL_NAMES: &[(Rules, &str, SkillId, usize)] = &[
    // upstream bb2025/special/IllCarryYou (0909): super("I'll Carry You", TRAIT, ONCE_PER_HALF)
    (Rules::Bb2025, "I'll Carry You", SkillId::IllCarryYou, crate::model::server_revision::sw::ILL_CARRY_YOU),
    // §U1.5 groups 6-12: upstream bb2025/special/DwarfenGrit (0909):
    // super("Dwarfen Grit", TRAIT, ONCE_PER_GAME)
    (Rules::Bb2025, "Dwarfen Grit", SkillId::DwarfenGrit, crate::model::server_revision::sw::DWARFEN_GRIT),
    // §U1.5 groups 1-5: upstream bb2025/SquigRage, SquigRestraint (head 9946dfdfd)
    (Rules::Bb2025, "Squig Rage", SkillId::SquigRage, crate::model::server_revision::sw::SQUIG_RAGE),
    (Rules::Bb2025, "Squig Restraint", SkillId::SquigRestraint, crate::model::server_revision::sw::SQUIG_RAGE),
];

pub struct SkillFactory {
    /// Keyed by the exact Java class simple name, e.g. "Block", "SideStep".
    /// Built from `SkillId::class_name()` at construction time.
    skills: HashMap<String, SkillId>,
}

impl SkillFactory {
    pub fn new() -> Self {
        let mut skills = HashMap::with_capacity(ALL_SKILL_IDS.len());
        for &id in ALL_SKILL_IDS {
            skills.insert(id.class_name().to_string(), id);
        }
        // Java alias: "Ball & Chain" / "Ball &amp; Chain" → BallAndChain.
        // `for_name` handles this alias via `from_class_name`; we also add it
        // to the class-name map for completeness so callers using either key
        // get the right result.
        skills.insert("Ball & Chain".to_string(), SkillId::BallAndChain);
        skills.insert("Ball &amp; Chain".to_string(), SkillId::BallAndChain);
        Self { skills }
    }

    /// Java: `SkillFactory.forName(String)`.
    ///
    /// Case-insensitive lookup by display name (the value returned by `Skill.getName()`
    /// in Java, which is usually the human-readable skill name).  Delegates to
    /// `SkillId::from_class_name` which normalises the input identically to the Java
    /// factory (strips non-alphanumeric characters, lowercases).
    ///
    /// Special aliases (Java source):
    /// ```text
    /// if ("Ball & Chain".equalsIgnoreCase(name) || "Ball &amp; Chain".equalsIgnoreCase(name))
    ///     return skills.get("ball and chain");
    /// ```
    pub fn for_name(&self, name: &str) -> Option<SkillId> {
        // Handle the explicit Java alias before the generic normalisation path.
        if name.eq_ignore_ascii_case("Ball & Chain") || name.eq_ignore_ascii_case("Ball &amp; Chain") {
            return Some(SkillId::BallAndChain);
        }
        SkillId::from_class_name(name)
    }

    /// Exact Java class simple-name lookup, e.g. `"Block"` → `Some(SkillId::Block)`.
    ///
    /// Used during JSON/network deserialization where the wire format carries the
    /// unqualified Java class name.  Unlike `for_name`, this is case-sensitive and
    /// does **not** normalise the input.
    pub fn for_class_name(&self, name: &str) -> Option<SkillId> {
        self.skills.get(name).copied()
    }

    /// Java: `SkillFactory.forName(String)` on the factory of a game with `rules` -- 1:1 with the
    /// Java registry (`ruleset_skill_names.rs`, generated from the Java skill classes): an EXACT
    /// lower-case match on `Skill.getName()` among the skills whose `@RulesCollection` covers the
    /// rules, then the "Ball & Chain" alias; anything else is `None` (Java `null`). Unlike
    /// [`Self::for_name`], no normalisation: "BoneHead" or a skill of another edition is `None`.
    pub fn for_name_in(rules: Rules, name: &str) -> Option<SkillId> {
        let lower = name.to_lowercase();
        let find = |key: &str| {
            RULESET_SKILL_NAMES
                .iter()
                .find(|(r, n, _)| *r == rules && n.to_lowercase() == key)
                .map(|(_, _, id)| *id)
        };
        if let Some(id) = find(&lower) {
            return Some(id);
        }
        // §U1.5: a skill class upstream added after 3.2.0 exists from its switch on, at the
        // revision the data is loaded at (`server_revision::loading_revision`).
        let loading = crate::model::server_revision::loading_revision();
        if let Some((_, _, id, _)) = UPSTREAM_SKILL_NAMES
            .iter()
            .find(|(r, n, _, switch)| *r == rules && n.to_lowercase() == lower && loading.is_on(*switch))
        {
            return Some(*id);
        }
        if "Ball & Chain".eq_ignore_ascii_case(&lower) || "Ball &amp; Chain".eq_ignore_ascii_case(&lower) {
            return find("ball and chain");
        }
        None
    }

    /// Java: `skill.getName()` of the `rules` factory's instance of `id`; `None` if the ruleset has
    /// no such skill (Java could not hold that skill object in the first place).
    pub fn name_in(rules: Rules, id: SkillId) -> Option<&'static str> {
        RULESET_SKILL_NAMES.iter().find(|(r, _, s)| *r == rules && *s == id).map(|(_, n, _)| *n)
            .or_else(|| UPSTREAM_SKILL_NAMES.iter().find(|(r, _, s, _)| *r == rules && *s == id).map(|(_, n, _, _)| *n))
    }

    /// Java: `skill.getDefaultSkillValue()` of the `rules` factory's instance of `id` (generated);
    /// `None` if the ruleset has no such skill.
    pub fn default_skill_value_in(rules: Rules, id: SkillId) -> Option<i32> {
        Self::name_in(rules, id)?;
        Some(
            crate::factory::ruleset_skill_names::RULESET_SKILL_DEFAULT_VALUE
                .iter()
                .find(|(r, s, _)| *r == rules && *s == id)
                .map_or(0, |(_, _, v)| *v),
        )
    }

    /// Java: `skill.getSkillUsageType()` of the `rules` factory's instance of `id` (generated from
    /// the Java classes, `ruleset_skill_names.rs`); `None` if the ruleset has no such skill. NOTE:
    /// the engine's hand-kept `SkillId::usage_type_for` gives BB2016/BB2020 skills their BB2025
    /// type in places (e.g. Dodge ONCE_PER_TURN; Java's `skill/mixed/Dodge` is REGULAR) -- BACKLOG §O.
    pub fn usage_type_in(rules: Rules, id: SkillId) -> Option<crate::enums::SkillUsageType> {
        crate::factory::ruleset_skill_names::RULESET_SKILL_USAGE
            .iter()
            .find(|(r, s, _)| *r == rules && *s == id)
            .map(|(_, _, u)| *u)
    }

    /// Java `(Skill) UtilJson.toEnumWithName(skillFactory, value)` -- also what a SKILL-factory
    /// `JsonEnumWithNameOption.getFrom` does with the member value: absent or JSON null -> null,
    /// a non-string throws (`asString`), else [`Self::for_name_in`] (an unknown name is null).
    pub fn from_json_value_in(rules: Rules, value: Option<&serde_json::Value>) -> Result<Option<SkillId>, String> {
        match value {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(name)) => Ok(Self::for_name_in(rules, name)),
            Some(other) => Err(format!("skill: asString on {other}")),
        }
    }

    /// Java `UtilJson.toJsonValue(Skill)`: null -> JSON null, else `skill.getName()` of the `rules`
    /// factory. A skill the ruleset does not have is an `Err` (Java could not hold it).
    pub fn to_json_value_in(rules: Rules, skill: Option<SkillId>) -> Result<serde_json::Value, String> {
        match skill {
            None => Ok(serde_json::Value::Null),
            Some(id) => Self::name_in(rules, id)
                .map(serde_json::Value::from)
                .ok_or_else(|| format!("skill {id:?} is not a {rules:?} skill")),
        }
    }

    /// Returns an iterator over every registered `SkillId`.
    ///
    /// Mirrors `SkillFactory.getSkills()` which returns `skills.values()`.
    pub fn get_skills(&self) -> impl Iterator<Item = SkillId> + '_ {
        self.skills.values().copied()
    }

    /// Total number of registered skills.
    pub fn len(&self) -> usize {
        // Subtract the two alias entries that map to BallAndChain.
        self.skills.len() - 2
    }

    /// Returns `true` when the factory holds no skills (should never be true in practice).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for SkillFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factory() -> SkillFactory {
        SkillFactory::new()
    }

    // ── for_class_name: exact Java class-name lookups ──────────────────────

    #[test]
    fn for_class_name_block() {
        assert_eq!(factory().for_class_name("Block"), Some(SkillId::Block));
    }

    #[test]
    fn for_class_name_dodge() {
        assert_eq!(factory().for_class_name("Dodge"), Some(SkillId::Dodge));
    }

    #[test]
    fn for_class_name_mighty_blow() {
        assert_eq!(factory().for_class_name("MightyBlow"), Some(SkillId::MightyBlow));
    }

    #[test]
    fn for_class_name_ball_and_chain() {
        assert_eq!(factory().for_class_name("BallAndChain"), Some(SkillId::BallAndChain));
    }

    #[test]
    fn for_class_name_side_step_bb2020() {
        // BB2020 variant has uppercase S in both words.
        assert_eq!(factory().for_class_name("SideStep"), Some(SkillId::SideStep));
    }

    #[test]
    fn for_class_name_sidestep_bb2025() {
        // BB2025 variant is all lowercase second word.
        assert_eq!(factory().for_class_name("Sidestep"), Some(SkillId::Sidestep));
    }

    #[test]
    fn for_class_name_regeneration() {
        assert_eq!(factory().for_class_name("Regeneration"), Some(SkillId::Regeneration));
    }

    #[test]
    fn for_class_name_secret_weapon() {
        assert_eq!(factory().for_class_name("SecretWeapon"), Some(SkillId::SecretWeapon));
    }

    #[test]
    fn for_class_name_pogo_stick() {
        assert_eq!(factory().for_class_name("PogoStick"), Some(SkillId::PogoStick));
    }

    #[test]
    fn for_class_name_pogo_bb2025() {
        assert_eq!(factory().for_class_name("Pogo"), Some(SkillId::Pogo));
    }

    #[test]
    fn for_class_name_hypnotic_gaze() {
        assert_eq!(factory().for_class_name("HypnoticGaze"), Some(SkillId::HypnoticGaze));
    }

    #[test]
    fn for_class_name_unknown_returns_none() {
        assert_eq!(factory().for_class_name("NonExistentSkill"), None);
    }

    #[test]
    fn for_class_name_empty_string_returns_none() {
        assert_eq!(factory().for_class_name(""), None);
    }

    #[test]
    fn for_class_name_wrong_case_returns_none() {
        // for_class_name is case-sensitive (unlike for_name).
        assert_eq!(factory().for_class_name("block"), None);
        assert_eq!(factory().for_class_name("BLOCK"), None);
    }

    // ── for_class_name: alias entries for Ball & Chain ────────────────────

    #[test]
    fn for_class_name_ball_ampersand_chain_alias() {
        assert_eq!(factory().for_class_name("Ball & Chain"), Some(SkillId::BallAndChain));
    }

    #[test]
    fn for_class_name_ball_amp_entity_alias() {
        assert_eq!(factory().for_class_name("Ball &amp; Chain"), Some(SkillId::BallAndChain));
    }

    // ── for_name: case-insensitive / normalised lookups ───────────────────

    #[test]
    fn for_name_ball_and_chain_alias() {
        assert_eq!(factory().for_name("Ball & Chain"), Some(SkillId::BallAndChain));
        assert_eq!(factory().for_name("ball & chain"), Some(SkillId::BallAndChain));
        assert_eq!(factory().for_name("Ball &amp; Chain"), Some(SkillId::BallAndChain));
    }

    #[test]
    fn for_name_block_lowercase() {
        // from_class_name normalises to lowercase.
        assert_eq!(factory().for_name("block"), Some(SkillId::Block));
    }

    #[test]
    fn for_name_unknown_returns_none() {
        assert_eq!(factory().for_name("no such skill"), None);
    }

    // ── round-trip: every variant reachable via for_class_name ───────────

    #[test]
    fn all_variants_round_trip_via_for_class_name() {
        let factory = factory();
        for &id in ALL_SKILL_IDS {
            let name = id.class_name();
            assert_eq!(
                factory.for_class_name(name),
                Some(id),
                "for_class_name(\"{name}\") did not return {id:?}"
            );
        }
    }

    // ── for_name_in / name_in: the per-ruleset Java registry ─────────────

    #[test]
    fn for_name_in_is_exact_and_per_ruleset() {
        // bb2016 spells it "Bone-Head"; bb2020+ "Bone Head" (the slann_fumbbl divergence).
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2016, "bone-head"), Some(SkillId::BoneHead));
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2016, "Bone Head"), None);
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Bone Head"), Some(SkillId::BoneHead));
        // no normalisation: the class name is not a skill name
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "BoneHead"), None);
        // a bb2020-only special skill is unknown to a bb2025 game (Java null -> silently omitted)
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2020, "Consummate Professional"), Some(SkillId::ConsummateProfessional));
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Consummate Professional"), None);
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Ball & Chain"), Some(SkillId::BallAndChain));
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "+ST"), Some(SkillId::StrengthIncrease));
    }

    /// §U1.5 DWARFEN_GRIT: the 3.2.0 jar has no DwarfenGrit class (forName -> null; the roster
    /// data drops the skill, `data/star_players/bb2025.json` "dropped_skills"); the 0909 jar
    /// registers bb2025/special/DwarfenGrit as "Dwarfen Grit" (0909 DwarfenGrit.java:16).
    #[test]
    fn dwarfen_grit_resolves_only_from_its_switch_on() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Dwarfen Grit"), None);
        {
            let _at = LoadingRevision::set(ServerRevision::at("0909").unwrap());
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Dwarfen Grit"), Some(SkillId::DwarfenGrit));
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2020, "Dwarfen Grit"), None);
        }
        assert_eq!(SkillFactory::name_in(Rules::Bb2025, SkillId::DwarfenGrit), Some("Dwarfen Grit"));
        assert_eq!(SkillId::DwarfenGrit.usage_type(), crate::enums::SkillUsageType::OncePerGame);
    }

    /// §U1.5 ILL_CARRY_YOU: the 3.2.0 jar has no IllCarryYou class (forName -> null, the name
    /// stays an unknown skill slot); the 0909 jar registers bb2025/special/IllCarryYou as
    /// "I'll Carry You" (0909 IllCarryYou.java: super("I'll Carry You", ...)).
    #[test]
    fn ill_carry_you_resolves_only_from_its_switch_on() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "I'll Carry You"), None);
        {
            let _at = LoadingRevision::set(ServerRevision::at("0909").unwrap());
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "I'll Carry You"), Some(SkillId::IllCarryYou));
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "i'll carry you"), Some(SkillId::IllCarryYou));
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2020, "I'll Carry You"), None);
        }
        assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "I'll Carry You"), None);
        assert_eq!(SkillFactory::name_in(Rules::Bb2025, SkillId::IllCarryYou), Some("I'll Carry You"));
        assert_eq!(SkillId::IllCarryYou.properties(), &["canCarryPartner"]);
        assert_eq!(SkillId::IllCarryYou.enhancement_skills(), Some(&[SkillId::BreakTackle, SkillId::Dodge][..]));
    }

    /// §U1.5 SQUIG_RAGE: the 1121 jar has neither class; the head jar registers
    /// skill/bb2025/SquigRage ("Squig Rage", TRAIT, requiresRageRollBeforeDeclaringAction) and
    /// skill/bb2025/SquigRestraint ("Squig Restraint", TRAIT, preventsRageRollOfNearbyTeamMates).
    #[test]
    fn squig_rage_and_restraint_resolve_only_from_their_switch_on() {
        use crate::model::server_revision::{LoadingRevision, ServerRevision};
        {
            let _at = LoadingRevision::set(ServerRevision::at("1121").unwrap());
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Squig Rage"), None);
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Squig Restraint"), None);
        }
        {
            let _at = LoadingRevision::set(ServerRevision::newest());
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Squig Rage"), Some(SkillId::SquigRage));
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2025, "Squig Restraint"), Some(SkillId::SquigRestraint));
            assert_eq!(SkillFactory::for_name_in(Rules::Bb2020, "Squig Rage"), None);
        }
        assert_eq!(SkillId::SquigRage.properties(), &["requiresRageRollBeforeDeclaringAction"]);
        assert_eq!(SkillId::SquigRestraint.properties(), &["preventsRageRollOfNearbyTeamMates"]);
    }

    #[test]
    fn name_in_round_trips_every_registered_skill() {
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            for (r, name, id) in RULESET_SKILL_NAMES.iter().filter(|(r, _, _)| *r == rules) {
                assert_eq!(SkillFactory::name_in(*r, *id), Some(*name), "{rules:?} {id:?} has two names");
                assert_eq!(SkillFactory::for_name_in(*r, name), Some(*id));
            }
        }
        assert_eq!(SkillFactory::name_in(Rules::Bb2016, SkillId::Sidestep), None);
    }

    // ── coverage / count ──────────────────────────────────────────────────

    #[test]
    fn skill_count_matches_all_skill_ids_slice() {
        let factory = factory();
        // Every entry in ALL_SKILL_IDS must appear in the map exactly once
        // (the alias entries are excluded by `len()`).
        assert_eq!(factory.len(), ALL_SKILL_IDS.len());
    }

    #[test]
    fn get_skills_returns_all_variants() {
        let factory = factory();
        let mut found: Vec<SkillId> = factory.get_skills().collect();
        found.sort_by_key(|id| id.class_name());
        // Just check the count; order is HashMap-dependent.
        // +2 because the HashMap contains the two Ball & Chain alias entries.
        assert_eq!(found.len(), ALL_SKILL_IDS.len() + 2);
    }
}
