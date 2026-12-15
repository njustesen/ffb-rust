use crate::inducement::inducement_collection::{InducementCollection as BaseCollection, InducementTypeEntry};
use crate::inducement::usage::Usage;

/// 1:1 translation of `com.fumbbl.ffb.inducement.bb2025.InducementCollection`.
///
/// BB2025-specific inducement types (extends base collection).
pub struct InducementCollection {
    base: BaseCollection,
    sub_types: Vec<InducementTypeEntry>,
}

impl Default for InducementCollection {
    fn default() -> Self {
        Self::new()
    }
}

impl InducementCollection {
    /// The collection of the jar that wrote the data being loaded
    /// ([`loading_revision`](crate::model::server_revision::loading_revision); 3.2.0 when unset).
    pub fn new() -> Self {
        Self::new_at(crate::model::server_revision::loading_revision())
    }

    /// The collection at `revision`. From §U1.5 `DWARFEN_WISDOM` (upstream PR #251, 0909
    /// `InducementCollection.java:135-145`) Bugman's XXXXXX is no longer a staff type that re-rolls
    /// ones on KO recovery (`REROLL_ONES_ON_KOS`, 3.2.0 :135) but a dummy-priced type adding to KO
    /// recovery (`ADD_TO_KO_RECOVERY`), and the types `josefBugman` (bought, `BUGMAN`) and
    /// `dwarfenWisdom` (`RESETUP_D3_PLAYERS`) exist.
    pub fn new_at(revision: crate::model::server_revision::ServerRevision) -> Self {
        use crate::inducement::inducement_collection::InducementTypeRule as Rule;
        use crate::model::special_rule::SpecialRule;
        use crate::option::game_option_id::*;
        // `with_ids(max, cost, reducedCost, reducedMax)` exactly as each Java constructor call fills
        // them (the short constructors repeat costId / maxId).
        let mut sub_types = vec![
            InducementTypeEntry::new("teamMascot", vec![Usage::CONDITIONAL_REROLL, Usage::REROLL_CHEERING_FANS])
                .with_ids(Some(INDUCEMENT_MASCOT_MAX), Some(INDUCEMENT_MASCOT_COST),
                    Some(INDUCEMENT_MASCOT_COST), Some(INDUCEMENT_MASCOT_MAX)),
            InducementTypeEntry::new("prayers", vec![Usage::GAME_MODIFICATION])
                .with_ids(Some(INDUCEMENT_PRAYERS_MAX), Some(INDUCEMENT_PRAYERS_COST),
                    Some(INDUCEMENT_PRAYERS_COST), Some(INDUCEMENT_PRAYERS_MAX)),
            InducementTypeEntry::new("partTimeCoach", vec![Usage::ADD_COACH])
                .with_ids(Some(INDUCEMENT_PART_TIME_COACH_MAX), Some(INDUCEMENT_PART_TIME_COACH_COST),
                    Some(INDUCEMENT_PART_TIME_COACH_COST), Some(INDUCEMENT_PART_TIME_COACH_MAX))
                .with_rule(Rule::PartTimeCoachTotal),
            InducementTypeEntry::new("tempCheerleader", vec![Usage::ADD_CHEERLEADER])
                .with_ids(Some(INDUCEMENT_TEMP_CHEERLEADER_MAX), Some(INDUCEMENT_TEMP_CHEERLEADER_COST),
                    Some(INDUCEMENT_TEMP_CHEERLEADER_COST), Some(INDUCEMENT_TEMP_CHEERLEADER_MAX))
                .with_rule(Rule::TempCheerleaderTotal),
            InducementTypeEntry::new("weatherMage", vec![Usage::CHANGE_WEATHER])
                .with_ids(Some(INDUCEMENT_WEATHER_MAGE_MAX), Some(INDUCEMENT_WEATHER_MAGE_COST),
                    None, Some(INDUCEMENT_WEATHER_MAGE_MAX)),
            InducementTypeEntry::new("bloodweiserBabes", vec![Usage::KNOCKOUT_RECOVERY])
                .with_ids(Some(INDUCEMENT_KEGS_MAX), Some(INDUCEMENT_KEGS_COST),
                    Some(INDUCEMENT_KEGS_COST), Some(INDUCEMENT_KEGS_MAX)),
            InducementTypeEntry::new("bribes", vec![Usage::AVOID_BAN])
                .with_ids(Some(INDUCEMENT_BRIBES_MAX), Some(INDUCEMENT_BRIBES_COST),
                    Some(INDUCEMENT_BRIBES_REDUCED_COST), Some(INDUCEMENT_BRIBES_REDUCED_MAX))
                .with_rule(Rule::ReducedForBriberyAndCorruption),
            InducementTypeEntry::new("mortuaryAssistant", vec![Usage::REGENERATION])
                .with_ids(Some(INDUCEMENT_MORTUARY_ASSISTANTS_MAX), Some(INDUCEMENT_MORTUARY_ASSISTANTS_COST),
                    Some(INDUCEMENT_MORTUARY_ASSISTANTS_COST), Some(INDUCEMENT_MORTUARY_ASSISTANTS_MAX))
                .with_rule(Rule::RequiresSpecialRule(SpecialRule::MASTERS_OF_UNDEATH.get_rule_name())),
            InducementTypeEntry::new("briberyAndCorruption", vec![Usage::REROLL_ARGUE])
                .with_ids(Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY)),
            InducementTypeEntry::new("plagueDoctor", vec![Usage::REGENERATION, Usage::APOTHECARY_JOURNEYMEN])
                .with_ids(Some(INDUCEMENT_PLAGUE_DOCTORS_MAX), Some(INDUCEMENT_PLAGUE_DOCTORS_COST),
                    Some(INDUCEMENT_PLAGUE_DOCTORS_COST), Some(INDUCEMENT_PLAGUE_DOCTORS_MAX))
                .with_rule(Rule::RequiresSpecialRule(SpecialRule::FAVOURED_OF_NURGLE.get_rule_name())),
            InducementTypeEntry::new("riotousRookies", vec![Usage::ADD_LINEMEN])
                .with_ids(Some(INDUCEMENT_RIOTOUS_ROOKIES_MAX), Some(INDUCEMENT_RIOTOUS_ROOKIES_COST),
                    Some(INDUCEMENT_RIOTOUS_ROOKIES_COST), Some(INDUCEMENT_RIOTOUS_ROOKIES_MAX))
                .with_rule(Rule::RequiresSpecialRule(SpecialRule::LOW_COST_LINEMEN.get_rule_name())),
            InducementTypeEntry::new("throwARock", vec![Usage::THROW_ROCK])
                .with_ids(Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY)),
            InducementTypeEntry::new("halflingMasterChef", vec![Usage::STEAL_REROLL])
                .with_ids(Some(INDUCEMENT_CHEFS_MAX), Some(INDUCEMENT_CHEFS_COST),
                    Some(INDUCEMENT_CHEFS_REDUCED_COST), Some(INDUCEMENT_CHEFS_REDUCED_MAX))
                .with_rule(Rule::ReducedForMasterChefKeyword),
            InducementTypeEntry::new("biasedRef", vec![Usage::ADD_TO_ARGUE_ROLL, Usage::SPOT_FOUL])
                .with_ids(Some(INDUCEMENT_BIASED_REF_MAX), Some(INDUCEMENT_BIASED_REF_COST),
                    Some(INDUCEMENT_BIASED_REF_REDUCED_COST), Some(INDUCEMENT_BIASED_REF_REDUCED_MAX))
                .with_rule(Rule::ReducedForBriberyAndCorruption),
            InducementTypeEntry::new("infamousStaff", vec![Usage::STAFF])
                .with_ids(Some(INDUCEMENT_STAFF_MAX), None, None, Some(INDUCEMENT_STAFF_MAX)),
        ];
        if revision.is_on(crate::model::server_revision::sw::DWARFEN_WISDOM) {
            sub_types.push(InducementTypeEntry::new("josefBugman", vec![Usage::BUGMAN])
                .with_ids(Some(INDUCEMENT_JOSEF_BUGMAN_MAX), Some(INDUCEMENT_JOSEF_BUGMAN_COST), None,
                    Some(INDUCEMENT_JOSEF_BUGMAN_MAX)));
            sub_types.push(InducementTypeEntry::new("bugmansXXXXXX", vec![Usage::ADD_TO_KO_RECOVERY])
                .with_ids(Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), None, Some(INDUCEMENT_DUMMY)));
            sub_types.push(InducementTypeEntry::new("dwarfenWisdom", vec![Usage::RESETUP_D3_PLAYERS])
                .with_ids(Some(INDUCEMENT_DUMMY), Some(INDUCEMENT_DUMMY), None, Some(INDUCEMENT_DUMMY)));
        } else {
            sub_types.push(InducementTypeEntry::new("bugmansXXXXXX", vec![Usage::REROLL_ONES_ON_KOS])
                .with_ids(Some(INDUCEMENT_STAFF_MAX), None, None, Some(INDUCEMENT_STAFF_MAX)));
        }
        // §U1.5 BRETONNIAN_PASTRIES n296 (1f850a9cb; u14head InducementCollection.java, before
        // throwARock): `new InducementType("bretonnianPastries", ..., INDUCEMENT_BRETONNIAN_PASTRIES_MAX,
        // INDUCEMENT_BRETONNIAN_PASTRIES_COST, INDUCEMENT_BRETONNIAN_PASTRIES_COST, true,
        // RESOURCE_PASTRIES, Usage.KNOCKOUT_RESERVE)`: the short constructor, reducedMax = max.
        if revision.is_on(crate::model::server_revision::sw::BRETONNIAN_PASTRIES) {
            let at = sub_types.iter().position(|t| t.id == "throwARock").unwrap_or(sub_types.len());
            sub_types.insert(at, InducementTypeEntry::new("bretonnianPastries", vec![Usage::KNOCKOUT_RESERVE])
                .with_ids(Some(INDUCEMENT_BRETONNIAN_PASTRIES_MAX), Some(INDUCEMENT_BRETONNIAN_PASTRIES_COST),
                    Some(INDUCEMENT_BRETONNIAN_PASTRIES_COST), Some(INDUCEMENT_BRETONNIAN_PASTRIES_MAX)));
        }
        Self { base: BaseCollection::new(), sub_types }
    }

    pub fn get_all_types(&self) -> Vec<&InducementTypeEntry> {
        self.base.get_types().iter().chain(self.sub_types.iter()).collect()
    }

    pub fn get_key(&self) -> &str {
        "InducementCollection"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bb2025_has_team_mascot() {
        let c = InducementCollection::new();
        assert!(c.get_all_types().iter().any(|t| t.id == "teamMascot"));
    }

    #[test]
    fn bb2025_has_throw_a_rock() {
        let c = InducementCollection::new();
        assert!(c.get_all_types().iter().any(|t| t.id == "throwARock"));
    }

    /// 3.2.0 `InducementCollection.java:135`: bugmansXXXXXX re-rolls ones on KOs; no Josef Bugman
    /// or Dwarfen Wisdom type. 0909 :135-145: josefBugman (BUGMAN), bugmansXXXXXX
    /// (ADD_TO_KO_RECOVERY, dummy-priced), dwarfenWisdom (RESETUP_D3_PLAYERS).
    #[test]
    fn bugman_types_follow_the_dwarfen_wisdom_switch() {
        use crate::model::server_revision::ServerRevision;
        let usages = |c: &InducementCollection, id: &str| c.get_all_types().iter()
            .find(|t| t.id == id).map(|t| t.usages.clone());
        let base = InducementCollection::new_at(ServerRevision::base());
        assert_eq!(usages(&base, "bugmansXXXXXX"), Some(vec![Usage::REROLL_ONES_ON_KOS]));
        assert_eq!(usages(&base, "josefBugman"), None);
        assert_eq!(usages(&base, "dwarfenWisdom"), None);
        let at = InducementCollection::new_at(ServerRevision::at("0909").unwrap());
        assert_eq!(usages(&at, "bugmansXXXXXX"), Some(vec![Usage::ADD_TO_KO_RECOVERY]));
        assert_eq!(usages(&at, "josefBugman"), Some(vec![Usage::BUGMAN]));
        assert_eq!(usages(&at, "dwarfenWisdom"), Some(vec![Usage::RESETUP_D3_PLAYERS]));
        // Unset loading revision = 3.2.0.
        assert_eq!(usages(&InducementCollection::new(), "josefBugman"), None);
    }

    /// u14head BretonnianPastriesInducementTest: bretonnianPastries carries the single usage
    /// KNOCKOUT_RESERVE, its cost / max ids are the pastries options, and it sits before
    /// throwARock (InducementCollection.java:110-114). Not in 3.2.0.
    #[test]
    fn bretonnian_pastries_exist_from_the_switch_on() {
        use crate::model::server_revision::ServerRevision;
        use crate::option::game_option_id::*;
        let base = InducementCollection::new_at(ServerRevision::base());
        assert!(base.get_all_types().iter().all(|t| !t.usages.contains(&Usage::KNOCKOUT_RESERVE)));
        let head = InducementCollection::new_at(ServerRevision::at("u14head").unwrap());
        let ids: Vec<&str> = head.sub_types.iter().map(|t| t.id.as_str()).collect();
        let at = ids.iter().position(|id| *id == "bretonnianPastries").expect("bretonnianPastries");
        assert_eq!(ids[at + 1], "throwARock");
        let pastries = &head.sub_types[at];
        assert_eq!(pastries.usages, vec![Usage::KNOCKOUT_RESERVE]);
        assert_eq!(pastries.max_id, Some(INDUCEMENT_BRETONNIAN_PASTRIES_MAX));
        assert_eq!(pastries.cost_id, Some(INDUCEMENT_BRETONNIAN_PASTRIES_COST));
    }

    #[test]
    fn total_count_is_at_least_16() {
        let c = InducementCollection::new();
        assert!(c.get_all_types().len() >= 16);
    }
}
