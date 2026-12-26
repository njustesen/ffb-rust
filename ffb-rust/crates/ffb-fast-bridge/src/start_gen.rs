//! F12.27 (P1): the static tables of the standalone start, written from the existing engine's
//! own loader and factories (no source parsing): `fast-bench --gen-data25` writes
//! `ffb-fast-start/src/data25.rs`; the test below fails when that file is out of date.
//!
//! - the bb2025 rosters (`bb2025_rosters()`) with their positions (infamous staff last), each
//!   position's player as a team file makes him (`Player::from_position`, then
//!   `apply_player_modifiers_from_behaviours`) and as a raise makes him (`from_position` alone),
//!   read as `convert::player_data` reads a player, the keywords left as names (`Kw`);
//! - the raise positions of each roster (`InjuryMechanic::raise_positions`, the engine's order);
//! - the synthetic lineman of `harness_api::make_team("lineman", ..)`;
//! - every game option with its kind and factory default (`GameOptionFactory`), the names of
//!   the option ids, the CHAINSAW_TURNOVER values, the cost options of
//!   `minimum_inducement_cost`, the parity harness's base options;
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
    let start: Vec<String> = p
        .starting_skills
        .iter()
        .map(|e| format!("({}, {:?})", e.skill_id as u8, e.value.as_deref()))
        .collect();
    let start = format!("&[{}]", start.join(", "));
    format!(
        "Proto {{ stats: [{}, {}, {}, {}, {}], base_agility: {}, base_strength: {}, skills: [{:#x}, {:#x}, {:#x}, {:#x}], \
         lineman: {}, thrall: {}, can_pass: {}, niggling: {}, mighty_blow: {}, blood_lust: {}, weapon_penalty: {}, loner: {}, \
         keywords: {}, get_even: {}, hates: {}, animosity: {animosity}, animosity_all: {animosity_all}, animosity_parts: {}, start: {start} }}",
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

/// The skills (`SKILLS`, by discriminant), the names `SkillId::from_class_name` resolves
/// (`SKILL_KEYS` and the two lists before it), each skill's player modifier checked against
/// `game_start::raise_stat` on every position.
fn skill_section(s: &mut String, rosters: &[ffb_model::data::roster_json::RosterJson]) {
    use crate::enum_maps::SKILL_IDS;
    use ffb_fast_start::tables::skill_flag as f;
    use ffb_model::model::property::named_properties::NamedProperties as NP;
    use ffb_model::model::skill_def::SkillWithValue;
    let rules = Rules::Bb2025;
    let mut probes: Vec<Player> = Vec::new();
    for rj in rosters {
        for pos in rj.positions.iter().chain(rj.infamous_staff.iter()) {
            let rp = ffb_model::data::loader::position_json_to_roster_position(pos, &rj.id, rj.undead, rules);
            probes.push(Player::from_position("p", "p", 1, &rp));
        }
    }
    let stats = |p: &Player| [p.movement, p.strength, p.agility, p.passing, p.armour];
    let mut rows = Vec::new();
    for (i, (e, _)) in SKILL_IDS.iter().enumerate() {
        assert_eq!(*e as usize, i, "SKILL_IDS is in discriminant order");
        let mut flags = 0u8;
        let props = e.properties();
        if props.contains(&NP::GETS_SENT_OFF_AT_END_OF_DRIVE) {
            flags |= f::SENT_OFF;
        }
        if props.contains(&NP::HAS_TO_ROLL_TO_USE_TEAM_REROLL) {
            flags |= f::LONER;
        }
        if props.contains(&NP::HAS_TO_ROLL_TO_PASS_BALL_ON) {
            flags |= f::PASS_BALL_ON;
        }
        if e.properties_for(rules).contains(&NP::CAN_REROLL_SINGLE_SKULL) {
            flags |= f::SINGLE_SKULL;
        }
        // `Player::get_skill_int_value`'s ROLL evaluators.
        if matches!(e, SkillId::Loner | SkillId::SecretWeapon | SkillId::HypnoticGaze | SkillId::BloodLust) {
            flags |= f::ROLL;
        }
        // The stat the skill's player modifier changes, found on the probes, then held to
        // `raise_stat` on every probe.
        let mut stat = 0u8;
        let mut results = Vec::new();
        for p in &probes {
            if p.all_skill_ids().any(|x| x == *e) {
                continue;
            }
            let mut q = p.clone();
            q.extra_skills.push(SkillWithValue { skill_id: *e, value: None });
            ffb_engine::skill_behaviour::registry::apply_player_modifiers_from_behaviours(&mut q, rules);
            let (a, b) = (stats(p), stats(&q));
            for k in 0..5 {
                if a[k] != b[k] {
                    let st = k as u8 + 1;
                    assert!(stat == 0 || stat == st, "{e:?} changes two stats");
                    stat = st;
                }
            }
            results.push((a, b));
        }
        for (a, b) in results {
            let base: [i8; 5] = a.map(|v| v as i8);
            let got = ffb_fast_start::game_start::raise_stat(stat, base, base);
            assert_eq!(got, b.map(|v| v as i8), "{e:?}: the player modifier is not `raise_stat`");
        }
        flags |= stat << f::STAT_SHIFT;
        let default = i8::try_from(e.default_skill_value()).expect("a small default");
        rows.push(format!("    SkillRow {{ flags: {flags:#x}, default: {default} }}, // {e:?}\n"));
    }
    writeln!(s, "/// What the start reads of each skill, by `SkillId` discriminant.\npub const SKILLS: [SkillRow; {}] = [", rows.len()).unwrap();
    s.extend(rows);
    s.push_str("];\n\n");
    // Names: the two names told apart by case, the stat increases' "+XX", then the normalised
    // names (alphanumerics, lower case) of each skill's variant and bb2025 name.
    let exact: Vec<String> = ["SideStep", "Sidestep"]
        .iter()
        .map(|n| format!("({n:?}, {})", SkillId::from_class_name(n).expect("resolves") as u8))
        .collect();
    let plus: Vec<String> = ["+MA", "+ST", "+AG", "+PA", "+AV"]
        .iter()
        .map(|n| format!("({n:?}, {})", SkillId::from_class_name(n).expect("resolves") as u8))
        .collect();
    let norm = |x: &str| x.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    // The candidate names: each skill's variant and its name in every edition, with and without
    // a plural 's', and every skill name of the rosters of every edition and of the data files
    // (team files, squads, star catalogue). Each that `from_class_name` resolves is a key.
    let mut cands: Vec<String> = Vec::new();
    for (e, _) in SKILL_IDS.iter() {
        let mut names = vec![format!("{e:?}")];
        for r in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            names.push(e.category_and_name_for(r).1.to_string());
        }
        for n in names {
            cands.push(format!("{n}s"));
            cands.extend(n.strip_suffix('s').map(str::to_string));
            cands.push(n);
        }
    }
    for rs in [ffb_model::data::loader::bb2016_rosters(), ffb_model::data::loader::bb2020_rosters(), ffb_model::data::loader::bb2025_rosters()] {
        for rj in &rs {
            for pos in rj.positions.iter().chain(rj.infamous_staff.iter()) {
                cands.extend(pos.skills.iter().map(|e| e.name().to_string()));
            }
        }
    }
    for d in ["data/teams", "data/teams_skills", "data/teams_stats", "data/star_players"] {
        skill_names_under(&crate::jobs::root().join(d), &mut cands);
    }
    let mut keys: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    for cand in &cands {
        let k = norm(cand);
        if let Some(e) = SkillId::from_class_name(&k) {
            let old = keys.insert(k.clone(), e as u8);
            assert!(old.is_none() || old == Some(e as u8), "{k}: two skills");
        }
    }
    let keys: Vec<String> = keys.iter().map(|(k, v)| format!("({k:?}, {v})")).collect();
    writeln!(s, "/// `SkillId::from_class_name`: the names told apart by case.\npub const SKILL_EXACT: &[(&str, u8)] = &[{}];", exact.join(", ")).unwrap();
    writeln!(s, "/// The stat increases' names, any case.\npub const SKILL_PLUS: &[(&str, u8)] = &[{}];", plus.join(", ")).unwrap();
    writeln!(s, "/// Normalised names (alphanumerics, lower case), sorted.\npub const SKILL_KEYS: &[(&str, u8)] = &[{}];\n", keys.join(", ")).unwrap();
}

/// Every skill name (`"skills"` entries: a name or `{name, value}`) of the JSON files under
/// `dir`, sorted directory walk.
pub fn skill_names_under(dir: &std::path::Path, out: &mut Vec<String>) {
    fn collect(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(o) => {
                for (k, x) in o {
                    if k == "skills" {
                        for s in x.as_array().into_iter().flatten() {
                            match s {
                                serde_json::Value::String(n) => out.push(n.clone()),
                                serde_json::Value::Object(o) => out.extend(o.get("name").and_then(|n| n.as_str()).map(str::to_string)),
                                _ => {}
                            }
                        }
                    } else {
                        collect(x, out);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
            _ => {}
        }
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            skill_names_under(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&p).unwrap_or_default()) {
                collect(&v, out);
            }
        }
    }
}

/// The hireable stars of `data/star_players/bb2025.json`, as `stars::apply_star` adds them.
fn star_section(s: &mut String) {
    let path = crate::jobs::root().join("data/star_players/bb2025.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("the star catalogue")).expect("json");
    let rules = Rules::Bb2025;
    let (mut stars, mut players) = (Vec::new(), Vec::new());
    for star in v["stars"].as_array().expect("stars") {
        let first = players.len();
        for sp in star["players"].as_array().expect("players") {
            let pos: ffb_model::data::roster_json::PositionJson = serde_json::from_value(sp["position"].clone()).expect("a position");
            // (The roster id goes to `race` only, which the player table does not read.)
            let rp = ffb_model::data::loader::position_json_to_roster_position(&pos, "star", false, rules);
            let p = Player::from_position("p", "p", 1, &rp);
            let mvp_never = matches!(rp.player_type, PlayerType::Star | PlayerType::Mercenary | PlayerType::InfamousStaff);
            players.push(format!(
                "    StarPlayerRow {{ id: {:?}, cost: {}, mvp_never: {mvp_never}, proto: {} }},\n",
                rp.id,
                pos.cost,
                proto(&p)
            ));
        }
        let eligible: Vec<&str> = star["eligible"].as_array().expect("eligible").iter().map(|e| e.as_str().expect("a squad")).collect();
        stars.push(format!(
            "    StarRow {{ id: {:?}, eligible: {}, first: {first}, count: {} }},\n",
            star["id"].as_str().expect("an id"),
            str_list(&eligible),
            players.len() - first
        ));
    }
    writeln!(s, "/// The bb2025 star catalogue (`data/star_players/bb2025.json`).\npub const STARS: [StarRow; {}] = [", stars.len()).unwrap();
    s.extend(stars);
    s.push_str("];\n\n");
    writeln!(s, "/// The players of the stars.\npub const STAR_PLAYERS: [StarPlayerRow; {}] = [", players.len()).unwrap();
    s.extend(players);
    s.push_str("];\n\n");
}

pub fn generate() -> String {
    use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
    let rules = Rules::Bb2025;
    let mut s = String::new();
    s.push_str("//! Generated by `fast-bench --gen-data25` (`ffb-fast-bridge/src/start_gen.rs`). Do not edit.\n");
    s.push_str("//! The bb2025 rosters, positions, options and defaults of the existing engine (F12.27, P1).\n\n");
    s.push_str("#![allow(clippy::all)]\n\nuse crate::tables::{Kw, OptKind, OptionRow, PositionRow, Proto, RosterRow, SkillRow, StarPlayerRow, StarRow};\n\n");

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
            // No position starts with a skill whose player modifier changes the player: the
            // advancements' modifiers (`game_start::with_advancements`) then run on the
            // position's own stats, as the engine's do, and a drafted team's player
            // (`make_team_from_roster`: no modifiers) is the team file's.
            assert_eq!(proto(&team), proto(&raise), "{}: a starting skill with a player modifier", rp.id);
            position_rows.push(format!(
                "    PositionRow {{ id: {:?}, roster: {ri}, mvp_never: {mvp_never}, quantity: {}, cost: {}, json_type: {:?}, team: {}, raise: {} }},\n",
                rp.id,
                rp.quantity,
                rp.cost,
                pos.player_type,
                proto(&team),
                proto(&raise)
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
    writeln!(s, "/// The player of the synthetic lineman team (`make_lineman_team`).\npub const LINEMAN: Proto = {};\n", proto(&lineman.players[0])).unwrap();
    skill_section(&mut s, &rosters);
    star_section(&mut s);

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
