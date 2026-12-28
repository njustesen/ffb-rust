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
//! - (m37 round 7: the gate "Bombardier with Hail Mary Pass" is gone: a goblin Bombardier can
//!   learn Hail Mary Pass; the Hail Mary bomb is declared only by the GUI, class a);
//! - Blood Lust with Throw Team-Mate or Kick Team-Mate on one player;
//! - (m37 round 7) Strong Passing Game with Hail Mary Pass on one player (Skrull Halfheight's
//!   Trait; he has no Hail Mary Pass and never advances);
//! - (m37 round 7: the gate "Ball and Chain on a player who can be thrown" is gone; the drop of a
//!   Ball and Chain player in the mode THROWN_PLAYER is ported);
//! - a `swoopDistance` option beyond 100 squares either way (m37 round 8: a negative one is
//!   held);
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
//! - (m37 round 6) an injury modification but Lone Fouler's on a non-star (each a bb2025 star's
//!   own rule); Old Pro or Savage Mauling with Stab, Treacherous, a vomit skill or Ball and
//!   Chain; Projectile Vomit with Putrid Regurgitation; Treacherous on a non-star, with Violent
//!   Innovator or a stab modification, or with a chainsaw team-mate who can hold the ball; A
//!   Sneaky Pair with Toxin Connoisseur, Master Assassin or a foul modification; a block
//!   modification with Animal Savagery; a single-die re-roll skill (Halfling Luck, Thinking
//!   Man's Troll) on a non-star; Quick Bite on a non-star or with Dirty Player, Lethal Flight or
//!   A Sneaky Pair (no bb2025 star or roster has any of these combinations);
//! - (m37 round 10, an option gate: `inducementWizardsMax` has no maximum) more wizard uses
//!   left and zap entries held than `players::ZAP_HELD` (8; [`zaps_possible`]; the purchase
//!   refuses as many, `buy_inducements::add_to_set`);
//! - (m37 r15) a zapped player the conversion does not hold (`Scalars::drive_end_unheld`);
//! - (m37 r15, a stated limit) a team of 32 that can still raise ([`raise_unheld`]; the hire
//!   that would make one refuses too, `buy_inducements::remake_with`);
//! - `grantsSppFromSpecialActionsCas` as a temporary property (no bb2025 source grants it).
//!   (m37 round 8: the gate on a CHAINSAW_TURNOVER value the steps do not name is gone; such a
//!   value is none of the three the steps compare with.)

use crate::board::SLOTS;
use crate::enums::SkillId;
use crate::props::prop;
use crate::state::{PlayerData, Position};

/// The largest `swoopDistance` (either sign) the swoop holds: the line from any square stays in
/// the coordinate byte.
pub const SWOOP_DISTANCE_HELD: u8 = 100;

/// The zaps a game at `pos` can hold at once at most: the zap entries held now and one per
/// wizard use left (`TurnData::wizards`, -1 without a wizard). A use is never given back in
/// bb2025 (`StateMechanic::reset_inducements` resets the CONDITIONAL_REROLL inducement only)
/// and only the wizard zaps, so no game from `pos` holds more entries than this.
pub fn zaps_possible(pos: &Position) -> usize {
    let held = pos.players.raise().zap_slot.iter().filter(|s| **s != crate::board::NO_SLOT).count();
    held + pos.turn[0].wizards.max(0) as usize + pos.turn[1].wizards.max(0) as usize
}

/// (m37 r15) The team (0 home, 1 away) that can still raise (Masters of Undeath, or a player of
/// the match who raises infected players; not raised yet) while the table holds no raise
/// candidates for it (`Raise::held`: none for a full team of 32). `None`: no such team.
pub fn raise_unheld(pos: &Position) -> Option<usize> {
    let infected = (0..SLOTS).any(|s| pos.players[s].has_prop(prop::ALLOWS_RAISING_LINEMAN));
    let r = pos.players.raise();
    (0..2).find(|&t| (pos.g.masters_of_undeath[t] || infected) && !pos.g.raised[t] && !r.held[t])
}

/// The first class-c gate `pos` holds, named; `None` when the fast core holds every rule the
/// game can reach.
pub fn class_c(pos: &Position) -> Option<&'static str> {
    // (m37 round 8) A negative distance is held (the swoop flies backwards, `swoop`); a distance
    // whose line leaves the coordinate byte is not.
    if pos.g.swoop_distance.unsigned_abs() > SWOOP_DISTANCE_HELD {
        return Some("a swoopDistance option beyond 100 squares");
    }
    if pos.g.end_unheld {
        return Some("a conceded or admin-mode game");
    }
    // (m37 round 9) The zap entries (`players::ZAP_HELD`, the bound proved there): the wizard
    // uses left of both teams and the zap entries held must fit them.
    if zaps_possible(pos) > crate::players::ZAP_HELD {
        return Some("more wizard uses and zapped players than players::ZAP_HELD (8)");
    }
    // (m37 r15) A zapped player the conversion does not hold (more than ZAP_HELD zapped
    // players, or one whose temporaries it does not read): the drive end's unzap is not held.
    if pos.g.drive_end_unheld {
        return Some("a zapped player the conversion does not hold");
    }
    // (m37 r15, a stated limit) A team that can raise, has not raised, and whose raise
    // candidates the table does not hold: since m37 r14 every roster's candidates fit, so that is
    // a team of 32 players (the raised player would be its 33rd; the board holds 32 a team).
    if let Some(t) = raise_unheld(pos) {
        return Some(if t == 0 { "a home team of 32 players that can raise" } else { "an away team of 32 players that can raise" });
    }
    // (m37 round 10: the gate "Animal Savagery with animalSavageryLashOutEndsActivation off" is
    // gone; the action that goes on, `fallback_action`, is ported.)
    let mut s = 0;
    while s < SLOTS {
        if let Some(why) = player_gate(&pos.players[s]) {
            return Some(why);
        }
        s += 1;
    }
    // (m37 round 6) Treacherous with a team-mate who has a chainsaw and can hold the ball: the
    // stab's +3 of the defender's chainsaw (`InjuryTypeStab(true, true)`) is not made.
    let team = crate::board::TEAM_SLOTS;
    for t in 0..2 {
        let players = &pos.players;
        let any = |f: &dyn Fn(&PlayerData) -> bool| (t * team..(t + 1) * team).any(|s| f(&players[s]));
        if any(&|p| p.has_skill(SkillId::Treacherous))
            && any(&|p| p.has_prop(prop::BLOCKS_LIKE_CHAINSAW) && !p.has_prop(prop::PREVENT_HOLD_BALL))
        {
            return Some("Treacherous with a chainsaw team-mate who can hold the ball");
        }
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
    if p.has_skill(SkillId::BloodLust) && (p.has_skill(SkillId::ThrowTeamMate) || p.has_skill(SkillId::KickTeamMate)) {
        return Some("Blood Lust with Throw / Kick Team-Mate");
    }
    // (m37 round 7) Strong Passing Game (Skrull Halfheight's Trait; no Hail Mary Pass, never
    // advances) with Hail Mary Pass: the Hail Mary pass's modifying skill is not made.
    if p.has_prop(prop::CAN_ADD_STRENGTH_TO_PASS) && p.has_prop(prop::CAN_PASS_TO_ANY_SQUARE) {
        return Some("Strong Passing Game with Hail Mary Pass");
    }
    if p.has_skill(SkillId::TwoForOne) || p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
        return Some("Two for One");
    }
    if p.has_skill(SkillId::GhostlyFlames) {
        return Some("Ghostly Flames");
    }
    // (m37 round 6) The injury modifications but Lone Fouler's (Old Pro, Savage Mauling, Crushing
    // Blow, Ram, the Scourges, Brutal Block, Slayer, Krump and Smash, Master Assassin, Toxin
    // Connoisseur: each a bb2025 star's own rule, never learnt) on a player who is no star.
    {
        use crate::injury::itype;
        const NOT_FOULS: u16 = itype::BLOCK
            | itype::BLOCK_PRONE
            | itype::BLOCK_STUNNED
            | itype::CHAINSAW
            | itype::STAB
            | itype::STAB_FOR_SPP
            | itype::PROJECTILE_VOMIT;
        if crate::injury::has_modification_for(p, NOT_FOULS) && !p.star {
            return Some("an injury modification star rule on a non-star");
        }
        // Old Pro and Savage Mauling (Helmut Wulf, Wilhelm Chaney) with a stab (Stab, Treacherous),
        // a vomit (Projectile Vomit, Putrid Regurgitation) or Ball and Chain (`movesRandomly`, who
        // blocks prone players): the alternate results of those types with them are not made.
        if (p.has_skill(SkillId::OldPro) || p.has_skill(SkillId::SavageMauling))
            && (p.has_skill(SkillId::Stab)
                || p.has_skill(SkillId::Treacherous)
                || p.has_skill(SkillId::ProjectileVomit)
                || p.has_skill(SkillId::PutridRegurgitation)
                || p.has_prop(prop::MOVES_RANDOMLY))
        {
            return Some("Old Pro or Savage Mauling with a stab, a vomit or Ball and Chain");
        }
        // Both vomit skills on one player (Putrid Regurgitation is Bilerot Vomitflesh's star
        // rule, never learnt): which one the vomit marks used is not made.
        if p.has_skill(SkillId::ProjectileVomit) && p.has_skill(SkillId::PutridRegurgitation) {
            return Some("Projectile Vomit with Putrid Regurgitation");
        }
        // Treacherous (Hakflem Skuttlespike's star rule) on a non-star, with Violent Innovator
        // (the stab "for SPP" kind is not made) or with a stab modification.
        if p.has_skill(SkillId::Treacherous)
            && (!p.star
                || p.has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
                || crate::injury::has_modification_for(p, itype::STAB | itype::STAB_FOR_SPP))
        {
            return Some("Treacherous on a non-star, with Violent Innovator or with a stab modification");
        }
        // A Sneaky Pair (Drull's and Dribl's star rule) with a foul modification (Old Pro, Savage
        // Mauling, Lone Fouler): the foul's alternate result with the pair's +1 is not made.
        if p.has_skill(SkillId::ASneakyPair)
            && crate::injury::has_modification_for(p, itype::FOUL | itype::FOUL_FOR_SPP | itype::FOUL_WITH_CHAINSAW | itype::FOUL_FOR_SPP_WITH_CHAINSAW)
        {
            return Some("A Sneaky Pair with a foul injury modification");
        }
        // A block modification with Animal Savagery: the lash-out's alternate result is not made.
        if crate::injury::has_modification_for(p, itype::BLOCK) && p.has_skill(SkillId::AnimalSavagery) {
            return Some("a block injury modification with Animal Savagery");
        }
    }
    // (m37 round 6) The single-die re-roll skills (Halfling Luck, Thinking Man's Troll: Puggy
    // Baconbreath's and Ripper Bolgrot's star rules, never learnt) on a non-star: Getting Even's
    // offer with them (the star does not roll, GETTING_EVEN_NOT_FOR_STARS) is not made.
    if p.has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) && !p.star {
        return Some("a single-die re-roll skill on a non-star");
    }
    // (m37 round 6) Quick Bite (Guffle Pusmaw's star rule) on a non-star or with Dirty Player,
    // Lethal Flight or A Sneaky Pair: the bite's injury modifiers with them are not made.
    if p.has_skill(SkillId::QuickBite)
        && (!p.star || p.has_skill(SkillId::DirtyPlayer) || p.has_skill(SkillId::LethalFlight) || p.has_skill(SkillId::ASneakyPair))
    {
        return Some("Quick Bite on a non-star or with Dirty Player, Lethal Flight or A Sneaky Pair");
    }
    // (m37 round 6) A Sneaky Pair with an alternate-result stab (Toxin Connoisseur, Master
    // Assassin): their order on the stab is not made. Drull's A Sneaky Pair is not learnt.
    if p.has_skill(SkillId::ASneakyPair) && (p.has_skill(SkillId::ToxinConnoisseur) || p.has_skill(SkillId::MasterAssassin)) {
        return Some("A Sneaky Pair with Toxin Connoisseur or Master Assassin");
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
    pos.g.swoop_distance = pos.g.swoop_distance.clamp(-(SWOOP_DISTANCE_HELD as i8), SWOOP_DISTANCE_HELD as i8);
    pos.g.end_unheld = false;
    pos.g.drive_end_unheld = false;
    pos.g.options |= crate::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
    // (m37 r15) A team that could raise without held candidates has raised already.
    while let Some(t) = raise_unheld(pos) {
        pos.g.raised[t] = true;
    }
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
    if class_c(pos).is_some() {
        // The team gate (Treacherous with a chainsaw team-mate): the Treacherous players lose
        // their skills.
        for s in 0..SLOTS {
            if pos.players[s].has_skill(SkillId::Treacherous) {
                pos.players[s].set_skills(crate::state::SkillSet::EMPTY);
            }
        }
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
        assert!(class_c(&p).is_none());
        p.g.swoop_distance = -101;
        assert!(class_c(&p).is_some());
        p.g.swoop_distance = 101;
        assert!(class_c(&p).is_some());
        let mut p = pos.clone();
        p.g.chainsaw_turnover = crate::state::chainsaw_turnover::OTHER;
        assert!(class_c(&p).is_none());
        let mut p = pos.clone();
        p.g.end_unheld = true;
        assert!(class_c(&p).is_some());
        // (m37 r15) A zapped player the conversion does not hold.
        let mut p = pos.clone();
        p.g.drive_end_unheld = true;
        assert_eq!(class_c(&p), Some("a zapped player the conversion does not hold"));
        // (m37 r15, a stated limit) A team that can raise without held candidates (a full team);
        // with them, or once raised, it passes.
        let mut p = pos.clone();
        p.g.masters_of_undeath[1] = true;
        assert_eq!((raise_unheld(&p), class_c(&p)), (Some(1), Some("an away team of 32 players that can raise")));
        p.g.raised[1] = true;
        assert_eq!(class_c(&p), None);
        p.g.raised[1] = false;
        let mut r = *p.players.raise();
        r.held[1] = true;
        r.slot[1] = crate::board::TEAM_SLOTS as crate::board::Slot + 11;
        p.players.set_raise(r);
        assert_eq!(class_c(&p), None);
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
            &[SkillId::BloodLust, SkillId::ThrowTeamMate],
            &[SkillId::BloodLust, SkillId::KickTeamMate],
            &[SkillId::StrongPassingGame, SkillId::HailMaryPass],
            &[SkillId::TwoForOne],
            &[SkillId::GhostlyFlames],
            &[SkillId::ThenIStartedBlastin],
            &[SkillId::IllCarryYou],
            &[SkillId::ConsummateProfessional],
            &[SkillId::FuriousOutburst, SkillId::ToxinConnoisseur],
            &[SkillId::FuriousOutburst, SkillId::MasterAssassin],
            &[SkillId::ToxinConnoisseur, SkillId::MasterAssassin],
            &[SkillId::OldPro],
            &[SkillId::SavageMauling],
            &[SkillId::ASneakyPair, SkillId::ToxinConnoisseur],
            &[SkillId::ASneakyPair, SkillId::MasterAssassin],
        ] {
            assert!(one(gate).is_some(), "{gate:?}");
        }
        // (m37 round 7) Bombardier with Hail Mary Pass (a goblin Bombardier's advance) and Ball and
        // Chain with Right Stuff are fielded.
        for fine in [&[SkillId::Bombardier, SkillId::HailMaryPass][..], &[SkillId::BallAndChain, SkillId::RightStuff], &[SkillId::Bombardier][..], &[SkillId::BloodLust], &[SkillId::ThrowTeamMate], &[SkillId::FuriousOutburst], &[SkillId::LoneFouler], &[SkillId::ASneakyPair, SkillId::Stab]] {
            assert_eq!(one(fine), None, "{fine:?}");
        }
        // (m37 round 6) Old Pro and Savage Mauling on a star: fielded (Helmut Wulf, Wilhelm
        // Chaney); with Stab or Ball and Chain not.
        let star = |skills: &[SkillId]| {
            let mut p = pos.clone();
            let mut set = crate::state::SkillSet::EMPTY;
            for k in skills {
                set.insert(*k);
            }
            p.players[3].set_skills(set);
            p.players[3].star = true;
            class_c(&p)
        };
        assert_eq!(star(&[SkillId::OldPro, SkillId::Chainsaw]), None);
        assert_eq!(star(&[SkillId::SavageMauling, SkillId::Claw]), None);
        assert_eq!(star(&[SkillId::MasterAssassin, SkillId::Stab]), None);
        assert_eq!(star(&[SkillId::QuickBite]), None);
        assert_eq!(star(&[SkillId::HalflingLuck]), None);
        assert!(star(&[SkillId::OldPro, SkillId::Stab]).is_some());
        assert!(star(&[SkillId::SavageMauling, SkillId::BallAndChain]).is_some());
        assert!(star(&[SkillId::OldPro, SkillId::ProjectileVomit]).is_some());
        assert!(star(&[SkillId::Ram, SkillId::AnimalSavagery]).is_some());
        assert!(star(&[SkillId::QuickBite, SkillId::DirtyPlayer]).is_some());
        // ... and on a non-star.
        for gate in [&[SkillId::MasterAssassin][..], &[SkillId::QuickBite], &[SkillId::HalflingLuck], &[SkillId::ThinkingMansTroll]] {
            assert!(one(gate).is_some(), "{gate:?}");
        }
    }
}
