//! F12.27 (P1): the static tables of the standalone start, written from the existing engine's
//! own loader and factories (no source parsing): `fast-bench --gen-data25` writes
//! `ffb-fast-start/src/data25.rs`; the test below fails when that file is out of date.
//!
//! - the bb2025 rosters (`bb2025_rosters()`) with their positions (infamous staff last), each
//!   position's player as a team file makes him (`Player::from_position`, then
//!   `apply_player_modifiers_from_behaviours`) and as a raise makes him (`from_position` alone),
//!   read as `convert::player_data` reads a player, the keywords left as names (`Kw`);
//! - the raise positions of each roster (`InjuryMechanic::raise_positions`, the engine's order);
//! - per position the pre-game's view (`convert::hires_of`, `convert::trainable`): the hire
//!   candidate (a mercenary with his type and Loner), the riotous rookie, and the Intensive
//!   Training counts of the team's player, the candidate and the rookie;
//! - the synthetic lineman of `harness_api::make_team("lineman", ..)`;
//! - every game option with its kind and factory default (`GameOptionFactory`), the names of
//!   the option ids, the CHAINSAW_TURNOVER values, the cost options of
//!   `minimum_inducement_cost`, the parity harness's base options;
//! - the cost options of each inducement type and which rosters take the reduced one
//!   (`convert::inducement_costs`);
//! - the switches of the default server revision the start reads.

use ffb_model::enums::{Keyword, PlayerType, Rules, SkillId};
use ffb_model::model::player::Player;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::server_revision::{sw, ServerRevision};
use std::fmt::Write as _;

fn newest_keyword(name: &str) -> Keyword {
    Keyword::for_name_at(name, ServerRevision::newest())
}

fn kw(name: &str) -> String {
    match newest_keyword(name) {
        Keyword::CUSTOM(c) => format!("Kw::Custom({:?})", c.key()),
        k => match ffb_fast::state::keyword::NAMES.iter().position(|n| *n == k.get_name()) {
            Some(i) => format!("Kw::Off({i})"),
            None => "Kw::NoName".to_string(),
        },
    }
}

fn kw_list(names: &[String]) -> String {
    let parts: Vec<String> = names.iter().map(|n| kw(n)).collect();
    format!("&[{}]", parts.join(", "))
}

/// A player as the `Proto` literal (`convert::player_data` without the match's keyword numbers).
pub fn proto(p: &Player) -> String {
    assert!(p.temporary_properties.is_empty() && p.temporary_skills.is_empty(), "{}: temporary skills", p.id);
    assert!(crate::convert::tracked_enhancements(p).is_empty(), "{}: a tracked enhancement", p.id);
    let mut skills = ffb_fast::state::SkillSet::EMPTY;
    for s in p.all_skill_ids() {
        skills.insert(ffb_fast::enums::SkillId::from_u8(s as u8));
    }
    let keywords: Vec<String> = p.keywords.clone();
    let get_even: Vec<String> = p.keywords.iter().filter(|k| newest_keyword(k).is_can_get_even_with()).cloned().collect();
    let mut hates: Vec<String> = Vec::new();
    if p.has_skill_property_in(Rules::Bb2025, NamedProperties::CAN_REROLL_SINGLE_SKULL) {
        let mut hated: Vec<String> = p.temporary_skill_values(SkillId::Hatred).into_iter().collect();
        hated.extend(p.skill_value_excluding_temporary_ones(SkillId::Hatred));
        for v in hated {
            hates.extend(v.split(';').map(str::to_string));
        }
    }
    let (mut animosity, mut animosity_all, mut parts) = (false, false, Vec::new());
    if let Some(a) = p.skill_id_with_property(NamedProperties::HAS_TO_ROLL_TO_PASS_BALL_ON) {
        animosity = true;
        let mut values: Vec<String> = p.temporary_skill_values(a).into_iter().collect();
        values.push(p.skill_value_excluding_temporary_ones(a).unwrap_or_else(|| "all".to_string()));
        for v in values {
            for part in v.split(';') {
                if newest_keyword(part).get_name().to_lowercase() == "all" {
                    animosity_all = true;
                }
                parts.push(part.to_string());
            }
        }
    }
    let i8v = |v: i32, what: &str| -> i8 { i8::try_from(v).unwrap_or_else(|_| panic!("{}: {what} = {v}", p.id)) };
    format!(
        "Proto {{ stats: [{}, {}, {}, {}, {}], base_agility: {}, base_strength: {}, skills: [{:#x}, {:#x}, {:#x}, {:#x}], \
         lineman: {}, thrall: {}, can_pass: {}, niggling: {}, mighty_blow: {}, blood_lust: {}, weapon_penalty: {}, loner: {}, \
         star: {}, keywords: {}, get_even: {}, hates: {}, animosity: {animosity}, animosity_all: {animosity_all}, animosity_parts: {} }}",
        i8v(p.movement_with_modifiers(), "MA"),
        i8v(p.strength_with_modifiers(), "ST"),
        i8v(p.agility_with_modifiers(), "AG"),
        i8v(p.passing_with_modifiers(), "PA"),
        i8v(p.armour_with_modifiers(), "AV"),
        i8v(p.agility, "base AG"),
        i8v(p.strength, "base ST"),
        skills.0[0],
        skills.0[1],
        skills.0[2],
        skills.0[3],
        p.is_lineman,
        p.is_thrall,
        p.passing != 0,
        i8v(p.niggling_injury_count(), "niggling"),
        i8v(p.get_skill_value_int(SkillId::MightyBlow, 1), "Mighty Blow"),
        i8v(p.get_skill_value_int(SkillId::BloodLust, 2), "Blood Lust"),
        i8v(p.get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE), "secret weapon"),
        i8v(p.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL), "Loner"),
        p.player_type == PlayerType::Star,
        kw_list(&keywords),
        kw_list(&get_even),
        kw_list(&hates),
        kw_list(&parts),
    )
}

/// The cost options of `minimum_inducement_cost` (bb2025 `actual_cost_ids`), without and with
/// the special rule Bribery and Corruption.
fn min_cost_ids(bribery: bool) -> Vec<&'static str> {
    use ffb_model::option::game_option_id::*;
    let bribes = if bribery { INDUCEMENT_BRIBES_REDUCED_COST } else { INDUCEMENT_BRIBES_COST };
    let biased_ref = if bribery { INDUCEMENT_BIASED_REF_REDUCED_COST } else { INDUCEMENT_BIASED_REF_COST };
    vec![
        INDUCEMENT_EXTRA_TRAINING_COST,
        INDUCEMENT_APOS_COST,
        INDUCEMENT_WIZARDS_COST,
        INDUCEMENT_MASCOT_COST,
        INDUCEMENT_PRAYERS_COST,
        INDUCEMENT_PART_TIME_COACH_COST,
        INDUCEMENT_TEMP_CHEERLEADER_COST,
        INDUCEMENT_WEATHER_MAGE_COST,
        INDUCEMENT_KEGS_COST,
        bribes,
        INDUCEMENT_MORTUARY_ASSISTANTS_COST,
        INDUCEMENT_DUMMY,
        INDUCEMENT_PLAGUE_DOCTORS_COST,
        INDUCEMENT_RIOTOUS_ROOKIES_COST,
        INDUCEMENT_DUMMY,
        INDUCEMENT_CHEFS_COST,
        biased_ref,
    ]
}

fn str_list(v: &[&str]) -> String {
    let parts: Vec<String> = v.iter().map(|s| format!("{s:?}")).collect();
    format!("&[{}]", parts.join(", "))
}

pub fn generate() -> String {
    use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
    let rules = Rules::Bb2025;
    let mut s = String::new();
    s.push_str("//! Generated by `fast-bench --gen-data25` (`ffb-fast-bridge/src/start_gen.rs`). Do not edit.\n");
    s.push_str("//! The bb2025 rosters, positions, options and defaults of the existing engine (F12.27, P1).\n\n");
    s.push_str("#![allow(clippy::all)]\n\nuse crate::tables::{CostRow, Kw, OptKind, OptionRow, PositionRow, Proto, Reduce, RosterRow};\n\n");

    // Rosters and positions.
    let rosters = ffb_model::data::loader::bb2025_rosters();
    let mut roster_rows = Vec::new();
    let mut position_rows = Vec::new();
    let mut template = ffb_parity::harness_api::make_team("lineman", "home", "bb2025");
    template.players.clear();
    for (ri, rj) in rosters.iter().enumerate() {
        let first = position_rows.len();
        let mut ids: Vec<String> = Vec::new();
        for pos in rj.positions.iter().chain(rj.infamous_staff.iter()) {
            let rp = ffb_model::data::loader::position_json_to_roster_position(pos, &rj.id, rj.undead, rules);
            let mut team = Player::from_position("p", "p", 1, &rp);
            ffb_engine::skill_behaviour::registry::apply_player_modifiers_from_behaviours(&mut team, rules);
            let raise = Player::from_position("raise candidate", "raise candidate", 0, &rp);
            let mvp_never = matches!(rp.player_type, PlayerType::Star | PlayerType::Mercenary | PlayerType::InfamousStaff);
            // `convert::hires_of`: the hire candidate (a mercenary with his type and Loner) and
            // the riotous rookie of the position.
            use ffb_fast::players::hire;
            let hire_kind = match rp.player_type {
                PlayerType::Star => hire::STAR,
                PlayerType::InfamousStaff => hire::STAFF,
                PlayerType::Irregular => 0,
                _ => hire::MERCENARY,
            };
            let mut cand = Player::from_position("hire candidate", rp.name.clone(), 0, &rp);
            if hire_kind == hire::MERCENARY {
                cand.player_type = PlayerType::Mercenary;
                cand.add_skill(SkillId::Loner);
            }
            let mut rookie = Player::from_position("rookie", "rookie", 0, &rp);
            rookie.player_type = PlayerType::RiotousRookie;
            rookie.add_skill(SkillId::Loner);
            rookie.player_status = ffb_model::model::player_status::PlayerStatus::JOURNEYMAN;
            let team_kind = match rp.player_type {
                PlayerType::Star => hire::STAR,
                PlayerType::InfamousStaff => hire::STAFF,
                _ => 0,
            };
            position_rows.push(format!(
                "    PositionRow {{ id: {:?}, name: {:?}, roster: {ri}, mvp_never: {mvp_never}, quantity: {}, cost: {}, team: {}, raise: {}, \
                 team_kind: {team_kind}, team_trainable: {}, hire_kind: {hire_kind}, hire: {}, hire_trainable: {}, rookie: {}, rookie_trainable: {} }},\n",
                rp.id,
                rp.name,
                rp.quantity,
                rp.cost,
                proto(&team),
                proto(&raise),
                crate::convert::trainable(&team),
                proto(&cand),
                crate::convert::trainable(&cand),
                proto(&rookie),
                crate::convert::trainable(&rookie),
            ));
            ids.push(rp.id.clone());
        }
        let mut team = template.clone();
        team.roster_id = rj.id.clone();
        team.roster = None;
        let raise: Vec<String> = ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new()
            .raise_positions(&team, rules)
            .iter()
            .map(|p| (first + ids.iter().position(|i| *i == p.id).expect("a raise position of the roster")).to_string())
            .collect();
        let rules_text: Vec<&str> = rj.special_rules.iter().map(String::as_str).collect();
        roster_rows.push(format!(
            "    RosterRow {{ id: {:?}, name: {:?}, undead: {}, apothecary: {}, necromancer: {}, vampire_lord: {}, special_rules: {}, first: {first}, count: {}, positions: {}, raise: &[{}] }},\n",
            rj.id,
            rj.name,
            rj.undead,
            rj.apothecary,
            rj.has_necromancer(),
            rj.has_vampire_lord(),
            str_list(&rules_text),
            ids.len(),
            rj.positions.len(),
            raise.join(", ")
        ));
    }
    writeln!(s, "/// The bb2025 rosters, in the loader's order.\npub const ROSTERS: [RosterRow; {}] = [", roster_rows.len()).unwrap();
    s.extend(roster_rows);
    s.push_str("];\n\n");
    writeln!(s, "/// Every position of every roster, by roster, the infamous staff last.\npub const POSITIONS: [PositionRow; {}] = [", position_rows.len()).unwrap();
    s.extend(position_rows);
    s.push_str("];\n\n");

    // The synthetic lineman.
    let lineman = ffb_parity::harness_api::make_team("lineman", "home", "bb2025");
    writeln!(s, "/// The player of the synthetic lineman team (`make_lineman_team`).\npub const LINEMAN: Proto = {};", proto(&lineman.players[0])).unwrap();
    writeln!(s, "/// His Intensive Training count (`convert::trainable`).\npub const LINEMAN_TRAINABLE: u8 = {};\n", crate::convert::trainable(&lineman.players[0])).unwrap();

    // Options.
    let factory = ffb_model::factory::game_option_factory::GameOptionFactory::new();
    let mut opt_rows = Vec::new();
    let mut id_consts = String::new();
    for id in ffb_model::option::game_option_id::GameOptionId::values() {
        let name = id.get_name();
        writeln!(id_consts, "    pub const {id:?}: &str = {name:?};").unwrap();
        if ffb_model::option::game_option_id::GameOptionId::for_name(name) != Some(*id) {
            continue;
        }
        let fresh = factory.create_game_option(*id).expect("a factory option");
        let default = fresh.get_value_as_string();
        let mut probe = factory.create_game_option(*id).expect("a factory option");
        probe.set_value("1");
        let kind = if probe.get_value_as_string() == "true" {
            "Bool"
        } else {
            probe.set_value("x");
            if probe.get_value_as_string() == "0" {
                "Int"
            } else {
                "Text"
            }
        };
        opt_rows.push(format!("    OptionRow {{ name: {name:?}, kind: OptKind::{kind}, default: {default:?} }},\n"));
    }
    writeln!(s, "/// Every game option with its kind and factory default.\npub const OPTIONS: [OptionRow; {}] = [", opt_rows.len()).unwrap();
    s.extend(opt_rows);
    s.push_str("];\n\n");
    s.push_str("/// The names of the option ids (`GameOptionId::get_name`).\n#[allow(dead_code)]\npub mod id {\n");
    s.push_str(&id_consts);
    s.push_str("}\n\n");
    {
        use ffb_model::option::game_option_string as text;
        writeln!(s, "/// The CHAINSAW_TURNOVER values.\npub const CHAINSAW_TURNOVER_KICKBACK: &str = {:?};", text::CHAINSAW_TURNOVER_KICKBACK).unwrap();
        writeln!(s, "pub const CHAINSAW_TURNOVER_NEVER: &str = {:?};", text::CHAINSAW_TURNOVER_NEVER).unwrap();
        writeln!(s, "pub const CHAINSAW_TURNOVER_ALL_AV_BREAKS: &str = {:?};\n", text::CHAINSAW_TURNOVER_ALL_AV_BREAKS).unwrap();
    }
    writeln!(s, "/// The cost options of `minimum_inducement_cost` (bb2025).\npub const MIN_COST_IDS: &[&str] = {};", str_list(&min_cost_ids(false))).unwrap();
    writeln!(s, "/// The same for a team with Bribery and Corruption.\npub const MIN_COST_IDS_BRIBERY: &[&str] = {};\n", str_list(&min_cost_ids(true))).unwrap();
    // The inducement costs (`convert::inducement_costs`): per `ity::NAMES` type its cost options
    // and which teams take the reduced one.
    {
        use ffb_model::inducement::inducement_collection::InducementTypeRule as R;
        let types = {
            let _loading = ffb_model::model::server_revision::LoadingRevision::set(ServerRevision::default());
            ffb_model::factory::inducement_type_factory::all_types_in(rules)
        };
        let mut rows = Vec::new();
        let mut roster_masks = vec![0u32; rosters.len()];
        for (k, name) in ffb_fast::state::ity::NAMES.iter().enumerate() {
            let Some(t) = types.iter().find(|t| t.id == *name) else {
                rows.push(format!("    CostRow {{ name: {name:?}, held: false, cost_id: None, reduced_cost_id: None, reduce: Reduce::Never }},\n"));
                continue;
            };
            let reduce = match t.rule {
                R::ReducedForBriberyAndCorruption => "Bribery",
                R::ReducedForMasterChefKeyword | R::ReducedForRosterNames(_) => "Roster",
                _ => "Never",
            };
            if reduce == "Roster" {
                for (ri, rj) in rosters.iter().enumerate() {
                    let mut team = template.clone();
                    team.roster_id = rj.id.clone();
                    team.roster = Some(Box::new(ffb_model::data::loader::roster_json_to_roster(rj, rules)));
                    team.special_rules.clear();
                    if t.actual_cost_id(&team) != t.cost_id {
                        roster_masks[ri] |= 1 << k;
                    }
                }
            }
            rows.push(format!(
                "    CostRow {{ name: {name:?}, held: true, cost_id: {:?}, reduced_cost_id: {:?}, reduce: Reduce::{reduce} }},\n",
                t.cost_id, t.reduced_cost_id
            ));
        }
        writeln!(s, "/// The inducement types of `ffb_fast::state::ity::NAMES`, in that order, with their cost options.\npub const INDUCEMENT_COSTS: [CostRow; {}] = [", rows.len()).unwrap();
        s.extend(rows);
        s.push_str("];\n");
        let masks: Vec<String> = roster_masks.iter().map(|m| format!("{m:#x}")).collect();
        writeln!(s, "/// Per roster of `ROSTERS`, the `INDUCEMENT_COSTS` types (bit = index) with `Reduce::Roster`\n/// whose reduced cost the roster takes.\npub const INDUCEMENT_ROSTER_REDUCED: [u32; {}] = [{}];\n", masks.len(), masks.join(", ")).unwrap();
    }
    let base: Vec<String> =
        ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.iter().map(|(k, v)| format!("({k:?}, {v:?})")).collect();
    writeln!(
        s,
        "/// The options every game of the parity harness and of the bridge is built with\n/// (`harness_api::BASELINE_SETUP_OPTIONS`), before a job's own.\npub const BASELINE_OPTIONS: &[(&str, &str)] = &[{}];\n",
        base.join(", ")
    )
    .unwrap();

    // Server revision switches of `Game::new`.
    let rev = ServerRevision::default();
    writeln!(s, "/// The switches of the default server revision (`Game::new`) the start reads.").unwrap();
    writeln!(s, "pub const GRAB_BLITZ_DEFAULT_ON: bool = {};", rev.is_on(sw::GRAB_BLITZ_DEFAULT_ON)).unwrap();
    writeln!(s, "pub const PRAYER_COST_ZERO_SKIPS: bool = {};", rev.is_on(sw::PRAYER_COST_ZERO_SKIPS)).unwrap();
    writeln!(s, "pub const PLAGUE_RIDDEN_BLOCK_ONLY: bool = {};", rev.is_on(sw::PLAGUE_RIDDEN_BLOCK_ONLY)).unwrap();
    writeln!(s, "pub const PRAYER_BLESSING_OF_NUFFLE: bool = {};", rev.is_on(sw::PRAYER_BLESSING_OF_NUFFLE)).unwrap();
    writeln!(s, "pub const PRAYER_ROLL_NOT_HARD_CODED: bool = {};", rev.is_on(sw::PRAYER_ROLL_NOT_HARD_CODED)).unwrap();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checked_in_table_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ffb-fast-start/src/data25.rs");
        let on_disk = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        assert!(on_disk == generate(), "run `fast-bench --gen-data25`");
    }
}
