//! (F17.2 W2) The host carry: class B of `docs/fast/F17_2_MODEL_VIEW.md` (sections 1.4.7, 6.1
//! and 8). History that `Position` drops and the model view needs (the game result, then the
//! inducement sets, blood spots, the dialog carry): written from the fast core's `Rep::Res`
//! records at the engine's write sites (decision 5: not derived from the reports), never read
//! by a rule, not hashed. It rides in the recorder's carry (`reports::RecCarry::host`), so it
//! exists only on recording dice: the search path builds none of it.
//!
//! A fast game entered from the engine starts its carry from the engine's game
//! ([`HostCarry::from_game`]); a game the fast core starts itself starts from the empty carry.
//! The differential runner compares the carry with the engine's game after every recorded apply
//! ([`compare`], `RESULT*` lines of `fast-bench --diff --reports`; a difference on a field not
//! in [`OPEN_FIELDS`] fails the run).
//!
//! Save and resume (section 2.2): [`HostCarry::to_json`] / [`HostCarry::from_json`], versioned
//! ([`HOST_CARRY_VERSION`]); the decoder checks that what it read writes back the same.

use crate::convert::SlotMap;
use ffb_fast::board::{is_home_slot, Slot, SLOTS};
use ffb_fast::report::{stat, Res};
use ffb_model::model::game::Game;
use ffb_model::model::game_result::{GameResult, PlayerResult};
use ffb_model::enums::{SendToBoxReason, SeriousInjuryKind};
use ffb_model::model::prayer_state::PrayerState;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The codec's version: a save with another one is refused.
pub const HOST_CARRY_VERSION: u64 = 7;

/// The `PlayerResult` counters by [`stat`] code, as the engine's JSON names them.
pub const STAT_NAMES: [&str; stat::COUNT] = [
    "touchdowns",
    "completions",
    "casualties",
    "interceptions",
    "deflections",
    "landings",
    "blocks",
    "fouls",
    "rushing",
    "passing",
    "playerAwards",
    "turnsPlayed",
    "sppGained",
    "catchesWithAdditionalSpp",
    "completionsWithAdditionalSpp",
    "casualtiesWithAdditionalSpp",
];

/// One player's counters, by [`stat`] code.
pub type Counters = [i32; stat::COUNT];

/// The counters of an engine `PlayerResult`, by [`stat`] code.
pub fn engine_counters(r: &PlayerResult) -> Counters {
    let mut c = [0; stat::COUNT];
    c[stat::TOUCHDOWNS as usize] = r.touchdowns;
    c[stat::COMPLETIONS as usize] = r.completions;
    c[stat::CASUALTIES as usize] = r.casualties;
    c[stat::INTERCEPTIONS as usize] = r.interceptions;
    c[stat::DEFLECTIONS as usize] = r.deflections;
    c[stat::LANDINGS as usize] = r.landings;
    c[stat::BLOCKS as usize] = r.blocks;
    c[stat::FOULS as usize] = r.fouls;
    c[stat::RUSHING as usize] = r.rushing;
    c[stat::PASSING as usize] = r.passing;
    c[stat::PLAYER_AWARDS as usize] = r.player_awards;
    c[stat::TURNS_PLAYED as usize] = r.turns_played;
    c[stat::SPP_GAINED as usize] = r.spp_gained;
    c[stat::CATCHES_WITH_ADDITIONAL_SPP as usize] = r.catches_with_additional_spp;
    c[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize] = r.completions_with_additional_spp;
    c[stat::CASUALTIES_WITH_ADDITIONAL_SPP as usize] = r.casualties_with_additional_spp;
    c
}

/// The host carry. A player without an entry has every counter 0 (the engine creates a zero
/// result on read), so an entry that comes back to all zeros is dropped: two carries of the
/// same results are equal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostCarry {
    /// Per slot the `PlayerResult` counters.
    pub players: BTreeMap<Slot, Counters>,
    /// The prayer state's team sets of additional SPP (bit 0 home, bit 1 away), in the order
    /// [`PRAYER_SETS`]: completions, catches, casualties.
    pub spp_teams: [u8; 3],
    /// `PlayerResult::mvp`, a bit per slot.
    pub mvp: u64,
    /// Per slot the injury fields of its `PlayerResult` (none: all empty).
    pub boxes: BTreeMap<Slot, BoxFields>,
    /// Per team (home, away) `TeamResult::{badly_hurt, serious_injury, rip}_suffered`.
    pub suffered: [[i32; 3]; 2],
    /// Per team `TeamResult::raised_dead`.
    pub raised_dead: [i32; 2],
    /// Per team the `TeamResult` money and end-of-game fields, in [`TEAM_NAMES`] order:
    /// winnings, dedicated_fans_modifier, treasury_spent_on_inducements, petty_cash_used,
    /// team_value.
    pub team: [[i32; TEAM_FIELDS]; 2],
    /// `TeamResult::stalled` (bit 0 home, bit 1 away).
    pub stalled: u8,
    /// Roster data, not compared: the teams' `dedicated_fans` (the dedicated-fans modifier
    /// reads it), from the engine's game at the entry.
    pub dedicated_fans: [i32; 2],
    /// Per team the prayers of its inducement set (`InducementSet::prayers`), a bit per index
    /// of the bb2025 `Prayer::ALL` ([`PRAYER_UNKNOWN`] for a name that is none of them).
    pub prayers: [u32; 2],
    /// Per team the inducements of its inducement set (`InducementSet::inducements`): type name
    /// to (value, uses).
    pub inducements: [Inducements; 2],
    /// `FieldModel::bloodspots` in order: (x, y, the injury's state id); (-1, -1) for none, state
    /// 0 for none.
    pub bloodspots: Vec<Spot>,
    /// The dialog carry (`UtilServerDialog`): `Game::dialog_id` as a `DialogId` ordinal (the
    /// last dialog shown and not hidden), `Game::dialog_set_count` (the shows, and the hides of a
    /// shown dialog) and `Game::waiting_for_opponent` (set by a show that stops the turn timer,
    /// cleared by a hide).
    pub dialog: Option<u8>,
    pub dialog_set_count: u64,
    pub waiting_for_opponent: bool,
    /// `Game::dialog_parameter` is set (a few engine sites clear or set it without the id; a
    /// hide counts only when it is set).
    pub dialog_parameter: bool,
}

/// The names of the dialog carry's fields (the engine's `Game` field names).
pub const DIALOG_NAMES: [&str; 4] = ["dialogId", "dialogSetCount", "waitingForOpponent", "dialogParameter"];

/// `Game::dialog_id` as a `DialogId` ordinal.
fn engine_dialog(game: &ffb_model::model::game::Game) -> Option<u8> {
    game.dialog_id.map(|d| ffb_model::dialog::dialog_id::DialogId::VALUES.iter().position(|&v| v == d).expect("a DialogId value") as u8)
}

/// A dialog ordinal by its `DialogId` name (`-` for none).
fn dialog_text(d: Option<u8>) -> String {
    d.and_then(|i| ffb_model::dialog::dialog_id::DialogId::VALUES.get(i as usize)).map_or("-".into(), |v| v.get_name().to_string())
}

/// One [`HostCarry::bloodspots`] entry: x, y, state id.
pub type Spot = (i8, i8, u32);

/// The name of [`HostCarry::bloodspots`] (engine JSON: the field model's `bloodspotArray`).
pub const BLOODSPOTS: &str = "bloodspots";

/// The field model's blood spots as [`HostCarry::bloodspots`].
fn engine_bloodspots(f: &ffb_model::model::field_model::FieldModel) -> Vec<Spot> {
    f.bloodspots
        .iter()
        .map(|b| {
            let (x, y) = b.coordinate.map_or((-1, -1), |c| (c.x as i8, c.y as i8));
            (x, y, b.injury.map_or(0, |s| s.0))
        })
        .collect()
}

/// A [`Spot`] of the fast core's square `at` (none or off the board: (-1, -1)).
fn spot_of(at: Option<ffb_fast::geom::Coord>, state: u32) -> Spot {
    match at {
        Some(c) if !c.is_none() => (c.x, c.y, state),
        _ => (-1, -1, state),
    }
}

/// [`HostCarry::bloodspots`] as a text (`x,y:state` in order, `-` for none).
fn spots_text(v: &[Spot]) -> String {
    if v.is_empty() {
        return "-".into();
    }
    v.iter().map(|(x, y, s)| format!("{x},{y}:{s:#x}")).collect::<Vec<_>>().join(" ")
}

/// [`HostCarry::inducements`] of a team: type name to (value, uses).
pub type Inducements = BTreeMap<String, (i32, i32)>;

/// The name of [`HostCarry::inducements`] (engine JSON: the inducement set's `inducements`).
pub const INDUCEMENTS: &str = "inducements";

/// The inducement set's inducements as [`HostCarry::inducements`].
fn engine_inducements(set: &ffb_model::model::inducement_set::InducementSet) -> Inducements {
    set.get_inducements().iter().map(|i| (i.type_id.clone(), (i.get_value(), i.get_uses()))).collect()
}

/// [`Inducements`] as a text (`type:value:uses` by type, `-` for none).
fn inducements_text(m: &Inducements) -> String {
    if m.is_empty() {
        return "-".into();
    }
    m.iter().map(|(k, (v, u))| format!("{k}:{v}:{u}")).collect::<Vec<_>>().join(",")
}

/// The name of [`HostCarry::prayers`] (engine JSON: the inducement set's `prayers`).
pub const PRAYERS: &str = "prayers";
/// [`HostCarry::prayers`]' bit for a prayer name outside the bb2025 `Prayer::ALL`.
pub const PRAYER_UNKNOWN: u32 = 1 << 31;

/// The inducement set's prayers as [`HostCarry::prayers`] bits.
fn engine_prayers(set: &ffb_model::model::inducement_set::InducementSet) -> u32 {
    use ffb_model::inducement::bb2025::prayer::Prayer;
    set.get_prayers().iter().fold(0, |b, name| {
        b | Prayer::for_enum_name(name).and_then(|p| Prayer::ALL.iter().position(|&q| q == p)).map_or(PRAYER_UNKNOWN, |i| 1 << i)
    })
}

/// The number of [`HostCarry::team`] fields.
pub const TEAM_FIELDS: usize = 5;
/// The names of [`HostCarry::team`] (engine JSON: `dedicatedFans` is `dedicated_fans_modifier`,
/// `treasuryUsedOnInducements` is `treasury_spent_on_inducements`).
pub const TEAM_NAMES: [&str; TEAM_FIELDS] = ["winnings", "dedicatedFans", "treasuryUsedOnInducements", "pettyCashUsed", "teamValue"];
/// The name of [`HostCarry::stalled`] (engine JSON).
pub const STALLED: &str = "stalling";
const WINNINGS: usize = 0;
const FANS_MODIFIER: usize = 1;
const TREASURY_SPENT: usize = 2;
const PETTY_CASH_USED: usize = 3;
const TEAM_VALUE: usize = 4;

/// The send-to-box reason of a `report::box_reason` code.
fn box_reason(code: u8) -> Option<SendToBoxReason> {
    use ffb_fast::report::box_reason as r;
    use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
    match code {
        r::FOUL_BAN => Some(SendToBoxReason::FoulBan),
        r::OFFICIOUS_REF => Some(SendToBoxReason::OficiousRef),
        r::THREW_TWO_BOMBS => Some(SendToBoxReason::ThrewTwoBombs),
        r::SECRET_WEAPON_BAN => Some(SendToBoxReason::SecretWeaponBan),
        r::RAISED => Some(SendToBoxReason::Raised),
        r::RAISED_BY_NURGLE => Some(ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic.raised_by_nurgle_reason()),
        _ => None,
    }
}

/// The injury fields of a `PlayerResult` (`InjuryResult::apply_to`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoxFields {
    pub serious: Option<SeriousInjuryKind>,
    pub decay: Option<SeriousInjuryKind>,
    pub reason: Option<SendToBoxReason>,
    pub turn: i32,
    pub half: i32,
    /// `send_to_box_by_player_id` as a slot.
    pub by: Option<Slot>,
}

/// What `InjuryResult::apply_to` needs of an applied result (`reports::RecCarry`'s
/// `injury_applied` of a `Res::Injury`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    pub injury: ffb_fast::injury::Injury,
    /// The state the injury rolled.
    pub rolled: u32,
    /// The apothecary status RESULT_CHOICE.
    pub choice: bool,
    pub turn: i16,
    pub half: i8,
    /// The defender's square at the roll (`defender_coordinate`), when the context was found.
    pub spot: Option<ffb_fast::geom::Coord>,
    /// The result's state at its first report (`suffered_injury`, before an apothecary or a
    /// regeneration changed it), when known: the blood spot's.
    pub evaluated: Option<u32>,
    /// The result's context was found (its injury type is known).
    pub typed: bool,
    /// The injury type's `is_caused_by_opponent`, `is_worth_spps`, and its send-to-box reason
    /// when the rolled state goes to a box.
    pub opponent: bool,
    pub worth_spp: bool,
    pub reason: Option<SendToBoxReason>,
    /// The serious injury of a SERIOUS INJURY.
    pub serious: Option<SeriousInjuryKind>,
}

/// The names of [`HostCarry::suffered`] (engine JSON).
pub const SUFFERED: [&str; 3] = ["badlyHurtSuffered", "seriousInjurySuffered", "ripSuffered"];
/// The names of [`BoxFields`] (engine JSON).
pub const BOX_NAMES: [&str; 6] = ["seriousInjury", "seriousInjuryDecay", "sendToBoxReason", "sendToBoxTurn", "sendToBoxHalf", "sendToBoxByPlayerId"];

/// The names of [`HostCarry::spp_teams`] in the save form.
pub const PRAYER_SETS: [&str; 3] = ["additionalCompletionSppTeams", "additionalCatchSppTeams", "additionalCasSppTeams"];
const COMPLETION_TEAMS: usize = 0;
const CATCH_TEAMS: usize = 1;
const CAS_TEAMS: usize = 2;
/// `SppCalc::mvp_spp(Bb2025)`.
const MVP_SPP: i32 = 4;

impl HostCarry {
    /// One record.
    pub fn apply(&mut self, r: Res) {
        match r {
            Res::Add { slot, stat, n } => self.add(slot, stat, n as i32),
            Res::Completion { slot, prayer_spp } => {
                self.add(slot, stat::COMPLETIONS, 1);
                self.add(slot, stat::SPP_GAINED, 1);
                if self.in_set(COMPLETION_TEAMS, slot) {
                    self.add(slot, stat::COMPLETIONS_WITH_ADDITIONAL_SPP, 1);
                    if prayer_spp {
                        self.add(slot, stat::SPP_GAINED, 1);
                    }
                }
            }
            Res::Catch { slot } => {
                if self.in_set(CATCH_TEAMS, slot) {
                    self.add(slot, stat::CATCHES_WITH_ADDITIONAL_SPP, 1);
                }
            }
            Res::Mvp { slot } => {
                self.mvp |= 1u64 << (slot as usize % SLOTS);
                self.add(slot, stat::PLAYER_AWARDS, 1);
                self.add(slot, stat::SPP_GAINED, MVP_SPP);
            }
            // The recorder turns these into `apply_injury` (they need its injury contexts).
            Res::Injury { .. } | Res::ApothecarySecond { .. } | Res::Rolled { .. } | Res::RolledDone | Res::InjuryTurn { .. } | Res::MultipleEnd { .. } => {
                debug_assert!(false, "{r:?} reached HostCarry::apply")
            }
            Res::Regenerated { slot } => {
                let b = self.boxes.entry(slot).or_default();
                b.serious = None;
                b.decay = None;
                self.drop_empty_box(slot);
            }
            Res::SendToBox { slot, reason, turn, half, clear_by } => {
                let b = self.boxes.entry(slot).or_default();
                b.reason = box_reason(reason);
                b.turn = turn as i32;
                b.half = half as i32;
                if clear_by {
                    b.by = None;
                }
                self.drop_empty_box(slot);
            }
            Res::RaisedDead { home } => self.raised_dead[!home as usize] += 1,
            Res::Stalled { home } => self.stalled |= 1 << (!home as u8),
            Res::Winnings { score, attendance } => {
                // bb2025 `StepWinnings` without a concession (refused at entry).
                let att = attendance as f64;
                for t in 0..2 {
                    let not_stalled = if self.stalled >> t & 1 == 0 { 1.0 } else { 0.0 };
                    self.team[t][WINNINGS] = ((score[t] as f64 + not_stalled + att / 2.0) * 10_000.0) as i32;
                }
            }
            Res::DedicatedFans { rolls, winner } => {
                // `StepDedicatedFans::modifier` without a concession.
                for t in 0..2 {
                    let (roll, fans) = (rolls[t] as i32, self.dedicated_fans[t]);
                    let winning = winner as usize == t + 1;
                    self.team[t][FANS_MODIFIER] = if winning { (roll >= fans) as i32 } else if roll >= fans { 0 } else { -1 };
                }
            }
            Res::Treasury { home, spent, petty_used, underdog } => {
                let t = &mut self.team[!home as usize];
                t[TREASURY_SPENT] = spent;
                if underdog {
                    t[PETTY_CASH_USED] = petty_used;
                }
            }
            Res::TeamValue { tv } => {
                for t in 0..2 {
                    self.team[t][TEAM_VALUE] = self.team[t][TEAM_VALUE].max(tv[t]);
                }
            }
            // bb2025 StepPrayer: the handler's `add_get_additional_*_spp(team)`. Nothing removes
            // a team (the bb2025 prayers last for the game).
            Res::PrayerSpp { home, catches } => {
                let set = if catches { CATCH_TEAMS } else { COMPLETION_TEAMS };
                self.spp_teams[set] |= 1 << (!home as u8);
            }
            Res::Prayer { home, prayer, add } => {
                let bit = if (prayer as u32) < 31 { 1u32 << prayer } else { PRAYER_UNKNOWN };
                let p = &mut self.prayers[!home as usize];
                if add {
                    *p |= bit;
                } else {
                    *p &= !bit;
                }
            }
            Res::BloodSpot { at, state } => {
                count_bloodspot_site(if state as u32 == ffb_fast::pstate::HIT_BY_BOMB { 1 } else { 2 });
                self.bloodspots.push(spot_of(Some(at), state as u32));
            }
            Res::Dialog { op, id, flag } => {
                use ffb_fast::report::dlg_op;
                count_dialog_site(op);
                match op {
                    dlg_op::SHOW => {
                        self.dialog = Some(id);
                        self.dialog_parameter = true;
                        self.dialog_set_count += 1;
                        if flag {
                            self.waiting_for_opponent = true;
                        }
                    }
                    dlg_op::HIDE => {
                        // The counter moves only when a parameter was set.
                        self.dialog = None;
                        if std::mem::take(&mut self.dialog_parameter) {
                            self.dialog_set_count += 1;
                        }
                        self.waiting_for_opponent = false;
                    }
                    dlg_op::CLEAR_PARAMETER => self.dialog_parameter = false,
                    dlg_op::SET_PARAMETER => self.dialog_parameter = true,
                    dlg_op::WAITING => self.waiting_for_opponent = flag,
                    _ => debug_assert!(false, "Res::Dialog: op {op}"),
                }
            }
            Res::Inducement { home, kind, op, n, m } => {
                use ffb_fast::report::ind_op;
                let Some(name) = ffb_fast::state::ity::NAMES.get(kind as usize) else {
                    debug_assert!(false, "Res::Inducement: type {kind}");
                    return;
                };
                let set = &mut self.inducements[!home as usize];
                let (n, m) = (n as i32, m as i32);
                match op {
                    ind_op::SET => {
                        set.insert(name.to_string(), (n, m));
                    }
                    ind_op::REMOVE => {
                        set.remove(*name);
                    }
                    ind_op::ADD_VALUE => set.entry(name.to_string()).or_insert((0, 0)).0 += n,
                    ind_op::USE => {
                        if let Some((v, u)) = set.get_mut(*name) {
                            for _ in 0..n {
                                if *v - *u > 0 {
                                    *u += 1;
                                }
                            }
                        }
                    }
                    ind_op::RESET_USES => {
                        if let Some((_, u)) = set.get_mut(*name) {
                            *u = 0;
                        }
                    }
                    ind_op::REDUCE => {
                        if let Some((v, _)) = set.get_mut(*name) {
                            *v -= n;
                            if *v <= 0 {
                                set.remove(*name);
                            }
                        }
                    }
                    _ => debug_assert!(false, "Res::Inducement: op {op}"),
                }
            }
        }
    }

    /// `InjuryResult::apply_to` (bb2025 `apply_to_with_stats`, stats on): the defender's serious
    /// injury and send-to-box fields, his team's suffered counters, the attacker's casualty.
    pub fn apply_injury(&mut self, a: Applied) {
        use ffb_fast::pstate::{PState, BADLY_HURT, KNOCKED_OUT, RESERVE, RIP};
        let (defender, attacker, base) = (a.injury.defender, a.injury.attacker, a.injury.base);
        let b = self.boxes.entry(defender).or_default();
        if base == RIP {
            b.serious = Some(SeriousInjuryKind::Dead);
            b.decay = None;
        } else if b.serious.is_some() {
            b.decay = a.serious;
        } else {
            b.serious = a.serious;
            b.decay = None;
        }
        if let Some(reason) = a.reason {
            b.reason = Some(reason);
            b.turn = a.turn as i32;
            b.half = a.half as i32;
            b.by = (attacker != ffb_fast::board::NO_SLOT).then_some(attacker);
        }
        self.drop_empty_box(defender);
        let suffered = a.rolled == KNOCKED_OUT || PState(a.rolled).is_casualty();
        // The blood spot of the suffered injury (`suffered_injury`: the evaluated state, a knock-out
        // or a casualty) at the defender's square of the roll.
        let evaluated = a.evaluated.unwrap_or(a.rolled);
        if evaluated == KNOCKED_OUT || PState(evaluated).is_casualty() {
            count_bloodspot_site(0);
            self.bloodspots.push(spot_of(a.spot, evaluated));
        }
        if suffered && a.opponent {
            let counted = if a.choice && base == RESERVE { BADLY_HURT } else { base };
            if let Some(i) = [BADLY_HURT, ffb_fast::pstate::SERIOUS_INJURY, RIP].iter().position(|&s| s == counted) {
                self.suffered[!is_home_slot(defender) as usize][i] += 1;
            }
            if attacker != ffb_fast::board::NO_SLOT && PState(a.rolled).is_casualty() && a.worth_spp && is_home_slot(attacker) != is_home_slot(defender) {
                self.add(attacker, stat::CASUALTIES, 1);
                if self.in_set(CAS_TEAMS, attacker) {
                    count_casualty_in_set();
                    self.add(attacker, stat::CASUALTIES_WITH_ADDITIONAL_SPP, 1);
                }
            }
        }
    }

    /// An entry back to all empty is dropped: equal results, equal carries.
    fn drop_empty_box(&mut self, slot: Slot) {
        if self.boxes.get(&slot).is_some_and(|b| *b == BoxFields::default()) {
            self.boxes.remove(&slot);
        }
    }

    fn in_set(&self, set: usize, slot: Slot) -> bool {
        self.spp_teams[set] >> (!is_home_slot(slot) as u8) & 1 != 0
    }

    fn add(&mut self, slot: Slot, stat: u8, n: i32) {
        let i = stat as usize;
        if i >= stat::COUNT {
            debug_assert!(false, "Res::Add: stat code {stat}");
            return;
        }
        let c = self.players.entry(slot).or_insert([0; stat::COUNT]);
        c[i] += n;
        if c.iter().all(|&v| v == 0) {
            self.players.remove(&slot);
        }
    }

    /// The counters of the player in `slot`.
    pub fn counters(&self, slot: Slot) -> Counters {
        self.players.get(&slot).copied().unwrap_or([0; stat::COUNT])
    }

    /// The carry of a fast game entered from the engine's `game`.
    pub fn from_game(game: &Game, map: &SlotMap) -> HostCarry {
        let mut h = HostCarry::from_parts(&game.game_result, &game.prayer_state, map);
        h.dedicated_fans = [game.team_home.dedicated_fans, game.team_away.dedicated_fans];
        h.prayers = [engine_prayers(&game.turn_data_home.inducement_set), engine_prayers(&game.turn_data_away.inducement_set)];
        h.inducements = [engine_inducements(&game.turn_data_home.inducement_set), engine_inducements(&game.turn_data_away.inducement_set)];
        h.bloodspots = engine_bloodspots(&game.field_model);
        h.dialog = engine_dialog(game);
        h.dialog_set_count = game.dialog_set_count;
        h.waiting_for_opponent = game.waiting_for_opponent;
        h.dialog_parameter = game.dialog_parameter.is_some();
        h
    }

    /// Where the carry's inducement sets differ from the engine's `game`: (team slot, [`PRAYERS`]
    /// with the engine's and the carry's bits, or [`INDUCEMENTS`] with their texts).
    pub fn game_differences(&self, game: &Game) -> Vec<(Slot, &'static str, String, String)> {
        let sets = [&game.turn_data_home.inducement_set, &game.turn_data_away.inducement_set];
        let team_slot = |t: usize| (t * ffb_fast::board::TEAM_SLOTS) as Slot;
        let mut out = Vec::new();
        for (t, set) in sets.into_iter().enumerate() {
            let e = engine_prayers(set);
            if e != self.prayers[t] {
                out.push((team_slot(t), PRAYERS, format!("{e:#x}"), format!("{:#x}", self.prayers[t])));
            }
            let e = engine_inducements(set);
            if e != self.inducements[t] {
                out.push((team_slot(t), INDUCEMENTS, inducements_text(&e), inducements_text(&self.inducements[t])));
            }
        }
        let e = engine_bloodspots(&game.field_model);
        if e != self.bloodspots {
            // The first spot that differs and the lists from there.
            let i = e.iter().zip(&self.bloodspots).take_while(|(a, b)| a == b).count();
            out.push((0, BLOODSPOTS, format!("[{i}..] {}", spots_text(&e[i..])), format!("[{i}..] {}", spots_text(&self.bloodspots[i..]))));
        }
        let e = engine_dialog(game);
        if e != self.dialog {
            out.push((0, DIALOG_NAMES[0], dialog_text(e), dialog_text(self.dialog)));
        }
        if game.dialog_set_count != self.dialog_set_count {
            out.push((0, DIALOG_NAMES[1], game.dialog_set_count.to_string(), self.dialog_set_count.to_string()));
        }
        if game.waiting_for_opponent != self.waiting_for_opponent {
            out.push((0, DIALOG_NAMES[2], game.waiting_for_opponent.to_string(), self.waiting_for_opponent.to_string()));
        }
        if game.dialog_parameter.is_some() != self.dialog_parameter {
            out.push((0, DIALOG_NAMES[3], game.dialog_parameter.is_some().to_string(), self.dialog_parameter.to_string()));
        }
        out
    }

    /// The carry of a fast game entered from the engine's game: what its result `r` and its
    /// prayer state `p` hold for the players and teams of `map`.
    pub fn from_parts(r: &GameResult, p: &PrayerState, map: &SlotMap) -> HostCarry {
        let mut h = HostCarry {
            spp_teams: engine_spp_teams(p, map),
            mvp: engine_mvp(r, map),
            suffered: [engine_suffered(&r.home), engine_suffered(&r.away)],
            raised_dead: [r.home.raised_dead, r.away.raised_dead],
            team: [engine_team(&r.home), engine_team(&r.away)],
            stalled: r.home.stalled as u8 | (r.away.stalled as u8) << 1,
            ..HostCarry::default()
        };
        for s in 0..SLOTS.min(map.ids.len()) {
            let c = engine_of(r, map, s as Slot);
            if c.iter().any(|&v| v != 0) {
                h.players.insert(s as Slot, c);
            }
            let b = engine_box(r, map, s as Slot);
            if b != BoxFields::default() {
                h.boxes.insert(s as Slot, b);
            }
        }
        h
    }

    /// The injury fields of the player in `slot`.
    pub fn box_of(&self, slot: Slot) -> BoxFields {
        self.boxes.get(&slot).copied().unwrap_or_default()
    }

    /// The save form: `{"version", "players": [[slot, {name: value}]]}` (non-zero counters only).
    pub fn to_json(&self) -> Value {
        let players: Vec<Value> = self
            .players
            .iter()
            .map(|(&s, c)| {
                let mut o = serde_json::Map::new();
                for (i, &v) in c.iter().enumerate() {
                    if v != 0 {
                        o.insert(STAT_NAMES[i].into(), v.into());
                    }
                }
                json!([s, o])
            })
            .collect();
        let mut v = json!({ "version": HOST_CARRY_VERSION, "players": players });
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            v[*name] = json!(self.spp_teams[i]);
        }
        v["mvp"] = json!((0..SLOTS).filter(|&s| self.mvp >> s & 1 != 0).collect::<Vec<_>>());
        v["suffered"] = json!(self.suffered);
        v["raisedDead"] = json!(self.raised_dead);
        v["team"] = json!(self.team);
        v[STALLED] = json!(self.stalled);
        v["dedicatedFansRoster"] = json!(self.dedicated_fans);
        v[PRAYERS] = json!(self.prayers);
        v[BLOODSPOTS] = json!(self.bloodspots.iter().map(|&(x, y, s)| json!([x, y, s])).collect::<Vec<_>>());
        v[DIALOG_NAMES[0]] = json!(self.dialog);
        v[DIALOG_NAMES[1]] = json!(self.dialog_set_count);
        v[DIALOG_NAMES[2]] = json!(self.waiting_for_opponent);
        v[DIALOG_NAMES[3]] = json!(self.dialog_parameter);
        v[INDUCEMENTS] = json!(self.inducements.iter().map(|m| m.iter().map(|(k, &(v, u))| (k.clone(), json!([v, u]))).collect::<serde_json::Map<_, _>>()).collect::<Vec<_>>());
        let boxes: Vec<Value> = self
            .boxes
            .iter()
            .map(|(&s, b)| {
                let mut o = serde_json::Map::new();
                if let Some(k) = b.serious {
                    o.insert(BOX_NAMES[0].into(), k.name().into());
                }
                if let Some(k) = b.decay {
                    o.insert(BOX_NAMES[1].into(), k.name().into());
                }
                if let Some(r) = b.reason {
                    o.insert(BOX_NAMES[2].into(), r.name().into());
                }
                if b.turn != 0 {
                    o.insert(BOX_NAMES[3].into(), b.turn.into());
                }
                if b.half != 0 {
                    o.insert(BOX_NAMES[4].into(), b.half.into());
                }
                if let Some(by) = b.by {
                    o.insert(BOX_NAMES[5].into(), by.into());
                }
                json!([s, o])
            })
            .collect();
        v["boxes"] = json!(boxes);
        v
    }

    /// Reads [`HostCarry::to_json`]; refuses another version, an unknown name, and a form that
    /// does not write back the same.
    pub fn from_json(v: &Value) -> Result<HostCarry, String> {
        let version = v.get("version").and_then(Value::as_u64).ok_or("host carry: no version")?;
        if version != HOST_CARRY_VERSION {
            return Err(format!("host carry: version {version}, this build reads {HOST_CARRY_VERSION}"));
        }
        let mut h = HostCarry::default();
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            h.spp_teams[i] = v.get(*name).and_then(Value::as_u64).filter(|&b| b < 4).ok_or_else(|| format!("host carry: no {name}"))? as u8;
        }
        for s in v.get("mvp").and_then(Value::as_array).ok_or("host carry: no mvp")? {
            let s = s.as_u64().filter(|&s| (s as usize) < SLOTS).ok_or("host carry: a bad mvp slot")?;
            h.mvp |= 1 << s;
        }
        for p in v.get("players").and_then(Value::as_array).ok_or("host carry: no players")? {
            let slot = p.get(0).and_then(Value::as_u64).filter(|&s| (s as usize) < SLOTS).ok_or("host carry: a bad slot")? as Slot;
            let mut c = [0; stat::COUNT];
            for (k, n) in p.get(1).and_then(Value::as_object).ok_or("host carry: no counters")? {
                let i = STAT_NAMES.iter().position(|x| x == k).ok_or_else(|| format!("host carry: unknown counter {k}"))?;
                c[i] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("host carry: {k} is no i32"))?;
            }
            if h.players.insert(slot, c).is_some() {
                return Err(format!("host carry: slot {slot} twice"));
            }
        }
        let suffered = v.get("suffered").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no suffered")?;
        for (t, row) in suffered.iter().enumerate() {
            let row = row.as_array().filter(|r| r.len() == 3).ok_or("host carry: a bad suffered row")?;
            for (i, n) in row.iter().enumerate() {
                h.suffered[t][i] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("host carry: a suffered count is no i32")?;
            }
        }
        let raised = v.get("raisedDead").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no raisedDead")?;
        for (t, n) in raised.iter().enumerate() {
            h.raised_dead[t] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("host carry: raisedDead is no i32")?;
        }
        let team = v.get("team").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no team")?;
        for (t, row) in team.iter().enumerate() {
            let row = row.as_array().filter(|r| r.len() == TEAM_FIELDS).ok_or("host carry: a bad team row")?;
            for (i, n) in row.iter().enumerate() {
                h.team[t][i] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("host carry: a team field is no i32")?;
            }
        }
        h.stalled = v.get(STALLED).and_then(Value::as_u64).filter(|&b| b < 4).ok_or("host carry: no stalling")? as u8;
        let fans = v.get("dedicatedFansRoster").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no dedicatedFansRoster")?;
        for (t, n) in fans.iter().enumerate() {
            h.dedicated_fans[t] = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("host carry: dedicatedFansRoster is no i32")?;
        }
        let prayers = v.get(PRAYERS).and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no prayers")?;
        for (t, n) in prayers.iter().enumerate() {
            h.prayers[t] = n.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("host carry: prayers is no u32")?;
        }
        h.dialog = match v.get(DIALOG_NAMES[0]).ok_or("host carry: no dialogId")? {
            Value::Null => None,
            d => Some(d.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|&n| (n as usize) < ffb_fast::report::dialog_id::COUNT).ok_or("host carry: a bad dialogId")?),
        };
        h.dialog_set_count = v.get(DIALOG_NAMES[1]).and_then(Value::as_u64).ok_or("host carry: no dialogSetCount")?;
        h.waiting_for_opponent = v.get(DIALOG_NAMES[2]).and_then(Value::as_bool).ok_or("host carry: no waitingForOpponent")?;
        h.dialog_parameter = v.get(DIALOG_NAMES[3]).and_then(Value::as_bool).ok_or("host carry: no dialogParameter")?;
        for b in v.get(BLOODSPOTS).and_then(Value::as_array).ok_or("host carry: no bloodspots")? {
            let a = b.as_array().filter(|a| a.len() == 3).ok_or("host carry: a bad blood spot")?;
            let xy = |i: usize| a[i].as_i64().and_then(|n| i8::try_from(n).ok()).ok_or("host carry: a blood spot square is no i8");
            let s = a[2].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("host carry: a blood spot state is no u32")?;
            h.bloodspots.push((xy(0)?, xy(1)?, s));
        }
        let inducements = v.get(INDUCEMENTS).and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("host carry: no inducements")?;
        for (t, m) in inducements.iter().enumerate() {
            for (k, x) in m.as_object().ok_or("host carry: an inducement set is no object")? {
                let pair = x.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("host carry: a bad inducement {k}"))?;
                let num = |i: usize| pair[i].as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("host carry: inducement {k} is no i32 pair"));
                h.inducements[t].insert(k.clone(), (num(0)?, num(1)?));
            }
        }
        for p in v.get("boxes").and_then(Value::as_array).ok_or("host carry: no boxes")? {
            let slot = p.get(0).and_then(Value::as_u64).filter(|&s| (s as usize) < SLOTS).ok_or("host carry: a bad box slot")? as Slot;
            let mut b = BoxFields::default();
            for (k, x) in p.get(1).and_then(Value::as_object).ok_or("host carry: no box fields")? {
                let bad = || format!("host carry: a bad {k}");
                match BOX_NAMES.iter().position(|n| n == k) {
                    Some(0) => b.serious = Some(x.as_str().and_then(SeriousInjuryKind::from_name).ok_or_else(bad)?),
                    Some(1) => b.decay = Some(x.as_str().and_then(SeriousInjuryKind::from_name).ok_or_else(bad)?),
                    Some(2) => b.reason = Some(x.as_str().and_then(SendToBoxReason::from_name).ok_or_else(bad)?),
                    Some(3) => b.turn = x.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(bad)?,
                    Some(4) => b.half = x.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(bad)?,
                    Some(5) => b.by = Some(x.as_u64().filter(|&s| (s as usize) < SLOTS).ok_or_else(bad)? as Slot),
                    _ => return Err(format!("host carry: unknown box field {k}")),
                }
            }
            if h.boxes.insert(slot, b).is_some() {
                return Err(format!("host carry: box slot {slot} twice"));
            }
        }
        if h.to_json() != *v {
            return Err("host carry: the form does not write back the same".into());
        }
        Ok(h)
    }

    /// Where the carry differs from the engine's game result `r` and prayer state `p`: (slot,
    /// counter name, engine, carry); a prayer set under its name with slot 0 (home) or 32
    /// (away), as 0 / 1.
    pub fn differences(&self, r: &GameResult, p: &PrayerState, map: &SlotMap) -> Vec<(Slot, &'static str, String, String)> {
        let mut out = Vec::new();
        let sets = engine_spp_teams(p, map);
        let team_slot = |t: usize| (t * ffb_fast::board::TEAM_SLOTS) as Slot;
        for (i, name) in PRAYER_SETS.iter().enumerate() {
            for t in 0..2 {
                let (e, c) = (sets[i] >> t & 1, self.spp_teams[i] >> t & 1);
                if e != c {
                    out.push((team_slot(t), *name, e.to_string(), c.to_string()));
                }
            }
        }
        for (t, tr) in [&r.home, &r.away].into_iter().enumerate() {
            if tr.raised_dead != self.raised_dead[t] {
                out.push((team_slot(t), "raisedDead", tr.raised_dead.to_string(), self.raised_dead[t].to_string()));
            }
            let e = engine_team(tr);
            for i in 0..TEAM_FIELDS {
                if e[i] != self.team[t][i] {
                    out.push((team_slot(t), TEAM_NAMES[i], e[i].to_string(), self.team[t][i].to_string()));
                }
            }
            let c = self.stalled >> t & 1 != 0;
            if tr.stalled != c {
                out.push((team_slot(t), STALLED, tr.stalled.to_string(), c.to_string()));
            }
            let e = engine_suffered(tr);
            for i in 0..3 {
                if e[i] != self.suffered[t][i] {
                    out.push((team_slot(t), SUFFERED[i], e[i].to_string(), self.suffered[t][i].to_string()));
                }
            }
        }
        let mvp = engine_mvp(r, map);
        for s in 0..SLOTS.min(map.ids.len()) {
            let e = engine_of(r, map, s as Slot);
            let c = self.counters(s as Slot);
            for i in 0..stat::COUNT {
                if e[i] != c[i] {
                    out.push((s as Slot, STAT_NAMES[i], e[i].to_string(), c[i].to_string()));
                }
            }
            let (e, c) = (mvp >> s & 1, self.mvp >> s & 1);
            if e != c {
                out.push((s as Slot, "mvp", e.to_string(), c.to_string()));
            }
            let (e, c) = (box_texts(&engine_box(r, map, s as Slot), map), box_texts(&self.box_of(s as Slot), map));
            for i in 0..BOX_NAMES.len() {
                if e[i] != c[i] {
                    out.push((s as Slot, BOX_NAMES[i], e[i].clone(), c[i].clone()));
                }
            }
        }
        out
    }
}

/// A team result's money and end-of-game fields, as [`HostCarry::team`].
fn engine_team(tr: &ffb_model::model::game_result::TeamResult) -> [i32; TEAM_FIELDS] {
    [tr.winnings, tr.dedicated_fans_modifier, tr.treasury_spent_on_inducements, tr.petty_cash_used, tr.team_value]
}

/// A team result's suffered counters, as [`HostCarry::suffered`].
fn engine_suffered(tr: &ffb_model::model::game_result::TeamResult) -> [i32; 3] {
    [tr.badly_hurt_suffered, tr.serious_injury_suffered, tr.rip_suffered]
}

/// The engine's injury fields of the player in `slot`.
fn engine_box(r: &GameResult, map: &SlotMap, s: Slot) -> BoxFields {
    let Some(id) = map.id(s) else { return BoxFields::default() };
    let tr = if is_home_slot(s) { &r.home } else { &r.away };
    let Some(p) = tr.player_result(id) else { return BoxFields::default() };
    let by = p.send_to_box_by_player_id.as_deref().map(|id| (0..SLOTS.min(map.ids.len())).find(|&t| map.id(t as Slot) == Some(id)).map_or(Slot::MAX, |t| t as Slot));
    BoxFields {
        serious: p.serious_injury,
        decay: p.serious_injury_decay,
        reason: p.send_to_box_reason,
        turn: p.send_to_box_turn,
        half: p.send_to_box_half,
        by,
    }
}

/// [`BoxFields`] as texts in [`BOX_NAMES`] order (the player id for `by`).
fn box_texts(b: &BoxFields, map: &SlotMap) -> [String; 6] {
    let opt = |s: Option<&str>| s.unwrap_or("-").to_string();
    [
        opt(b.serious.map(SeriousInjuryKind::name)),
        opt(b.decay.map(SeriousInjuryKind::name)),
        opt(b.reason.map(SendToBoxReason::name)),
        b.turn.to_string(),
        b.half.to_string(),
        b.by.map_or("-".to_string(), |s| map.id(s).unwrap_or("?").to_string()),
    ]
}

/// The engine's `PlayerResult::mvp` as [`HostCarry::mvp`] bits.
fn engine_mvp(r: &GameResult, map: &SlotMap) -> u64 {
    let mut bits = 0u64;
    for s in 0..SLOTS.min(map.ids.len()) {
        let Some(id) = map.id(s as Slot) else { continue };
        let tr = if is_home_slot(s as Slot) { &r.home } else { &r.away };
        if tr.player_result(id).is_some_and(|p| p.mvp) {
            bits |= 1 << s;
        }
    }
    bits
}

/// The prayer state's team sets of additional SPP as [`HostCarry::spp_teams`] bits.
fn engine_spp_teams(p: &PrayerState, map: &SlotMap) -> [u8; 3] {
    let bits = |set: &std::collections::HashSet<String>| (0..2).filter(|&t| set.contains(&map.teams[t])).fold(0u8, |b, t| b | 1 << t);
    [bits(p.get_additional_completion_spp_teams()), bits(p.get_additional_catches_spp_teams()), bits(p.get_additional_cas_spp_teams())]
}

/// The engine's counters of the player in `slot` (zeros for none).
fn engine_of(r: &GameResult, map: &SlotMap, s: Slot) -> Counters {
    let Some(id) = map.id(s) else { return [0; stat::COUNT] };
    let tr = if is_home_slot(s) { &r.home } else { &r.away };
    tr.player_result(id).map(engine_counters).unwrap_or([0; stat::COUNT])
}

// ---------------------------------------------------------------------------------------------
// The comparison with the engine (`fast-bench --diff --reports`).

#[derive(Default)]
struct Tally {
    decisions: u64,
    equal: u64,
    /// Per counter name: decisions where every player agreed, decisions where one did not.
    fields: BTreeMap<&'static str, [u64; 2]>,
    examples: Vec<String>,
    /// The `Res::Injury` records StepApothecaryMultiple made (`multi`), so that its fields'
    /// zero differences are seen to have been reached.
    multiple_applies: u64,
    /// Of those, the results whose state the step changed (a `Res::Rolled` taken: regeneration,
    /// apothecary, pastries).
    multiple_changed: u64,
    /// The team-result records applied, by [`TEAM_SITES`] kind.
    team_sites: [u64; 5],
    /// StepApothecaryMultiple's main applies (`Res::MultipleEnd`): double attacker downs, those
    /// with a player who can regenerate, and those that left exactly two results of one player
    /// unapplied (the first two conditions of the engine's double-attacker branch).
    multiple_ends: [u64; 4],
    /// The prayer-set records and the records they change, by [`PRAYER_SITES`] kind.
    prayer_sites: [u64; 7],
    /// The inducement-set records, by [`INDUCEMENT_SITES`] kind.
    inducement_sites: [u64; 6],
    /// The blood spots added, by [`BLOODSPOT_SITES`] kind.
    bloodspot_sites: [u64; 3],
    /// The dialog records, by [`DIALOG_SITES`] op.
    dialog_sites: [u64; 5],
}

/// The prayer sites, as [`count_prayer_site`] counts them (`RESULTSITE prayer`): the two
/// prayers' records, the completions and catches of a team in its set (the extra SPP written
/// or not), the casualties of a team in the casualty set (none in bb2025), the prayers added
/// to and removed from an inducement set (`Res::Prayer`).
pub const PRAYER_SITES: [&str; 7] = ["perfectPassing", "dazzlingCatching", "completionInSet", "catchInSet", "casualtyInSet", "prayerAdded", "prayerRemoved"];

/// Counts a record of the prayer sites (the recorder, before it applies `r` to `h`).
pub(crate) fn count_prayer_site(r: &Res, h: &HostCarry) {
    let i = match *r {
        Res::PrayerSpp { catches: false, .. } => 0,
        Res::PrayerSpp { catches: true, .. } => 1,
        Res::Completion { slot, .. } if h.in_set(COMPLETION_TEAMS, slot) => 2,
        Res::Catch { slot } if h.in_set(CATCH_TEAMS, slot) => 3,
        Res::Prayer { add: true, .. } => 5,
        Res::Prayer { add: false, .. } => 6,
        _ => return,
    };
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    t.get_or_insert_with(Tally::default).prayer_sites[i] += 1;
}

/// Counts a casualty of a team in the casualty set (`apply_injury`).
fn count_casualty_in_set() {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    t.get_or_insert_with(Tally::default).prayer_sites[4] += 1;
}

/// Counts a `Res::MultipleEnd` (the recorder).
pub(crate) fn count_multiple_end(double: bool, regen: bool, pair_left: bool) {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let m = &mut t.get_or_insert_with(Tally::default).multiple_ends;
    m[0] += 1;
    m[1] += double as u64;
    m[2] += (double && regen) as u64;
    m[3] += pair_left as u64;
}

static TALLY: Mutex<Option<Tally>> = Mutex::new(None);

/// Counts one StepApothecaryMultiple apply (the recorder, at its `Res::Injury`); `changed`: the
/// step changed the result's state.
pub(crate) fn count_multiple_apply(changed: bool) {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.get_or_insert_with(Tally::default);
    t.multiple_applies += 1;
    t.multiple_changed += changed as u64;
}

/// Every name [`HostCarry::differences`] reports under.
fn compared_names() -> impl Iterator<Item = &'static str> {
    STAT_NAMES.into_iter().chain(["mvp"]).chain(BOX_NAMES).chain(PRAYER_SETS).chain(SUFFERED).chain(["raisedDead"]).chain(TEAM_NAMES).chain([STALLED]).chain([PRAYERS]).chain([INDUCEMENTS]).chain([BLOODSPOTS]).chain(DIALOG_NAMES)
}

/// The dialog records by [`ffb_fast::report::dlg_op`], as [`count_dialog_site`] counts them
/// (`RESULTSITE dialog`).
pub const DIALOG_SITES: [&str; 5] = ["show", "hide", "clearParameter", "setParameter", "waiting"];

/// Counts one dialog record (`RESULTSITE dialog`).
fn count_dialog_site(op: u8) {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = t.get_or_insert_with(Tally::default).dialog_sites.get_mut(op as usize) {
        *n += 1;
    }
}

/// The blood-spot records by kind, as [`count_bloodspot_site`] counts them (`RESULTSITE
/// bloodspot`): of an injury apply, of a bomb, of a spell.
pub const BLOODSPOT_SITES: [&str; 3] = ["injury", "bomb", "spell"];

/// Counts one blood spot the carry added (its index in [`BLOODSPOT_SITES`]).
fn count_bloodspot_site(i: usize) {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    t.get_or_insert_with(Tally::default).bloodspot_sites[i] += 1;
}

/// The inducement-set records by change, as [`count_inducement_site`] counts them (`RESULTSITE
/// inducement`, in [`ffb_fast::report::ind_op`] order).
pub const INDUCEMENT_SITES: [&str; 6] = ["set", "remove", "addValue", "use", "resetUses", "reduce"];

/// Counts one `Res::Inducement` (the recorder), so that the field's zero differences are seen to
/// have been reached.
pub(crate) fn count_inducement_site(r: &Res) {
    let Res::Inducement { op, .. } = *r else { return };
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = t.get_or_insert_with(Tally::default).inducement_sites.get_mut(op as usize) {
        *n += 1;
    }
}

/// The team-result records by kind, as [`count_team_site`] counts them (`RESULTSITE team`).
pub const TEAM_SITES: [&str; 5] = ["stalled", "winnings", "dedicatedFans", "treasury", "teamValue"];

/// Counts one team-result record the recorder applied (its index in [`TEAM_SITES`]), so that the
/// team fields' zero differences are seen to have been reached.
pub(crate) fn count_team_site(r: &Res) {
    let i = match r {
        Res::Stalled { .. } => 0,
        Res::Winnings { .. } => 1,
        Res::DedicatedFans { .. } => 2,
        Res::Treasury { .. } => 3,
        Res::TeamValue { .. } => 4,
        _ => return,
    };
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    t.get_or_insert_with(Tally::default).team_sites[i] += 1;
}

/// The fields whose records are not all written yet (`docs/fast/F17_2_MODEL_VIEW.md` section
/// 8.5): a difference on one of them is counted only. A difference on any other field is a
/// `RESULTFAIL` line, which fails the `fast-bench` run. The commit that finishes a field takes
/// it out of this list.
/// The dialog carry's four fields, until their show and hide sites are all recorded.
pub const OPEN_FIELDS: &[&str] = &["dialogId", "dialogSetCount", "waitingForOpponent", "dialogParameter"];

const EXAMPLES: usize = 40;

/// Compares the carry after a recorded apply with the engine's game after it.
pub(crate) fn compare(seed: u64, d: usize, h: &HostCarry, game: &Game, map: &SlotMap) {
    let mut diffs = h.differences(&game.game_result, &game.prayer_state, map);
    diffs.extend(h.game_differences(game));
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.get_or_insert_with(Tally::default);
    t.decisions += 1;
    if diffs.is_empty() {
        t.equal += 1;
    }
    for name in compared_names() {
        let bad = diffs.iter().any(|x| x.1 == name);
        t.fields.entry(name).or_default()[bad as usize] += 1;
    }
    // The example shown is a failing field's when there is one; an open field's take at most a
    // quarter of the examples, so that a failing field always finds room.
    let failing = diffs.iter().find(|x| !OPEN_FIELDS.contains(&x.1));
    let room = if failing.is_some() { EXAMPLES } else { EXAMPLES / 4 };
    if let Some((s, name, e, c)) = failing.or(diffs.first()) {
        if t.examples.len() < room {
            t.examples.push(format!("seed {seed} decision {d}: slot {s} ({}) {name}: engine {e} carry {c}", map.id(*s).unwrap_or("?")));
        }
    }
}

/// The comparison's lines: `RESULTS` (decisions compared, all equal), a `RESULTFIELD` per
/// counter (`open` for a field of [`OPEN_FIELDS`]), a `RESULTFAIL` per finished field that
/// differed, the first differences (`RESULTDIFF`).
pub fn report() -> String {
    let t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    render(t.as_ref().unwrap_or(&Tally::default()), OPEN_FIELDS)
}

/// The lines of `t`, with `open_fields` the open ones ([`OPEN_FIELDS`]).
fn render(t: &Tally, open_fields: &[&str]) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    writeln!(s, "RESULTS decisions={} equal={}", t.decisions, t.equal).unwrap();
    writeln!(s, "RESULTSITE apothecaryMultiple applies={} changed={}", t.multiple_applies, t.multiple_changed).unwrap();
    let m = t.multiple_ends;
    writeln!(s, "RESULTSITE apothecaryMultipleEnd steps={} doubleAttackerDown={} withRegeneration={} pairLeft={}", m[0], m[1], m[2], m[3]).unwrap();
    write!(s, "RESULTSITE team").unwrap();
    for (name, n) in TEAM_SITES.iter().zip(t.team_sites) {
        write!(s, " {name}={n}").unwrap();
    }
    writeln!(s).unwrap();
    write!(s, "RESULTSITE prayer").unwrap();
    for (name, n) in PRAYER_SITES.iter().zip(t.prayer_sites) {
        write!(s, " {name}={n}").unwrap();
    }
    writeln!(s).unwrap();
    write!(s, "RESULTSITE inducement").unwrap();
    for (name, n) in INDUCEMENT_SITES.iter().zip(t.inducement_sites) {
        write!(s, " {name}={n}").unwrap();
    }
    writeln!(s).unwrap();
    write!(s, "RESULTSITE bloodspot").unwrap();
    for (name, n) in BLOODSPOT_SITES.iter().zip(t.bloodspot_sites) {
        write!(s, " {name}={n}").unwrap();
    }
    writeln!(s).unwrap();
    write!(s, "RESULTSITE dialog").unwrap();
    for (name, n) in DIALOG_SITES.iter().zip(t.dialog_sites) {
        write!(s, " {name}={n}").unwrap();
    }
    writeln!(s).unwrap();
    let mut fails = Vec::new();
    for name in compared_names() {
        let v = t.fields.get(name).copied().unwrap_or_default();
        let open = open_fields.contains(&name);
        writeln!(s, "RESULTFIELD {name} equal={} differences={}{}", v[0], v[1], if open { " open" } else { "" }).unwrap();
        if v[1] > 0 && !open {
            fails.push((name, v[1]));
        }
    }
    for (name, n) in fails {
        writeln!(s, "RESULTFAIL {name} differences={n} (a finished field of the host carry)").unwrap();
    }
    for e in &t.examples {
        writeln!(s, "RESULTDIFF {e}").unwrap();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::Rec;
    use ffb_fast::dice::{Dice, SeededDice};
    use ffb_fast::report::Rep;

    /// A difference on a field outside [`OPEN_FIELDS`] writes a `RESULTFAIL` line (the run fails);
    /// one on an open field is counted only. Every open field is a compared name.
    #[test]
    fn a_finished_field_fails_and_an_open_one_only_counts() {
        for f in OPEN_FIELDS {
            assert!(compared_names().any(|n| n == *f), "{f} is no compared field");
        }
        let finished = compared_names().find(|n| !OPEN_FIELDS.contains(n)).unwrap();
        let mut t = Tally { decisions: 3, equal: 2, ..Tally::default() };
        t.fields.insert(finished, [2, 1]);
        let r = render(&t, OPEN_FIELDS);
        assert!(r.lines().any(|l| l.starts_with(&format!("RESULTFAIL {finished} differences=1"))), "{r}");
        // An open field (the list's first, or any compared field when the list is empty): counted.
        let open = OPEN_FIELDS.first().copied().unwrap_or(finished);
        let open_list = [open];
        let mut t = Tally { decisions: 3, equal: 2, ..Tally::default() };
        t.fields.insert(open, [2, 1]);
        let r = render(&t, &open_list);
        assert!(!r.contains("RESULTFAIL"), "{r}");
        assert!(r.contains(&format!("RESULTFIELD {open} equal=2 differences=1 open")), "{r}");
        assert!(!render(&Tally::default(), OPEN_FIELDS).contains("RESULTFAIL"));
        let t = Tally { prayer_sites: [1, 2, 3, 4, 0, 5, 6], ..Tally::default() };
        assert!(render(&t, OPEN_FIELDS).contains("RESULTSITE prayer perfectPassing=1 dazzlingCatching=2 completionInSet=3 catchInSet=4 casualtyInSet=0 prayerAdded=5 prayerRemoved=6\n"));
    }

    fn map() -> SlotMap {
        let mut ids = vec![String::new(); SLOTS];
        ids[0] = "home_01".into();
        ids[3] = "home_04".into();
        ids[40] = "away_09".into();
        SlotMap { ids, teams: ["teamHome".into(), "teamAway".into()], customs: Vec::new(), raise: [Vec::new(), Vec::new()] }
    }

    fn sample() -> HostCarry {
        let mut h = HostCarry { spp_teams: [0, 0, 0], ..HostCarry::default() };
        h.apply(Res::Add { slot: 3, stat: stat::BLOCKS, n: 2 });
        h.apply(Res::Add { slot: 3, stat: stat::RUSHING, n: -4 });
        h.apply(Res::Add { slot: 40, stat: stat::TOUCHDOWNS, n: 1 });
        h.apply(Res::Add { slot: 40, stat: stat::CASUALTIES_WITH_ADDITIONAL_SPP, n: 1 });
        h
    }

    /// Section 2.2: every carry type decodes what it wrote; another version, an unknown name, a
    /// slot twice and a non-canonical form are refused.
    #[test]
    fn the_codec_round_trips_and_checks_itself() {
        let mut h = sample();
        h.spp_teams = [1, 2, 3];
        h.apply(Res::Mvp { slot: 40 });
        assert_eq!((h.mvp, h.counters(40)[stat::SPP_GAINED as usize], h.counters(40)[stat::PLAYER_AWARDS as usize]), (1 << 40, 4, 1));
        let v = h.to_json();
        assert_eq!(HostCarry::from_json(&v).unwrap(), h);
        assert_eq!(HostCarry::from_json(&HostCarry::default().to_json()).unwrap(), HostCarry::default());
        let mut bad = v.clone();
        bad["version"] = json!(HOST_CARRY_VERSION + 1);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("version"));
        let mut bad = v.clone();
        bad["players"][0][1]["yards"] = json!(3);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("unknown counter"));
        let mut bad = v.clone();
        let first = bad["players"][0].clone();
        bad["players"].as_array_mut().unwrap().push(first);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("twice"));
        // A zero written out is not the canonical form.
        let mut bad = v.clone();
        bad["players"][0][1]["fouls"] = json!(0);
        assert!(HostCarry::from_json(&bad).unwrap_err().contains("write back"));
    }

    /// A counter that comes back to 0 leaves no entry: equal results, equal carries.
    #[test]
    fn zero_counters_leave_no_entry() {
        let mut h = HostCarry::default();
        h.apply(Res::Add { slot: 5, stat: stat::RUSHING, n: 2 });
        h.apply(Res::Add { slot: 5, stat: stat::RUSHING, n: -2 });
        assert_eq!(h, HostCarry::default());
    }

    /// The team results: the stalled mark takes the winnings' +1 (`StepWinnings`), the
    /// dedicated-fans modifier compares the roll with the roster's fans (`StepDedicatedFans`:
    /// winner +1 at or above, loser -1 below), the treasury bookkeeping writes the petty cash
    /// used for the underdog only, the team value keeps the larger (`StepPettyCash`); the codec
    /// keeps all of it, and the comparison names them.
    #[test]
    fn the_team_results_follow_the_engines_steps() {
        let mut h = HostCarry { dedicated_fans: [4, 3], ..HostCarry::default() };
        h.apply(Res::TeamValue { tv: [1_100_000, 1_000_000] });
        h.apply(Res::TeamValue { tv: [1_050_000, 1_200_000] });
        h.apply(Res::Treasury { home: true, spent: 0, petty_used: 0, underdog: false });
        h.apply(Res::Treasury { home: false, spent: 20_000, petty_used: 70_000, underdog: true });
        h.apply(Res::Stalled { home: false });
        h.apply(Res::Winnings { score: [2, 1], attendance: 9 });
        h.apply(Res::DedicatedFans { rolls: [4, 2], winner: 1 });
        // (2 + 1 + 4.5) and (1 + 0 + 4.5) times 10,000; home won with 4 >= 4, away lost with 2 < 3.
        assert_eq!(h.team, [[75_000, 1, 0, 0, 1_100_000], [55_000, -1, 20_000, 70_000, 1_200_000]]);
        assert_eq!(h.stalled, 0b10);
        h.apply(Res::DedicatedFans { rolls: [1, 5], winner: 2 });
        assert_eq!((h.team[0][FANS_MODIFIER], h.team[1][FANS_MODIFIER]), (-1, 1));
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
        let mut r = GameResult::default();
        r.home.winnings = 75_000;
        r.home.dedicated_fans_modifier = -1;
        r.home.team_value = 1_100_000;
        r.away.winnings = 55_000;
        r.away.dedicated_fans_modifier = 1;
        r.away.treasury_spent_on_inducements = 20_000;
        r.away.petty_cash_used = 70_000;
        r.away.team_value = 1_200_000;
        r.away.stalled = true;
        let (p, m) = (PrayerState::default(), map());
        assert!(h.differences(&r, &p, &m).is_empty());
        let e = HostCarry::from_parts(&r, &p, &m);
        assert_eq!((e.team, e.stalled), (h.team, h.stalled));
        r.home.stalled = true;
        r.away.petty_cash_used = 0;
        let d = |s: Slot, n: &'static str, e: &str, c: &str| (s, n, e.to_string(), c.to_string());
        assert_eq!(h.differences(&r, &p, &m), vec![d(0, STALLED, "true", "false"), d(32, "pettyCashUsed", "0", "70000")]);
    }

    /// The carry of an entered game is the engine's; the comparison names what differs.
    #[test]
    fn the_carry_starts_from_the_engines_results_and_compares_with_them() {
        let mut r = GameResult::default();
        r.home.player_result_mut("home_04").blocks = 2;
        r.home.player_result_mut("home_04").rushing = -4;
        r.away.player_result_mut("away_09").touchdowns = 1;
        r.away.player_result_mut("away_09").casualties_with_additional_spp = 1;
        // A zero result the engine created on read is no entry.
        r.home.player_result_mut("home_01");
        let m = map();
        let mut p = PrayerState::default();
        let h = HostCarry::from_parts(&r, &p, &m);
        assert_eq!(h, sample());
        assert!(h.differences(&r, &p, &m).is_empty());
        r.home.player_result_mut("home_01").fouls = 1;
        let d = |s: Slot, n: &'static str, e: &str, c: &str| (s, n, e.to_string(), c.to_string());
        assert_eq!(h.differences(&r, &p, &m), vec![d(0, "fouls", "1", "0")]);
        p.add_get_additional_catches_spp("teamAway");
        assert_eq!(h.differences(&r, &p, &m)[0], d(32, "additionalCatchSppTeams", "1", "0"));
        assert_eq!(HostCarry::from_parts(&r, &p, &m).spp_teams, [0, 2, 0]);
        // The injury fields and the suffered counters.
        r.away.badly_hurt_suffered = 2;
        let pr = r.home.player_result_mut("home_04");
        pr.serious_injury = Some(SeriousInjuryKind::SeriouslyHurt);
        pr.send_to_box_reason = Some(SendToBoxReason::Blocked);
        pr.send_to_box_turn = 3;
        pr.send_to_box_half = 1;
        pr.send_to_box_by_player_id = Some("away_09".into());
        let h = HostCarry::from_parts(&r, &p, &m);
        assert_eq!(h.suffered, [[0, 0, 0], [2, 0, 0]]);
        assert_eq!(h.box_of(3), BoxFields { serious: Some(SeriousInjuryKind::SeriouslyHurt), decay: None, reason: Some(SendToBoxReason::Blocked), turn: 3, half: 1, by: Some(40) });
        assert!(h.differences(&r, &p, &m).is_empty());
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
        r.home.player_result_mut("home_04").send_to_box_half = 2;
        assert_eq!(h.differences(&r, &p, &m), vec![d(3, "sendToBoxHalf", "2", "1")]);
    }

    fn applied(defender: Slot, attacker: Slot, base: u32, rolled: u32) -> Applied {
        let injury = ffb_fast::injury::Injury { defender, attacker, base, ..ffb_fast::injury::Injury::FALL };
        Applied { injury, rolled, choice: false, turn: 4, half: 2, spot: None, evaluated: None, typed: true, opponent: true, worth_spp: true, reason: Some(SendToBoxReason::Blocked), serious: None }
    }

    /// `InjuryResult::apply_to`: the box fields, the suffered counter (a healed casualty counts
    /// as BADLY HURT), the attacker's casualty only against the other team and with SPP worth.
    #[test]
    fn an_applied_injury_writes_the_box_the_suffered_count_and_the_casualty() {
        use ffb_fast::pstate::{BADLY_HURT, KNOCKED_OUT, RESERVE, RIP, SERIOUS_INJURY, STUNNED};
        let mut h = HostCarry::default();
        h.spp_teams = [0, 0, 1];
        h.apply_injury(Applied { serious: Some(SeriousInjuryKind::SeriouslyHurt), ..applied(40, 3, SERIOUS_INJURY, SERIOUS_INJURY) });
        assert_eq!(h.box_of(40), BoxFields { serious: Some(SeriousInjuryKind::SeriouslyHurt), decay: None, reason: Some(SendToBoxReason::Blocked), turn: 4, half: 2, by: Some(3) });
        assert_eq!(h.suffered[1], [0, 1, 0]);
        let c = h.counters(3);
        assert_eq!((c[stat::CASUALTIES as usize], c[stat::CASUALTIES_WITH_ADDITIONAL_SPP as usize]), (1, 1));
        // An apothecary's heal of a BADLY HURT (RESULT_CHOICE, RESERVE) counts as BADLY HURT.
        h.apply_injury(Applied { choice: true, ..applied(41, 3, RESERVE, BADLY_HURT) });
        assert_eq!(h.suffered[1], [1, 1, 0]);
        // A knock-out healed to a stun counts nothing and is no casualty.
        h.apply_injury(Applied { choice: true, ..applied(42, 3, STUNNED, KNOCKED_OUT) });
        assert_eq!(h.suffered[1], [1, 1, 0]);
        assert_eq!(h.counters(3)[stat::CASUALTIES as usize], 2);
        // A team-mate's casualty or one worth no SPP: counted as suffered, no casualty.
        h.apply_injury(applied(4, 3, RIP, RIP));
        h.apply_injury(Applied { worth_spp: false, ..applied(43, 3, BADLY_HURT, BADLY_HURT) });
        assert_eq!(h.counters(3)[stat::CASUALTIES as usize], 2);
        assert_eq!((h.suffered[0], h.box_of(4).serious), ([0, 0, 1], Some(SeriousInjuryKind::Dead)));
        // Not caused by an opponent: the box fields only.
        h.apply_injury(Applied { opponent: false, ..applied(44, NO_SLOT_T, BADLY_HURT, BADLY_HURT) });
        assert_eq!((h.suffered[1], h.box_of(44).by), ([2, 1, 0], None));
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }
    const NO_SLOT_T: Slot = ffb_fast::board::NO_SLOT;

    /// The completion and the catch: SPP and the prayer teams' extra counters (and SPP only
    /// where the step adds it).
    #[test]
    fn completions_and_catches_follow_the_prayer_sets() {
        let mut h = HostCarry::default();
        h.apply(Res::Completion { slot: 3, prayer_spp: true });
        h.apply(Res::Catch { slot: 4 });
        assert_eq!(h.counters(3)[stat::COMPLETIONS as usize], 1);
        assert_eq!(h.counters(3)[stat::SPP_GAINED as usize], 1);
        assert_eq!(h.counters(3)[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize], 0);
        assert_eq!(h.counters(4), [0; stat::COUNT]);
        h.spp_teams = [1, 1, 0];
        h.apply(Res::Completion { slot: 3, prayer_spp: true });
        h.apply(Res::Completion { slot: 3, prayer_spp: false });
        h.apply(Res::Catch { slot: 4 });
        h.apply(Res::Catch { slot: 40 });
        let c = h.counters(3);
        assert_eq!((c[stat::COMPLETIONS as usize], c[stat::SPP_GAINED as usize], c[stat::COMPLETIONS_WITH_ADDITIONAL_SPP as usize]), (3, 4, 2));
        assert_eq!(h.counters(4)[stat::CATCHES_WITH_ADDITIONAL_SPP as usize], 1);
        assert_eq!(h.counters(40), [0; stat::COUNT]);
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }

    /// bb2025 StepPrayer's Perfect Passing and Dazzling Catching put the praying team into the
    /// completion / catch set (`add_get_additional_*_spp`), as the engine's prayer state holds it;
    /// a second prayer of the kind changes nothing, and nothing takes a team out.
    #[test]
    fn the_spp_prayers_fill_the_prayer_sets() {
        let m = map();
        let mut h = HostCarry::default();
        let mut p = PrayerState::default();
        h.apply(Res::PrayerSpp { home: false, catches: false });
        p.add_get_additional_completion_spp("teamAway");
        assert_eq!(h.spp_teams, [2, 0, 0]);
        h.apply(Res::PrayerSpp { home: true, catches: true });
        p.add_get_additional_catches_spp("teamHome");
        h.apply(Res::PrayerSpp { home: true, catches: true });
        assert_eq!(h.spp_teams, [2, 1, 0]);
        assert_eq!(h.spp_teams, engine_spp_teams(&p, &m));
        assert!(h.differences(&GameResult::default(), &p, &m).is_empty());
        // The sets' counters follow: a home catch is counted, an away completion gets its SPP.
        h.apply(Res::Catch { slot: 4 });
        h.apply(Res::Completion { slot: 40, prayer_spp: true });
        assert_eq!(h.counters(4)[stat::CATCHES_WITH_ADDITIONAL_SPP as usize], 1);
        assert_eq!(h.counters(40)[stat::SPP_GAINED as usize], 2);
    }

    /// The fast StepPrayer on recording dice writes the prayer sets into the recorder's carry:
    /// Perfect Passing for the away team, Dazzling Catching for the home team; a roll without a
    /// prayer writes nothing.
    #[test]
    fn the_fast_prayer_step_records_the_prayer_sets() {
        use ffb_fast::steps::prayer::{entry, roll, start};
        let mut c = ffb_fast::rules::Ctx { pos: ffb_fast::state::Position::blank(), dice: Rec::new(SeededDice::new(0)), path: ffb_fast::geom::Path::EMPTY };
        for (r, home) in [(roll::PERFECT_PASSING, false), (roll::DAZZLING_CATCHING, true), (17, true)] {
            assert_eq!(start(&mut c, &mut entry(r, home), &mut ffb_fast::machine::Fx::new()), ffb_fast::machine::Flow::Next);
        }
        assert_eq!(c.dice.carry.host.spp_teams, [2, 1, 0]);
        // `add_prayer` for each roll with a handler: Dazzling Catching (index 10) home, Perfect
        // Passing (index 9) away.
        assert_eq!(c.dice.carry.host.prayers, [1 << 10, 1 << 9]);
    }

    /// The inducement set's prayers: StepPrayer adds (`add_prayer`), StepThrowARock removes
    /// THROW_A_ROCK (`remove_prayer`); the carry's bits are the engine set's.
    #[test]
    fn the_inducement_set_prayers_follow_add_and_remove() {
        use ffb_model::model::inducement_set::InducementSet;
        let mut h = HostCarry::default();
        let mut set = InducementSet::default();
        h.apply(Res::Prayer { home: true, prayer: ffb_fast::report::PRAYER_THROW_A_ROCK, add: true });
        h.apply(Res::Prayer { home: true, prayer: ffb_fast::report::PRAYER_BLESSING_OF_NUFFLE, add: true });
        set.add_prayer("THROW_A_ROCK");
        set.add_prayer("BLESSING_OF_NUFFLE");
        assert_eq!(h.prayers[0], engine_prayers(&set));
        h.apply(Res::Prayer { home: true, prayer: ffb_fast::report::PRAYER_THROW_A_ROCK, add: false });
        set.remove_prayer("THROW_A_ROCK");
        assert_eq!((h.prayers, engine_prayers(&set)), ([1 << 16, 0], 1 << 16));
        set.add_prayer("NO_SUCH_PRAYER");
        assert_eq!(engine_prayers(&set), 1 << 16 | PRAYER_UNKNOWN);
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }

    /// The inducement sets: each `Res::Inducement` change does to the carry what its engine site
    /// does to the set (`add` / `add_inducement`, `remove_inducement`, Get the Ref's and the
    /// rock's value, `use_one_of`, `reset_conditional_reroll`, `remove_duplicate_player_inducements`).
    #[test]
    fn the_inducement_sets_follow_the_engines_changes() {
        use ffb_fast::report::ind_op;
        use ffb_fast::state::ity;
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::model::inducement_set::InducementSet;
        let mut h = HostCarry::default();
        let mut set = InducementSet::default();
        let step = |h: &mut HostCarry, set: &mut InducementSet, kind: usize, op: u8, n: i16, f: &dyn Fn(&mut InducementSet)| {
            h.apply(Res::Inducement { home: false, kind: kind as u8, op, n, m: 0 });
            f(set);
            assert_eq!(h.inducements[1], engine_inducements(set), "{} op {op}", ity::NAMES[kind]);
            assert!(h.inducements[0].is_empty());
        };
        let add = |name: &'static str, v: i32| {
            move |s: &mut InducementSet| {
                s.add_inducement(Inducement::new(name, v, vec![]));
            }
        };
        step(&mut h, &mut set, ity::BRIBES, ind_op::SET, 2, &add("bribes", 2));
        step(&mut h, &mut set, ity::BRIBES, ind_op::USE, 1, &|s| {
            s.use_one_of("bribes");
        });
        // Two uses asked, one left: one spent.
        step(&mut h, &mut set, ity::BRIBES, ind_op::USE, 2, &|s| {
            s.use_one_of("bribes");
            s.use_one_of("bribes");
        });
        step(&mut h, &mut set, ity::BRIBES, ind_op::ADD_VALUE, 1, &|s| {
            let mut i = s.get("bribes").unwrap();
            i.value += 1;
            s.add_inducement(i);
        });
        step(&mut h, &mut set, ity::THROW_A_ROCK, ind_op::ADD_VALUE, 1, &add("throwARock", 1));
        step(&mut h, &mut set, ity::TEAM_MASCOT, ind_op::RESET_USES, 0, &|_| {});
        step(&mut h, &mut set, ity::TEAM_MASCOT, ind_op::SET, 1, &add("teamMascot", 1));
        step(&mut h, &mut set, ity::TEAM_MASCOT, ind_op::USE, 1, &|s| {
            s.use_one_of("teamMascot");
        });
        step(&mut h, &mut set, ity::TEAM_MASCOT, ind_op::RESET_USES, 0, &|s| {
            let mut i = s.get("teamMascot").unwrap();
            i.set_uses(0);
            s.add_inducement(i);
        });
        step(&mut h, &mut set, ity::STAR_PLAYERS, ind_op::SET, 2, &add("starPlayers", 2));
        step(&mut h, &mut set, ity::STAR_PLAYERS, ind_op::REDUCE, 1, &add("starPlayers", 1));
        step(&mut h, &mut set, ity::STAR_PLAYERS, ind_op::REDUCE, 1, &|s| {
            s.remove_inducement("starPlayers");
        });
        step(&mut h, &mut set, ity::INFAMOUS_STAFF, ind_op::REDUCE, 1, &|_| {});
        step(&mut h, &mut set, ity::JOSEF_BUGMAN, ind_op::SET, 1, &add("josefBugman", 1));
        step(&mut h, &mut set, ity::JOSEF_BUGMAN, ind_op::REMOVE, 0, &|s| {
            s.remove_inducement("josefBugman");
        });
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
        assert_eq!(inducements_text(&h.inducements[1]), "bribes:3:2,teamMascot:1:0,throwARock:1:0");
    }

    /// The blood spots: an applied knock-out or casualty at the defender's square of the roll
    /// (`InjuryResult::apply_to`), none for a stun; the bomb's and the spell's from their records;
    /// in the engine's order and form (`FieldModel::bloodspots`).
    #[test]
    fn the_blood_spots_follow_the_engines() {
        use ffb_fast::geom::Coord;
        use ffb_fast::pstate::{BADLY_HURT, HIT_BY_BOMB, KNOCKED_OUT, SERIOUS_INJURY, STUNNED};
        use ffb_model::model::blood_spot::BloodSpot;
        use ffb_model::types::FieldCoordinate;
        let mut h = HostCarry::default();
        h.apply_injury(Applied { spot: Some(Coord::new(7, 3)), ..applied(40, 3, KNOCKED_OUT, KNOCKED_OUT) });
        h.apply_injury(Applied { spot: Some(Coord::new(8, 3)), ..applied(41, 3, STUNNED, STUNNED) });
        // The apothecary's better result applied: the spot keeps the evaluated serious injury.
        h.apply_injury(Applied { spot: Some(Coord::new(9, 3)), evaluated: Some(SERIOUS_INJURY), ..applied(42, 3, BADLY_HURT, BADLY_HURT) });
        h.apply(Res::BloodSpot { at: Coord::new(12, 9), state: HIT_BY_BOMB as u8 });
        let mut f = ffb_model::model::field_model::FieldModel::default();
        f.bloodspots.push(BloodSpot::new(FieldCoordinate::new(7, 3), ffb_model::enums::PlayerState(KNOCKED_OUT)));
        f.bloodspots.push(BloodSpot::new(FieldCoordinate::new(9, 3), ffb_model::enums::PlayerState(SERIOUS_INJURY)));
        f.bloodspots.push(BloodSpot::new(FieldCoordinate::new(12, 9), ffb_model::enums::PlayerState(HIT_BY_BOMB)));
        assert_eq!(h.bloodspots, engine_bloodspots(&f));
        assert_eq!(spots_text(&h.bloodspots), "7,3:0x5 9,3:0x7 12,9:0x13");
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }

    /// `UtilServerDialog`: a show sets the id and counts, and with the timer stopped sets
    /// `waiting_for_opponent`; a hide clears both and counts only when a dialog was set. The
    /// fast core's ordinals are the engine's `DialogId` order.
    #[test]
    fn the_dialog_carry_follows_show_and_hide() {
        use ffb_fast::report::dialog_id as d;
        use ffb_model::dialog::dialog_id::DialogId;
        assert_eq!(DialogId::VALUES.len(), d::COUNT);
        for (i, id) in [(d::RE_ROLL, DialogId::RE_ROLL), (d::SKILL_USE, DialogId::SKILL_USE), (d::USE_APOTHECARY, DialogId::USE_APOTHECARY), (d::RE_ROLL_FOR_TARGETS_PROPERTIES, DialogId::RE_ROLL_FOR_TARGETS_PROPERTIES)] {
            assert_eq!(DialogId::VALUES[i as usize], id);
        }
        use ffb_fast::report::dlg_op;
        let show = |id, stop| Res::Dialog { op: dlg_op::SHOW, id, flag: stop };
        let op = |op, flag| Res::Dialog { op, id: 0, flag };
        let mut h = HostCarry::default();
        h.apply(show(d::RE_ROLL, false));
        assert_eq!((h.dialog, h.dialog_set_count, h.waiting_for_opponent, h.dialog_parameter), (Some(d::RE_ROLL), 1, false, true));
        h.apply(show(d::SKILL_USE, true));
        assert_eq!((h.dialog, h.dialog_set_count, h.waiting_for_opponent), (Some(d::SKILL_USE), 2, true));
        h.apply(op(dlg_op::HIDE, false));
        assert_eq!((h.dialog, h.dialog_set_count, h.waiting_for_opponent, h.dialog_parameter), (None, 3, false, false));
        h.apply(op(dlg_op::HIDE, false));
        assert_eq!(h.dialog_set_count, 3, "a hide without a dialog does not count");
        h.apply(show(d::RE_ROLL, false));
        h.apply(op(dlg_op::CLEAR_PARAMETER, false));
        assert_eq!((h.dialog, h.dialog_parameter), (Some(d::RE_ROLL), false), "the id stays");
        h.apply(op(dlg_op::HIDE, false));
        assert_eq!((h.dialog, h.dialog_set_count), (None, 4), "a hide without a parameter does not count");
        h.apply(op(dlg_op::SET_PARAMETER, false));
        h.apply(op(dlg_op::WAITING, true));
        assert_eq!((h.dialog, h.dialog_parameter, h.waiting_for_opponent), (None, true, true));
        h.apply(op(dlg_op::HIDE, false));
        assert_eq!(h.dialog_set_count, 5);
        let mut g = ffb_model::model::game::Game::new(Default::default(), Default::default(), ffb_model::enums::Rules::Bb2025);
        g.dialog_id = Some(DialogId::SKILL_USE);
        g.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(Default::default()));
        g.dialog_set_count = 5;
        h.apply(show(d::SKILL_USE, false));
        let dialog: Vec<_> = h.game_differences(&g).into_iter().filter(|x| DIALOG_NAMES.contains(&x.1)).map(|x| (x.1, x.2, x.3)).collect();
        assert_eq!(dialog, [("dialogSetCount", "5".to_string(), "6".to_string())]);
        assert_eq!(HostCarry::from_json(&h.to_json()).unwrap(), h);
    }

    /// The recorder keeps a `Res` record in its carry, not in its records.
    #[test]
    fn the_recorder_keeps_res_records_in_the_host_carry() {
        let mut d = Rec::new(SeededDice::new(1));
        d.report(Rep::Res(Res::Add { slot: 3, stat: stat::BLOCKS, n: 1 }));
        assert!(d.recs.is_empty());
        assert_eq!(d.carry.host.counters(3)[stat::BLOCKS as usize], 1);
        assert_eq!(crate::reports::engine_json(&[Rep::Res(Res::Add { slot: 3, stat: stat::BLOCKS, n: 1 })], &map()).unwrap(), vec![]);
    }

    /// The rolled states of results a step changed: a `Res::Rolled` is kept until the apply of the
    /// same result takes it (another result's apply leaves it); a newer one of the same result
    /// replaces it.
    #[test]
    fn an_apply_takes_the_rolled_state_of_its_result() {
        use ffb_fast::injury::Injury;
        use ffb_fast::pstate::{BADLY_HURT, KNOCKED_OUT, RESERVE, SERIOUS_INJURY};
        let mut d = Rec::new(SeededDice::new(1));
        let r = Injury { defender: 40, attacker: 3, base: SERIOUS_INJURY, ..Injury::FALL };
        d.report(Rep::Res(Res::Rolled { injury: Injury { base: KNOCKED_OUT, ..r } }));
        d.report(Rep::Res(Res::Rolled { injury: r }));
        d.report(Rep::Res(Res::Rolled { injury: Injury { attacker: 4, base: BADLY_HURT, ..r } }));
        assert_eq!(d.carry.rolled.len(), 2);
        let other = Injury { defender: 41, base: RESERVE, ..r };
        d.report(Rep::Res(Res::Injury { injury: other, rolled: RESERVE, choice: false, turn: 1, half: 1, multi: false }));
        assert_eq!(d.carry.rolled.len(), 2);
        assert!(d.recs.is_empty());
        let healed = Injury { base: RESERVE, ..r };
        assert_eq!(d.carry.take_rolled(healed), Some(SERIOUS_INJURY));
        assert_eq!(d.carry.take_rolled(healed), None);
        d.report(Rep::Res(Res::Injury { injury: Injury { attacker: 4, base: RESERVE, ..r }, rolled: RESERVE, choice: true, turn: 1, half: 1, multi: true }));
        assert!(d.carry.rolled.is_empty());
        // The ones StepApothecaryMultiple did not apply are dropped at its end.
        d.report(Rep::Res(Res::Rolled { injury: r }));
        d.report(Rep::Res(Res::RolledDone));
        assert!(d.carry.rolled.is_empty() && d.recs.is_empty());
    }

    /// The names are the engine's JSON names of the counters (`PlayerResult::to_json_value`).
    #[test]
    fn the_counter_names_are_the_engines() {
        let mut r = PlayerResult::default();
        r.touchdowns = 1;
        r.completions = 2;
        r.casualties = 3;
        r.interceptions = 4;
        r.deflections = 5;
        r.landings = 6;
        r.blocks = 7;
        r.fouls = 8;
        r.rushing = 9;
        r.passing = 10;
        r.player_awards = 11;
        r.turns_played = 12;
        r.spp_gained = 13;
        r.catches_with_additional_spp = 14;
        r.completions_with_additional_spp = 15;
        r.casualties_with_additional_spp = 16;
        let c = engine_counters(&r);
        assert_eq!(c.to_vec(), (1..=16).collect::<Vec<i32>>());
    }
}
