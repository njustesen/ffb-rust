//! The single refusal at entry for class (c) (m37): a game the fast core plays only when none of
//! the rules it does not hold can come up, because no bb2025 roster, star or option of the
//! comparison sets fields them. Checked once, on the position a game starts from
//! (`ffb-fast-start` `start_in`) and on every position the bridge enters (`runner::enter_view`);
//! the steps' class-c sites are then `debug_assert!`s.
//!
//! The gates, the union of every lane's class-c rows in `docs/fast/tools/unported_classes.tsv`:
//! - Squig Rage (the skill, or `requiresRageRollBeforeDeclaringAction`);
//! - Dwarfen Grit (dropped from every bb2025 star);
//! - two skills with an injury modification on one player (`injury::modification_skills`);
//! - Bombardier with Hail Mary Pass on one player (the Hail Mary bomb);
//! - Blood Lust with Throw Team-Mate or Kick Team-Mate on one player;
//! - a negative `swoopDistance` option;
//! - Two for One (`reducesLonerRollIfPartnerIsHurt`), Ghostly Flames, Then I Started Blastin',
//!   I'll Carry You (`canCarryPartner`), Consummate Professional (bb2020 skills, or dropped from
//!   the bb2025 stars);
//! - Furious Outburst with `grantsSppFromSpecialActionsCas`, Toxin Connoisseur or Master
//!   Assassin on one player;
//! - `ignoreFirstArmourBreak`, `preventArmourModifications`,
//!   `preventDamagingInjuryModifications` (bb2016 cards; no bb2025 skill, roster, star or prayer);
//! - a keyword that is not held (`keyword::UNHELD`: more custom keywords in the match than
//!   `keyword::CUSTOMS`; no bb2025 roster or star has a custom keyword);
//! - a conceded or admin-mode game (`Scalars::end_unheld`): the fast core has no concede
//!   command, so only a position entered from the engine can hold one;
//! - a CHAINSAW_TURNOVER option value the chainsaw steps do not name, and
//!   `grantsSppFromSpecialActionsCas` as a temporary property (no bb2025 source grants it).

use crate::board::SLOTS;
use crate::enums::SkillId;
use crate::props::prop;
use crate::state::{PlayerData, Position};

/// The first class-c gate `pos` holds, named; `None` when the fast core holds every rule the
/// game can reach.
pub fn class_c(pos: &Position) -> Option<&'static str> {
    if pos.g.swoop_distance < 0 {
        return Some("a negative swoopDistance option");
    }
    if pos.g.end_unheld {
        return Some("a conceded or admin-mode game");
    }
    // (m37 round 5) The option is on by default (`game_option_factory`); off, an Animal Savagery
    // lash out that does not end the turn continues the action (`fallback_action`), not held.
    if pos.g.options & crate::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION == 0
        && (0..SLOTS).any(|s| pos.players[s].has_skill(SkillId::AnimalSavagery))
    {
        return Some("Animal Savagery with the option animalSavageryLashOutEndsActivation off");
    }
    if pos.g.chainsaw_turnover == crate::state::chainsaw_turnover::OTHER {
        return Some("a CHAINSAW_TURNOVER option value the steps do not name");
    }
    let mut s = 0;
    while s < SLOTS {
        if let Some(why) = player_gate(&pos.players[s]) {
            return Some(why);
        }
        s += 1;
    }
    None
}

/// The gates of one player.
fn player_gate(p: &PlayerData) -> Option<&'static str> {
    if p.has_skill(SkillId::SquigRage) || p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return Some("Squig Rage");
    }
    if p.has_skill(SkillId::DwarfenGrit) {
        return Some("Dwarfen Grit");
    }
    if crate::injury::modification_skills(p) > 1 {
        return Some("two injury modification skills on one player");
    }
    if p.has_skill(SkillId::Bombardier) && p.has_skill(SkillId::HailMaryPass) {
        return Some("Bombardier with Hail Mary Pass");
    }
    if p.has_skill(SkillId::BloodLust) && (p.has_skill(SkillId::ThrowTeamMate) || p.has_skill(SkillId::KickTeamMate)) {
        return Some("Blood Lust with Throw / Kick Team-Mate");
    }
    if p.has_skill(SkillId::TwoForOne) || p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
        return Some("Two for One");
    }
    // (m37 round 5) A Ball and Chain player who can be thrown: his drop in the mode
    // THROWN_PLAYER (`handle_ball_and_chain`) has the fumbled kick's kind code.
    if p.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL)
        && (p.has_prop(prop::CAN_BE_THROWN) || p.has_prop(prop::CAN_BE_THROWN_IF_STRENGTH_IS3OR_LESS))
    {
        return Some("Ball and Chain on a player who can be thrown");
    }
    if p.has_skill(SkillId::GhostlyFlames) {
        return Some("Ghostly Flames");
    }
    if p.has_skill(SkillId::ThenIStartedBlastin) {
        return Some("Then I Started Blastin'");
    }
    if p.has_skill(SkillId::IllCarryYou) || p.has_prop(prop::CAN_CARRY_PARTNER) {
        return Some("I'll Carry You");
    }
    if p.has_skill(SkillId::ConsummateProfessional) {
        return Some("Consummate Professional");
    }
    if p.has_skill(SkillId::FuriousOutburst)
        && (p.has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
            || p.has_skill(SkillId::ToxinConnoisseur)
            || p.has_skill(SkillId::MasterAssassin))
    {
        return Some("Furious Outburst with an SPP-granting or alternate-result stab");
    }
    if p.has_prop(prop::IGNORE_FIRST_ARMOUR_BREAK)
        || p.has_prop(prop::PREVENT_ARMOUR_MODIFICATIONS)
        || p.has_prop(prop::PREVENT_DAMAGING_INJURY_MODIFICATIONS)
    {
        return Some("a bb2016 card property (Lucky Charm and the like)");
    }
    if (p.keywords | p.get_even | p.animosity) & crate::state::keyword::UNHELD != 0 {
        return Some("a keyword that is not held (more custom keywords than keyword::CUSTOMS)");
    }
    if p.temp_props().has(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS) {
        return Some("grantsSppFromSpecialActionsCas as a temporary property");
    }
    None
}

/// For the random-position tests: the position made one the entry admits (a player with a
/// class-c gate loses his skills; the option and the conceded / admin flag are cleared), so a
/// test does not reach the steps' asserted class-c sites.
#[cfg(test)]
pub fn strip_unfielded(pos: &mut Position) {
    pos.g.swoop_distance = pos.g.swoop_distance.max(0);
    pos.g.end_unheld = false;
    if pos.g.chainsaw_turnover == crate::state::chainsaw_turnover::OTHER {
        pos.g.chainsaw_turnover = crate::state::chainsaw_turnover::KICKBACK;
    }
    pos.g.options |= crate::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
    let mut s = 0;
    while s < SLOTS {
        if player_gate(&pos.players[s]).is_some() {
            pos.players[s].set_skills(crate::state::SkillSet::EMPTY);
        }
        if player_gate(&pos.players[s]).is_some() {
            pos.players[s].set_temp_props(crate::props::PropSet::EMPTY);
        }
        s += 1;
    }
    debug_assert_eq!(class_c(pos), None);
}

/// For the unit tests of an asserted class-c site: `f` reaches it. With debug assertions it
/// panics with "refused at entry"; without, it returns `release` (the site's refusal).
#[cfg(test)]
pub fn assert_refused_at_entry<R: PartialEq + std::fmt::Debug>(release: R, f: impl FnOnce() -> R) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    if cfg!(debug_assertions) {
        let e = r.expect_err("the class-c site was not reached");
        let msg = e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_default();
        assert!(msg.contains("refused at entry"), "{msg}");
    } else {
        assert_eq!(r.expect("no panic without debug assertions"), release);
    }
}

/// For the unit tests of a class-a site (impossible, `debug_assert!(false, ..)` plus the natural
/// refusal): `f` reaches it. With debug assertions it panics; without, it returns `release`.
#[cfg(test)]
pub fn assert_impossible<R: PartialEq + std::fmt::Debug>(release: R, f: impl FnOnce() -> R) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    if cfg!(debug_assertions) {
        assert!(r.is_err(), "the class-a site was not reached");
    } else {
        assert_eq!(r.expect("no panic without debug assertions"), release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blank position passes; each gate refuses on its own.
    #[test]
    fn each_gate_refuses_and_a_plain_game_passes() {
        let pos = Position::blank();
        assert_eq!(class_c(&pos), None);
        let mut p = pos.clone();
        p.g.swoop_distance = -1;
        assert!(class_c(&p).is_some());
        let mut p = pos.clone();
        p.g.end_unheld = true;
        assert!(class_c(&p).is_some());
        let one = |skills: &[SkillId]| {
            let mut p = pos.clone();
            let mut set = crate::state::SkillSet::EMPTY;
            for k in skills {
                set.insert(*k);
            }
            p.players[3].set_skills(set);
            class_c(&p)
        };
        for gate in [
            &[SkillId::SquigRage][..],
            &[SkillId::DwarfenGrit],
            &[SkillId::Bombardier, SkillId::HailMaryPass],
            &[SkillId::BloodLust, SkillId::ThrowTeamMate],
            &[SkillId::BloodLust, SkillId::KickTeamMate],
            &[SkillId::TwoForOne],
            &[SkillId::GhostlyFlames],
            &[SkillId::ThenIStartedBlastin],
            &[SkillId::IllCarryYou],
            &[SkillId::ConsummateProfessional],
            &[SkillId::FuriousOutburst, SkillId::ToxinConnoisseur],
            &[SkillId::FuriousOutburst, SkillId::MasterAssassin],
            &[SkillId::ToxinConnoisseur, SkillId::MasterAssassin],
        ] {
            assert!(one(gate).is_some(), "{gate:?}");
        }
        for fine in [&[SkillId::Bombardier][..], &[SkillId::BloodLust], &[SkillId::ThrowTeamMate], &[SkillId::FuriousOutburst], &[SkillId::MasterAssassin]] {
            assert_eq!(one(fine), None, "{fine:?}");
        }
    }
}
