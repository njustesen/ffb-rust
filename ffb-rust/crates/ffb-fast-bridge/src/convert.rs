//! Engine → fast: the existing engine's `Game` as a fast-core `Position` (F3.7, F3.8).
//!
//! The same function serves two purposes. It is how the fast engine enters a game at a
//! decision, and it is the canonical form of the comparison: at every decision the oracle's
//! `Game` is converted and compared with the fast engine's own `Position`, field by field.
//!
//! A game state the fast core cannot hold yet is an `Err` naming what it met; the runner then
//! does not enter (or drops out), it never guesses.

use ffb_fast::board::{Board, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use ffb_fast::enums as fe;
use ffb_fast::geom::Coord;
use ffb_fast::pstate::PState;
use ffb_fast::props::{PropSet, PROP_KEYS};
use ffb_fast::players::{Players, Table, TableX};
use ffb_fast::state::{ap, ind, opt, td, ts, Acting, MoveSq, MoveSquares, PlayerData, Position, Scalars, SkillSet, TargetSel, TurnData};
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;

/// Slot ↔ player id for one game: home players in `team_home.players` order from slot 0, away
/// players in `team_away.players` order from slot 32 (§4.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotMap {
    /// Per slot the player id; empty for an unused slot.
    pub ids: Vec<String>,
    /// The id of the home team and of the away team.
    pub teams: [String; 2],
    /// The custom keywords of the players of the two teams, as Java's `key(name)` (trimmed,
    /// lower case), in that order (`Keyword.compareTo` of two custom keywords) and without
    /// repeats. A custom keyword is `keyword::OFFICIAL` + its place here in the fast core.
    pub customs: Vec<String>,
    /// Per team (home, away) the ids of its raise positions (`InjuryMechanic::raise_positions`,
    /// the engine's order): the candidates of `Raise` are these, and `Action::PositionSelection`
    /// names one of them.
    pub raise: [Vec<String>; 2],
}

/// `InjuryMechanic::raise_positions` (bb2025) of a team: the Lineman-keyword positions of its
/// roster in the engine's order.
pub fn raise_positions(game: &Game, home: bool) -> Vec<ffb_model::model::roster_position::RosterPosition> {
    use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
    let team = if home { &game.team_home } else { &game.team_away };
    ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new().raise_positions(team, game.rules)
}

impl SlotMap {
    pub fn of(game: &Game) -> Result<SlotMap, String> {
        let mut ids = vec![String::new(); SLOTS];
        let mut customs: Vec<String> = Vec::new();
        for (base, team) in [(0, &game.team_home), (TEAM_SLOTS, &game.team_away)] {
            if team.players.len() > TEAM_SLOTS {
                return Err(format!("team {} has {} players, above {TEAM_SLOTS} slots", team.id, team.players.len()));
            }
            for (i, p) in team.players.iter().enumerate() {
                ids[base + i] = p.id.clone();
                for k in &p.keywords {
                    if let ffb_model::enums::Keyword::CUSTOM(c) = newest_keyword(k) {
                        customs.push(c.key().to_string());
                    }
                }
            }
        }
        // (m37 r14) The raise positions' custom keywords: a raise to a position whose custom
        // keyword no player carries is held (`raise_of` finds it here).
        let positions = [true, false].map(|home| raise_positions(game, home));
        // (m37 r14) And the hire candidates' (`hires_of`: the roster's positions but IRREGULAR):
        // a star whose custom keyword no player carries is hireable.
        let rosters = [&game.team_home, &game.team_away].map(|t| ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, t));
        let hires = rosters.iter().flatten().flat_map(|r| r.positions.iter()).filter(|p| p.player_type != ffb_model::enums::PlayerType::Irregular);
        for p in positions.iter().flatten().chain(hires) {
            for k in &p.keywords {
                if let ffb_model::enums::Keyword::CUSTOM(c) = newest_keyword(k) {
                    customs.push(c.key().to_string());
                }
            }
        }
        customs.sort();
        customs.dedup();
        let raise = positions.map(|ps| ps.into_iter().map(|p| p.id).collect());
        Ok(SlotMap { ids, teams: [game.team_home.id.clone(), game.team_away.id.clone()], customs, raise })
    }

    /// A keyword as the fast core holds it: the place of an official keyword in
    /// `keyword::NAMES` (`Keyword::sort_key`), `keyword::OFFICIAL` + its place in `customs` for
    /// a custom keyword of the match. `None`: a custom keyword no player of the match has, or
    /// one beyond `keyword::CUSTOMS`.
    pub fn keyword(&self, name: &str) -> Option<u8> {
        use ffb_fast::state::keyword;
        match newest_keyword(name) {
            ffb_model::enums::Keyword::CUSTOM(c) => {
                let i = self.customs.iter().position(|k| k == c.key())?;
                (i < keyword::CUSTOMS).then_some((keyword::OFFICIAL + i) as u8)
            }
            k => keyword::NAMES.iter().position(|n| *n == k.get_name()).map(|i| i as u8),
        }
    }

    /// Whether the map is still the game's: every player of the two team lists has the slot of
    /// his place in the list, and no slot holds anybody else. The engine adds a player in a
    /// game (a raised player: `raise_player` pushes him at the end of his team's list), which
    /// leaves the slots of the others as they are; the map is then built again.
    pub fn covers(&self, game: &Game) -> bool {
        [(0, &game.team_home), (TEAM_SLOTS, &game.team_away)].into_iter().all(|(base, team)| {
            let n = team.players.len();
            n <= TEAM_SLOTS
                && (n == TEAM_SLOTS || self.ids[base + n].is_empty())
                && (n == 0 || self.ids[base + n - 1] == team.players[n - 1].id)
        })
    }

    /// A team id as the fast core holds a team: 1 for the home team, 0 for the away team.
    pub fn home_team(&self, id: &str) -> Option<i16> {
        if id == self.teams[0] {
            Some(1)
        } else if id == self.teams[1] {
            Some(0)
        } else {
            None
        }
    }

    pub fn slot(&self, id: &str) -> Option<Slot> {
        self.ids.iter().position(|x| !x.is_empty() && x == id).map(|s| s as Slot)
    }

    pub fn id(&self, s: Slot) -> Option<&str> {
        self.ids.get(s as usize).filter(|x| !x.is_empty()).map(|x| x.as_str())
    }

    /// Per slot the rank of its id in string order (unused slots rank after all players).
    pub fn id_rank(&self) -> [u8; SLOTS] {
        let mut order: Vec<usize> = (0..SLOTS).collect();
        order.sort_by(|&a, &b| {
            (self.ids[a].is_empty(), &self.ids[a], a).cmp(&(self.ids[b].is_empty(), &self.ids[b], b))
        });
        let mut rank = [0u8; SLOTS];
        for (r, &s) in order.iter().enumerate() {
            rank[s] = r as u8;
        }
        rank
    }

    fn opt(&self, id: &Option<String>, what: &str) -> Result<Slot, String> {
        match id {
            None => Ok(NO_SLOT),
            Some(id) => self.slot(id).ok_or_else(|| format!("{what} {id} is not a player of this game")),
        }
    }
}

pub fn coord(c: FieldCoordinate) -> Result<Coord, String> {
    if (-100..=100).contains(&c.x) && (-100..=100).contains(&c.y) {
        Ok(Coord::new(c.x as i8, c.y as i8))
    } else {
        Err(format!("coordinate {c} out of range"))
    }
}

fn opt_coord(c: Option<FieldCoordinate>) -> Result<Coord, String> {
    c.map(coord).unwrap_or(Ok(Coord::NONE))
}

fn small<T: TryFrom<i32>>(v: i32, what: &str) -> Result<T, String> {
    T::try_from(v).map_err(|_| format!("{what} = {v} out of range"))
}

fn turn_data(t: &ffb_model::model::turn_data::TurnData, map: &SlotMap) -> Result<TurnData, String> {
    let mut flags = 0u16;
    for (bit, on) in [
        (td::FIRST_TURN_AFTER_KICKOFF, t.first_turn_after_kickoff),
        (td::TURN_STARTED, t.turn_started),
        (td::BLITZ_USED, t.blitz_used),
        (td::FOUL_USED, t.foul_used),
        (td::REROLL_USED, t.reroll_used),
        (td::HAND_OVER_USED, t.hand_over_used),
        (td::PASS_USED, t.pass_used),
        (td::TTM_USED, t.ttm_used),
        (td::KTM_USED, t.ktm_used),
        (td::BOMB_USED, t.bomb_used),
        (td::SECURE_THE_BALL_USED, t.secure_the_ball_used),
        (td::PUNT_USED, t.punt_used),
        (td::COACH_BANNED, t.coach_banned),
    ] {
        if on {
            flags |= bit;
        }
    }
    let mut acted = 0u32;
    for id in &t.acted_player_ids {
        let s = map.slot(id).ok_or_else(|| format!("acted player {id} is not a player of this game"))?;
        acted |= 1 << (s as usize % TEAM_SLOTS);
    }
    mascot_uses_ok(&t.inducement_set)?;
    let (wizards, rocks) = spell_uses(&t.inducement_set)?;
    let (mortuary_left, plague_regen_left) = regeneration_uses(&t.inducement_set)?;
    let pastries_left = pastries_uses(&t.inducement_set)?;
    Ok(TurnData {
        mortuary_left,
        plague_regen_left,
        pastries_left,
        wizards,
        rocks,
        biased_refs: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::SPOT_FOUL), "biased referees")?,
        turn_nr: small(t.turn_nr, "turn_nr")?,
        rerolls: small(t.rerolls, "rerolls")?,
        single_use_rerolls: small(t.single_use_rerolls, "single_use_rerolls")?,
        rerolls_brilliant_coaching_one_drive: small(t.rerolls_brilliant_coaching_one_drive, "brilliant coaching")?,
        reroll_show_star_one_drive: small(t.reroll_show_star_one_drive, "show star")?,
        rerolls_pump_up_the_crowd_one_drive: small(t.rerolls_pump_up_the_crowd_one_drive, "pump up the crowd")?,
        apothecaries: small(t.apothecaries, "apothecaries")?,
        wandering_apothecaries: small(t.wandering_apothecaries, "wandering apothecaries")?,
        plague_doctors: small(t.plague_doctors, "plague doctors")?,
        leader_state: fe::LeaderState::from_u8(t.leader_state as u8),
        flags,
        acted,
        inducements: inducement_bits(&t.inducement_set),
        blitzing: map.opt(&t.blitzing_player_id, "blitzing player")?,
        chefs: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::STEAL_REROLL), "chefs")?,
        bribes: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::AVOID_BAN), "bribes")?,
        bribes_used: {
            use ffb_model::inducement::usage::Usage;
            let all = t.inducement_set.get_inducements();
            let avoid: Vec<_> = all.iter().filter(|i| i.has_usage(Usage::AVOID_BAN)).collect();
            let odd = avoid.len() > 1
                || avoid.iter().any(|i| i.type_id != "bribes")
                || all.iter().any(|i| i.type_id == "bribes" && !i.has_usage(Usage::AVOID_BAN));
            if odd {
                -1
            } else {
                let uses = avoid.first().map_or(0, |i| i.get_uses());
                if uses < 0 {
                    return Err(format!("bribes used = {uses}"));
                }
                small(uses, "bribes used")?
            }
        },
        argue_bonus: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::ADD_TO_ARGUE_ROLL), "argue bonus")?,
        bribery_left: small(
            t.inducement_set
                .get_inducements()
                .iter()
                .find(|i| i.has_usage(ffb_model::inducement::usage::Usage::REROLL_ARGUE))
                .map_or(0, |i| i.get_uses_left()),
            "bribery and corruption",
        )?,
        add_cheerleaders: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::ADD_CHEERLEADER), "cheerleaders")?,
        add_coaches: small(t.inducement_set.value(ffb_model::inducement::usage::Usage::ADD_COACH), "coaches")?,
        cheering_fans_block_assist: small(t.cheering_fans_block_assist, "cheering fans assist")?,
        ko_recovery_bonus: small(
            t.inducement_set.value(ffb_model::inducement::usage::Usage::KNOCKOUT_RECOVERY)
                + t.inducement_set.value(ffb_model::inducement::usage::Usage::ADD_TO_KO_RECOVERY),
            "knock-out recovery bonus",
        )?,
    })
}

/// The entry refusal of a team with more than one mascot use left: `reroll::named` spends a
/// use by clearing `ind::MASCOT`, which holds only "a use left"; and of a mascot bought more
/// than once, whose uses `start_half` gives back as more than one use left.
fn mascot_uses_ok(set: &ffb_model::model::inducement_set::InducementSet) -> Result<(), String> {
    use ffb_model::inducement::usage::Usage;
    for i in set.get_inducements() {
        if i.has_usage(Usage::CONDITIONAL_REROLL) && i.get_uses_left() > 1 {
            return Err(format!("{} mascot uses left", i.get_uses_left()));
        }
        if i.has_usage(Usage::CONDITIONAL_REROLL) && i.get_value() > 1 {
            return Err(format!("{} mascots bought", i.get_value()));
        }
    }
    Ok(())
}

/// `TurnData::pastries_left`: the uses left of "bretonnianPastries" (0 without one). The entry
/// refusal: an inducement of the usage KNOCKOUT_RESERVE by another name, or a second one
/// (`knockout_reserve_service` would offer it).
fn pastries_uses(set: &ffb_model::model::inducement_set::InducementSet) -> Result<i8, String> {
    use ffb_model::inducement::usage::Usage;
    let mut left = None;
    for i in set.get_inducements() {
        if !i.has_usage(Usage::KNOCKOUT_RESERVE) {
            continue;
        }
        if i.type_id != "bretonnianPastries" || left.is_some() {
            return Err(format!("an inducement {} of the usage KNOCKOUT_RESERVE", i.type_id));
        }
        left = Some(small(i.get_uses_left().max(0), "pastries uses")?);
    }
    Ok(left.unwrap_or(0))
}

/// `TurnData::wizards` and `TurnData::rocks`: the uses left of the inducement "wizard" (-1 for
/// none in the set) and of "throwARock". The entry refusals: an inducement of the usage SPELL,
/// THROW_ROCK or CHANGE_WEATHER by another name (the steps name these types), and more than one
/// Weather Mage use left (`StepWeatherMage` spends a use by clearing `ind::WEATHER`).
fn spell_uses(set: &ffb_model::model::inducement_set::InducementSet) -> Result<(i8, i8), String> {
    use ffb_model::inducement::usage::Usage;
    let (mut wizards, mut rocks) = (-1, 0);
    for i in set.get_inducements() {
        let named = |want: &str, usage: Usage| -> Result<bool, String> {
            if !i.has_usage(usage) {
                return Ok(false);
            }
            if i.type_id != want {
                return Err(format!("an inducement {} of the usage {usage:?}", i.type_id));
            }
            Ok(true)
        };
        if named("wizard", Usage::SPELL)? {
            wizards = small(i.get_uses_left().max(0), "wizard uses")?;
        }
        if named("throwARock", Usage::THROW_ROCK)? {
            rocks = small(i.get_uses_left().max(0), "throw a rock uses")?;
        }
        if named("weatherMage", Usage::CHANGE_WEATHER)? && i.get_uses_left() > 1 {
            return Err(format!("{} weather mage uses left", i.get_uses_left()));
        }
    }
    Ok((wizards, rocks))
}

/// `TurnData::mortuary_left` and `plague_regen_left`: the uses left of "mortuaryAssistant" and
/// "plagueDoctor" (0 without one). The entry refusal: an inducement of the usage REGENERATION
/// by another name (`StepApothecary::regeneration_inducement_type` would offer it).
fn regeneration_uses(set: &ffb_model::model::inducement_set::InducementSet) -> Result<(i8, i8), String> {
    use ffb_model::inducement::usage::Usage;
    let (mut mortuary, mut plague) = (0, 0);
    for i in set.get_inducements() {
        if !i.has_usage(Usage::REGENERATION) {
            continue;
        }
        let left = small(i.get_uses_left().max(0), "regeneration inducement uses")?;
        match i.type_id.as_str() {
            "mortuaryAssistant" => mortuary = left,
            "plagueDoctor" => plague = left,
            other => return Err(format!("an inducement {other} of the usage REGENERATION")),
        }
    }
    Ok((mortuary, plague))
}

/// The `ind::*` bits: what bb2025 `StepInitInducement::find_useable_inducements` reads of the
/// set, whether an inducement of the usage has a use left.
fn inducement_bits(set: &ffb_model::model::inducement_set::InducementSet) -> u8 {
    use ffb_model::inducement::usage::Usage;
    let mut bits = 0;
    for i in set.get_inducements() {
        if i.has_usage(Usage::REROLL_CHEERING_FANS) {
            bits |= ind::REROLL_CHEERING_FANS;
        }
        if i.has_usage(Usage::CONDITIONAL_REROLL) {
            bits |= ind::CONDITIONAL_REROLL;
        }
        if !set.has_uses_left(&i.type_id) {
            continue;
        }
        if i.has_usage(Usage::SPELL) || i.has_usage(Usage::THROW_ROCK) {
            bits |= ind::SPELL_OR_ROCK;
        }
        if i.has_usage(Usage::CHANGE_WEATHER) {
            bits |= ind::WEATHER;
        }
        if i.has_usage(Usage::KNOCKOUT_RESERVE) {
            bits |= ind::KNOCKOUT_RESERVE;
        }
        // `RollMechanic::is_mascot_available` asks `get_uses_left() > 0`, which is
        // `has_uses_left`.
        if i.has_usage(Usage::CONDITIONAL_REROLL) {
            bits |= ind::MASCOT;
        }
        if i.has_usage(Usage::RESETUP_D3_PLAYERS) {
            bits |= ind::RESETUP;
        }
        if i.has_usage(Usage::REGENERATION) {
            bits |= ind::REGENERATION;
        }
    }
    bits
}

fn acting(a: &ActingPlayer, map: &SlotMap) -> Result<Acting, String> {
    if !a.initial_adjacent_partner_ids.is_empty() {
        return Err("acting player has carry partners".into());
    }
    let mut flags = 0u32;
    for (bit, on) in [
        (ap::GOES_FOR_IT, a.goes_for_it),
        (ap::STANDING_UP, a.standing_up),
        (ap::TOOK_SQUARE, a.took_square),
        (ap::JUMPING, a.jumping),
        (ap::JUMPS_WITHOUT_MODIFIERS, a.jumps_without_modifiers),
        (ap::HAS_JUMPED, a.has_jumped),
        (ap::WAS_PRONE, a.was_prone),
        (ap::HAS_FOULED, a.has_fouled),
        (ap::HELD_IN_PLACE, a.held_in_place),
        (ap::HAS_MOVED, a.has_moved),
        (ap::HAS_BLOCKED, a.has_blocked),
        (ap::SUFFERING_BLOOD_LUST, a.suffering_blood_lust),
        (ap::BLOOD_LUST_DISCARDS_MOVE_STACK, a.blood_lust_discards_move_stack),
        (ap::MOVE_STACK_AT_SELECTION, a.move_stack_at_selection),
        (ap::MOVE_AFTER_FOUL, a.move_after_foul),
        (ap::FORGONE, a.forgone),
        (ap::FELL_FROM_RUSH, a.fell_from_rush),
        (ap::HAS_TRIGGERED_EFFECT, a.has_triggered_effect),
        (ap::DODGING, a.dodging),
        (ap::HAS_FED, a.has_fed),
        (ap::HAS_PASSED, a.has_passed),
        (ap::SUFFERING_ANIMOSITY, a.suffering_animosity),
        (ap::MUST_COMPLETE_ACTION, a.must_complete_action),
        (ap::FUMBLEROOSKIE_PENDING, a.fumblerooskie_pending),
        (ap::AWAITING_ACTION_DECLARATION, a.awaiting_action_declaration),
    ] {
        if on {
            flags |= bit;
        }
    }
    let mut used_skills = SkillSet::EMPTY;
    for s in &a.used_skills {
        used_skills.insert(fe::SkillId::from_u8(*s as u8));
    }
    let slot = map.opt(&a.player_id, "acting player")?;
    Ok(Acting {
        slot,
        action: a.player_action.map(|x| fe::PlayerAction::from_u8(x as u8)),
        current_move: small(a.current_move, "current_move")?,
        strength: small(a.strength, "acting strength")?,
        old_state: a.old_player_state.map(|p| PState(p.id())),
        flags,
        used_skills,
        wisdom_target: wisdom_target(a, slot, map)?,
    })
}

/// `skills_granted_by` as the fast core holds it ([`Acting::wisdom_target`]): empty, or
/// `{Wisdom of the White Dwarf: [acting player, target]}` with a target that is not the acting
/// player; any other ledger is refused.
fn wisdom_target(a: &ActingPlayer, slot: Slot, map: &SlotMap) -> Result<Slot, String> {
    use ffb_model::enums::SkillId;
    if a.skills_granted_by.is_empty() {
        return Ok(NO_SLOT);
    }
    let refused = || Err(format!("acting player has skills granted by others ({:?})", a.skills_granted_by));
    let (Some(ids), 1) = (a.skills_granted_by.get(&SkillId::WisdomOfTheWhiteDwarf), a.skills_granted_by.len()) else {
        return refused();
    };
    let [granter, target] = ids.as_slice() else { return refused() };
    let (Some(g), Some(t)) = (map.slot(granter), map.slot(target)) else { return refused() };
    if g != slot || t == slot || slot == NO_SLOT {
        return refused();
    }
    Ok(t)
}

/// What the pre-game steps read, each read as they read it: `StepBuyInducements`
/// (`get_available_gold`, `show_dialog`, `leave_step`, `grant_special_rule_inducements`),
/// `StepPrayers::execute_step`, `StepRiotousRookies::hire_riotous_rookies_for_team`.
fn pregame(game: &Game) -> ffb_fast::state::Pregame {
    use ffb_engine::step::game::start::util_minimum_inducement_cost::minimum_inducement_cost;
    use ffb_fast::state::pg;
    use ffb_model::inducement::usage::Usage;
    use ffb_model::option::game_option_id as id;
    use ffb_model::option::util_game_option::{get_int_option, is_option_enabled};
    let mut flags = 0;
    if is_option_enabled(game, id::INDUCEMENTS_ALWAYS_USE_TREASURY) {
        flags |= pg::ALWAYS_USE_TREASURY;
    }
    if is_option_enabled(game, id::INDUCEMENTS_ALLOW_UNDERDOG_SPENDING) {
        flags |= pg::ALLOW_UNDERDOG_SPENDING;
    }
    let bnc = ffb_model::model::special_rule::SpecialRule::BRIBERY_AND_CORRUPTION.get_rule_name();
    if game.team_home.special_rules.iter().any(|r| r == bnc) {
        flags |= pg::BRIBERY_AND_CORRUPTION_HOME;
    }
    if game.team_away.special_rules.iter().any(|r| r == bnc) {
        flags |= pg::BRIBERY_AND_CORRUPTION_AWAY;
    }
    if game
        .options
        .get(id::INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG)
        .map(|v| !matches!(v, "false" | "0" | "no"))
        .unwrap_or(true)
    {
        flags |= pg::PRAYERS_FOR_UNDERDOG;
    }
    for (set, home) in [(&game.turn_data_home.inducement_set, true), (&game.turn_data_away.inducement_set, false)] {
        if let Some(id) = set.for_usage(Usage::ADD_LINEMEN) {
            // `hire_riotous_rookies` reads the value as `get(type).map_or(0, get_value)`: a
            // batch of rookies each (12-26).
            flags |= pg::add_linemen_bits(home, set.get(id).map_or(0, |i| i.get_value()));
        }
    }
    {
        use ffb_model::model::server_revision::sw;
        if game.server_revision.is_on(sw::PRAYER_BLESSING_OF_NUFFLE) && !game.server_revision.is_on(sw::PRAYER_ROLL_NOT_HARD_CODED) {
            flags |= pg::PRAYER_ROLL_8;
        }
        if game.server_revision.is_on(sw::PRAYER_BLESSING_OF_NUFFLE) {
            flags |= pg::BLESSING_OF_NUFFLE;
        }
    }
    // `StepPrayers`: the option, the default for a value not above 0, and none at all for a
    // value set to 0 or less from PRAYER_COST_ZERO_SKIPS on.
    let set_cost = game.options.get_int(id::INDUCEMENT_PRAYERS_COST);
    let prayers_cost = if game.server_revision.is_on(ffb_model::model::server_revision::sw::PRAYER_COST_ZERO_SKIPS)
        && set_cost.is_some_and(|c| c <= 0)
    {
        0
    } else {
        match set_cost.unwrap_or(50_000) {
            c if c > 0 => c,
            _ => 50_000,
        }
    };
    ffb_fast::state::Pregame {
        team_value: [game.team_home.team_value, game.team_away.team_value],
        treasury: [game.team_home.treasury, game.team_away.treasury],
        petty_cash_from_tv_diff: [game.game_result.home.petty_cash_from_tv_diff, game.game_result.away.petty_cash_from_tv_diff],
        min_inducement_cost: [minimum_inducement_cost(game, &game.team_home), minimum_inducement_cost(game, &game.team_away)],
        free_cash: get_int_option(game, id::FREE_INDUCEMENT_CASH),
        prayers_cost,
        flags,
        costs: [inducement_costs(game, &game.team_home), inducement_costs(game, &game.team_away)],
    }
}

/// `Pregame::costs` of a team: per `ity::NAMES` type what `StepBuyInducements::apply_purchase`
/// charges for one (`inducementCosts`: `get_int_option(getActualCostId(team))`, 0 for a type
/// without a cost id) in thousands, `ity::UNHELD` for a type the game's collection lacks or a
/// cost that is no whole thousand or does not fit.
fn inducement_costs(game: &Game, team: &ffb_model::model::team::Team) -> [u16; ffb_fast::state::ity::N] {
    use ffb_fast::state::ity;
    let types = {
        let _loading = ffb_model::model::server_revision::LoadingRevision::set(game.server_revision);
        ffb_model::factory::inducement_type_factory::all_types_in(ffb_model::enums::Rules::Bb2025)
    };
    let mut costs = [ity::UNHELD; ity::N];
    for (k, name) in ity::NAMES.iter().enumerate() {
        let Some(t) = types.iter().find(|t| t.id == *name) else { continue };
        let cost = t.actual_cost_id(team).map_or(0, |id| ffb_model::option::util_game_option::get_int_option(game, id));
        if cost >= 0 && cost % 1000 == 0 && cost / 1000 < ity::UNHELD as i32 {
            costs[k] = (cost / 1000) as u16;
        }
    }
    costs
}

/// The table maker of the fast core (`ffb_fast::players::set_remake`): the table of
/// [`shared_table`] (one per distinct content, kept for the life of the process) with its
/// grants.
fn remake(t: &Table, raise: &ffb_fast::players::Raise) -> Option<Players> {
    shared_table(*t, *raise, None, None).ok().map(players_of)
}

/// The engine's game as a fast-core position.
pub fn position_of(game: &Game, map: &SlotMap) -> Result<Position, String> {
    // `evaluateHatredAvailability` compares `keyword.to_lowercase()`, the fast core the keyword
    // (`PlayerData::hatred`): the same while every keyword is its name or key in some case.
    let players = || game.team_home.players.iter().chain(game.team_away.players.iter());
    if players().any(|p| !hatred_value(p).is_empty()) {
        if let Some(k) = players().flat_map(|p| p.keywords.iter()).find(|k| !canonical_keyword(k)) {
            return Err(format!("keyword {k:?} is not its name or key in some case (the Hatred test)"));
        }
    }
    let fm = &game.field_model;
    if fm.carried_player.is_some() {
        return Err("a carried player".into());
    }
    // Filled only by `add_multi_block_target`, which only the GUI server's command handler
    // calls; StepTrickster's eligible squares are worked out with both sets empty.
    if !fm.multi_block_target_coordinates.is_empty() || !fm.blocked_for_trickster_coordinates.is_empty() {
        return Err("multiple block target squares".into());
    }
    let target = match &fm.target_selection_state {
        None => None,
        Some(t) => {
            use ffb_model::model::target_selection_state::TargetSelectionStatus as S;
            let mut used_skills = SkillSet::EMPTY;
            for s in &t.used_skills {
                used_skills.insert(fe::SkillId::from_u8(*s as u8));
            }
            Some(TargetSel {
                status: match t.status {
                    S::STARTED => ts::STARTED,
                    S::CANCELED => ts::CANCELED,
                    S::SELECTED => ts::SELECTED,
                    S::SKIPPED => ts::SKIPPED,
                    S::FAILED => ts::FAILED,
                },
                selected: map.opt(&t.selected_player_id, "blitz target")?,
                committed: t.committed,
                old_state: t.old_acting_player_state.map(|p| PState(p.id())),
                used_skills,
            })
        }
    };
    let folded_blitz_target = map.opt(&game.folded_blitz_target, "folded blitz target")?;
    // The bomb options are option bits (`opt::BOMB_*`, `opt::CATCH_WORKS_FOR_BOMBS`), but
    // `bombUsesMb`: the bb2025 modifier sets ignore `set_use_all`, so it changes nothing.
    // `swoopDistance` is `Scalars::swoop_distance`.
    let mut board = Board::new(map.id_rank());
    for id in fm.player_coordinates.keys().chain(fm.player_states.keys()) {
        if map.slot(id).is_none() {
            return Err(format!("field player {id} is not in a team list"));
        }
    }
    for s in 0..SLOTS {
        let Some(id) = map.id(s as Slot) else { continue };
        let arrival = fm.coordinate_arrival.get(id).copied().unwrap_or(0);
        board.load(
            s as Slot,
            opt_coord(fm.player_coordinate(id))?,
            fm.player_state(id).map(|p| PState(p.id())),
            u32::try_from(arrival).map_err(|_| "arrival stamp out of range".to_string())?,
        );
    }
    board.load_done(u32::try_from(fm.arrival_counter).map_err(|_| "arrival counter out of range".to_string())?);
    // `FieldModel.chomped`, as a set of pairs (an emptied chomper's list holds none).
    for (chomper, chompees) in &fm.chomped {
        let c = map.slot(chomper).ok_or_else(|| format!("chomper {chomper} is not in a team list"))?;
        for chompee in chompees {
            let e = map.slot(chompee).ok_or_else(|| format!("chompee {chompee} is not in a team list"))?;
            if !board.load_chomp(c, e) {
                return Err(format!("more than {} chomps", ffb_fast::board::CHOMPS));
            }
        }
    }

    // `Game.active_shadowers`: one entry a Shadowing roll; held as a count per player, the
    // players in the order of their first roll.
    let mut shadowers = ([NO_SLOT; 4], [0u8; 4]);
    for id in &game.active_shadowers {
        let s = map.slot(id).ok_or_else(|| format!("shadower {id} has no slot"))?;
        let at = (0..4)
            .find(|i| shadowers.0[*i] == s || shadowers.0[*i] == NO_SLOT)
            .ok_or("more than four players rolled Shadowing this turn")?;
        shadowers.0[at] = s;
        shadowers.1[at] = shadowers.1[at].checked_add(1).ok_or("Shadowing rolls of one player")?;
    }
    let mut g = Scalars {
        status: fe::GameStatus::from_u8(game.status as u8),
        turn_mode: fe::TurnMode::from_u8(game.turn_mode as u8),
        turn_mode_null: game.turn_mode_null,
        last_turn_mode: game.last_turn_mode.map(|m| fe::TurnMode::from_u8(m as u8)),
        half: small(game.half, "half")?,
        home_playing: game.home_playing,
        home_first_offense: game.home_first_offense,
        setup_offense: game.setup_offense,
        defender: map.opt(&game.defender_id, "defender")?,
        defender_action: game.defender_action.map(|x| fe::PlayerAction::from_u8(x as u8)),
        thrower: map.opt(&game.thrower_id, "thrower")?,
        thrower_action: game.thrower_action.map(|x| fe::PlayerAction::from_u8(x as u8)),
        pass_coordinate: opt_coord(game.pass_coordinate)?,
        last_defender: map.opt(&game.last_defender_id, "last defender")?,
        timeout_enforced: game.timeout_enforced,
        concession_possible: game.concession_possible,
        conceded_legally: game.conceded_legally,
        stalling: game.stalling,
        home_additional_assists: small(game.home_additional_assists, "home assists")?,
        away_additional_assists: small(game.away_additional_assists, "away assists")?,
        score: [
            small(game.game_result.home.score, "home score")?,
            small(game.game_result.away.score, "away score")?,
        ],
        penalty_score: [
            small(game.game_result.home.penalty_score, "home penalty score")?,
            small(game.game_result.away.penalty_score, "away penalty score")?,
        ],
        weather: fe::Weather::from_u8(fm.weather as u8),
        ball: opt_coord(fm.ball_coordinate)?,
        ball_moving: fm.ball_moving,
        ball_in_play: fm.ball_in_play,
        out_of_bounds: fm.out_of_bounds,
        options: {
            use ffb_model::option::game_option_id as id;
            let mut bits = 0;
            for (bit, key) in [
                (opt::DIVING_TACKLE_LEAVING_TZ_ONLY, id::DIVING_TACKLE_LEAVING_TZ_ONLY),
                (opt::ENABLE_STALLING_CHECK, id::ENABLE_STALLING_CHECK),
                (opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE, id::STAND_FIRM_NO_DROP_ON_FAILED_DODGE),
                (opt::ASK_FOR_KICK_AFTER_ROLL, id::ASK_FOR_KICK_AFTER_ROLL),
                (opt::OVERTIME, id::OVERTIME),
                (opt::ENABLE_GETTING_EVEN, id::ENABLE_GETTING_EVEN),
                (opt::END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM, id::END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM),
                (opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION, id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION),
                (opt::ARGUE_THE_CALL, id::ARGUE_THE_CALL),
                (opt::ONLY_ONE_BRIBE_PER_SEND_OFF, id::ONLY_ONE_BRIBE_PER_SEND_OFF),
                (opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ, id::GRAB_CANCELS_SIDESTEP_DURING_BLITZ),
                (opt::CLAW_DOES_NOT_STACK, id::CLAW_DOES_NOT_STACK),
                (opt::MB_STACKS_AGAINST_CHAINSAW, id::MB_STACKS_AGAINST_CHAINSAW),
                (opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER, id::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER),
                (opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER, id::BOMBER_PLACED_PRONE_IGNORES_TURNOVER),
                (opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS, id::ALLOW_BRAWLER_ON_BOTH_BLOCKS),
            ] {
                if ffb_model::option::util_game_option::is_option_enabled(game, key) {
                    bits |= bit;
                }
            }
            // `StepKickoffResultRoll`: `options.get(OVERTIME_KICK_OFF_RESULTS).unwrap_or("all")`.
            match game.options.get(id::OVERTIME_KICK_OFF_RESULTS).unwrap_or("all") {
                "all" => bits |= opt::OVERTIME_KICKOFF_ALL,
                "randomBlitzOrSolidDefence" => bits |= opt::OVERTIME_KICKOFF_RANDOM,
                "blitz" => bits |= opt::OVERTIME_KICKOFF_BLITZ,
                "solidDefence" => bits |= opt::OVERTIME_KICKOFF_SOLID_DEFENCE,
                _ => {}
            }
            // `touchdown_ends_game`: `game.options.is_enabled("overtimeGoldenGoal")`.
            if game.options.is_enabled(id::OVERTIME_GOLDEN_GOAL) {
                bits |= opt::OVERTIME_GOLDEN_GOAL;
            }
            // `StepMvp`: `game.options.is_enabled("extraMvp")`.
            if game.options.is_enabled("extraMvp") {
                bits |= opt::EXTRA_MVP;
            }
            // `foul_armour_roll`: `game.options.is_enabled(..)`.
            if game.options.is_enabled(id::FOUL_BONUS) {
                bits |= opt::FOUL_BONUS;
            }
            if game.options.is_enabled(id::FOUL_BONUS_OUTSIDE_TACKLEZONE) {
                bits |= opt::FOUL_BONUS_OUTSIDE_TACKLEZONE;
            }
            // `SneakyGitBehaviour` (both hooks): `game.options.is_enabled("sneakyGitBanToKo")`.
            if game.options.is_enabled("sneakyGitBanToKo") {
                bits |= opt::SNEAKY_GIT_BAN_TO_KO;
            }
            // `StepEndMoving::ask_for_block_kind`, the throw team-mate test of a prone thrower:
            // `game.options.is_enabled(..)`.
            if game.options.is_enabled(id::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN) {
                bits |= opt::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN;
            }
            if game.options.is_enabled(id::ALLOW_SPECIAL_ACTIONS_FROM_PRONE) {
                bits |= opt::ALLOW_SPECIAL_ACTIONS_FROM_PRONE;
            }
            // `StepBlockChoice`: `game.options.get("rightStuffCancelsTackle") == Some("true")`.
            if game.options.get("rightStuffCancelsTackle") == Some("true") {
                bits |= opt::RIGHT_STUFF_CANCELS_TACKLE;
            }
            // `StepInitBomb`, `StepRecheckExplodeSkill`, `StepCatchScatterThrowIn`:
            // `get_option_with_default(..).get_value_as_string() == "true"`.
            {
                use ffb_model::option::game_option_id::GameOptionId as O;
                for (bit, key) in [
                    (opt::BOMB_BOUNCES_ON_EMPTY_SQUARES, O::BOMB_BOUNCES_ON_EMPTY_SQUARES),
                    (opt::CATCH_WORKS_FOR_BOMBS, O::CATCH_WORKS_FOR_BOMBS),
                ] {
                    if game.options.get_option_with_default(key).get_value_as_string() == "true" {
                        bits |= bit;
                    }
                }
            }
            // `StepCatchScatterThrowIn::handle_failed_catch`.
            if game.options.is_enabled(id::SPIKED_BALL)
                || game.is_active(ffb_model::model::property::named_properties::NamedProperties::DROPPED_BALL_CAUSES_ARMOUR_ROLL)
            {
                bits |= opt::SPIKED_BALL;
            }
            bits
        },
        moles: {
            let moles = game.prayer_state.get_moles_under_the_pitch();
            [moles.contains(&game.team_home.id), moles.contains(&game.team_away.id)]
        },
        max_players_on_field: {
            use ffb_model::option::{game_option_id as id, util_game_option::get_int_option};
            small(get_int_option(game, id::MAX_PLAYERS_ON_FIELD), "maxPlayersOnField")?
        },
        swoop_distance: {
            use ffb_model::option::{game_option_id as id, util_game_option::get_int_option};
            small(get_int_option(game, id::SWOOP_DISTANCE), "swoopDistance")?
        },
        max_players_in_wide_zone: {
            use ffb_model::option::{game_option_id as id, util_game_option::get_int_option};
            small(get_int_option(game, id::MAX_PLAYERS_IN_WIDE_ZONE), "maxPlayersInWideZone")?
        },
        min_players_on_los: {
            use ffb_model::option::{game_option_id as id, util_game_option::get_int_option};
            small(get_int_option(game, id::MIN_PLAYERS_ON_LOS), "minPlayersOnLos")?
        },
        // `SlotMap::of` refused a team above 32 players.
        team_players: [game.team_home.players.len() as u8, game.team_away.players.len() as u8],
        raised: [game.game_result.home.raised_dead != 0, game.game_result.away.raised_dead != 0],
        kicking_swarmers: small(game.kicking_swarmers, "kicking swarmers")?,
        swarming_team: {
            use ffb_model::model::SpecialRule;
            let has = |t: &ffb_model::model::team::Team| {
                t.special_rules.iter().any(|r| SpecialRule::from(r) == Some(SpecialRule::SWARMING))
            };
            [has(&game.team_home), has(&game.team_away)]
        },
        leaders: {
            let mut bits = [0u32; 2];
            for id in &game.active_leaders {
                let s = map.slot(id).ok_or_else(|| format!("leader {id} is not a player of this game"))? as usize;
                bits[s / TEAM_SLOTS] |= 1 << (s % TEAM_SLOTS);
            }
            bits
        },
        fan_factor: [
            small(game.game_result.home.fan_factor, "home fan factor")?,
            small(game.game_result.away.fan_factor, "away fan factor")?,
        ],
        cheerleaders: [small(game.team_home.cheerleaders, "cheerleaders")?, small(game.team_away.cheerleaders, "cheerleaders")?],
        assistant_coaches: [
            small(game.team_home.assistant_coaches, "assistant coaches")?,
            small(game.team_away.assistant_coaches, "assistant coaches")?,
        ],
        team_rerolls: [small(game.team_home.rerolls, "team rerolls")?, small(game.team_away.rerolls, "team rerolls")?],
        team_apothecaries: [
            small(game.team_home.apothecaries, "team apothecaries")?,
            small(game.team_away.apothecaries, "team apothecaries")?,
        ],
        extra_rerolls: {
            // `StateMechanic::add_re_rolls`: the first inducement with usage REROLL, if its
            // value is above 0.
            let extra = |t: &ffb_model::model::turn_data::TurnData| {
                t.inducement_set
                    .get_inducements()
                    .into_iter()
                    .find(|i| i.has_usage(ffb_model::inducement::usage::Usage::REROLL))
                    .filter(|i| i.value > 0)
                    .map_or(0, |i| i.value)
            };
            [small(extra(&game.turn_data_home), "extra re-rolls")?, small(extra(&game.turn_data_away), "extra re-rolls")?]
        },
        // `StateMechanic::add_apothecaries`: the first inducement with the usage, if its value
        // is above 0.
        extra_apothecaries: {
            let extra = |t: &ffb_model::model::turn_data::TurnData| {
                t.inducement_set
                    .get_inducements()
                    .into_iter()
                    .find(|i| i.has_usage(ffb_model::inducement::usage::Usage::APOTHECARY))
                    .filter(|i| i.value > 0)
                    .map_or(0, |i| i.value)
            };
            [small(extra(&game.turn_data_home), "extra apothecaries")?, small(extra(&game.turn_data_away), "extra apothecaries")?]
        },
        extra_plague_doctors: {
            let extra = |t: &ffb_model::model::turn_data::TurnData| {
                t.inducement_set
                    .get_inducements()
                    .into_iter()
                    .find(|i| i.has_usage(ffb_model::inducement::usage::Usage::APOTHECARY_JOURNEYMEN))
                    .filter(|i| i.value > 0)
                    .map_or(0, |i| i.value)
            };
            [small(extra(&game.turn_data_home), "plague doctors")?, small(extra(&game.turn_data_away), "plague doctors")?]
        },
        // What the EndGame steps read outside the held state, each asked as they ask it.
        end_unheld: game.game_result.home.conceded || game.game_result.away.conceded || game.admin_mode,
        // `StepMvp`: `get_int_option(game, "mvpNominations")`.
        mvp_nominations: small(ffb_model::option::util_game_option::get_int_option(game, "mvpNominations"), "mvp nominations")?,
        // `find_eligible_player_ids`: the player types that are never MVP.
        mvp_ineligible: {
            use ffb_model::enums::PlayerType;
            let mut bits = [0u32; 2];
            for p in game.team_home.players.iter().chain(game.team_away.players.iter()) {
                if matches!(p.player_type, PlayerType::Star | PlayerType::Mercenary | PlayerType::InfamousStaff) {
                    let s = map.slot(&p.id).ok_or_else(|| format!("player {} has no slot", p.id))? as usize;
                    bits[s / TEAM_SLOTS] |= 1 << (s % TEAM_SLOTS);
                }
            }
            bits
        },
        // (The Dodgy Snack is held: the player overlay.)
        // The zapped players' unzap is held when the table holds their originals (12-26).
        drive_end_unheld: !game.zapped_players.is_empty() && zap_entries(game, map).is_none(),
        // What `InjuryTypeFoul`, `StepFoul` and the referee (`sneaky_git_behaviour::referee`)
        // read outside the players and the board, each asked as they ask it.
        foul_unheld: {
            use ffb_model::model::property::named_properties::NamedProperties;
            game.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL)
        },
        // `StepFoul`: `has_fouling_frenzy(acting team)`; the referee: `is_under_scrutiny(the
        // fouler's team)`.
        fouling_frenzy: [
            game.prayer_state.has_fouling_frenzy(&game.team_home.id),
            game.prayer_state.has_fouling_frenzy(&game.team_away.id),
        ],
        under_scrutiny: [
            game.prayer_state.is_under_scrutiny(&game.team_home.id),
            game.prayer_state.is_under_scrutiny(&game.team_away.id),
        ],
        // CHAINSAW_TURNOVER as `StepBlockChainsaw` and `StepFoulChainsaw` compare it.
        chainsaw_turnover: {
            use ffb_fast::state::chainsaw_turnover as ct;
            use ffb_model::option::{game_option_id as id, game_option_string as text};
            let v = game.options.get(id::CHAINSAW_TURNOVER).unwrap_or(text::CHAINSAW_TURNOVER_KICKBACK);
            if v == text::CHAINSAW_TURNOVER_KICKBACK {
                ct::KICKBACK
            } else if v.eq_ignore_ascii_case(text::CHAINSAW_TURNOVER_NEVER) {
                ct::NEVER
            } else if v.eq_ignore_ascii_case(text::CHAINSAW_TURNOVER_ALL_AV_BREAKS) {
                ct::ALL_AV_BREAKS
            } else {
                ct::OTHER
            }
        },
        // What `StepBribes::roll_argue` reads outside the position.
        friends_with_ref: [
            game.prayer_state.is_friends_with_ref(&game.team_home.id),
            game.prayer_state.is_friends_with_ref(&game.team_away.id),
        ],
        // What `ApothecaryMechanic::apothecary_types` reads of the player.
        zapped: {
            let mut bits = [0u32; 2];
            for p in game.team_home.players.iter().chain(game.team_away.players.iter()) {
                if p.is_zapped() {
                    let s = map.slot(&p.id).ok_or_else(|| format!("player {} has no slot", p.id))? as usize;
                    bits[s / TEAM_SLOTS] |= 1 << (s % TEAM_SLOTS);
                }
            }
            bits
        },
        // What `StepPushback` reads of the prayers at a push into the crowd.
        fan_interaction: [
            game.prayer_state.has_fan_interaction(&game.team_home.id),
            game.prayer_state.has_fan_interaction(&game.team_away.id),
        ],
        argue_unheld: {
            use ffb_model::inducement::usage::Usage;
            [&game.turn_data_home, &game.turn_data_away].into_iter().any(|t| {
                let n = |u: Usage| t.inducement_set.get_inducements().iter().filter(|i| i.has_usage(u)).count();
                n(Usage::ADD_TO_ARGUE_ROLL) > 1 || n(Usage::REROLL_ARGUE) > 1
            })
        },
        secret_weapon_used: {
            let mut bits = [0u32; 2];
            for (t, result) in [&game.game_result.home, &game.game_result.away].into_iter().enumerate() {
                for (id, r) in &result.player_results {
                    if r.has_used_secret_weapon {
                        let s = map.slot(id).ok_or_else(|| format!("player result {id} is not a player of this game"))? as usize;
                        if s / TEAM_SLOTS != t {
                            return Err(format!("player result {id} is held by the other team"));
                        }
                        bits[t] |= 1 << (s % TEAM_SLOTS);
                    }
                }
            }
            bits
        },
        // `InjuryMechanic::can_raise_dead`: the team's special rules.
        masters_of_undeath: {
            let rule = ffb_model::model::SpecialRule::MASTERS_OF_UNDEATH.get_rule_name();
            [game.team_home.special_rules.iter().any(|r| r == rule), game.team_away.special_rules.iter().any(|r| r == rule)]
        },
        // The fast core holds the trap doors as one flag: none, or the two squares of the
        // Treacherous Trapdoor prayer. Any other set cannot be said, and is refused.
        trap_doors: {
            let squares = ffb_fast::steps::trap_door::TRAP_DOOR_SQUARES;
            let mut held = [false; 2];
            for c in &fm.trap_doors {
                let c = coord(*c)?;
                match squares.iter().position(|s| *s == c) {
                    Some(i) if !held[i] => held[i] = true,
                    _ => return Err(format!("a trap door on ({}, {})", c.x, c.y)),
                }
            }
            if held[0] != held[1] {
                return Err("one trap door of the two".into());
            }
            held[0]
        },
        pass_skill_used: game.pass_skill_used,
        pass_result: match game.pass_result.as_deref() {
            None => ffb_fast::state::pass_result::NONE,
            Some(name) => match ffb_fast::state::pass_result::NAMES.iter().position(|n| *n == name) {
                Some(i) => i as u8 + 1,
                None => return Err(format!("pass result {name}")),
            },
        },
        interceptor: map.opt(&game.pass_interceptor_id, "interceptor")?,
        interceptor_chosen: game.interceptor_chosen,
        // `PassState.usingBlastIt`: `Some(false)` reads as `None` (`Scalars::using_blast_it`).
        using_blast_it: game.using_blast_it == Some(true),
        pass_old_turn_mode: game.pass_old_turn_mode.map(|m| fe::TurnMode::from_u8(m as u8)),
        original_bombardier: map.opt(&game.original_bombardier, "original bombardier")?,
        throw_two_bombs: game.throw_two_bombs,
        allow_move_after_bomb: game.allow_move_after_bomb,
        bomb: opt_coord(fm.bomb_coordinate)?,
        bomb_moving: fm.bomb_moving,
        shadowers: shadowers.0,
        shadow_counts: shadowers.1,
        // Set only while a command runs; any source left at a decision is a difference (the
        // fast core holds 0 there).
        // (Which name it is does not matter: it is never set at a decision.)
        named_re_roll: match game.command_re_roll_source.as_ref() {
            None => ffb_fast::reroll::named::NONE,
            Some(_) => ffb_fast::reroll::named::NO_SOURCE,
        },
        // The alternates of the contexts a waiting StepSteadyFooting holds are filled from the
        // stack (`view::StackView::modified`).
        modified: [0; 2],
        // Filled with the players below (`player_split`).
        overlay: ffb_fast::state::Overlay::EMPTY,
        pregame: pregame(game),
    };
    let mut move_squares = MoveSquares::EMPTY;
    // Above the capacity: the Furious Outburst second move's squares, held in derived form
    // (`furious_outburst_form`, once the board is built).
    let mut all_squares: Vec<MoveSq> = Vec::new();
    for m in fm.move_squares.values() {
        let sq = MoveSq {
            c: opt_coord(Some(m.coordinate))?,
            dodge: small(m.minimum_roll_dodge, "minimum dodge roll")?,
            gfi: small(m.minimum_roll_gfi, "minimum rush roll")?,
        };
        if sq.dodge == ffb_fast::fo_squares::FO_MARK {
            return Err("a minimum dodge roll of the marker value".into());
        }
        all_squares.push(sq);
        move_squares.add(sq);
    }
    let mut players = [PlayerData::EMPTY; SLOTS];
    let mut used = [ffb_fast::state::UsedSet::EMPTY; SLOTS];
    let mut grant: Option<(ffb_fast::players::Grant, PlayerData)> = None;
    let mut wisdom: Option<(ffb_fast::players::Grant, PlayerData)> = None;
    for s in 0..SLOTS {
        let Some(id) = map.id(s as Slot) else { continue };
        let p = game.player(id).ok_or_else(|| format!("player {id} not found"))?;
        let (data, over, granted) = player_split(p, map)?;
        if let Some((skill, base)) = granted {
            if grant.is_some() {
                return Err("tracked skill enhancements of two players".into());
            }
            grant = Some((ffb_fast::players::Grant { slot: s as Slot, skill }, base));
        }
        if let Some((skill, base)) = wisdom_split(p, map)? {
            if wisdom.is_some() {
                return Err("Wisdom of the White Dwarf grants of two players".into());
            }
            wisdom = Some((ffb_fast::players::Grant { slot: s as Slot, skill }, base));
        }
        players[s] = data;
        for (kind, value) in over {
            if !g.overlay.add(s as Slot, kind, value) {
                return Err("more player overlay entries than the position holds".into());
            }
        }
        let all = player_used(p);
        used[s] = ffb_fast::state::UsedSet::of(&all).ok_or_else(|| format!("used skills without a used-set bit: {all:?}"))?;
    }
    let raise = raise_of(game, map, &players, &g)?;
    // (m37 r18 step 3b) The zapped players are the position's: the table holds each one's
    // original, the position his frog form and the entries (`zapped_forms`). Checked: every
    // slot reads the engine's player; else the table as the engine holds it and the drive end's
    // unzap not held, as for entries the conversion does not hold.
    let mut unheld = false;
    let mut pl = players_of(shared_table(players, raise, grant, wisdom)?);
    if !g.drive_end_unheld {
        let (mut zr, mut zw) = (raise, wisdom);
        if let Some((base, entries, frogs)) = zapped_forms(game, map, &players, &mut zr, &mut zw) {
            let mut zp = players_of(shared_table(base, zr, grant, zw)?);
            if zp.with_zaps(&entries, frogs) && (0..SLOTS).all(|s| zp[s] == players[s]) {
                pl = zp;
            } else {
                unheld = true;
            }
        }
    }
    let mut pos = Position {
        target,
        folded_blitz_target,
        g,
        acting: acting(&game.acting_player, map)?,
        turn: [turn_data(&game.turn_data_home, map)?, turn_data(&game.turn_data_away, map)?],
        board,
        players: pl,
        used,
        move_squares,
        // `StepPassBlock`'s saved states are on the step, not in the game: the runner fills them
        // from the step's JSON (`runner::pass_block_states`).
        pass_block: ffb_fast::state::PassBlockSave::EMPTY,
    };
    if unheld {
        pos.g.drive_end_unheld = true;
    }
    if all_squares.len() > MoveSquares::CAP {
        pos.move_squares = furious_outburst_form(&pos, &all_squares)
            .ok_or_else(|| format!("{} move squares", all_squares.len()))?;
    }
    Ok(pos)
}

/// The engine's move squares `all` (more than `MoveSquares::CAP`) in the derived form of
/// `ffb_fast::fo_squares` (module comment there): the held squares and one marker
/// whose derived squares (no dodge, no rush) are among `all`, such that the form expands to
/// exactly `all`. The marker's square is tried first on the acting player's square, then on
/// every square of the pitch, with and without the end-zone filter. `None`: no such form.
pub fn furious_outburst_form(pos: &Position, all: &[MoveSq]) -> Option<MoveSquares> {
    use ffb_fast::fo_squares::{expand, marker, radius_squares, MAX_EXPANDED};
    let mut candidates: Vec<Coord> = Vec::new();
    if pos.acting.slot != ffb_fast::board::NO_SLOT && pos.board.coord(pos.acting.slot).is_some() {
        candidates.push(pos.board.coord(pos.acting.slot));
    }
    for x in 0..26i8 {
        for y in 0..15i8 {
            candidates.push(Coord::new(x, y));
        }
    }
    let mut want: Vec<MoveSq> = all.to_vec();
    want.sort_by_key(|m| (m.c.x, m.c.y));
    for o in candidates {
        for endzone_only in [false, true] {
            let mut sq = [Coord::NONE; 48];
            let k = radius_squares(pos, o, endzone_only, &mut sq);
            if k == 0 || !sq[..k].iter().all(|c| all.contains(&MoveSq { c: *c, dodge: 0, gfi: 0 })) {
                continue;
            }
            let held: Vec<MoveSq> = all.iter().copied().filter(|m| !sq[..k].contains(&m.c)).collect();
            if held.len() >= MoveSquares::CAP {
                continue;
            }
            let mut form = MoveSquares::EMPTY;
            for m in &held {
                form.push(*m);
            }
            form.push(marker(o, endzone_only));
            let mut probe = *pos;
            probe.move_squares = form;
            let mut out = [MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 }; MAX_EXPANDED];
            let n = expand(&probe, &mut out);
            let mut got = out[..n].to_vec();
            got.sort_by_key(|m| (m.c.x, m.c.y));
            if got == want {
                return Some(form);
            }
        }
    }
    None
}

/// The move squares as the engine holds them, in coordinate order (a Furious Outburst marker
/// expanded, `ffb_fast::fo_squares::expand`).
pub fn expanded_move_squares(pos: &Position) -> Vec<MoveSq> {
    use ffb_fast::fo_squares::{expand, MAX_EXPANDED};
    let mut out = [MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 }; MAX_EXPANDED];
    let n = expand(pos, &mut out);
    let mut v = out[..n].to_vec();
    v.sort_by_key(|m| (m.c.x, m.c.y));
    v
}

/// The engine's zapped players as `players::Raise::zap_slot` / `zap_orig` hold them: each
/// original player's slot and `PlayerData`: the original as the unzap puts him back
/// (`Game::restore_original`: his own stats and skills with the live player's temporaries; the
/// copy the zap kept still has the temporaries he had then), without the overlay's. `None` (the
/// unzap is then not held, `Scalars::drive_end_unheld`): more than `ZAP_HELD`, an original the
/// conversion does not hold, or a zapped player whose temporaries the table does not hold
/// ([`temp_code`]: a tracked skill enhancement, a Wisdom grant, or another than a prayer's).
pub fn zap_entries(game: &Game, map: &SlotMap) -> Option<ZapEntries> {
    use ffb_fast::players::ZAP_HELD;
    let mut e = ZapEntries { slots: [ffb_fast::board::NO_SLOT; ZAP_HELD], data: [PlayerData::EMPTY; ZAP_HELD], jump: [0; ZAP_HELD] };
    if game.zapped_players.len() > ZAP_HELD {
        return None;
    }
    for (i, z) in game.zapped_players.iter().enumerate() {
        let id = &z.original_player.id;
        let live = game.player(id)?;
        let (_, granted) = temp_code(live)?;
        let mut orig = z.original_player.clone();
        orig.temporary_skills = live.temporary_skills.clone();
        orig.temporary_skill_sources = live.temporary_skill_sources.clone();
        orig.temporary_skills_map = live.temporary_skills_map.clone();
        orig.temporary_stat_mods = live.temporary_stat_mods.clone();
        orig.temporary_modifiers_map = live.temporary_modifiers_map.clone();
        orig.temporary_properties = live.temporary_properties.clone();
        orig.temporary_properties_map = live.temporary_properties_map.clone();
        // (m37 r14) A frog with a Wisdom grant: the grant is the table's (`Players::keep_wisdom`)
        // and the turn start takes it from the frog before the unzap, so the original is held
        // without it. A tracked skill enhancement on a frog is not held (its table has no base
        // for a zapped slot).
        if granted {
            if !live.has_active_enhancement(ffb_fast::players::WISDOM_SOURCE)
                || GRANTS.iter().any(|s| live.has_active_enhancement(s.category_and_name_for(ffb_model::enums::Rules::Bb2025).1))
            {
                return None;
            }
            strip_source(&mut orig, ffb_fast::players::WISDOM_SOURCE);
        }
        e.slots[i] = map.slot(id)?;
        e.data[i] = split_overlay(&orig, map, false).ok()?.0;
        e.jump[i] = jump_code(&orig);
    }
    Some(e)
}

/// (m37 r18 step 3b) The zapped players as the position holds them: the table with each zapped
/// player's original (his first entry's player, when that is not a frog: the slot reads the
/// frog of it now) and his jump order, the entries (slot; whether the player the entry puts
/// back is a frog: a frog zapped again, or a slot whose first entry was already put back), and
/// the slots that read their frog. A Wisdom grant on a frog: the table holds the original with
/// it, the grant's player without it is the original. `None`: no entries held.
pub fn zapped_forms(
    game: &Game,
    map: &SlotMap,
    live: &Table,
    raise: &mut ffb_fast::players::Raise,
    wisdom: &mut TableGrant,
) -> Option<(Table, Vec<(Slot, bool)>, u64)> {
    use ffb_fast::players::{temp, wisdom_enhancement, ZAP_HELD};
    if game.zapped_players.is_empty() {
        return None;
    }
    let z = zap_entries(game, map)?;
    let mut base = *live;
    let mut entries = Vec::new();
    let (mut frogs, mut seen) = (0u64, 0u64);
    for i in 0..ZAP_HELD {
        let s = z.slots[i];
        let su = s as usize;
        if su >= SLOTS {
            continue;
        }
        if seen >> su & 1 != 0 {
            entries.push((s, true));
            continue;
        }
        seen |= 1u64 << su;
        let d = z.data[i];
        if temp::apply(&ffb_fast::players::frog(&d), raise.temps[su]) == Some(d) {
            entries.push((s, true));
            continue;
        }
        base[su] = d;
        raise.jump[su] = z.jump[i];
        frogs |= 1u64 << su;
        entries.push((s, false));
        if let Some((w, wd)) = wisdom.as_mut() {
            if w.slot == s {
                *wd = d;
                base[su] = wisdom_enhancement(&d, w.skill);
            }
        }
    }
    Some((base, entries, frogs))
}

/// (m37 r14) The zapped players as [`zap_entries`] gives them: per entry the slot, the original
/// and his `Raise::jump` code.
pub struct ZapEntries {
    pub slots: [Slot; ffb_fast::players::ZAP_HELD],
    pub data: [PlayerData; ffb_fast::players::ZAP_HELD],
    pub jump: [u8; ffb_fast::players::ZAP_HELD],
}

/// (m37 r14) The player without the temporaries of `source` (its skills, stat modifiers and
/// properties, and the client maps' entries).
fn strip_source(p: &mut ffb_model::model::player::Player, source: &str) {
    let gone: Vec<ffb_model::enums::SkillId> = p.temporary_skill_sources.iter().filter(|(s, _)| s == source).map(|(_, k)| *k).collect();
    p.temporary_skill_sources.retain(|(s, _)| s != source);
    for k in gone {
        if let Some(i) = p.temporary_skills.iter().position(|sw| sw.skill_id == k) {
            p.temporary_skills.remove(i);
        }
    }
    p.temporary_stat_mods.retain(|m| m.0 != source);
    p.temporary_properties.retain(|(s, _)| s != source);
    p.temporary_skills_map.retain(|(s, _)| s != source);
    p.temporary_modifiers_map.retain(|(s, _)| s != source);
    p.temporary_properties_map.retain(|(s, _)| s != source);
}

/// The engine's prayer enhancement sources (`Prayer::get_name`, bb2025) and their
/// `players::temp` codes.
const PRAYER_TEMPS: [(&str, u16); 7] = [
    ("Stiletto", ffb_fast::players::temp::STAB),
    ("Iron Man", ffb_fast::players::temp::AV_UP),
    ("Greasy Cleats", ffb_fast::players::temp::MA_DOWN),
    ("Knuckle Dusters", ffb_fast::players::temp::MIGHTY_BLOW),
    ("Bad Habits", ffb_fast::players::temp::LONER),
    ("Blessed Statue of Nuffle", ffb_fast::players::temp::PRO),
    ("Blessing of Nuffle", ffb_fast::players::temp::PRO),
];
/// The Intensive Training enhancement source.
const INTENSIVE_TRAINING: &str = "Intensive Training";

/// The temporaries of a player as the table holds them (`players::Raise::temps`, 12-26): the
/// code of his prayer enhancements, apart from what the table does not hold as the player's
/// own (the overlay's Getting Even, Dodgy Snack and Baleful Hex, the tracked skill enhancements
/// and the Wisdom grant). With it, whether he holds a tracked skill enhancement or a Wisdom
/// grant. `None`: a temporary the codes do not say (another source, a prayer source with
/// another content, a trained skill `temp::apply` does not give).
pub fn temp_code(p: &ffb_model::model::player::Player) -> Option<(u16, bool)> {
    use ffb_fast::players::temp;
    use ffb_model::model::player::{STAT_AV, STAT_MA};
    let rules = ffb_model::enums::Rules::Bb2025;
    let granted = GRANTS.iter().any(|s| p.has_active_enhancement(s.category_and_name_for(rules).1))
        || p.has_active_enhancement(ffb_fast::players::WISDOM_SOURCE);
    let apart = |s: &str| {
        s == ffb_fast::players::WISDOM_SOURCE
            || s == DODGY_SNACK
            || s == BALEFUL_HEX
            || s.starts_with(GETTING_EVEN)
            || GRANTS.iter().any(|g| g.category_and_name_for(rules).1 == s)
    };
    let prayer = |s: &str| PRAYER_TEMPS.iter().find(|(n, _)| *n == s).map(|(_, c)| *c);
    let mut code = 0u16;
    for (s, k) in &p.temporary_skill_sources {
        if apart(s) {
            continue;
        }
        let bit = match (prayer(s), *k) {
            (Some(temp::STAB), ffb_model::enums::SkillId::Stab)
            | (Some(temp::MIGHTY_BLOW), ffb_model::enums::SkillId::MightyBlow)
            | (Some(temp::LONER), ffb_model::enums::SkillId::Loner)
            | (Some(temp::PRO), ffb_model::enums::SkillId::Pro) => prayer(s).unwrap_or(0),
            (None, k) if s == INTENSIVE_TRAINING && code >> temp::TRAINED_SHIFT == 0 => (k as u16 + 1) << temp::TRAINED_SHIFT,
            _ => return None,
        };
        code |= bit;
    }
    // The values: Bad Habits' Loner "2", no value on Knuckle Dusters' Mighty Blow, the default
    // on a trained skill (as `temp::apply` gives them).
    for sw in &p.temporary_skills {
        let want = match sw.skill_id {
            ffb_model::enums::SkillId::Loner if code & temp::LONER != 0 => Some("2".to_string()),
            _ => sw.value.clone(),
        };
        if sw.value != want {
            return None;
        }
    }
    for (s, stat, delta, ..) in &p.temporary_stat_mods {
        if apart(s) {
            continue;
        }
        match (prayer(s), *stat, *delta) {
            (Some(temp::AV_UP), STAT_AV, 1) => code |= temp::AV_UP,
            (Some(temp::MA_DOWN), STAT_MA, -1) => code |= temp::MA_DOWN,
            _ => return None,
        }
    }
    if p.temporary_properties.iter().any(|(s, _)| !apart(s)) {
        return None;
    }
    // The client maps hold the same sources (an enhancement's name stands in all three).
    let known = |s: &String| apart(s) || prayer(s).is_some() || s == INTENSIVE_TRAINING;
    if !(p.temporary_skills_map.iter().all(|(s, _)| known(s))
        && p.temporary_modifiers_map.iter().all(|(s, _)| known(s))
        && p.temporary_properties_map.iter().all(|(s, _)| known(s)))
    {
        return None;
    }
    if temp::apply(&PlayerData::EMPTY, code).is_none() {
        return None;
    }
    Some((code, granted))
}

/// The raise candidates of the match (`Raise`), per raising team, as `handle_rip_raise` would
/// raise them now: the team's raise positions (`raise_positions`), each player made by the
/// engine's own `Player::from_position` and converted by [`player_data`]; the state of
/// `raise_type` (MISSING for a THRALL); the team's next slot. A team's candidates are held only
/// when the team can raise at all (Masters of Undeath, or a player of the match with
/// `allowsRaisingLineman`), has not raised yet, has at most `RAISE_CANDIDATES` raise
/// positions and a free slot, and every candidate's custom keywords are the match's already
/// (a new one would change the keyword numbers of the slot map built after the raise). Also
/// the zapped players' originals ([`zap_entries`]).
///
/// `Err`: a game of a server revision without PLAGUE_RIDDEN_BLOCK_ONLY where a player could
/// raise by `allowsRaisingLineman` (the fast core plays the block-only gate).
pub fn raise_of(game: &Game, map: &SlotMap, players: &Table, g: &Scalars) -> Result<ffb_fast::players::Raise, String> {
    use ffb_fast::players::{Raise, RAISE_CANDIDATES};
    use ffb_fast::props::prop;
    use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
    use ffb_model::util::raise_type::RaiseType;
    let infected = players.iter().any(|p| p.has_prop(prop::ALLOWS_RAISING_LINEMAN));
    if infected && !game.server_revision.is_on(ffb_model::model::server_revision::sw::PLAGUE_RIDDEN_BLOCK_ONLY) {
        return Err("a player that raises infected players in a revision without PLAGUE_RIDDEN_BLOCK_ONLY".into());
    }
    let mut r = Raise::NONE;
    for (t, home) in [(0, true), (1, false)] {
        if !(g.masters_of_undeath[t] || infected) || g.raised[t] {
            continue;
        }
        let team = if home { &game.team_home } else { &game.team_away };
        let positions = raise_positions(game, home);
        if positions.len() > RAISE_CANDIDATES || team.players.len() >= TEAM_SLOTS {
            continue;
        }
        if positions.iter().map(|p| p.id.as_str()).ne(map.raise[t].iter().map(String::as_str)) {
            return Err("the raise positions differ from the slot map's".into());
        }
        let mut cands = [PlayerData::EMPTY; RAISE_CANDIDATES];
        let mut held = true;
        for (i, pos) in positions.iter().enumerate() {
            let p = ffb_model::model::player::Player::from_position("raise candidate", "raise candidate", 0, pos);
            if p.keywords.iter().any(|k| matches!(newest_keyword(k), ffb_model::enums::Keyword::CUSTOM(_)) && map.keyword(k).is_none()) {
                held = false;
                break;
            }
            cands[i] = player_data(&p, map)?;
        }
        if !held {
            continue;
        }
        let mechanic = ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new();
        r.held[t] = true;
        r.n[t] = positions.len() as u8;
        r.missing[t] = mechanic.raise_type(team) == RaiseType::THRALL;
        r.slot[t] = (t * TEAM_SLOTS + team.players.len()) as Slot;
        r.cands[t] = cands;
    }
    // The pre-game's view (`players::Hires`): every player's Intensive Training count, and in
    // the start of the game the hire candidates.
    for s in 0..SLOTS {
        if let Some(p) = map.id(s as Slot).and_then(|id| game.player(id)) {
            use ffb_fast::players::{hire, name_key};
            use ffb_model::enums::PlayerType;
            // (m37 round 10) The free jump skills in the order the fast core computes
            // (`Players::skill_before`): a frog's Very Long Legs before Leap, any other
            // player's Pogo, Leap, Very Long Legs. A team file's extra skills can list them
            // otherwise.
            // (m37 r14) Held for real (`Raise::jump`): the engine's order where it is not the
            // rule's (a frog's, a team file's, a trained skill's).
            r.jump[s] = jump_code(p);
            r.hires.trainable_slots[s] = trainable(p);
            r.hires.categories_slots[s] = categories_of(p);
            // `players::Raise::zap_plain`: nothing temporary on the player as the table holds
            // him (the overlay, a tracked skill enhancement and a Wisdom grant apart: the table
            // of the grant shares its root's raise); else `Raise::temps`, his prayers' code.
            match temp_code(p) {
                Some((code, _)) => {
                    r.temps[s] = code;
                    // (m37 r18 step 3b) The bit is the table player's (a zapped player's
                    // original, [`zapped_forms`]); a frog's temporaries are known by his form.
                    if code == 0 {
                        r.zap_plain |= 1u64 << s;
                    }
                }
                // (m37 lane T r16) Every temporary a bb2025 player can hold is a code bit or
                // apart (the six player prayers, Intensive Training's one skill, the overlay's
                // Getting Even / Dodgy Snack / Baleful Hex, the tracked grants and the Wisdom
                // grant); any other is not converted, so the table's temporaries are always
                // known (`Raise::temps_known`, asserted at the zap).
                None => return Err(format!("player {}: a temporary the table's codes do not hold", p.id)),
            }
            let kind = match p.player_type {
                PlayerType::Star => hire::STAR,
                PlayerType::InfamousStaff => hire::STAFF,
                _ => 0,
            };
            if kind != 0 {
                r.hires.kind_slots[s] = kind;
                r.hires.name_slots[s] = name_key(p.name.as_bytes());
            }
        }
    }
    if game.turn_mode == ffb_model::enums::TurnMode::StartGame {
        hires_of(game, map, &mut r.hires)?;
    }
    Ok(r)
}

/// The table of a position's players with the raise candidates of its match, kept for the life
/// of the process: one per distinct content (a match has one, and a new one whenever a skill,
/// a stat or a property of a player changes in the engine), with the tables a raise leads to
/// (`TableX::build`). The newest are looked at first.
/// With a tracked skill enhancement (`grant`: the grant and the player of its slot without it)
/// the table names it and leads to the table without it (`TableX::build_granted`).
fn shared_table(
    players: Table,
    raise: ffb_fast::players::Raise,
    grant: TableGrant,
    wisdom: TableGrant,
) -> Result<&'static TableX, String> {
    static TABLES: std::sync::Mutex<Vec<&'static TableX>> = std::sync::Mutex::new(Vec::new());
    let base = |g: &ffb_fast::players::Grant, d: &PlayerData| {
        let mut t = players;
        t[g.slot as usize] = *d;
        t
    };
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    // (m37 r18) Both entries of the grant list: each leads to the table without it.
    if let (Some((g, dg)), Some((w, dw))) = (grant, wisdom) {
        let same = |t: &&'static TableX| {
            t.t == players
                && t.raise == raise
                && t.grant == Some(g)
                && t.wisdom == Some(w)
                && t.base().is_some_and(|b| b.t == base(&g, &dg))
                && t.wbase().is_some_and(|b| b.t == base(&w, &dw))
        };
        if let Some(t) = tables.iter().rev().find(|t| same(t)) {
            return Ok(t);
        }
        let t = keep_both_table(&players, &raise, (g, dg), (w, dw))?;
        tables.push(t);
        return Ok(t);
    }
    let either = grant.or(wisdom);
    let same = |t: &&'static TableX| {
        t.t == players
            && t.raise == raise
            && t.grant == grant.map(|(g, _)| g)
            && t.wisdom == wisdom.map(|(g, _)| g)
            && match (either, if grant.is_some() { t.base() } else { t.wbase() }) {
                (None, None) => t.base().is_none() && t.wbase().is_none(),
                (Some((g, d)), Some(b)) => b.t == base(&g, &d),
                _ => false,
            }
    };
    if let Some(t) = tables.iter().rev().find(|t| same(t)) {
        return Ok(t);
    }
    let t = match wisdom {
        Some(w) => keep_wisdom_table(&players, &raise, w)?,
        None => keep_table(&players, &raise, grant)?,
    };
    tables.push(t);
    Ok(t)
}

/// A tracked skill enhancement or a Wisdom grant of a table: the grant and the player of its
/// slot without it.
pub(crate) type TableGrant = Option<(ffb_fast::players::Grant, PlayerData)>;

/// `TableX::build` (or `build_granted` over the table without the enhancement) with every table
/// kept for the life of the process, once per content (`ffb_fast_start::game_start::keep_table`,
/// the store the fast core's own tables go to: `players::derive`).
pub(crate) fn keep_table(
    players: &Table,
    raise: &ffb_fast::players::Raise,
    grant: TableGrant,
) -> Result<&'static TableX, String> {
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut ffb_fast_start::game_start::keep_table;
    match grant {
        None if *raise == ffb_fast::players::Raise::NONE => Ok(keep(TableX::plain(*players))),
        None => TableX::build(players, raise, keep).ok_or_else(|| "raise candidates out of range".to_string()),
        Some((g, d)) => {
            let mut t = *players;
            t[g.slot as usize] = d;
            let base = keep_table(&t, raise, None)?;
            // A match that raises nobody keeps no candidates (`TableX::plain`).
            TableX::build_granted(players, &base.raise, g, base, keep).ok_or_else(|| "a tracked skill enhancement out of range".to_string())
        }
    }
}

/// `TableX::build_wisdom` over the table without the Wisdom grant, every table kept as
/// [`keep_table`] keeps them.
pub(crate) fn keep_wisdom_table(
    players: &Table,
    raise: &ffb_fast::players::Raise,
    (w, d): (ffb_fast::players::Grant, PlayerData),
) -> Result<&'static TableX, String> {
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut ffb_fast_start::game_start::keep_table;
    let mut t = *players;
    t[w.slot as usize] = d;
    let base = keep_table(&t, raise, None)?;
    TableX::build_wisdom(players, w, base, keep).ok_or_else(|| "a Wisdom of the White Dwarf grant out of range".to_string())
}

/// (m37 r18) A table with both entries of the grant list: the table without the tracked grant
/// (it holds the Wisdom grant: [`keep_wisdom_table`]) with the tracked grant made in it
/// (`players::derive`, the table the fast core reaches the same way). `dg` is the player of the
/// tracked grant's slot without it, `dw` the Wisdom grant's without it; on one player the table
/// without both holds him without the Wisdom grant's skill too (`players::without_wisdom`).
pub(crate) fn keep_both_table(
    players: &Table,
    raise: &ffb_fast::players::Raise,
    (g, dg): (ffb_fast::players::Grant, PlayerData),
    (w, dw): (ffb_fast::players::Grant, PlayerData),
) -> Result<&'static TableX, String> {
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut ffb_fast_start::game_start::keep_table;
    let refused = || "a tracked skill enhancement and a Wisdom grant the fast core does not hold together".to_string();
    if g.slot as usize >= SLOTS || w.slot as usize >= SLOTS {
        return Err(refused());
    }
    let mut without = *players;
    without[g.slot as usize] = dg;
    let wd = if g.slot == w.slot { ffb_fast::players::without_wisdom(&dg, w.skill) } else { dw };
    let wt = keep_wisdom_table(&without, raise, (w, wd))?;
    let t = ffb_fast::players::derive(wt, ffb_fast::players::Change::Tracked(g.slot), keep).ok_or_else(refused)?;
    if t.t != *players || t.grant != Some(g) || t.wisdom != Some(w) || t.wbase().map(|b| b.t[w.slot as usize]) != Some(dw) {
        return Err(refused());
    }
    Ok(t)
}

/// The players of a table with the grants of its root (the table, or the table without its
/// grant: `ffb_fast::players::build_grants`), made once per root for the life of the process.
/// Every position the bridge makes goes through here, so the fast core's table maker is set
/// here ([`remake`]).
pub(crate) fn players_of(t: &'static TableX) -> Players {
    use std::collections::HashMap;
    if !ffb_fast::players::remake_set() {
        ffb_fast::players::set_remake(remake);
    }
    ffb_fast::players::set_keep(ffb_fast_start::game_start::keep_table);
    ffb_fast::players::set_trainable_count(ffb_fast_start::game_start::trainable_count);
    static GRANTS: std::sync::Mutex<Option<HashMap<usize, Option<&'static ffb_fast::players::Grants>>>> = std::sync::Mutex::new(None);
    let root = t.root();
    let Some(root) = root else { return Players::shared(t) };
    let mut all = GRANTS.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    let g = *all.entry(root as *const TableX as usize).or_insert_with(|| {
        let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut ffb_fast_start::game_start::keep_table;
        ffb_fast::players::build_grants(root, keep).map(|g| &*Box::leak(Box::new(g)))
    });
    Players::with_grants(t, g)
}

/// The Wisdom of the White Dwarf grant a player holds (the enhancement `WISDOM_SOURCE`): the
/// granted skill and the player without it (`remove_enhancements(WISDOM_SOURCE)`, his overlay
/// entries split off as for the player). Refused: a grant of another skill, of several, or of a
/// skill the player has of his own.
fn wisdom_split(p: &ffb_model::model::player::Player, map: &SlotMap) -> Result<Option<(fe::SkillId, PlayerData)>, String> {
    use ffb_fast::players::{WISDOM_SKILLS, WISDOM_SOURCE};
    if !p.has_active_enhancement(WISDOM_SOURCE) {
        return Ok(None);
    }
    let skills: Vec<ffb_model::enums::SkillId> =
        p.temporary_skill_sources.iter().filter(|(s, _)| s == WISDOM_SOURCE).map(|(_, id)| *id).collect();
    let refused = || Err(format!("a Wisdom of the White Dwarf grant the fast core does not hold ({skills:?})"));
    let [s] = skills.as_slice() else { return refused() };
    let skill = fe::SkillId::from_u8(*s as u8);
    if !WISDOM_SKILLS.contains(&skill) {
        return refused();
    }
    let mut base = p.clone();
    base.remove_enhancements(WISDOM_SOURCE);
    if base.has_skill(*s) || base.has_active_enhancement(WISDOM_SOURCE) {
        return refused();
    }
    // (m37 r18) A tracked skill enhancement on the same player is held next to the grant: the
    // player without the Wisdom grant keeps it (the grant list's other entry).
    let (d, _, _) = player_split(&base, map)?;
    Ok(Some((skill, d)))
}

/// `Player.used_skills`.
pub fn player_used(p: &ffb_model::model::player::Player) -> SkillSet {
    let mut used = SkillSet::EMPTY;
    for s in &p.used_skills {
        used.insert(fe::SkillId::from_u8(*s as u8));
    }
    used
}

/// The source of the enhancement `Game::add_hatred` gives a player, before the keyword's name.
const GETTING_EVEN: &str = "Getting Even ";
/// The enhancement of the kick-off result (`handle_dodgy_snack`).
const DODGY_SNACK: &str = "Dodgy Snack";
/// The enhancement `StepBalefulHex` gives its target (the property `hasToMissTurn`).
const BALEFUL_HEX: &str = "Baleful Hex";
/// The index of `hasToMissTurn` in a `PropSet`.
const HAS_TO_MISS_TURN_INDEX: usize = ffb_fast::props::prop::HAS_TO_MISS_TURN.0 as usize;

/// `Keyword::for_name` of the newest server revision.
fn newest_keyword(name: &str) -> ffb_model::enums::Keyword {
    ffb_model::enums::Keyword::for_name_at(name, ffb_model::model::server_revision::ServerRevision::newest())
}

/// A model `Player` split into what the player table holds (the player without what he gained
/// or lost in this game by Getting Even and the Dodgy Snack) and his overlay entries (kind,
/// value), with his tracked skill enhancement (`Grant`) when he holds one: the skill and the
/// player without it (`remove_enhancements(skill name)`, the engine's own removal).
pub type Split = (PlayerData, Vec<(u8, u8)>, Option<(fe::SkillId, PlayerData)>);

pub fn player_split(p: &ffb_model::model::player::Player, map: &SlotMap) -> Result<Split, String> {
    let tracked = tracked_enhancements(p);
    let grant = match tracked.as_slice() {
        [] => None,
        [s] if GRANTS.contains(s) => Some(*s),
        _ => return Err(format!("a tracked skill enhancement ({tracked:?})")),
    };
    let (d, over, base) = split_overlay(p, map, grant.is_some())?;
    let Some(s) = grant else { return Ok((d, over, None)) };
    let mut without = base;
    without.remove_enhancements(s.category_and_name_for(ffb_model::enums::Rules::Bb2025).1);
    Ok((d, over, Some((fe::SkillId::from_u8(s as u8), player_data(&without, map)?))))
}

/// [`player_split`] without the grant: the player without his overlay entries, the entries,
/// and that player as a model `Player` (a clone of `p` without them).
fn split_overlay(
    p: &ffb_model::model::player::Player,
    map: &SlotMap,
    granted: bool,
) -> Result<(PlayerData, Vec<(u8, u8)>, ffb_model::model::player::Player), String> {
    use ffb_fast::state::{ov, snacked, stat};
    let data = |q: &ffb_model::model::player::Player| if granted { player_data_with_enhancements(q, map) } else { player_data(q, map) };
    let mut even: Vec<&str> = Vec::new();
    for (source, _) in &p.temporary_skill_sources {
        if source.starts_with(GETTING_EVEN) && !even.contains(&source.as_str()) {
            even.push(source);
        }
    }
    let snack = p.has_active_enhancement(DODGY_SNACK);
    let hex = p.has_active_enhancement(BALEFUL_HEX);
    if even.is_empty() && !snack && !hex {
        return Ok((data(p)?, Vec::new(), p.clone()));
    }
    let mut over = Vec::new();
    let mut base = p.clone();
    if hex {
        // The enhancement grants the property hasToMissTurn and nothing else; no other source
        // grants it.
        base.remove_enhancements(BALEFUL_HEX);
        let (with, without) = (data(p)?, data(&base)?);
        let mut expect = with;
        let mut temp = *with.temp_props();
        let i = HAS_TO_MISS_TURN_INDEX;
        temp.0[i >> 6] &= !(1u64 << (i & 63));
        expect.set_temp_props(temp);
        if expect != without || without.has_prop(ffb_fast::props::prop::HAS_TO_MISS_TURN) {
            return Err("a Baleful Hex enhancement that is not hasToMissTurn alone".into());
        }
        over.push((ov::HEX, 0));
    }
    if !even.is_empty() {
        // Each of these enhancements is the skill Hatred with the keyword as its value, and
        // nothing else (`add_hatred`). (m37 r14) Stripped by source: the element of the
        // source's own skill and value goes, so a temporary Hatred of another source (Intensive
        // Training's) stays as the table holds it (`remove_enhancements` would take the first
        // temporary Hatred, whichever source gave it).
        if p.temporary_skill_sources.iter().filter(|(s, _)| s.starts_with(GETTING_EVEN)).count() != even.len() {
            return Err("a Getting Even enhancement that is not one Hatred".into());
        }
        for source in &even {
            // The fast core gains only keywords of the match's players.
            let Some(k) = map.keyword(&source[GETTING_EVEN.len()..]) else {
                return Err(format!("a hatred gained by Getting Even of a keyword no player of the match has ({source})"));
            };
            let own = ffb_model::model::skill_def::SkillWithValue::with_value(ffb_model::enums::SkillId::Hatred, &source[GETTING_EVEN.len()..]);
            let Some(i) = base.temporary_skills.iter().rposition(|sw| *sw == own) else {
                return Err(format!("a Getting Even enhancement without its Hatred ({source})"));
            };
            // (`begin_enhancement` keys the source in every map, the empty ones too.)
            let more = base.temporary_stat_mods.iter().any(|m| m.0 == **source)
                || base.temporary_properties.iter().any(|(s, _)| s == source)
                || base.temporary_modifiers_map.iter().any(|(s, v)| s == source && !v.is_empty())
                || base.temporary_properties_map.iter().any(|(s, v)| s == source && !v.is_empty());
            if more {
                return Err(format!("a Getting Even enhancement with more than its Hatred ({source})"));
            }
            base.temporary_skills.remove(i);
            base.temporary_skill_sources.retain(|(s, _)| s != source);
            base.temporary_skills_map.retain(|(s, _)| s != source);
            base.temporary_modifiers_map.retain(|(s, _)| s != source);
            base.temporary_properties_map.retain(|(s, _)| s != source);
            over.push((ov::HATRED, k));
        }
    }
    if snack {
        base.remove_enhancements(DODGY_SNACK);
        over.push((ov::SNACK, 0));
    }
    let d = data(&base)?;
    // The fast core's Dodgy Snack: one decrement within the stat's limits. Any other set of
    // modifiers under that name, or another modifier whose limit it would take over, is not it.
    if snack
        && (snacked(d.stats[stat::MA], 1, 9) as i32 != p.movement_with_modifiers()
            || snacked(d.stats[stat::AV], 3, 11) as i32 != p.armour_with_modifiers()
            || [d.stats[stat::ST] as i32, d.stats[stat::AG] as i32, d.stats[stat::PA] as i32]
                != [p.strength_with_modifiers(), p.agility_with_modifiers(), p.passing_with_modifiers()])
    {
        return Err("a Dodgy Snack that is not MA - 1 and AV - 1 on the player's own stats".into());
    }
    Ok((d, over, base))
}

/// What the rules read of a model `Player` (F3.2), with everything he has now.
pub fn player_data(p: &ffb_model::model::player::Player, map: &SlotMap) -> Result<PlayerData, String> {
    // The end of an action removes the enhancement of a skill tracked outside the activation
    // (`mark_skills_tracked_outside_of_activation_and_remove_effects`): such an enhancement is
    // held only as the table's `Grant` (`player_split`).
    if let Some(s) = tracked_enhancements(p).first() {
        return Err(format!("a tracked skill enhancement ({s:?})"));
    }
    player_data_with_enhancements(p, map)
}

/// The skills of a model player whose usage is tracked outside the activation, whose effects
/// are removed at the end of the turn, and whose enhancement (under the skill's name) is
/// active: what `mark_skills_tracked_outside_of_activation_and_remove_effects` removes.
pub fn tracked_enhancements(p: &ffb_model::model::player::Player) -> Vec<ffb_model::enums::SkillId> {
    let rules = ffb_model::enums::Rules::Bb2025;
    p.all_skill_ids()
        .filter(|s| {
            let usage = s.usage_type_for(rules);
            usage.track_outside_activation()
                && usage.remove_effects_at_end_of_turn()
                && p.has_active_enhancement(s.category_and_name_for(rules).1)
        })
        .collect()
}

/// The tracked skill enhancements the fast core holds as a `Grant`: the ones whose grant and
/// removal are known (each grants under the skill's name what `remove_enhancements` takes away).
/// (m37 r18) Excuse Me, Are You a Zoat? (its Hypnotic Gaze, `players::tracked_enhancement`).
const GRANTS: [ffb_model::enums::SkillId; 5] = [
    ffb_model::enums::SkillId::FrenziedRush,
    ffb_model::enums::SkillId::SlashingNails,
    ffb_model::enums::SkillId::ShotToNothing,
    ffb_model::enums::SkillId::Incorporeal,
    ffb_model::enums::SkillId::ExcuseMeAreYouAZoat,
];

/// A keyword of a position as `evaluateHatredAvailability` compares it (`k.to_lowercase()`) is
/// what the fast core compares (`game_start::hatred_bits`): its official name or its custom
/// key, in some case (not blank, no spaces around it).
pub fn canonical_keyword(k: &str) -> bool {
    let lower = k.to_lowercase();
    match newest_keyword(k) {
        ffb_model::enums::Keyword::CUSTOM(c) => lower == c.key(),
        o => lower == o.get_name().to_lowercase(),
    }
}

/// The value `evaluateHatredAvailability` reads: of the player's skill with
/// `canRerollSingleSkull`, the value without the temporary ones ("" for none).
pub fn hatred_value(p: &ffb_model::model::player::Player) -> String {
    p.skill_id_with_property(ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_SKULL)
        .and_then(|h| p.skill_value_excluding_temporary_ones(h))
        .unwrap_or_default()
}

/// [`player_data`] without the refusal of a tracked skill enhancement.
fn player_data_with_enhancements(p: &ffb_model::model::player::Player, map: &SlotMap) -> Result<PlayerData, String> {
    let stats = [
        small(p.movement_with_modifiers(), "MA")?,
        small(p.strength_with_modifiers(), "ST")?,
        small(p.agility_with_modifiers(), "AG")?,
        small(p.passing_with_modifiers(), "PA")?,
        small(p.armour_with_modifiers(), "AV")?,
    ];
    let mut skills = SkillSet::EMPTY;
    for s in p.all_skill_ids() {
        skills.insert(fe::SkillId::from_u8(s as u8));
    }
    let mut temp = PropSet::EMPTY;
    for (_, key) in &p.temporary_properties {
        let i = PROP_KEYS.iter().position(|k| k == key).ok_or_else(|| format!("unknown property {key}"))?;
        temp.0[i >> 6] |= 1u64 << (i & 63);
    }
    let mut d = PlayerData::new(stats, skills, temp);
    d.base_agility = small(p.agility, "base AG")?;
    d.base_strength = small(p.strength, "base ST")?;
    d.wisdom_granted = p.has_active_enhancement("Granted by Wisdom of the White Dwarf");
    d.lineman = p.is_lineman;
    d.thrall = p.is_thrall;
    d.star = p.player_type == ffb_model::enums::PlayerType::Star;
    d.can_pass = p.passing != 0;
    d.niggling = small(p.niggling_injury_count(), "niggling injuries")?;
    // `getting_even_keywords`: the attacker's half (the newest revision's keyword table).
    for k in &p.keywords {
        if newest_keyword(k).is_can_get_even_with() {
            d.get_even |= match map.keyword(k) {
                Some(i) => 1u64 << i,
                None => ffb_fast::state::keyword::UNHELD,
            };
        }
    }
    // The defender's half: the values of his Hatred, each split on ';'. A keyword no player of
    // the match has takes nothing away.
    if p.has_skill_property_in(
        ffb_model::enums::Rules::Bb2025,
        ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_SKULL,
    ) {
        let mut hated: Vec<String> = p.temporary_skill_values(ffb_model::enums::SkillId::Hatred).into_iter().collect();
        hated.extend(p.skill_value_excluding_temporary_ones(ffb_model::enums::SkillId::Hatred));
        for v in hated {
            for part in v.split(';') {
                if let Some(i) = map.keyword(part) {
                    d.hates |= 1u64 << i;
                }
            }
        }
    }
    // `SkillMechanic::animosity_exists` (bb2025): the catcher's keywords, and the values of the
    // thrower's skill (`animosity_values`), both through `Keyword::for_name` and compared by
    // their lower-case names, which is the keyword of the fast core ("all" apart).
    let unheld = ffb_fast::state::keyword::UNHELD;
    for k in &p.keywords {
        d.keywords |= map.keyword(k).map_or(unheld, |i| 1u64 << i);
    }
    // `evaluateHatredAvailability`: the attacker's value against the defender's keywords.
    d.hatred = ffb_fast_start::game_start::hatred_bits(&hatred_value(p), &map.customs);
    if let Some(animosity) =
        p.skill_id_with_property(ffb_model::model::property::named_properties::NamedProperties::HAS_TO_ROLL_TO_PASS_BALL_ON)
    {
        let mut values: Vec<String> = p.temporary_skill_values(animosity).into_iter().collect();
        values.push(p.skill_value_excluding_temporary_ones(animosity).unwrap_or_else(|| "all".to_string()));
        for v in values {
            for part in v.split(';') {
                if newest_keyword(part).get_name().to_lowercase() == "all" {
                    d.animosity_all = true;
                }
                match map.keyword(part) {
                    Some(i) => d.animosity |= 1u64 << i,
                    // A keyword no player of the match has matches no catcher, unless the match
                    // has custom keywords that are not held.
                    None if map.customs.len() > ffb_fast::state::keyword::CUSTOMS => d.animosity |= unheld,
                    None => {}
                }
            }
        }
    }
    d.mighty_blow = small(p.get_skill_value_int(ffb_model::enums::SkillId::MightyBlow, 1), "Mighty Blow value")?;
    d.blood_lust = small(p.get_skill_value_int(ffb_model::enums::SkillId::BloodLust, 2), "Blood Lust value")?;
    // `StepEndTurn::report_secret_weapons_used`: the penalty value of the secret weapon.
    d.weapon_penalty = small(
        p.get_skill_int_value(ffb_model::model::property::named_properties::NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE),
        "secret weapon penalty",
    )?;
    d.loner = small(
        p.get_skill_int_value(ffb_model::model::property::named_properties::NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL),
        "Loner value",
    )?;
    // `UtilPlayer::is_passing_to_partner`: the value of his own Working in Tandem (the one
    // skill with `canPassToPartnerWithNoModifiers`).
    d.tandem = ffb_fast::state::tandem::of(p.skill_value_excluding_temporary_ones(ffb_model::enums::SkillId::WorkingInTandem).as_deref());
    Ok(d)
}

/// `Hires::categories_slots`: the player's `skill_categories_normal`, a bit per `SkillCategory`
/// discriminant (as the start's `Proto::categories`).
pub(crate) fn categories_of(p: &ffb_model::model::player::Player) -> u16 {
    let mut m = 0u16;
    for c in &p.skill_categories_normal {
        m |= 1 << (*c as u16);
    }
    m
}

/// (m37 r14) `players::Raise::jump` of a player: the code of his free jump skills in the
/// engine's order (`Player::all_skill_ids`), 0 where that is the order of `JUMP_ORDER`.
pub(crate) fn jump_code(p: &ffb_model::model::player::Player) -> u8 {
    use ffb_fast::players::jump;
    let code = jump::of_list(p.all_skill_ids().into_iter().map(|s| ffb_fast::enums::SkillId::from_u8(s as u8)));
    if code == jump::canonical(code) {
        0
    } else {
        code
    }
}

/// `Hires::trainable_slots`: the length of `IntensiveTrainingHandler::eligible_skills` (bb2025)
/// for the player with his starting and extra skills only (no temporary skill, no temporary
/// property), capped at 254: the skills of the ruleset in his position's normal categories he
/// does not have and `can_be_assigned_to` him (StrongArm and Bullseye need canThrowTeamMates,
/// LethalFlight canBeThrown, Saboteur getsSentOffAtEndOfDrive, every other skill no property of
/// his it conflicts with). Read without `has_skill`, which records coverage.
pub(crate) fn trainable(p: &ffb_model::model::player::Player) -> u8 {
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::factory::skill_factory::SkillFactory;
    use ffb_model::model::property::named_properties::NamedProperties as N;
    let categories = &p.skill_categories_normal;
    if categories.is_empty() {
        return 0;
    }
    let rules = Rules::Bb2025;
    let own = || p.starting_skills.iter().chain(p.extra_skills.iter()).map(|s| s.skill_id);
    let has = |s: SkillId| own().any(|o| o == s);
    let prop_in = |prop: &str| own().any(|o| o.properties_for(rules).contains(&prop));
    let prop_any = |prop: &str| own().any(|o| o.properties().contains(&prop));
    // The skills of the ruleset (`SkillFactory::get_skills` with `name_in`), made once.
    static RULESET: std::sync::OnceLock<Vec<SkillId>> = std::sync::OnceLock::new();
    let all = RULESET.get_or_init(|| {
        let mut v: Vec<SkillId> = SkillFactory::new().get_skills().filter(|s| SkillFactory::name_in(rules, *s).is_some()).collect();
        v.sort_by_key(|s| *s as u16);
        v.dedup();
        v
    });
    let mut seen = 0usize;
    for &s in all {
        if !categories.contains(&s.category_and_name_for(rules).0) || has(s) {
            continue;
        }
        let assignable = match s {
            SkillId::StrongArm | SkillId::Bullseye => prop_any(N::CAN_THROW_TEAM_MATES),
            SkillId::LethalFlight => prop_any(N::CAN_BE_THROWN),
            SkillId::Saboteur => prop_any(N::GETS_SENT_OFF_AT_END_OF_DRIVE),
            _ => !s.conflicting_properties_for(rules).iter().any(|c| prop_in(c)),
        };
        if assignable {
            seen += 1;
        }
    }
    seen.min(254) as u8
}

/// `Hires`' candidates (bb2025 `StepBuyInducements`): the roster's STAR positions
/// (`add_star_players`), INFAMOUS_STAFF positions (`add_staff`) and every other position but
/// IRREGULAR as a mercenary (`add_mercenaries`: the type MERCENARY and Loner), each made by the
/// engine's own `Player::from_position`, in the roster's order. Not held for a team: a roster of
/// more than `HIRE_CANDIDATES`, a repeated key or name within a kind, a cost that is no whole
/// thousand. Not hireable (`Hires::hireable`): a candidate with a custom keyword the match does
/// not hold (`SlotMap::of` adds the candidates' own, m37 r14: only one beyond
/// `keyword::CUSTOMS`), or one `player_data` refuses.
fn hires_of(game: &Game, map: &SlotMap, h: &mut ffb_fast::players::Hires) -> Result<(), String> {
    use ffb_fast::players::{hire, hire_key, name_key, HIRE_CANDIDATES};
    use ffb_model::enums::PlayerType;
    use ffb_model::option::game_option_id as o;
    use ffb_model::option::util_game_option::{get_int_option, is_option_enabled};
    let thousands = |v: i32| (v >= 0 && v % 1000 == 0 && v / 1000 <= u16::MAX as i32 - 1).then_some((v / 1000) as u16);
    let extra = get_int_option(game, o::INDUCEMENT_MERCENARIES_EXTRA_COST);
    h.merc_skill_cost = thousands(get_int_option(game, o::INDUCEMENT_MERCENARIES_SKILL_COST)).unwrap_or(u16::MAX);
    h.both = [is_option_enabled(game, o::ALLOW_STAR_ON_BOTH_TEAMS), is_option_enabled(game, o::ALLOW_STAFF_ON_BOTH_TEAMS)];
    for (t, team) in [&game.team_home, &game.team_away].into_iter().enumerate() {
        let Some(roster) = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team) else {
            // No roster: no rookie position (the dice are rolled, nobody joins); no hire.
            h.rookies_held[t] = true;
            continue;
        };
        let mut n = 0usize;
        let mut held = true;
        for pos in &roster.positions {
            let kind = match pos.player_type {
                PlayerType::Star => hire::STAR,
                PlayerType::InfamousStaff => hire::STAFF,
                PlayerType::Irregular => continue,
                _ => hire::MERCENARY,
            };
            if n >= HIRE_CANDIDATES {
                held = false;
                break;
            }
            let mut p = ffb_model::model::player::Player::from_position("hire candidate", pos.name.clone(), 0, pos);
            if kind == hire::MERCENARY {
                p.player_type = PlayerType::Mercenary;
                p.add_skill(ffb_model::enums::SkillId::Loner);
            }
            let custom = p.keywords.iter().any(|k| matches!(newest_keyword(k), ffb_model::enums::Keyword::CUSTOM(_)) && map.keyword(k).is_none());
            let cost = if kind == hire::MERCENARY { pos.cost + extra } else { pos.cost };
            let Some(cost) = thousands(cost) else {
                held = false;
                break;
            };
            let (key, name) = (hire_key(pos.id.as_bytes()), name_key(pos.name.as_bytes()));
            // (A name matters only for a star or staff hired by both teams: a mercenary's may repeat.)
            if (0..n).any(|i| h.kind[t][i] == kind && (h.key[t][i] == key || (kind != hire::MERCENARY && h.name[t][i] == name))) {
                held = false;
                break;
            }
            h.kind[t][n] = kind;
            h.key[t][n] = key;
            h.name[t][n] = name;
            h.cost[t][n] = cost;
            let d = if custom { Err(String::new()) } else { player_data(&p, map) };
            h.hireable[t][n] = d.is_ok();
            h.trainable[t][n] = trainable(&p);
            h.categories[t][n] = categories_of(&p);
            if kind == hire::MERCENARY && d.is_ok() {
                (h.merc_drop[t][n], h.merc_keep[t][n]) = merc_trainable(&p, h.trainable[t][n]);
            }
            h.data[t][n] = d.unwrap_or(PlayerData::EMPTY);
            n += 1;
        }
        // `StepRiotousRookies::riotous_player` of each rookie position
        // (`GameMechanic::riotous_rookies_position`'s candidates).
        let mut rookies = 0usize;
        h.rookies_held[t] = true;
        for pos in roster.positions.iter().filter(|p| (p.quantity == 12 || p.quantity == 16) && p.player_type != PlayerType::Irregular) {
            let mut p = ffb_model::model::player::Player::from_position("rookie", "rookie", 0, pos);
            p.player_type = PlayerType::RiotousRookie;
            p.add_skill(ffb_model::enums::SkillId::Loner);
            p.player_status = ffb_model::model::player_status::PlayerStatus::JOURNEYMAN;
            let custom = p.keywords.iter().any(|k| matches!(newest_keyword(k), ffb_model::enums::Keyword::CUSTOM(_)) && map.keyword(k).is_none());
            match player_data(&p, map) {
                Ok(d) if rookies < ffb_fast::players::ROOKIE_CANDIDATES && !custom => {
                    h.rookie[t][rookies] = d;
                    h.rookie_trainable[t][rookies] = trainable(&p);
                    h.rookie_categories[t][rookies] = categories_of(&p);
                    rookies += 1;
                }
                _ => {
                    h.rookies_held[t] = false;
                    break;
                }
            }
        }
        h.rookie_n[t] = if h.rookies_held[t] { rookies as u8 } else { 0 };
        h.held[t] = held;
        h.n[t] = if held { n as u8 } else { 0 };
        if !held {
            h.kind[t] = [0; HIRE_CANDIDATES];
            h.key[t] = [0; HIRE_CANDIDATES];
            h.name[t] = [0; HIRE_CANDIDATES];
            h.cost[t] = [0; HIRE_CANDIDATES];
            h.trainable[t] = [0; HIRE_CANDIDATES];
            h.categories[t] = [ffb_fast::players::CATEGORIES_UNKNOWN; HIRE_CANDIDATES];
            h.data[t] = [PlayerData::EMPTY; HIRE_CANDIDATES];
            h.hireable[t] = [false; HIRE_CANDIDATES];
            h.merc_drop[t] = [ffb_fast::state::SkillSet::EMPTY; HIRE_CANDIDATES];
            h.merc_keep[t] = [ffb_fast::state::SkillSet::EMPTY; HIRE_CANDIDATES];
        }
    }
    Ok(())
}

/// `Hires::merc_drop`, `Hires::merc_keep` of a mercenary candidate with the count `n`: per
/// skill he lacks, [`trainable`] of him with the skill added as `Player::add_skill` adds it (an
/// extra skill without a value) is `n - 1` (drop) or `n` (keep); a capped count keeps neither.
pub(crate) fn merc_trainable(p: &ffb_model::model::player::Player, n: u8) -> (ffb_fast::state::SkillSet, ffb_fast::state::SkillSet) {
    use ffb_fast::state::SkillSet;
    let (mut drop, mut keep) = (SkillSet::EMPTY, SkillSet::EMPTY);
    if n >= 254 {
        return (drop, keep);
    }
    for (skill, fast) in crate::enum_maps::SKILL_IDS {
        if p.starting_skills.iter().chain(p.extra_skills.iter()).any(|s| s.skill_id == skill) {
            continue;
        }
        let mut q = p.clone();
        q.extra_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: skill, value: None });
        let m = trainable(&q);
        if m + 1 == n {
            drop.insert(fast);
        } else if m == n {
            keep.insert(fast);
        }
    }
    (drop, keep)
}

/// The fields in which two positions differ, as text; empty when they are equal.
pub fn diff(engine: &Position, fast: &Position, map: &SlotMap) -> Vec<String> {
    let mut out = Vec::new();
    if engine.g != fast.g {
        out.push(format!("scalars: engine {:?} | fast {:?}", engine.g, fast.g));
    }
    if engine.target != fast.target {
        out.push(format!("target selection: engine {:?} | fast {:?}", engine.target, fast.target));
    }
    if engine.folded_blitz_target != fast.folded_blitz_target {
        out.push(format!(
            "folded blitz target: engine {} | fast {}",
            engine.folded_blitz_target, fast.folded_blitz_target
        ));
    }
    if engine.acting != fast.acting {
        out.push(format!("acting: engine {:?} | fast {:?}", engine.acting, fast.acting));
    }
    for (i, side) in ["home", "away"].iter().enumerate() {
        if engine.turn[i] != fast.turn[i] {
            out.push(format!("turn data {side}: engine {:?} | fast {:?}", engine.turn[i], fast.turn[i]));
        }
    }
    if engine.board.arrival_counter() != fast.board.arrival_counter() {
        out.push(format!(
            "arrival counter: engine {} | fast {}",
            engine.board.arrival_counter(),
            fast.board.arrival_counter()
        ));
    }
    if engine.board.chomps() != fast.board.chomps() {
        out.push(format!("chomps: engine {:?} | fast {:?}", engine.board.chomps(), fast.board.chomps()));
    }
    for s in 0..SLOTS as Slot {
        let e = (engine.board.coord(s), engine.board.state(s), engine.board.arrival(s));
        let f = (fast.board.coord(s), fast.board.state(s), fast.board.arrival(s));
        if e != f {
            out.push(format!("player {} (slot {s}): engine {e:?} | fast {f:?}", map.id(s).unwrap_or("-")));
        }
    }
    for s in 0..SLOTS {
        if engine.players[s] != fast.players[s] {
            out.push(format!(
                "player data {} (slot {s}): engine {:?} | fast {:?}",
                map.id(s as Slot).unwrap_or("-"),
                engine.players[s],
                fast.players[s]
            ));
        }
        if engine.used[s] != fast.used[s] {
            out.push(format!(
                "used skills {} (slot {s}): engine {:?} | fast {:?}",
                map.id(s as Slot).unwrap_or("-"),
                engine.used[s],
                fast.used[s]
            ));
        }
    }
    // (A table a raise led to does not know the player without the enhancement: its removal is
    // unported, and nothing else reads him.)
    if engine.players.grant() != fast.players.grant()
        || fast.players.base_player().is_some_and(|b| engine.players.base_player() != Some(b))
    {
        out.push(format!(
            "tracked skill enhancement: engine {:?} {:?} | fast {:?} {:?}",
            engine.players.grant(),
            engine.players.base_player(),
            fast.players.grant(),
            fast.players.base_player()
        ));
    }
    if engine.players.wisdom() != fast.players.wisdom() || engine.players.wisdom_base_player() != fast.players.wisdom_base_player() {
        out.push(format!(
            "Wisdom of the White Dwarf grant: engine {:?} {:?} | fast {:?} {:?}",
            engine.players.wisdom(),
            engine.players.wisdom_base_player(),
            fast.players.wisdom(),
            fast.players.wisdom_base_player()
        ));
    }
    // In expanded form: a Furious Outburst marker stands for its derived squares on both sides.
    if expanded_move_squares(engine) != expanded_move_squares(fast) {
        out.push(format!(
            "move squares: engine {:?} | fast {:?}",
            engine.move_squares.as_slice(),
            fast.move_squares.as_slice()
        ));
    }
    // The saved states of StepPassBlock as its JSON shows them (`runner::pass_block_states`
    // fills the engine's side); the saved acting player and thrower's old state have no JSON
    // key and are not compared here (they are compared once restored into the game).
    let (e, f) = (&engine.pass_block, &fast.pass_block);
    if e.states != f.states || e.home != f.home {
        out.push(format!("pass block states: engine {:?} {:?} | fast {:?} {:?}", e.home, e.states, f.home, f.states));
    }
    if let Err(e) = fast.board.check() {
        out.push(format!("fast board: {e}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{new_oracle_game, AgentKind, Player};
    use ffb_engine::game_engine::GameEngine;

    /// (m37 r12) Every bb2025 roster's raise positions (`InjuryMechanic::raise_positions` of a
    /// team carrying it) fit `RAISE_CANDIDATES`, and one roster (renegades) fills it.
    #[test]
    fn every_roster_raise_is_held() {
        use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
        use ffb_model::enums::Rules;
        let mechanic = ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new();
        let mut most = 0;
        for rj in ffb_model::data::loader::bb2025_rosters() {
            let roster = ffb_model::data::loader::roster_json_to_roster(&rj, Rules::Bb2025);
            let mut team = ffb_model::model::team::Team::default();
            team.roster = Some(Box::new(roster).into());
            let n = mechanic.raise_positions(&team, Rules::Bb2025).len();
            assert!(n <= ffb_fast::players::RAISE_CANDIDATES, "{} has {n} raise positions", rj.id);
            most = most.max(n);
        }
        assert_eq!(most, ffb_fast::players::RAISE_CANDIDATES);
    }

    /// The Furious Outburst form: the engine's list of the second move (47 derived squares and a
    /// held one with a dodge) becomes the held square and one marker, which expands to the same
    /// list; a list that is no radius set has no form; one derived square with a dodge neither.
    #[test]
    fn the_furious_outburst_squares_take_the_derived_form() {
        use ffb_fast::pstate::{BIT_ACTIVE, STANDING};
        use ffb_fast::fo_squares::{marker, radius_squares};
        let mut pos = Position::blank();
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(40, Coord::new(7, 5));
        pos.board.set_state(40, PState(STANDING));
        pos.acting.slot = 1;
        let mut sq = [Coord::NONE; 48];
        let k = radius_squares(&pos, Coord::new(5, 5), false, &mut sq);
        assert_eq!(k, 47);
        let mut all: Vec<MoveSq> = sq[..k].iter().map(|c| MoveSq { c: *c, dodge: 0, gfi: 0 }).collect();
        let held = MoveSq { c: Coord::new(9, 9), dodge: 2, gfi: 1 };
        all.insert(3, held);
        let form = furious_outburst_form(&pos, &all).unwrap();
        assert_eq!(form.as_slice(), [held, marker(Coord::new(5, 5), false)]);
        let mut back = pos;
        back.move_squares = form;
        let mut want = all.clone();
        want.sort_by_key(|m| (m.c.x, m.c.y));
        assert_eq!(expanded_move_squares(&back), want);
        // Not a radius set.
        let scattered: Vec<MoveSq> = (0..30i32).map(|i| MoveSq { c: Coord::new((i % 26) as i8, ((i * 7) % 15) as i8), dodge: 1, gfi: 0 }).collect();
        assert!(furious_outburst_form(&pos, &scattered).is_none());
        let mut odd = all.clone();
        odd[0].dodge = 1;
        assert!(furious_outburst_form(&pos, &odd).is_none());
    }

    /// At every decision of a game the conversion succeeds or names what it cannot hold, a
    /// converted position equals itself converted again, and the board agrees with the model's
    /// `player_at` on every pitch square.
    #[test]
    fn every_decision_of_a_lineman_game_converts() {
        let mut g = new_oracle_game(3, "lineman", "lineman");
        let mut p = Player::new(AgentKind::Random, 3);
        let (mut ok, refused) = (0, 0);
        while !g.is_finished() && g.current_prompt().is_some() {
            let map = SlotMap::of(g.game()).unwrap();
            match position_of(g.game(), &map) {
                Ok(pos) => {
                    ok += 1;
                    pos.board.check().unwrap();
                    let again = position_of(g.game(), &map).unwrap();
                    assert!(diff(&pos, &again, &map).is_empty());
                    for i in 0..ffb_fast::geom::SQUARES {
                        let c = Coord::from_index(i);
                        let want = g.game().field_model.player_at(FieldCoordinate::new(c.x as i32, c.y as i32))
                            .and_then(|id| map.slot(id)).unwrap_or(NO_SLOT);
                        assert_eq!(pos.board.player_at(c), want, "square {c:?}");
                    }
                }
                // A lineman game has no state the position does not hold.
                Err(why) => panic!("not converted: {why}"),
            }
            let side = g.active_side();
            let action = p.act(&g);
            if g.apply(side, action).is_err() {
                break;
            }
        }
        assert!(ok > 100, "converted {ok}, refused {refused}");
        assert!(refused < ok / 10, "converted {ok}, refused {refused}");
    }

    /// injury_type_bomb_with_modifier.rs `bombUsesMb`: the bb2025 modifier sets ignore
    /// `set_use_all` (armour_modifiers.rs / injury_modifiers.rs of bb2025), so the option is not
    /// held; the bomb options and `allowBrawlerOnBothBlocks` are option bits, `swoopDistance`
    /// a scalar.
    #[test]
    fn the_bomb_and_swoop_options_are_held() {
        use ffb_mechanics::modifiers::armor_modifiers::ArmorModifiers as _;
        use ffb_mechanics::modifiers::injury_modifiers::InjuryModifiers as _;
        let names = |use_all: bool| {
            let mut a = ffb_mechanics::modifiers::bb2025::armor_modifiers::Bb2025ArmorModifiers;
            a.set_use_all(use_all);
            let mut i = ffb_mechanics::modifiers::bb2025::injury_modifiers::Bb2025InjuryModifiers;
            i.set_use_all(use_all);
            let mut n: Vec<String> = a.values().iter().map(|m| m.get_name().to_owned()).collect();
            n.extend(i.values().iter().map(|m| m.get_name().to_owned()));
            n
        };
        assert_eq!(names(false), names(true));
        let g = new_oracle_game(3, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let mut game = g.game().clone();
        use ffb_model::option::game_option_id as O;
        let pos = position_of(&game, &map).unwrap();
        assert_eq!(pos.g.options & (opt::BOMB_BOUNCES_ON_EMPTY_SQUARES | opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER),
            opt::BOMB_BOUNCES_ON_EMPTY_SQUARES | opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER);
        assert_eq!(pos.g.options & (opt::CATCH_WORKS_FOR_BOMBS | opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER | opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS), 0);
        assert_eq!(pos.g.swoop_distance, 0);
        for (key, v) in [
            (O::BOMB_BOUNCES_ON_EMPTY_SQUARES, "false"),
            (O::CATCH_WORKS_FOR_BOMBS, "true"),
            (O::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER, "false"),
            (O::BOMBER_PLACED_PRONE_IGNORES_TURNOVER, "true"),
            (O::ALLOW_BRAWLER_ON_BOTH_BLOCKS, "true"),
            (O::BOMB_USES_MB, "true"),
            (O::SWOOP_DISTANCE, "3"),
        ] {
            game.options.set(key, v);
        }
        let pos = position_of(&game, &map).unwrap();
        assert_eq!(pos.g.options & (opt::BOMB_BOUNCES_ON_EMPTY_SQUARES | opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER), 0);
        assert_eq!(pos.g.options & (opt::CATCH_WORKS_FOR_BOMBS | opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER | opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS),
            opt::CATCH_WORKS_FOR_BOMBS | opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER | opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS);
        assert_eq!(pos.g.swoop_distance, 3);
    }

    /// A change of each kind in the engine's game shows in the diff.
    /// What `ffb_fast::reroll` takes from the engine's skill tables: the re-roll skills are
    /// usable every turn (the dialog then drops the team properties), and the sources are
    /// written to the step JSON under the names of `SOURCE_NAMES`.
    #[test]
    fn the_re_roll_skills_and_source_names_equal_the_engines() {
        use ffb_fast::reroll::{self, source};
        use ffb_model::enums::{Rules, SkillId};
        for (skill, src, action) in [
            (SkillId::Dodge, source::DODGE, "DODGE"),
            (SkillId::SureFeet, source::SURE_FEET, "GFI"),
            (SkillId::SureHands, source::SURE_HANDS, "PICKUP"),
        ] {
            assert!(skill.usage_type_for(Rules::Bb2025).is_usable_every_turn(), "{skill:?}");
            assert!(skill.reroll_sources_for(Rules::Bb2025).iter().any(|(a, _)| *a == action), "{skill:?}");
            let mut obj = serde_json::Map::new();
            let name = format!("{skill:?}");
            ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, None, Some(&name), None);
            assert_eq!(obj["reRollSource"], reroll::SOURCE_NAMES[src as usize - 1], "{skill:?}");
            assert_eq!(reroll::skill_of_source(src).map(|s| s as u8), Some(skill as u8));
        }
        let mut obj = serde_json::Map::new();
        ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, None, Some("TRR"), None);
        assert_eq!(obj["reRollSource"], reroll::SOURCE_NAMES[source::TEAM as usize - 1]);
        // StepMoveDodge records the source a command names (`handle_command_1121`): its own
        // list holds "Drive Bonus ReRoll" in the last code, the others as `SOURCE_NAMES`.
        use ffb_fast::steps::move_dodge;
        let mut obj = serde_json::Map::new();
        ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, None, Some("Drive Bonus ReRoll"), None);
        assert_eq!(obj["reRollSource"], move_dodge::SOURCE_NAMES[move_dodge::SRC_DRIVE_BONUS as usize - 1]);
        // ... and the Team Mascot a command names in the code of The Ballista (12-26: no dodge
        // re-roll), the others as `SOURCE_NAMES`.
        let mut obj = serde_json::Map::new();
        ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, None, Some("Team Mascot"), None);
        assert_eq!(obj["reRollSource"], move_dodge::SOURCE_NAMES[move_dodge::SRC_TEAM_MASCOT as usize - 1]);
        assert_eq!(reroll::SOURCE_NAMES[move_dodge::SRC_TEAM_MASCOT as usize - 1], "The Ballista");
        assert_eq!(move_dodge::SOURCE_NAMES[..3], reroll::SOURCE_NAMES[..3]);
        assert_eq!(move_dodge::SOURCE_NAMES[3..5], ["Pro", "Pro TRR"]);
        let mut obj = serde_json::Map::new();
        ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, None, Some("Team ReRoll"), None);
        assert_eq!(obj["reRollSource"], move_dodge::SOURCE_NAMES[source::TEAM as usize - 1]);
    }

    /// What the fast pass step takes from the engine's skill tables: which skill of regular
    /// usage re-rolls a pass (the one the step offers), which skills re-roll a pass at all (the
    /// re-roll dialog's skill), which skills a skill-use answer at the step acts on, and the
    /// JSON names of the two skill sources.
    #[test]
    fn the_pass_skills_equal_the_engines() {
        use ffb_engine::model::step_modifier::RerollHookState;
        use ffb_engine::step::{StepCommandStatus, StepId};
        use ffb_fast::reroll::{self, source};
        use ffb_model::enums::{Rules, SkillId, SkillUsageType};
        use ffb_model::model::property::named_properties::NamedProperties;
        let mut game = new_oracle_game(3, "lineman", "lineman").game().clone();
        // The fast interception step plays the 1121 flow without "Thrower has Stunty".
        for sw in [
            ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS,
            ffb_model::model::server_revision::sw::STUNTY_NO_EASIER_INTERCEPTION,
        ] {
            assert!(game.rules == Rules::Bb2025 && game.server_revision.is_on(sw));
        }
        // No bb2025 skill re-rolls an interception.
        for (skill, _) in crate::enum_maps::SKILL_IDS {
            assert!(!skill.reroll_sources_for(Rules::Bb2025).iter().any(|(a, _)| *a == "INTERCEPTION"), "{skill:?}");
        }
        for (skill, fast) in crate::enum_maps::SKILL_IDS {
            assert_eq!(skill as u8, fast as u8);
            let re_rolls = skill.reroll_sources_for(Rules::Bb2025).iter().any(|(a, _)| *a == "PASS");
            assert_eq!(re_rolls, matches!(skill, SkillId::Pass | SkillId::TheBallista), "{skill:?}");
            if re_rolls {
                assert_eq!(skill.usage_type() == SkillUsageType::Regular, skill == SkillId::Pass, "{skill:?}");
            }
            assert_eq!(
                skill.properties().contains(&NamedProperties::DONT_DROP_FUMBLES),
                matches!(skill, SkillId::SafePass | SkillId::SafeThrow),
                "{skill:?}"
            );
            assert_eq!(
                skill.properties().contains(&NamedProperties::CAN_ADD_STRENGTH_TO_PASS),
                skill == SkillId::StrongPassingGame,
                "{skill:?}"
            );
            for used in [true, false] {
                let mut hs = RerollHookState::default();
                let status = ffb_engine::skill_behaviour::dispatch::handle_skill_command(&mut game, StepId::Pass, &mut hs, skill, used);
                if matches!(skill, SkillId::Pass | SkillId::TheBallista) {
                    assert_eq!(status, StepCommandStatus::ExecuteStep, "{skill:?}");
                    assert_eq!(hs.re_rolled_action.as_deref(), Some("PASS"), "{skill:?}");
                    let src = if skill == SkillId::Pass { source::PASS } else { source::THE_BALLISTA };
                    let mut obj = serde_json::Map::new();
                    ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, hs.re_rolled_action.as_deref(), hs.re_roll_source.as_deref(), None);
                    assert_eq!(obj["reRolledAction"], reroll::ACTION_NAMES[reroll::action::PASS as usize - 1]);
                    if used {
                        assert_eq!(obj["reRollSource"], reroll::SOURCE_NAMES[src as usize - 1], "{skill:?}");
                        assert_eq!(reroll::skill_of_source(src).map(|s| s as u8), Some(skill as u8));
                    } else {
                        assert!(hs.re_roll_source.is_none());
                    }
                } else {
                    assert_ne!(status, StepCommandStatus::ExecuteStep, "{skill:?}");
                    assert!(hs.re_rolled_action.is_none() && hs.re_roll_source.is_none(), "{skill:?}");
                }
            }
        }
    }

    /// What the fast Dauntless step takes from the engine's tables: the three skills with a
    /// hook on the step, the one skill whose answer sets the status, the one whose answer
    /// records the re-roll, that no other skill re-rolls the action, and the JSON names of the
    /// step's re-roll state and status.
    #[test]
    fn the_dauntless_skills_equal_the_engines() {
        use ffb_engine::model::step_modifier::StepModifierTrait;
        use ffb_engine::step::action::block::step_dauntless::{DauntlessStatus, StepDauntless, StepDauntlessHookState, StepDauntlessState};
        use ffb_engine::step::{Step, StepId};
        use ffb_fast::steps::dauntless;
        use ffb_model::enums::{Rules, SkillId};
        use ffb_model::model::property::named_properties::NamedProperties;
        let mut game = new_oracle_game(3, "lineman", "lineman").game().clone();
        let registry = ffb_engine::skill_behaviour::registry::registry_for(Rules::Bb2025);
        let mut hooked: Vec<u16> = registry
            .behaviours_iter()
            .filter(|(_, sb)| sb.get_step_modifiers().iter().any(|m| m.applies_to(StepId::Dauntless)))
            .map(|(s, _)| *s as u16)
            .collect();
        hooked.sort();
        let mut want = vec![SkillId::BlindRage as u16, SkillId::Dauntless as u16, SkillId::Indomitable as u16];
        want.sort();
        assert_eq!(hooked, want);
        for (skill, fast) in crate::enum_maps::SKILL_IDS {
            assert_eq!(skill as u8, fast as u8);
            assert_eq!(
                skill.properties().contains(&NamedProperties::CAN_DOUBLE_STRENGTH_AFTER_DAUNTLESS),
                skill == SkillId::Indomitable,
                "{skill:?}"
            );
            if skill != SkillId::BlindRage {
                assert!(!skill.reroll_sources_for(Rules::Bb2025).iter().any(|(a, _)| *a == "DAUNTLESS"), "{skill:?}");
            }
            for used in [true, false] {
                let mut hs = StepDauntlessHookState { state: StepDauntlessState::default(), outcome: None };
                ffb_engine::skill_behaviour::dispatch::handle_skill_command(&mut game, StepId::Dauntless, &mut hs, skill, used);
                let s = &hs.state;
                match skill {
                    SkillId::Indomitable => {
                        let want = if used { DauntlessStatus::SkillChoiceYes } else { DauntlessStatus::SkillChoiceNo };
                        assert_eq!(s.status, Some(want));
                        assert!(s.re_rolled_action.is_none() && s.re_roll_source.is_none());
                    }
                    SkillId::BlindRage => {
                        assert!(s.status.is_none());
                        assert_eq!(s.re_rolled_action.as_deref(), Some("DAUNTLESS"));
                        assert_eq!(s.re_roll_source.as_deref(), used.then_some("Blind Rage"));
                    }
                    _ => assert!(s.status.is_none() && s.re_rolled_action.is_none() && s.re_roll_source.is_none(), "{skill:?}"),
                }
            }
        }
        // The names in the step's JSON.
        for (source, name) in [("TRR", dauntless::SOURCE_NAMES[0]), ("Blind Rage", dauntless::SOURCE_NAMES[1])] {
            let mut obj = serde_json::Map::new();
            ffb_engine::step::abstract_step_with_re_roll::re_roll_json(&mut obj, Some("DAUNTLESS"), Some(source), None);
            assert_eq!(obj["reRolledAction"], dauntless::ACTION_NAMES[0]);
            assert_eq!(obj["reRollSource"], name);
        }
        for (status, name) in [
            (DauntlessStatus::WaitingForSkillUse, dauntless::STATUS_NAMES[0]),
            (DauntlessStatus::SkillChoiceYes, dauntless::STATUS_NAMES[1]),
            (DauntlessStatus::SkillChoiceNo, dauntless::STATUS_NAMES[2]),
        ] {
            let mut step = StepDauntless::new();
            step.state.status = Some(status);
            let mut obj = serde_json::Map::new();
            step.json_fields(Rules::Bb2025, &mut obj);
            assert_eq!(obj["status"], name);
        }
    }

    /// `Game::add_hatred` for the home team's third player.
    fn gain_hatred(x: &mut Game) {
        let id = x.team_home.players[2].id.clone();
        let orc = ffb_model::model::keyword::Keyword::for_name_at("Orc", ffb_model::model::server_revision::ServerRevision::newest());
        ffb_model::model::change::model_change_processor::add_hatred(x, &id, orc).unwrap();
    }

    /// The enhancement of `handle_dodgy_snack` for the away team's second player.
    fn eat_snack(x: &mut Game) {
        use ffb_model::model::player::{stat_limit, STAT_AV, STAT_MA};
        let p = &mut x.team_away.players[1];
        p.add_temporary_stat_mod_limited("Dodgy Snack", STAT_MA, -1, stat_limit(ffb_model::enums::Rules::Bb2025, STAT_MA));
        p.add_temporary_stat_mod_limited("Dodgy Snack", STAT_AV, -1, stat_limit(ffb_model::enums::Rules::Bb2025, STAT_AV));
    }

    /// What a player gained by Getting Even and lost to the Dodgy Snack is in the overlay, and
    /// the player table is the one of the game without them; the stats the fast core reads
    /// through the overlay are the engine's. The keyword names are the engine's, in its order.
    /// The keyword masks of the player table give the engine's own `animosity_exists` (bb2025
    /// `SkillMechanic`) for every thrower value and catcher keyword list tried.
    #[test]
    fn the_animosity_masks_answer_as_the_engines_mechanic() {
        use ffb_mechanics::skill_mechanic::SkillMechanic as _;
        use ffb_model::model::skill_def::SkillWithValue;
        let g = new_oracle_game(3, "lineman", "lineman");
        let values: [Option<&str>; 9] =
            [None, Some("all"), Some("ALL"), Some("Goblin"), Some("goblin;Troll"), Some("Slann"), Some(" dark ELF ;Orc"), Some("Pirate"), Some("Orc;")];
        let keyword_lists: [&[&str]; 7] = [&[], &["Goblin"], &["Lineman", "troll"], &["Slann"], &["Dark Elf", "Human"], &[""], &["all"]];
        let mut rolls = 0;
        for temporary in [None, Some("Human"), Some("all")] {
            for value in values {
                for keywords in keyword_lists {
                    let mut game = g.game().clone();
                    // Another player of the match carries the custom keywords, so they are held.
                    game.team_away.players[0].keywords = vec!["Slann".into(), "dark elf".into()];
                    let thrower = &mut game.team_home.players[1];
                    thrower.starting_skills.push(match value {
                        Some(v) => SkillWithValue::with_value(ffb_model::enums::SkillId::Animosity, v),
                        None => SkillWithValue::new(ffb_model::enums::SkillId::Animosity),
                    });
                    if let Some(v) = temporary {
                        thrower.temporary_skills.push(SkillWithValue::with_value(ffb_model::enums::SkillId::Animosity, v));
                    }
                    game.team_home.players[2].keywords = keywords.iter().map(|k| k.to_string()).collect();
                    let want = {
                        let _at = ffb_model::model::server_revision::LoadingRevision::set(game.server_revision);
                        ffb_mechanics::bb2025::skill_mechanic::SkillMechanic::new()
                            .animosity_exists(&game.team_home.players[1], &game.team_home.players[2])
                    };
                    let map = SlotMap::of(&game).unwrap();
                    let mut pos = position_of(&game, &map).unwrap();
                    pos.g.thrower = 1;
                    let got = ffb_fast::steps::pass_steps::animosity::animosity_exists(&pos, 3);
                    assert_eq!(got, Some(want), "temporary {temporary:?} value {value:?} catcher {keywords:?}");
                    rolls += want as u32;
                    // A thrower without the skill rolls for nobody.
                    pos.g.thrower = 3;
                    assert_eq!(ffb_fast::steps::pass_steps::animosity::animosity_exists(&pos, 3), Some(false));
                }
            }
        }
        assert!(rolls > 40 && rolls < 3 * 9 * 7 - 20, "{rolls}");
    }

    /// bb2025 `StepBlockRoll` / `StepBlockRollMultiple` `evaluateHatredAvailability`'s
    /// `hatredPresent` (the value of the Hatred skill without the temporary ones, in lower case,
    /// contains a keyword of the defender in lower case) for every value and keyword list tried:
    /// `PlayerData::hatred_of` of the converted players gives it, or `None` only for a keyword no
    /// player of the match holds. A keyword that is not its name or key refuses the game.
    #[test]
    fn the_hatred_bits_answer_as_the_engines_test() {
        use ffb_model::model::skill_def::SkillWithValue;
        let g = new_oracle_game(3, "lineman", "lineman");
        let values: [Option<&str>; 7] = [None, Some(""), Some("Undead"), Some("high ELF;Dwarf"), Some("Slann"), Some("trollslayer"), Some("Big Guy")];
        let keyword_lists: [&[&str]; 6] = [&[], &["Undead"], &["Elf", "Lineman"], &["slann"], &["Dwarf", "Troll"], &["Big Guy"]];
        let mut present = 0;
        for value in values {
            for keywords in keyword_lists {
                for temporary in [false, true] {
                    let mut game = g.game().clone();
                    game.team_away.players[0].keywords = vec!["Slann".into()];
                    let attacker = &mut game.team_home.players[1];
                    if let Some(v) = value {
                        attacker.starting_skills.push(SkillWithValue::with_value(ffb_model::enums::SkillId::Hatred, v));
                    }
                    if temporary {
                        attacker.temporary_skills.push(SkillWithValue::with_value(ffb_model::enums::SkillId::Hatred, "Lineman"));
                    }
                    game.team_away.players[2].keywords = keywords.iter().map(|k| k.to_string()).collect();
                    let a = &game.team_home.players[1];
                    let hated = a
                        .skill_id_with_property(ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_SKULL)
                        .and_then(|h| a.skill_value_excluding_temporary_ones(h))
                        .unwrap_or_default()
                        .to_lowercase();
                    let want = game.team_away.players[2].keywords.iter().any(|k| !hated.is_empty() && hated.contains(&k.to_lowercase()));
                    let map = SlotMap::of(&game).unwrap();
                    let pos = position_of(&game, &map).unwrap();
                    let got = pos.players[1].hatred_of(&pos.players[34]);
                    assert_eq!(got, Some(want), "value {value:?} temporary {temporary} defender {keywords:?}");
                    present += want as u32;
                }
            }
        }
        assert!(present >= 8, "{present}");
        // A keyword in another case than its name or key, with a Hatred in the match.
        let mut game = g.game().clone();
        game.team_home.players[1].starting_skills.push(SkillWithValue::with_value(ffb_model::enums::SkillId::Hatred, "Elf"));
        game.team_away.players[2].keywords = vec![" Elf".into()];
        let map = SlotMap::of(&game).unwrap();
        assert!(position_of(&game, &map).err().is_some_and(|e| e.contains("the Hatred test")));
    }

    #[test]
    fn the_overlay_holds_the_hatred_and_the_snack_apart_from_the_table() {
        use ffb_fast::state::{keyword, ov, OvEntry};
        for (i, k) in ffb_model::model::keyword::Keyword::OFFICIAL.iter().enumerate() {
            assert_eq!(keyword::NAMES[i], k.get_name());
        }
        assert_eq!(keyword::NAMES.len(), keyword::OFFICIAL);
        let g = new_oracle_game(3, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        for (i, name) in keyword::NAMES.iter().enumerate() {
            assert_eq!(map.keyword(name), Some(i as u8));
        }
        assert_eq!(map.keyword("Pirate"), None);
        // The custom keywords of the match's players follow the official ones, by their key.
        let mut with = g.game().clone();
        with.team_away.players[0].keywords.push("Slann".into());
        with.team_home.players[4].keywords.push(" dark elf ".into());
        with.team_home.players[5].keywords.push("Dark Elf".into());
        let customs = SlotMap::of(&with).unwrap();
        assert_eq!(customs.customs, ["dark elf", "slann"]);
        assert_eq!((customs.keyword("DARK ELF"), customs.keyword("slann"), customs.keyword("Pirate")), (Some(45), Some(46), None));
        let d = player_data(&with.team_home.players[4], &customs).unwrap();
        assert_eq!(d.get_even & (1 << 45), 1 << 45);
        assert_eq!(player_data(&with.team_home.players[4], &map).unwrap().get_even & keyword::UNHELD, keyword::UNHELD);
        let base = position_of(g.game(), &map).unwrap();
        assert!(!base.g.overlay.any());
        let mut game = g.game().clone();
        gain_hatred(&mut game);
        eat_snack(&mut game);
        let pos = position_of(&game, &map).unwrap();
        let hater = map.slot(&game.team_home.players[2].id).unwrap();
        let eater = map.slot(&game.team_away.players[1].id).unwrap();
        assert_eq!(
            pos.g.overlay.entries(),
            &[OvEntry { slot: hater, kind: ov::HATRED, value: 22 }, OvEntry { slot: eater, kind: ov::SNACK, value: 0 }]
        );
        assert_eq!(pos.g.overlay.hated(hater), 1 << 22);
        for s in 0..SLOTS {
            assert_eq!(pos.players[s], base.players[s], "slot {s}");
        }
        let p = &game.team_away.players[1];
        assert_eq!((pos.ma(eater) as i32, pos.av(eater) as i32), (p.movement_with_modifiers(), p.armour_with_modifiers()));
        assert_eq!(pos.ma(eater), base.ma(eater) - 1);
        assert_eq!((pos.ma(hater), pos.av(hater)), (base.ma(hater), base.av(hater)));
        // Another set of modifiers under the name is not the fast core's snack.
        game.team_away.players[1].add_temporary_stat_mod("Dodgy Snack", ffb_model::model::player::STAT_MA, -1);
        assert!(position_of(&game, &map).is_err());
    }

    /// The Baleful Hex as `StepBalefulHex` gives it (`begin_enhancement` and the property
    /// hasToMissTurn under its name) is the overlay entry `ov::HEX`, not the table's property.
    #[test]
    fn the_overlay_holds_the_baleful_hex_apart_from_the_table() {
        use ffb_fast::state::{ov, OvEntry};
        let g = new_oracle_game(3, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let base = position_of(g.game(), &map).unwrap();
        let mut game = g.game().clone();
        let p = &mut game.team_away.players[2];
        p.begin_enhancement(BALEFUL_HEX);
        p.add_temporary_properties(BALEFUL_HEX, &[ffb_model::model::property::NamedProperties::HAS_TO_MISS_TURN]);
        let hexed = map.slot(&game.team_away.players[2].id).unwrap();
        let pos = position_of(&game, &map).unwrap();
        assert_eq!(pos.g.overlay.entries(), &[OvEntry { slot: hexed, kind: ov::HEX, value: 0 }]);
        assert!(pos.has_to_miss_turn(hexed) && !base.has_to_miss_turn(hexed));
        for s in 0..SLOTS {
            assert_eq!(pos.players[s], base.players[s], "slot {s}");
        }
        // Another property under the name is not the fast core's hex.
        game.team_away.players[2].add_temporary_properties(BALEFUL_HEX, &["canBlastRemotePlayer"]);
        assert!(position_of(&game, &map).is_err());
    }

    /// `temp_code` and `zap_entries` (start lane, fifth hand-back): a hexed player's table is
    /// the plain one (the overlay holds the hex; `zap_plain` as the fast core keeps it); a zapped
    /// player with Iron Man is held: the frog is `zapped` with the prayer (`temp::apply`), the
    /// original is the zap's copy with the live player's temporaries (`restore_original`: the
    /// Wisdom grant taken away after the zap is gone from him too), and the unzapped game reads
    /// the table the fast core's unzap makes (`Players::unzapped`: the same content, the same
    /// table).
    #[test]
    fn a_zapped_player_is_held_with_his_prayers_and_his_original_as_the_unzap_gives_him() {
        use ffb_fast::players::temp;
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        let g = new_oracle_game(3, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let base = position_of(g.game(), &map).unwrap();
        let mut hexed = g.game().clone();
        let p = &mut hexed.team_away.players[2];
        p.begin_enhancement(BALEFUL_HEX);
        p.add_temporary_properties(BALEFUL_HEX, &[ffb_model::model::property::NamedProperties::HAS_TO_MISS_TURN]);
        assert_eq!(position_of(&hexed, &map).unwrap().players.identity(), base.players.identity());
        let mut game = g.game().clone();
        let id = game.team_away.players[2].id.clone();
        let slot = map.slot(&id).unwrap() as usize;
        let p = game.player_mut(&id).unwrap();
        p.begin_enhancement("Iron Man");
        p.add_temporary_stat_mod_limited("Iron Man", ffb_model::model::player::STAT_AV, 1, (3, 11));
        let prayed = position_of(&game, &map).unwrap();
        assert_eq!((prayed.players.raise().temps[slot], prayed.players.raise().zap_plain >> slot & 1), (temp::AV_UP, 0));
        assert_eq!(Some(prayed.players[slot]), temp::apply(&base.players[slot], temp::AV_UP));
        game.player_mut(&id).unwrap().add_prayer_skill(ffb_fast::players::WISDOM_SOURCE, ffb_model::enums::SkillId::Dauntless, None);
        let original = game.player(&id).unwrap().clone();
        let (pid, name) = (original.position_id.clone(), original.name.clone());
        game.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020(pid, name)));
        game.player_mut(&id).unwrap().remove_enhancements(ffb_fast::players::WISDOM_SOURCE);
        let zapped = position_of(&game, &map).unwrap();
        // (m37 r18 step 3b) The table holds the original (the prayed game's table), the
        // position his frog form and the entry; the frog's code is his original's, known.
        assert_eq!(zapped.players.identity(), prayed.players.identity());
        assert_eq!(zapped.players.zap_held(), 1);
        assert!(zapped.players.has_zap_entry(slot as Slot));
        let r = zapped.players.raise();
        assert_eq!((r.temps[slot], r.zap_plain >> slot & 1), (temp::AV_UP, 0));
        assert!(zapped.players.temps_known(slot as Slot));
        let frog = temp::apply(&ffb_fast::players::frog(&base.players[slot]), temp::AV_UP);
        assert_eq!(Some(zapped.players[slot]), frog);
        assert!(!zapped.g.drive_end_unheld);
        let mut fast = zapped.players;
        assert_eq!(fast.unzap_all(), (1u64 << slot, 0));
        assert!(game.unzap_player(&id));
        let unzapped = position_of(&game, &map).unwrap();
        assert_eq!(fast.identity(), unzapped.players.identity());
        assert_eq!(fast.canon(), unzapped.players.canon());
        assert_eq!(fast[slot], prayed.players[slot]);
    }

    #[test]
    fn a_changed_field_shows_in_the_diff() {
        let mut g = new_oracle_game(3, "lineman", "lineman");
        let mut p = Player::new(AgentKind::Random, 3);
        for _ in 0..60 {
            let side = g.active_side();
            let action = p.act(&g);
            g.apply(side, action).unwrap();
        }
        let map = SlotMap::of(g.game()).unwrap();
        let base = position_of(g.game(), &map).unwrap();
        let changes: Vec<(&str, Box<dyn Fn(&mut Game)>)> = vec![
            ("half", Box::new(|x| x.half += 1)),
            ("home_playing", Box::new(|x| x.home_playing = !x.home_playing)),
            ("stalling", Box::new(|x| x.stalling = !x.stalling)),
            ("score", Box::new(|x| x.game_result.away.score += 1)),
            ("penalty score", Box::new(|x| x.game_result.home.penalty_score += 1)),
            ("ball", Box::new(|x| x.field_model.ball_coordinate = Some(FieldCoordinate::new(0, 0)))),
            ("ball_moving", Box::new(|x| x.field_model.ball_moving = !x.field_model.ball_moving)),
            ("rerolls", Box::new(|x| x.turn_data_home.rerolls += 1)),
            ("blitz_used", Box::new(|x| x.turn_data_away.blitz_used = !x.turn_data_away.blitz_used)),
            ("turn_nr", Box::new(|x| x.turn_data_away.turn_nr += 1)),
            ("blitzing player", Box::new(|x| {
                x.turn_data_home.blitzing_player_id = match x.turn_data_home.blitzing_player_id {
                    Some(_) => None,
                    None => Some(x.team_home.players[2].id.clone()),
                };
            })),
            ("target selection", Box::new(|x| {
                x.field_model.target_selection_state = match x.field_model.target_selection_state {
                    Some(_) => None,
                    None => Some(Default::default()),
                };
            })),
            ("target committed", Box::new(|x| {
                let mut t = x.field_model.target_selection_state.clone().unwrap_or_default();
                t.committed = !t.committed;
                t.select();
                x.field_model.target_selection_state = Some(t);
            })),
            ("trap doors", Box::new(|x| {
                if x.field_model.trap_doors.is_empty() {
                    x.field_model.add_trap_door(FieldCoordinate::new(19, 13));
                    x.field_model.add_trap_door(FieldCoordinate::new(6, 1));
                } else {
                    x.field_model.clear_trap_doors();
                }
            })),
            ("folded blitz target", Box::new(|x| {
                x.folded_blitz_target = match x.folded_blitz_target {
                    Some(_) => None,
                    None => Some(x.team_away.players[1].id.clone()),
                };
            })),
            ("wizard", Box::new(|x| x.turn_data_home.inducement_set.add_inducement(
                ffb_model::inducement::inducement::Inducement::new("wizard", 1, vec![ffb_model::inducement::usage::Usage::SPELL])))),
            ("rock", Box::new(|x| x.turn_data_away.inducement_set.add_inducement(
                ffb_model::inducement::inducement::Inducement::new("throwARock", 1, vec![ffb_model::inducement::usage::Usage::THROW_ROCK])))),
            ("weather mage", Box::new(|x| x.turn_data_away.inducement_set.add_inducement(
                ffb_model::inducement::inducement::Inducement::new("weatherMage", 1, vec![ffb_model::inducement::usage::Usage::CHANGE_WEATHER])))),
            ("base agility", Box::new(|x| x.team_home.players[0].agility += 1)),
            ("base strength", Box::new(|x| x.team_home.players[0].strength += 1)),
            ("thrall", Box::new(|x| x.team_home.players[1].is_thrall ^= true)),
            ("star", Box::new(|x| {
                use ffb_model::enums::PlayerType;
                let p = &mut x.team_home.players[1];
                p.player_type = if p.player_type == PlayerType::Star { PlayerType::Regular } else { PlayerType::Star };
            })),
            ("pastries", Box::new(|x| x.turn_data_home.inducement_set.add_inducement(
                ffb_model::inducement::inducement::Inducement::new("bretonnianPastries", 1, vec![ffb_model::inducement::usage::Usage::KNOCKOUT_RESERVE])))),
            ("mascot", Box::new(|x| x.turn_data_home.inducement_set.add_inducement(
                ffb_model::inducement::inducement::Inducement::new("teamMascot", 1, vec![ffb_model::inducement::usage::Usage::CONDITIONAL_REROLL])))),
            ("loner value", Box::new(|x| x.team_away.players[3].starting_skills.push(
                ffb_model::model::skill_def::SkillWithValue::with_value(ffb_model::enums::SkillId::Loner, "4")))),
            ("masters of undeath", Box::new(|x| x.team_away.special_rules.push(
                ffb_model::model::SpecialRule::MASTERS_OF_UNDEATH.get_rule_name().into()))),
            ("get-even keyword", Box::new(|x| x.team_home.players[1].keywords.push("Troll".into()))),
            ("hated keyword", Box::new(|x| x.team_home.players[1].starting_skills.push(
                ffb_model::model::skill_def::SkillWithValue::with_value(ffb_model::enums::SkillId::Hatred, "orc;Elf")))),
            ("gained hatred", Box::new(gain_hatred)),
            ("dodgy snack", Box::new(eat_snack)),
            ("pass skill used", Box::new(|x| x.pass_skill_used = !x.pass_skill_used)),
            ("pass result", Box::new(|x| x.pass_result = Some("INACCURATE".into()))),
            ("interceptor", Box::new(|x| x.pass_interceptor_id = Some(x.team_away.players[0].id.clone()))),
            ("interceptor chosen", Box::new(|x| x.interceptor_chosen = !x.interceptor_chosen)),
            ("using Blast It", Box::new(|x| x.using_blast_it = Some(true))),
            ("pass old turn mode", Box::new(|x| x.pass_old_turn_mode = Some(ffb_model::enums::TurnMode::Regular))),
            ("acting move", Box::new(|x| x.acting_player.current_move += 1)),
            ("acting flag", Box::new(|x| x.acting_player.has_blocked = !x.acting_player.has_blocked)),
            ("acted", Box::new(|x| {
                let id = x.team_home.players[5].id.clone();
                x.turn_data_home.acted_player_ids.push(id);
            })),
            ("player square", Box::new(|x| {
                let id = x.team_home.players[0].id.clone();
                x.field_model.set_player_coordinate(&id, FieldCoordinate::new(25, 14));
            })),
            ("player state", Box::new(|x| {
                let id = x.team_away.players[0].id.clone();
                let st = x.field_model.player_state(&id).unwrap();
                x.field_model.set_player_state(&id, st.change_confused(!st.is_confused()));
            })),
        ];
        for (name, change) in changes {
            let mut game = g.game().clone();
            change(&mut game);
            let pos = position_of(&game, &map).unwrap();
            assert!(!diff(&base, &pos, &map).is_empty(), "{name} changed, the diff is empty");
        }
    }

    /// The PRAYER steps the fast `StepPrayers` pushes are the engine's, roll for roll and team
    /// for team, on the same collections stream (`step_prayers.rs`
    /// `prayer_rolls_are_unique_within_sequence`, `tv_gap_awards_prayers_to_underdog`); and the
    /// bb2025 prayer table is the one `steps::prayer::roll` names.
    #[test]
    fn the_prayer_rolls_are_the_engines() {
        use ffb_engine::step::{Step, StepParameter};
        use ffb_fast::dice::SeededDice;
        use ffb_fast::steps::prayer;
        use ffb_model::factory::prayer_factory::PrayerFactory as _;
        for (n, (tv_home, tv_away, bought_home, bought_away)) in
            [(800_000, 1_000_000, 0, 0), (1_000_000, 1_000_000, 2, 3), (1_400_000, 1_000_000, 1, 0), (0, 2_000_000, 0, 16)].into_iter().enumerate()
        {
            for seed in 0..8i64 {
                let collections_seed = seed * 7919 + n as i64;
                let mut state = new_oracle_game(3, "goblin", "human");
                let game = &mut state.game;
                game.collections_rng = ffb_model::model::game::CollectionsRng::new(ffb_model::util::java_random::JavaRandom::new(collections_seed));
                let mut step = ffb_engine::step::bb2025::start::step_prayers::StepPrayers::new();
                for p in [
                    StepParameter::TvHome(tv_home),
                    StepParameter::TvAway(tv_away),
                    StepParameter::PrayersBoughtHome(bought_home),
                    StepParameter::PrayersBoughtAway(bought_away),
                ] {
                    assert!(step.set_parameter(&p));
                }
                let out = step.start(game, &mut ffb_model::util::rng::GameRng::new(0));
                let want: Vec<(i16, i16)> = out
                    .pushes
                    .iter()
                    .flatten()
                    .map(|e| {
                        let roll = e.params.iter().find_map(|p| if let StepParameter::PrayerRoll(r) = p { Some(*r as i16) } else { None }).unwrap();
                        let home = e.params.iter().any(|p| matches!(p, StepParameter::TeamId(t) if *t == game.team_home.id));
                        (roll, 1 + home as i16)
                    })
                    .collect();
                let mut pos = ffb_fast::state::Position::blank();
                pos.g.pregame = pregame(game);
                let mut ctx = ffb_fast::rules::Ctx { pos, dice: SeededDice::with_collections_seed(0, collections_seed), path: ffb_fast::geom::Path::EMPTY };
                let mut e = ffb_fast::stack::Entry::new(ffb_fast::enums::StepId::Prayers);
                for (key, v) in [
                    (ffb_fast::enums::ParamKey::TvHome, tv_home),
                    (ffb_fast::enums::ParamKey::TvAway, tv_away),
                    (ffb_fast::enums::ParamKey::PrayersBoughtHome, bought_home),
                    (ffb_fast::enums::ParamKey::PrayersBoughtAway, bought_away),
                ] {
                    ffb_fast::steps::prayers::set_param(&mut e, &ffb_fast::machine::Param { key, v });
                }
                let mut fx = ffb_fast::machine::Fx::new();
                assert_eq!(ffb_fast::steps::prayers::start(&mut ctx, &mut e, &mut fx), ffb_fast::machine::Flow::Next);
                let got: Vec<(i16, i16)> = fx.pushed().iter().map(|e| (e.p[prayer::ROLL], e.p[prayer::TEAM])).collect();
                assert_eq!(got, want, "case {n} seed {seed}");
                if bought_home + bought_away > 0 {
                    assert!(!want.is_empty(), "case {n}");
                }
            }
        }
        let mut factory = ffb_model::factory::bb2025::prayer_factory::PrayerFactory::new();
        factory.initialize();
        use prayer::roll as r;
        for (roll, name) in [
            (r::TREACHEROUS_TRAPDOOR, "TREACHEROUS_TRAPDOOR"),
            (r::FRIENDS_WITH_THE_REF, "FRIENDS_WITH_THE_REF"),
            (r::STILETTO, "STILETTO"),
            (r::IRON_MAN, "IRON_MAN"),
            (r::KNUCKLE_DUSTERS, "KNUCKLE_DUSTERS"),
            (r::BAD_HABITS, "BAD_HABITS"),
            (r::GREASY_CLEATS, "GREASY_CLEATS"),
            (r::BLESSED_STATUE_OF_NUFFLE, "BLESSED_STATUE_OF_NUFFLE"),
            (r::MOLES_UNDER_THE_PITCH, "MOLES_UNDER_THE_PITCH"),
            (r::PERFECT_PASSING, "PERFECT_PASSING"),
            (r::DAZZLING_CATCHING, "DAZZLING_CATCHING"),
            (r::FAN_INTERACTION, "FAN_INTERACTION"),
            (r::FOULING_FRENZY, "FOULING_FRENZY"),
            (r::THROW_A_ROCK, "THROW_A_ROCK"),
            (r::UNDER_SCRUTINY, "UNDER_SCRUTINY"),
            (r::INTENSIVE_TRAINING, "INTENSIVE_TRAINING"),
        ] {
            assert_eq!(factory.for_roll(roll as i32).map(|p| p.name()), Some(name), "roll {roll}");
        }
    }

    /// `ity::NAMES` is the BB2025 collection of the newest revision in `all_types_in` order;
    /// `Pregame::costs` is each type's `inducementCosts` price (the reduced bribe for a team with
    /// Bribery and Corruption, 0 for a type without a cost id, unheld for a type an older
    /// revision lacks).
    #[test]
    fn the_inducement_types_and_their_costs_are_the_engines() {
        use ffb_fast::state::ity;
        use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};
        let names: Vec<String> = {
            let _loading = LoadingRevision::set(ServerRevision::newest());
            ffb_model::factory::inducement_type_factory::all_types_in(ffb_model::enums::Rules::Bb2025)
                .into_iter()
                .map(|t| t.id)
                .collect()
        };
        assert_eq!(names, ity::NAMES);
        assert_eq!(ity::NAMES.len(), ity::N);
        let g = new_oracle_game(3, "goblin", "human");
        let mut game = g.game().clone();
        game.server_revision = ServerRevision::newest();
        let bnc = ffb_model::model::special_rule::SpecialRule::BRIBERY_AND_CORRUPTION.get_rule_name().to_string();
        game.team_home.special_rules.retain(|r| *r != bnc);
        game.team_away.special_rules.retain(|r| *r != bnc);
        game.team_home.special_rules.push(bnc);
        let p = pregame(&game);
        let opt = |id| ffb_model::option::util_game_option::get_int_option(&game, id) / 1000;
        use ffb_model::option::game_option_id as id;
        assert_eq!(p.costs[1][ity::BRIBES] as i32, opt(id::INDUCEMENT_BRIBES_COST));
        assert_eq!(p.costs[0][ity::BRIBES] as i32, opt(id::INDUCEMENT_BRIBES_REDUCED_COST));
        assert_eq!(p.costs[1][ity::WIZARD] as i32, opt(id::INDUCEMENT_WIZARDS_COST));
        assert_eq!((p.costs[0][ity::STAR_PLAYERS], p.costs[1][ity::MERCENARIES], p.costs[0][ity::INFAMOUS_STAFF]), (0, 0, 0));
        game.server_revision = ServerRevision::base();
        assert_eq!(pregame(&game).costs[0][ity::JOSEF_BUGMAN], ity::UNHELD);
    }

    /// `StepBuyInducements::add_star_players` / `add_mercenaries` (`hiring_one_star_player`,
    /// `hiring_mercenaries_with_an_extra_skill`): the hire candidates are the roster's stars and
    /// mercenaries as the engine makes them, at their costs; a mercenary's extra skill
    /// (`Player::add_skill`) gives the player `buy_inducements::merc_skill` makes, for every
    /// skill it does not refuse (the coverage agent's four among them).
    #[test]
    fn the_hire_candidates_are_the_players_the_engine_hires() {
        use ffb_fast::players::{hire, hire_key, Hires};
        use ffb_fast::steps::buy_inducements::merc_skill;
        use ffb_model::enums::{PlayerType, SkillId};
        use ffb_model::option::game_option_id as id;
        use ffb_model::option::util_game_option::get_int_option;
        let g = new_oracle_game(3, "goblin", "human");
        let game = g.game();
        let map = SlotMap::of(game).unwrap();
        let mut h = Hires::NONE;
        hires_of(game, &map, &mut h).unwrap();
        let rules = ffb_model::enums::Rules::Bb2025;
        let skills: Vec<SkillId> = ffb_model::factory::skill_factory::SkillFactory::new()
            .get_skills()
            .filter(|s| ffb_model::factory::skill_factory::SkillFactory::name_in(rules, *s).is_some())
            .collect();
        let extra = get_int_option(game, id::INDUCEMENT_MERCENARIES_EXTRA_COST);
        assert_eq!(h.merc_skill_cost as i32 * 1000, get_int_option(game, id::INDUCEMENT_MERCENARIES_SKILL_COST));
        let (mut stars, mut checked) = (0, 0);
        for (t, team) in [&game.team_home, &game.team_away].into_iter().enumerate() {
            assert!(h.held[t]);
            let roster = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team).unwrap();
            for pos in roster.positions.iter().filter(|p| p.player_type != PlayerType::Irregular) {
                let mut p = ffb_model::model::player::Player::from_position(format!("{}S1", team.id), pos.name.clone(), 9, pos);
                let kind = match pos.player_type {
                    PlayerType::Star => hire::STAR,
                    PlayerType::InfamousStaff => hire::STAFF,
                    _ => hire::MERCENARY,
                };
                let c = h.find(t, kind, hire_key(pos.id.as_bytes())).unwrap();
                if kind == hire::MERCENARY {
                    p.player_type = PlayerType::Mercenary;
                    p.add_skill(SkillId::Loner);
                    assert_eq!(h.cost[t][c] as i32 * 1000, pos.cost + extra);
                } else {
                    assert_eq!(h.cost[t][c] as i32 * 1000, pos.cost);
                    stars += (kind == hire::STAR) as usize;
                }
                assert_eq!(h.data[t][c], player_data(&p, &map).unwrap(), "{}", pos.id);
                assert_eq!(h.trainable[t][c], trainable(&p));
                if kind != hire::MERCENARY || t == 1 {
                    continue;
                }
                for &s in &skills {
                    let fast = merc_skill(&h.data[t][c], fe::SkillId::from_u8(s as u8));
                    if [SkillId::Block, SkillId::Dodge, SkillId::Guard, SkillId::Accurate].contains(&s) {
                        assert!(fast.is_some(), "{s:?}");
                    }
                    let Some(d) = fast else { continue };
                    let mut q = p.clone();
                    q.add_skill(s);
                    assert_eq!(d, player_data(&q, &map).unwrap(), "{} + {s:?}", pos.id);
                    // The count with the extra skill (`merc_drop`, `merc_keep`), where held.
                    let fs = fe::SkillId::from_u8(s as u8);
                    let n = h.trainable[t][c];
                    if d != h.data[t][c] {
                        if h.merc_drop[t][c].has(fs) {
                            assert_eq!(trainable(&q), n - 1, "{} + {s:?}", pos.id);
                        } else if h.merc_keep[t][c].has(fs) {
                            assert_eq!(trainable(&q), n, "{} + {s:?}", pos.id);
                        }
                        if [SkillId::Block, SkillId::Dodge, SkillId::Guard].contains(&s) {
                            assert!(h.merc_drop[t][c].has(fs) || h.merc_keep[t][c].has(fs), "{} + {s:?}", pos.id);
                        }
                    }
                    checked += 1;
                }
            }
        }
        // (The oracle game's rosters have no star: the inducement sets' games check those.)
        assert!(checked > 100, "{stars} {checked}");
    }

    /// The inducement set's squads hold their hire candidates and rookies.
    #[test]
    fn the_inducement_squads_hold_their_hires() {
        for (home, away) in [("human_sk", "orc_sk"), ("necromantic_sk", "nurgle_sk"), ("vampire_sk", "lizardman_sk"), ("goblin_sk", "chaos_dwarf_sk")] {
            let spec = crate::jobs::GameSpec::plain(home, away);
            let g = crate::jobs::new_oracle_game_with(1, &spec, &[]);
            let game = g.game();
            let map = SlotMap::of(game).unwrap();
            let mut h = ffb_fast::players::Hires::NONE;
            hires_of(game, &map, &mut h).unwrap();
            let sizes: Vec<usize> = [&game.team_home, &game.team_away]
                .iter()
                .map(|t| {
                    let r = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, t);
                    r.map_or(0, |r| r.positions.iter().filter(|p| p.player_type != ffb_model::enums::PlayerType::Irregular).count())
                })
                .collect();
            assert!(h.held == [true; 2] && h.rookies_held == [true; 2], "{home} {away}: {:?} {:?} n {:?} roster {sizes:?}", h.held, h.rookies_held, h.n);
            assert_eq!(h.n.map(usize::from).to_vec(), sizes, "{home} {away}");
        }
    }
}
