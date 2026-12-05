/// 1:1 translation of com.fumbbl.ffb.server.model.SkillFactory (skill registry aspect).
///
/// Java: SkillFactory holds all skill instances; each skill has a getSkillBehaviour()
/// that returns its ISkillBehaviour. The behaviour holds registered StepModifiers.
///
/// Rust: SkillRegistry maps SkillId → SkillBehaviourContainer (which holds StepModifiers).
/// One registry per rules edition, lazily initialized via OnceLock.
///
/// NOTE: Only skills with `register_into` implemented are registered here. As each
/// edition-specific behaviour's `register_into` is ported, add the corresponding call
/// to the relevant build_* function(s).
use std::collections::HashMap;
use std::sync::Arc;
use once_cell::sync::Lazy;

use ffb_model::enums::{Rules, SkillId};
use crate::model::skill_behaviour::SkillBehaviour as SkillBehaviourContainer;

// ── Edition-specific static registries ───────────────────────────────────────

static REGISTRY_BB2025: Lazy<Arc<SkillRegistry>> =
    Lazy::new(|| Arc::new(SkillRegistry::build_bb2025()));

static REGISTRY_BB2020: Lazy<Arc<SkillRegistry>> =
    Lazy::new(|| Arc::new(SkillRegistry::build_bb2020()));

static REGISTRY_BB2016: Lazy<Arc<SkillRegistry>> =
    Lazy::new(|| Arc::new(SkillRegistry::build_bb2016()));

/// Return the singleton registry for a given edition.
/// Java: game.getRules().getSkillFactory()
pub fn registry_for(rules: Rules) -> Arc<SkillRegistry> {
    match rules {
        Rules::Bb2025 | Rules::Common => REGISTRY_BB2025.clone(),
        Rules::Bb2020 => REGISTRY_BB2020.clone(),
        Rules::Bb2016 => REGISTRY_BB2016.clone(),
    }
}

// ── SkillRegistry ─────────────────────────────────────────────────────────────

/// Maps SkillId → SkillBehaviourContainer for one rules edition.
/// Java: the per-skill registration done by SkillBehaviour<T> constructor calls.
pub struct SkillRegistry {
    behaviours: HashMap<SkillId, SkillBehaviourContainer>,
}

impl SkillRegistry {
    /// Empty registry — used for testing and as the base for `build_*` constructors.
    pub fn empty() -> Self {
        Self { behaviours: HashMap::new() }
    }

    /// Register one skill's behaviour container.
    pub fn register(&mut self, skill_id: SkillId, sb: SkillBehaviourContainer) {
        self.behaviours.insert(skill_id, sb);
    }

    /// Look up a skill's behaviour container.
    /// Java: skillFactory.getSkill(id).getSkillBehaviour()
    pub fn get(&self, skill_id: SkillId) -> Option<&SkillBehaviourContainer> {
        self.behaviours.get(&skill_id)
    }

    /// Iterate over all (SkillId, container) pairs.
    pub fn behaviours_iter(&self) -> impl Iterator<Item=(&SkillId, &SkillBehaviourContainer)> {
        self.behaviours.iter()
    }

    /// Number of registered skills.
    pub fn len(&self) -> usize { self.behaviours.len() }

    /// True if no skills are registered.
    pub fn is_empty(&self) -> bool { self.behaviours.is_empty() }

    // ── Edition builders ──────────────────────────────────────────────────────

    /// Build the BB2025 registry.
    /// Java: SkillFactory initialisation for BB2025 rules.
    fn build_bb2025() -> Self {
        use crate::skill_behaviour::common::horns_behaviour::HornsBehaviour;
        use crate::skill_behaviour::bb2025::{
            animal_savagery_behaviour::AnimalSavageryBehaviour,
            animosity_behaviour::AnimosityBehaviour,
            blood_lust_behaviour::BloodLustBehaviour,
            bombardier_behaviour::BombardierBehaviour,
            bone_head_behaviour::BoneHeadBehaviour,
            bullseye_behaviour::BullseyeBehaviour,
            catch_behaviour::CatchBehaviour,
            diving_tackle_behaviour::DivingTackleBehaviour,
            dump_off_behaviour::DumpOffBehaviour,
            eye_gouge_behaviour::EyeGougeBehaviour,
            foul_appearance_behaviour::FoulAppearanceBehaviour,
            grab_behaviour::GrabBehaviour,
            juggernaut_behaviour::JuggernautBehaviour,
            monstrous_mouth_behaviour::MonstrousMouthBehaviour,
            pass_behaviour::PassBehaviour,
            really_stupid_behaviour::ReallyStupidBehaviour,
            saboteur_behaviour::SaboteurBehaviour,
            shadowing_behaviour::ShadowingBehaviour,
            sidestep_behaviour::SidestepBehaviour,
            sneaky_git_behaviour::SneakyGitBehaviour,
            stab_behaviour::StabBehaviour,
            stand_firm_behaviour::StandFirmBehaviour,
            swoop_behaviour::SwoopBehaviour,
            take_root_behaviour::TakeRootBehaviour,
            tentacles_behaviour::TentaclesBehaviour,
            the_ballista_behaviour::TheBallistaBehaviour,
            throw_team_mate_behaviour::ThrowTeamMateBehaviour,
            unchannelled_fury_behaviour::UnchannelledFuryBehaviour,
            wrestle_behaviour::WrestleBehaviour,
        };
        use crate::skill_behaviour::mixed::dauntless_behaviour::DauntlessBehaviour;
        use crate::skill_behaviour::mixed::abstract_dodging_behaviour::AbstractDodgingBehaviour;
        let mut reg = Self::empty();
        // Common (all editions)
        HornsBehaviour::register_into(&mut reg);
        // Dodge-family (mixed AbstractDodgingBehaviour, priority/requireUnusedSkill per Java ctor)
        AbstractDodgingBehaviour::register_into(&mut reg, SkillId::Dodge, 1, false);
        AbstractDodgingBehaviour::register_into(&mut reg, SkillId::WatchOut, 2, true);
        // BB2025 skills
        AnimalSavageryBehaviour::register_into(&mut reg);
        AnimosityBehaviour::register_into(&mut reg);
        BloodLustBehaviour::register_into(&mut reg);
        BombardierBehaviour::register_into(&mut reg);
        BoneHeadBehaviour::register_into(&mut reg);
        BullseyeBehaviour::register_into(&mut reg);
        CatchBehaviour::register_into(&mut reg);
        DivingTackleBehaviour::register_into(&mut reg);
        DumpOffBehaviour::register_into(&mut reg);
        EyeGougeBehaviour::register_into(&mut reg);
        FoulAppearanceBehaviour::register_into(&mut reg);
        GrabBehaviour::register_into(&mut reg);
        JuggernautBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::jump_up_behaviour::JumpUpBehaviour::register_into(&mut reg);
        MonstrousMouthBehaviour::register_into(&mut reg);
        PassBehaviour::register_into(&mut reg);
        ReallyStupidBehaviour::register_into(&mut reg);
        SaboteurBehaviour::register_into(&mut reg);
        ShadowingBehaviour::register_into(&mut reg);
        SidestepBehaviour::register_into(&mut reg);
        SneakyGitBehaviour::register_into(&mut reg);
        StabBehaviour::register_into(&mut reg);
        StandFirmBehaviour::register_into(&mut reg);
        SwoopBehaviour::register_into(&mut reg);
        TakeRootBehaviour::register_into(&mut reg);
        TentaclesBehaviour::register_into(&mut reg);
        TheBallistaBehaviour::register_into(&mut reg);
        ThrowTeamMateBehaviour::register_into(&mut reg);
        UnchannelledFuryBehaviour::register_into(&mut reg);
        WrestleBehaviour::register_into(&mut reg);
        // Mixed (shared logic across editions)
        DauntlessBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::indomitable_behaviour::IndomitableBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::blind_rage_behaviour::BlindRageBehaviour::register_into(&mut reg);
        // Stat increases: load-time PlayerModifiers (§M 2b(h)); +MA/+AV are the mixed classes.
        crate::skill_behaviour::bb2025::stat_increase_behaviours::AgilityIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2025::stat_increase_behaviours::PassingIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2025::stat_increase_behaviours::StrengthIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::movement_increase_behaviour::MovementIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::armour_increase_behaviour::ArmourIncreaseBehaviour::register_into(&mut reg);
        reg
    }

    /// Build the BB2020 registry.
    /// Uses BB2020-specific implementations where they differ from BB2025;
    /// falls back to BB2025 impls where the logic is identical.
    fn build_bb2020() -> Self {
        use crate::skill_behaviour::common::horns_behaviour::HornsBehaviour;
        // BB2025 impls reused unchanged for BB2020
        use crate::skill_behaviour::bb2025::{
            animosity_behaviour::AnimosityBehaviour,
            bombardier_behaviour::BombardierBehaviour,
        };
        // BB2020-specific implementations
        use crate::skill_behaviour::bb2020::{
            blood_lust_behaviour::BloodLustBehaviour,
            unchannelled_fury_behaviour::UnchannelledFuryBehaviour,
            diving_tackle_behaviour::DivingTackleBehaviour,
            dump_off_behaviour::DumpOffBehaviour,
            foul_appearance_behaviour::FoulAppearanceBehaviour,
            sneaky_git_behaviour::SneakyGitBehaviour,
            take_root_behaviour::TakeRootBehaviour,
            stab_behaviour::StabBehaviour,
            tentacles_behaviour::TentaclesBehaviour,
            wrestle_behaviour::WrestleBehaviour,
            bone_head_behaviour::BoneHeadBehaviour,
            catch_behaviour::CatchBehaviour,
            grab_behaviour::GrabBehaviour,
            monstrous_mouth_behaviour::MonstrousMouthBehaviour,
            piling_on_behaviour::PilingOnBehaviour,
            really_stupid_behaviour::ReallyStupidBehaviour,
            side_step_behaviour::SideStepBehaviour,
            stand_firm_behaviour::StandFirmBehaviour,
            the_ballista_behaviour::TheBallistaBehaviour,
        };
        use crate::skill_behaviour::mixed::dauntless_behaviour::DauntlessBehaviour;
        use crate::skill_behaviour::mixed::abstract_dodging_behaviour::AbstractDodgingBehaviour;
        let mut reg = Self::empty();
        // Common (all editions)
        HornsBehaviour::register_into(&mut reg);
        // Dodge-family (mixed AbstractDodgingBehaviour, priority/requireUnusedSkill per Java ctor)
        AbstractDodgingBehaviour::register_into(&mut reg, SkillId::Dodge, 1, false);
        AbstractDodgingBehaviour::register_into(&mut reg, SkillId::WatchOut, 2, true);
        // BB2025 impls (identical behaviour in BB2020)
        AnimosityBehaviour::register_into(&mut reg);
        BloodLustBehaviour::register_into(&mut reg);
        BombardierBehaviour::register_into(&mut reg);
        DivingTackleBehaviour::register_into(&mut reg);
        DumpOffBehaviour::register_into(&mut reg);
        FoulAppearanceBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::jump_up_behaviour::JumpUpBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::shadowing_behaviour::ShadowingBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::swoop_behaviour::SwoopBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::throw_team_mate_behaviour::ThrowTeamMateBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::pass_behaviour::PassBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::animal_savagery_behaviour::AnimalSavageryBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::swarming_behaviour::SwarmingBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::juggernaut_behaviour::JuggernautBehaviour::register_into(&mut reg);
        UnchannelledFuryBehaviour::register_into(&mut reg);
        // Java has its own `skillbehaviour/bb2020/SneakyGitBehaviour` (@RulesCollection BB2020)
        // whose StepEjectPlayer modifier is byte-identical to the BB2025 one — it is the ONLY
        // code that sets PlayerState.BANNED on a spotted fouler. Without it registered, BB2020's
        // shared `mixed/foul/StepEjectPlayer` called `putPlayerIntoBox` on a still-STANDING
        // player, whose `switch` hits `default: break` → boxX == 0 → the fouler stayed on the
        // pitch. (BB2016 is unaffected: it routes to its own `bb2016/foul/StepEjectPlayer`.)
        SneakyGitBehaviour::register_into(&mut reg);
        StabBehaviour::register_into(&mut reg);
        TakeRootBehaviour::register_into(&mut reg);
        TentaclesBehaviour::register_into(&mut reg);
        WrestleBehaviour::register_into(&mut reg);
        // BB2020-specific behaviours
        BoneHeadBehaviour::register_into(&mut reg);
        CatchBehaviour::register_into(&mut reg);
        GrabBehaviour::register_into(&mut reg);
        MonstrousMouthBehaviour::register_into(&mut reg);
        PilingOnBehaviour::register_into(&mut reg);
        ReallyStupidBehaviour::register_into(&mut reg);
        SideStepBehaviour::register_into(&mut reg);
        StandFirmBehaviour::register_into(&mut reg);
        TheBallistaBehaviour::register_into(&mut reg);
        // Mixed (shared logic across editions)
        DauntlessBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::indomitable_behaviour::IndomitableBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::blind_rage_behaviour::BlindRageBehaviour::register_into(&mut reg);
        // Stat increases: load-time PlayerModifiers (§M 2b(h)); +MA/+AV are the mixed classes.
        crate::skill_behaviour::bb2020::stat_increase_behaviours::AgilityIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::stat_increase_behaviours::PassingIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2020::stat_increase_behaviours::StrengthIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::movement_increase_behaviour::MovementIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::armour_increase_behaviour::ArmourIncreaseBehaviour::register_into(&mut reg);
        reg
    }

    /// Build the BB2016 registry.
    /// Uses BB2016-specific implementations where they differ from BB2025;
    /// falls back to BB2025 impls where the logic is identical.
    fn build_bb2016() -> Self {
        use crate::skill_behaviour::common::horns_behaviour::HornsBehaviour;
        // BB2025 impls reused unchanged for BB2016
        use crate::skill_behaviour::bb2025::{
            bombardier_behaviour::BombardierBehaviour,
        };
        // BB2016-specific implementations
        use crate::skill_behaviour::bb2016::{
            animosity_behaviour::AnimosityBehaviour,
            diving_tackle_behaviour::DivingTackleBehaviour,
            dump_off_behaviour::DumpOffBehaviour,
            blood_lust_behaviour::BloodLustBehaviour,
            sneaky_git_behaviour::SneakyGitBehaviour,
            take_root_behaviour::TakeRootBehaviour,
            stab_behaviour::StabBehaviour,
            wrestle_behaviour::WrestleBehaviour,
            bone_head_behaviour::BoneHeadBehaviour,
            catch_behaviour::CatchBehaviour,
            grab_behaviour::GrabBehaviour,
            monstrous_mouth_behaviour::MonstrousMouthBehaviour,
            piling_on_behaviour::PilingOnBehaviour,
            really_stupid_behaviour::ReallyStupidBehaviour,
            side_step_behaviour::SideStepBehaviour,
            stand_firm_behaviour::StandFirmBehaviour,
            wild_animal_behaviour::WildAnimalBehaviour,
        };
        let mut reg = Self::empty();
        // Common (all editions)
        HornsBehaviour::register_into(&mut reg);
        // BB2025 impls (identical behaviour in BB2016)
        AnimosityBehaviour::register_into(&mut reg);
        BloodLustBehaviour::register_into(&mut reg);
        BombardierBehaviour::register_into(&mut reg);
        DivingTackleBehaviour::register_into(&mut reg);
        DumpOffBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::foul_appearance_behaviour::FoulAppearanceBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::jump_up_behaviour::JumpUpBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::shadowing_behaviour::ShadowingBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::swoop_behaviour::SwoopBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::throw_team_mate_behaviour::ThrowTeamMateBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::pass_behaviour::PassBehaviour::register_into(&mut reg);
        StabBehaviour::register_into(&mut reg);
        TakeRootBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::tentacles_behaviour::TentaclesBehaviour::register_into(&mut reg);
        WrestleBehaviour::register_into(&mut reg);
        // BB2016-specific behaviours
        BoneHeadBehaviour::register_into(&mut reg);
        CatchBehaviour::register_into(&mut reg);
        GrabBehaviour::register_into(&mut reg);
        MonstrousMouthBehaviour::register_into(&mut reg);
        PilingOnBehaviour::register_into(&mut reg);
        ReallyStupidBehaviour::register_into(&mut reg);
        SideStepBehaviour::register_into(&mut reg);
        SneakyGitBehaviour::register_into(&mut reg);
        StandFirmBehaviour::register_into(&mut reg);
        WildAnimalBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::dauntless_behaviour::DauntlessBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::dodge_behaviour::DodgeBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::leap_behaviour::LeapBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::swarming_behaviour::SwarmingBehaviour::register_into(&mut reg);
        crate::skill_behaviour::mixed::juggernaut_behaviour::JuggernautBehaviour::register_into(&mut reg);
        // Stat increases: load-time PlayerModifiers (§M 2b(h)); BB2016 has its own four classes.
        crate::skill_behaviour::bb2016::stat_increase_behaviours::AgilityIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::stat_increase_behaviours::ArmourIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::stat_increase_behaviours::MovementIncreaseBehaviour::register_into(&mut reg);
        crate::skill_behaviour::bb2016::stat_increase_behaviours::StrengthIncreaseBehaviour::register_into(&mut reg);
        reg
    }
}

/// 1:1 translation of `RosterPlayer.applyPlayerModifiersFromBehaviours`: every skill of the
/// player (Java's `fSkills` order: the team file's `<skillList>` advancements first -- added by
/// the XML parser -- then the position's skills, added by `updatePosition`) applies each
/// `PlayerModifier` its server behaviour registered. Java runs it from
/// `RosterPlayer.updatePosition(.., updateStats=true, ..)` right after the stats are reset from
/// the position, i.e. when `HeadlessGameSetup` calls `team.updateRoster(..)`; the Rust parity
/// loader calls it at the same point. Today only the stat increases (+MA/+ST/+AG/+PA/+AV)
/// register a PlayerModifier (BACKLOG §M phase 2b(h)).
pub fn apply_player_modifiers_from_behaviours(player: &mut ffb_model::model::Player, rules: Rules) {
    let reg = registry_for(rules);
    let ids: Vec<SkillId> = player.extra_skills.iter().map(|s| s.skill_id)
        .chain(player.starting_skills.iter().map(|s| s.skill_id))
        .collect();
    for id in ids {
        if let Some(sb) = reg.get(id) {
            let mods = sb.get_player_modifiers();
            if !mods.is_empty() {
                ffb_model::skill_touch::touch(id); // §M telemetry (observational only)
            }
            for m in mods {
                m.apply(player);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java registers `skillbehaviour/bb2020/SneakyGitBehaviour` under @RulesCollection(BB2020),
    /// and its StepEjectPlayer modifier is the only writer of PlayerState.BANNED for a spotted
    /// fouler. If BB2020 loses it, `StepEjectPlayer` boxes a STANDING player — a no-op — and the
    /// fouler stays on the pitch (bb2020 human seed 2 i=52).
    #[test]
    fn bb2020_registers_sneaky_git_with_an_eject_player_modifier() {
        use crate::step::framework::StepId;
        let reg = registry_for(Rules::Bb2020);
        let sb = reg.get(SkillId::SneakyGit).expect("BB2020 must register SneakyGitBehaviour");
        assert!(
            sb.get_step_modifiers().iter().any(|m| m.applies_to(StepId::EjectPlayer)),
            "BB2020 SneakyGitBehaviour must carry the StepEjectPlayer modifier that bans the fouler"
        );
    }

    #[test]
    fn empty_registry_has_no_entries() {
        let reg = SkillRegistry::empty();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
    }

    #[test]
    fn register_adds_skill() {
        let mut reg = SkillRegistry::empty();
        let sb = SkillBehaviourContainer::new();
        reg.register(SkillId::Horns, sb);
        assert_eq!(reg.len(), 1);
        assert!(reg.get(SkillId::Horns).is_some());
    }

    #[test]
    fn get_missing_skill_returns_none() {
        let reg = SkillRegistry::empty();
        assert!(reg.get(SkillId::Horns).is_none());
    }

    #[test]
    fn behaviours_iter_yields_all_registered() {
        let mut reg = SkillRegistry::empty();
        reg.register(SkillId::Horns, SkillBehaviourContainer::new());
        reg.register(SkillId::Wrestle, SkillBehaviourContainer::new());
        assert_eq!(reg.behaviours_iter().count(), 2);
    }

    #[test]
    fn build_bb2025_is_not_empty() {
        let reg = SkillRegistry::build_bb2025();
        assert!(!reg.is_empty());
    }

    #[test]
    fn build_bb2020_is_not_empty() {
        let reg = SkillRegistry::build_bb2020();
        assert!(!reg.is_empty());
    }

    #[test]
    fn build_bb2016_is_not_empty() {
        let reg = SkillRegistry::build_bb2016();
        assert!(!reg.is_empty());
    }

    #[test]
    fn registry_for_bb2025_returns_same_arc() {
        let a = registry_for(Rules::Bb2025);
        let b = registry_for(Rules::Bb2025);
        assert!(Arc::ptr_eq(&a, &b), "should return the same Arc");
    }

    #[test]
    fn bb2025_registry_contains_horns() {
        let reg = SkillRegistry::build_bb2025();
        assert!(reg.get(SkillId::Horns).is_some());
    }

    #[test]
    fn bb2025_registry_contains_wrestle() {
        let reg = SkillRegistry::build_bb2025();
        assert!(reg.get(SkillId::Wrestle).is_some());
    }

    #[test]
    fn bb2025_registry_contains_bone_head() {
        let reg = SkillRegistry::build_bb2025();
        assert!(reg.get(SkillId::BoneHead).is_some());
    }

    #[test]
    fn bb2025_registry_contains_tentacles() {
        let reg = SkillRegistry::build_bb2025();
        assert!(reg.get(SkillId::Tentacles).is_some());
    }

    #[test]
    // Translation fidelity (2026-08-01): dropped from 35 — the bb2025 WildAnimalBehaviour was an
    // over-translation with no Java counterpart (Java bb2025 has AnimalSavageryBehaviour and no
    // Wild Animal skill); the spurious file and its registration were removed.
    // §M 2b(h) (2026-11-20): +5 / +4 / +5 for the stat-increase behaviours (load-time
    // PlayerModifiers): BB2025 AG/PA/ST + mixed MA/AV; BB2016 its own AG/AV/MA/ST; BB2020 AG/PA/ST
    // + mixed MA/AV.
    fn bb2025_registry_has_thirty_nine_entries() {
        let reg = SkillRegistry::build_bb2025();
        assert_eq!(reg.len(), 41, "BB2025 registry should have 41 registered skill entries (32 + Dodge + WatchOut + Indomitable + BlindRage + 5 stat increases)");
    }

    #[test]
    fn bb2016_registry_has_thirty_five_entries() {
        let reg = SkillRegistry::build_bb2016();
        assert_eq!(reg.len(), 35, "BB2016 registry should have 35 registered skill entries (20 + Catch + MonstrousMouth + 4 stat increases + SneakyGit + DivingTackle + Swoop + ThrowTeamMate + Pass + Dodge + Leap + Swarming + Juggernaut, Java's bb2016 classes)");
    }

    #[test]
    fn bb2020_registry_has_forty_entries() {
        let reg = SkillRegistry::build_bb2020();
        assert_eq!(reg.len(), 40, "BB2020 registry should have 40 registered skill entries (21 + Catch + MonstrousMouth + TheBallista + SneakyGit + DivingTackle + UnchannelledFury + Swoop + ThrowTeamMate + Pass + AnimalSavagery + Indomitable + BlindRage + Swarming + Juggernaut + 5 stat increases)");
    }

    #[test]
    fn stat_increase_modifiers_follow_the_java_lambdas() {
        use ffb_model::model::Player;
        let mut p = Player::default();
        p.position_passing = 0;
        p.passing = 0;
        p.position_agility = 3;
        p.agility = 3;
        let mut q = p.clone();
        q.extra_skills.push(ffb_model::model::skill_def::SkillWithValue::new(SkillId::PassingIncrease));
        q.extra_skills.push(ffb_model::model::skill_def::SkillWithValue::new(SkillId::AgilityIncrease));
        apply_player_modifiers_from_behaviours(&mut q, Rules::Bb2025);
        assert_eq!((q.passing, q.agility), (6, 2), "'-' PA becomes 6+; AG 3+ becomes 2+");
        let mut r = p.clone();
        r.extra_skills.push(ffb_model::model::skill_def::SkillWithValue::new(SkillId::AgilityIncrease));
        apply_player_modifiers_from_behaviours(&mut r, Rules::Bb2016);
        assert_eq!(r.agility, 4, "BB2016 AG is a characteristic: +1");
    }

    #[test]
    fn bb2020_registry_contains_the_ballista_with_three_step_modifiers() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::TheBallista).expect("TheBallista must be registered in BB2020");
        assert_eq!(sb.get_step_modifiers().len(), 3);
    }

    #[test]
    fn bb2025_registry_contains_dodge_with_step_modifier() {
        let reg = SkillRegistry::build_bb2025();
        let sb = reg.get(SkillId::Dodge).expect("Dodge must be in BB2025 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2025_registry_contains_watch_out_with_step_modifier() {
        let reg = SkillRegistry::build_bb2025();
        let sb = reg.get(SkillId::WatchOut).expect("WatchOut must be in BB2025 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_dodge_and_watch_out() {
        let reg = SkillRegistry::build_bb2020();
        assert!(reg.get(SkillId::Dodge).is_some());
        assert!(reg.get(SkillId::WatchOut).is_some());
    }

    #[test]
    fn bb2020_registry_contains_bone_head_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::BoneHead).expect("BoneHead must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_really_stupid_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::ReallyStupid).expect("ReallyStupid must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_piling_on() {
        let reg = SkillRegistry::build_bb2020();
        assert!(reg.get(SkillId::PilingOn).is_some(), "PilingOn must be in BB2020 registry");
    }

    #[test]
    fn bb2020_registry_contains_grab_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::Grab).expect("Grab must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_side_step_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::SideStep).expect("SideStep must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_stand_firm_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::StandFirm).expect("StandFirm must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2016_registry_contains_grab_with_step_modifier() {
        let reg = SkillRegistry::build_bb2016();
        let sb = reg.get(SkillId::Grab).expect("Grab must be in BB2016 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2016_registry_contains_side_step_with_step_modifier() {
        let reg = SkillRegistry::build_bb2016();
        let sb = reg.get(SkillId::SideStep).expect("SideStep must be in BB2016 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2016_registry_contains_stand_firm_with_step_modifier() {
        let reg = SkillRegistry::build_bb2016();
        let sb = reg.get(SkillId::StandFirm).expect("StandFirm must be in BB2016 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2016_registry_contains_catch_with_step_modifier() {
        let reg = SkillRegistry::build_bb2016();
        let sb = reg.get(SkillId::Catch).expect("Catch must be in BB2016 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2016_registry_contains_monstrous_mouth_with_step_modifier() {
        let reg = SkillRegistry::build_bb2016();
        let sb = reg.get(SkillId::MonstrousMouth).expect("MonstrousMouth must be in BB2016 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_catch_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::Catch).expect("Catch must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn bb2020_registry_contains_monstrous_mouth_with_step_modifier() {
        let reg = SkillRegistry::build_bb2020();
        let sb = reg.get(SkillId::MonstrousMouth).expect("MonstrousMouth must be in BB2020 registry");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }
}
