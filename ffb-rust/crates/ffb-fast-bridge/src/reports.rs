//! (F17.1) The report comparison of the differential runner: `fast-bench --diff --reports`
//! (`docs/fast/F17_SCOPE.md`, "F17.1 design").
//!
//! At each decision the fast core plays natively, the runner applies the action a second time
//! to a copy of the fast game that runs on [`Rec`] dice: the step machine alone (the fast paths
//! are off while the dice record), every report record kept. The copy must end equal to the
//! fast game (position, machine, path, dice). Its records, rebuilt as the engine's own report
//! types ([`engine_json`]), are compared with the reports the engine added in the same apply
//! ([`ReportSide`]: the live engine's report list, or a recording's interval), kind and every
//! field, in order, for the kinds the fast core reports ([`PORTED`]). The engine's other kinds
//! are counted: the work still to do (`docs/fast/REPORT_LEDGER.md`).

use crate::convert::SlotMap;
use crate::runner::Fast;
use crate::view::{Live, Miss};
use ffb_fast::dice::{Dice, RollKind, SeededDice};
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::report::{Rep, RollId};
use ffb_fast::rules::{Action, Bb25, Ctx};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// The report kinds (engine `ReportId` names) the fast core makes at every site the engine
/// does: the kinds compared. `docs/fast/tools/report_ledger.py` reads this list.
/// `injury` is compared for the types of [`PORTED_INJURY`].
pub const PORTED: &[&str] = &["goForItRoll", "pickUpRoll", "dodgeRoll", "playerAction", "turnEnd", "block", "blockRoll", "blockReRoll", "blockChoice", "injury", "passRoll", "catchRoll", "scatterBall", "handOver", "throwIn", "interceptionRoll", "confusionRoll", "selectBlitzTarget", "reRoll", "mascotUsed", "skillUse", "apothecaryRoll", "apothecaryChoice", "regenerationRoll", "pushback", "dauntlessRoll", "foulAppearanceRoll", "standUpRoll", "jumpUpRoll", "bloodLustRoll", "gettingEvenRoll", "tentaclesShadowingRoll", "animalSavagery", "foul", "referee", "argueTheCall", "briberyAndCorruptionReRoll", "secretWeaponBan", "kickoffResult", "kickoffScatter", "startHalf", "coinThrow", "receiveChoice", "weather", "cheeringFans", "extraReRoll", "brilliantCoachingReRoll", "blitzRoll", "quickSnapRoll", "solidDefenceRoll", "kickoffDodgySnack", "dodgySnackRoll", "kickoffTimeout", "kickoffPitchInvasion", "event", "scatterPlayer", "throwTeamMateRoll", "rightStuffRoll", "swoopPlayer", "swoopDirectionRoll", "alwaysHungryRoll", "escapeRoll", "kickTeamMateFumble", "bombOutOfBounds", "playerEvent", "pickMeUp", "projectileVomit", "steadyFootingRoll", "stallerDetected", "throwAtStallingPlayer", "swarmingPlayersRoll", "hitAndRun", "hypnoticGazeRoll", "animosityRoll", "chainsawRoll", "breatheFire", "spellEffectRoll", "fumblerooskie", "puntDirectionRoll", "puntDistanceRoll", "placedBallDirection", "bribesRoll", "mostValuablePlayers", "leader", "leapRoll", "throwAtPlayer", "raiseDead", "thrownKeg", "chompRoll", "dwarfenWisdomRoll", "trapDoor", "raidingParty", "saboteurRoll", "balefulHex", "thenIStartedBlastin", "indomitable", "catchOfTheDay", "lookIntoMyEyesRoll", "fanFactor", "freePettyCash", "prayerAmount", "prayerRoll", "prayerWasted", "prayersAndInducementsBought", "doubleHiredStarPlayer", "doubleHiredStaff", "masterChefRoll", "riotousRookies", "penaltyShootout", "winnings", "dedicatedFans", "kickoffSequenceActivationsCount", "kickoffSequenceActivationsExhausted", "biasedRef", "wizardUse", "weatherMageRoll", "weatherMageResult", "inducement", "bretonnianPastriesRoll", "pumpUpTheCrowdReRollLost", "showStarReRollLost", "pumpUpTheCrowdReRoll", "showStarReRoll", "allYouCanEat", "modifiedPassResult", "oldPro", "chompRemoved"];

/// Dice that record: `D` with every report record kept in order, and the carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rec<D> {
    pub d: D,
    pub recs: Vec<Rep>,
    pub carry: RecCarry,
}

/// The recorder's carry: data reports need that the position does not keep from the apply
/// that knows it to the apply that reports it (`docs/fast/state_gaps.tsv`). Outside
/// `Position`, not hashed; it goes with the recording game (cloned, put back with the dice),
/// and save/resume of a recording game must keep it. Steps write it through `Dice::report`
/// and never read it: the trait has no method that gives it back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecCarry {
    /// `blockChoiceDice`: the dice of the block choices still to run, first first.
    pub choice_dice: std::collections::VecDeque<i16>,
    /// `koBonusSplit`: per team, the Bugman's XXXXXX in its knock-out recovery bonus.
    pub bugmans: [i8; 2],
    /// `injuryContexts`: the injury contexts not reported to the end, one per defender and
    /// apothecary mode (the result's key).
    pub injuries: Vec<InjuryCarry>,
    /// `missedPassRolls`: the rolls of the missed pass in its `rollList` so far.
    pub scatter_rolls: Vec<i8>,
    /// `inducementsBought`: per team its purchase as `generate_report` reads the set (other,
    /// staff, stars, mercenaries: `Rep::InducementsBoughtSet`), from its answer to the purchase
    /// report (the leave's in parallel mode, a later apply). None: an empty set.
    pub bought: [Option<[i16; 4]>; 2],
    /// `oldProDice`: per modified context (defender, apothecary mode) Old Pro's armour dice
    /// (`Rep::OldProDice`), until the successful PRO reports them (`Rep::OldPro`).
    pub old_pro: Vec<Rep>,
    /// `chompOrder`: the chomps (chomper, chompee) in the order `FieldModel::add_chomp` put
    /// them in the chomper's list (`Rep::ChompAdded`); the chomps a recording game was entered
    /// with are not in it (their order is not known: slot order).
    pub chomps: Vec<(ffb_fast::board::Slot, ffb_fast::board::Slot)>,
    /// `injuryContexts`: StepPro ended without SUCCESSFUL_PRO (`Rep::ProNotPublished`): the next
    /// alternate not used stays, as the engine keeps the modified context.
    pub pro_unpublished: bool,
    /// (F17.2 W2) The host carry: the game result and inducement data no rule reads, from the
    /// `Rep::Res` records (`host/carry.rs`).
    pub host: crate::host::carry::HostCarry,
    /// (F17.2 W2) Per player the last apothecary casualty roll (`Rep::ApothecaryRoll`) and
    /// whether the coach took it (`Res::ApothecarySecond`), until the result is applied.
    pub apo_rolls: Vec<(ffb_fast::board::Slot, Rep, bool)>,
    /// (F17.2 W2) The results a step changed on a call before the one that applies them, as
    /// rolled (`Res::Rolled`), until the apply (`Res::Injury`): their `suffered_injury`.
    pub rolled: Vec<ffb_fast::injury::Injury>,
    /// (F17.2 W2) Per result (defender, attacker, kind and mode) its report before the
    /// regeneration (StepApothecary's, StepApothecaryMultiple's first pass): its state is the
    /// evaluated `suffered_injury`, the blood spot's. A newer report of the result replaces it.
    pub evaluated: Vec<ffb_fast::injury::Injury>,
}

// The ChompRemovalObserver's records (`ffb_fast::report::chomp_rec`): the board hands them to
// this thread's queue while [`play`] records an apply; the recorder takes them before its next
// record and at the end of the apply.
thread_local! {
    static CHOMP_QUEUE: std::cell::RefCell<Vec<Rep>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn queue_chomp(r: Rep) {
    CHOMP_QUEUE.with(|q| q.borrow_mut().push(r));
}

/// The board's sink (`ffb_fast::chomp_obs`): the removal's record, queued.
fn chomp_sink(board: &ffb_fast::board::Board, chomper: ffb_fast::board::Slot, freed: &[ffb_fast::board::Slot]) {
    queue_chomp(ffb_fast::report::chomp_rec::record(board, chomper, freed));
}

fn take_chomp_queue() -> Vec<Rep> {
    CHOMP_QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        if q.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut *q)
        }
    })
}

impl RecCarry {
    /// A `ChompRemoved` record: its chompees put in the order of the chomper's list (the ones
    /// the carry does not know after, in their order; the released player of `release_all`
    /// last), the chomps it ended taken off the carry.
    fn chomp_removed(&mut self, r: Rep) -> Rep {
        let Rep::ChompRemoved { chomper, chompees, cleared, n, release_all } = r else { return r };
        let n = (n as usize).min(chompees.len());
        let mut items: Vec<(usize, ffb_fast::board::Slot, bool)> = (0..n)
            .map(|i| {
                let c = chompees[i];
                let at = self.chomps.iter().position(|&p| p == (chomper, c)).unwrap_or(usize::MAX);
                (at, c, cleared >> i & 1 != 0)
            })
            .collect();
        items.sort_by_key(|&(at, _, _)| at);
        for &(_, c, _) in &items {
            self.chomps.retain(|&p| p != (chomper, c));
        }
        if release_all {
            self.chomps.retain(|&(_, e)| e != chomper);
        }
        let mut out = [ffb_fast::board::NO_SLOT; ffb_fast::board::CHOMPS];
        let mut bits = 0u8;
        for (i, &(_, c, cl)) in items.iter().enumerate() {
            out[i] = c;
            bits |= (cl as u8) << i;
        }
        Rep::ChompRemoved { chomper, chompees: out, cleared: bits, n: n as u8, release_all }
    }
}

/// One injury context of the carry (`injuryContexts`): its dice and modifiers
/// ([`Rep::InjuryRolls`]), the modified context it holds, which of the two it is, and the
/// result's `alreadyReported`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InjuryCarry {
    /// The context's record (`alt` 0; after `swap_to_alternate_context` the alternate's).
    pub ctx: Rep,
    /// `modified_injury_context`: the alternate's record (`alt` 1 ARMOUR, 2 INJURY).
    pub alt: Option<Rep>,
    /// `injury_context.modification`: 0 NONE, 1 ARMOUR, 2 INJURY (the context is the modified
    /// one).
    pub modification: u8,
    /// `InjuryResult::already_reported`.
    pub reported: bool,
    /// The attacker of the result this context was first reported with: two results of one key
    /// in flight at once (the attacker of a Multiple Block falling against both defenders) are
    /// told apart by their attacker.
    pub bound: Option<ffb_fast::board::Slot>,
    /// (F17.2 W2) The context's send-to-box turn and half, the roll's (`Res::InjuryTurn`).
    pub at: Option<(i16, i8)>,
    /// (F17.2 W2) The defender's square at the roll (`defender_coordinate`, `Res::InjuryTurn`).
    pub spot: Option<ffb_fast::geom::Coord>,
    /// (F17.2 W2) The serious injury of the apothecary's casualty roll the coach took
    /// (`handle_apothecary_choice` writes it into the context; its casualty roll stays): a second
    /// apply of the context (the stalling rock's drop context) keeps it.
    pub apo_serious: Option<Option<ffb_model::enums::SeriousInjuryKind>>,
}

impl InjuryCarry {
    /// The context's key: the result's defender, apothecary mode and kind (a context of another
    /// kind for the same player and mode, such as the Ball and Chain injury a dropped player
    /// rolls while a bomb's result is the one reported, is another context).
    fn key(r: &Rep) -> Option<(ffb_fast::board::Slot, ffb_fast::enums::ApothecaryMode, u8)> {
        match *r {
            Rep::InjuryRolls { defender, mode, kind, .. } => Some((defender, mode, result_kind(kind))),
            _ => None,
        }
    }
}

/// The kind a context is keyed under: the engine's type. The Treacherous and the Furious
/// Outburst stab are kinds of their own only until StepHandleDropPlayerContext publishes their
/// result, which is the plain stab from there on (the apothecary reports it as a STAB).
fn result_kind(kind: u8) -> u8 {
    use ffb_fast::injury::kind as k;
    if kind == k::TREACHEROUS || kind == k::FO_STAB {
        k::STAB
    } else {
        kind
    }
}

/// The `SkipInjuryParts` codes of [`Rep::Injury`] (the part + 1; 0: not decided).
pub mod skip {
    pub const NONE: u8 = 1;
    pub const ARMOUR: u8 = 2;
    pub const ARMOUR_AND_CAS: u8 = 3;
    pub const ARMOUR_AND_INJURY: u8 = 4;
    pub const EVERYTHING_BUT_CAS: u8 = 5;
    pub const INJURY: u8 = 6;
    pub const CAS: u8 = 7;
}

impl RecCarry {
    /// `StateMechanic::report_injury` (bb2025, the newest revision) of the result `injury`: the
    /// records it adds (the context's item and the report with its skip), none when the result
    /// was reported already; `alreadyReported` kept, reset after when `reset`. A result whose
    /// context the carry does not hold (an injury type not ported) gives the report alone, its
    /// skip 0.
    fn report_injury(&mut self, injury: ffb_fast::injury::Injury, pre_regen: bool, reset: bool, out: &mut Vec<Rep>) {
        if pre_regen {
            // (F17.2 W2) The report before the regeneration: the state the context
            // evaluated (`suffered_injury`, before the regeneration, the apothecary or the
            // coach's choice change it), the blood spot's.
            self.evaluated.retain(|e| !same_result(e, &injury));
            self.evaluated.push(injury);
        }
        let of_key = |c: &InjuryCarry| {
            matches!(c.ctx, Rep::InjuryRolls { defender, mode, kind, .. }
                if defender == injury.defender && mode == injury.mode && result_kind(kind) == result_kind(injury.kind))
        };
        // The context bound to this result's attacker; else the first one not reported yet whose
        // armour agrees with the result's, else the first not reported yet; else the newest.
        let broke = |c: &InjuryCarry| matches!(c.ctx, Rep::InjuryRolls { injury: i, .. } if (i != 0) == injury.armor_broken);
        let at = self
            .injuries
            .iter()
            .position(|c| of_key(c) && c.bound == Some(injury.attacker))
            .or_else(|| self.injuries.iter().position(|c| of_key(c) && c.bound.is_none() && broke(c)))
            .or_else(|| self.injuries.iter().position(|c| of_key(c) && c.bound.is_none()))
            .or_else(|| self.injuries.iter().rposition(of_key));
        let found = at.map(|i| &mut self.injuries[i]);
        let Some(c) = found else {
            out.push(Rep::Injury { injury, pre_regen, reset, skip: 0 });
            return;
        };
        // DECLINED_MODIFICATION_REPORTED_ONCE: the declined modification only before
        // regeneration.
        let declined_handled = pre_regen;
        let mut s = if pre_regen { skip::CAS } else { skip::EVERYTHING_BUT_CAS };
        let alt_modification = match c.alt {
            Some(Rep::InjuryRolls { alt, .. }) => alt,
            _ => 0,
        };
        if c.modification != 0 {
            if c.modification == 2 {
                s = if pre_regen { skip::ARMOUR_AND_CAS } else { skip::EVERYTHING_BUT_CAS };
            }
        } else if alt_modification != 0 && declined_handled {
            if c.reported {
                s = if alt_modification == 1 {
                    if pre_regen { skip::ARMOUR_AND_CAS } else { skip::ARMOUR }
                } else {
                    skip::ARMOUR_AND_INJURY
                };
                c.reported = false;
            } else {
                s = if alt_modification == 1 { skip::INJURY } else { skip::CAS };
            }
        }
        c.bound = Some(injury.attacker);
        if !c.reported {
            out.push(c.ctx);
            out.push(Rep::Injury { injury, pre_regen, reset, skip: s });
            c.reported = true;
        }
        if reset {
            c.reported = false;
        }
    }
}

impl RecCarry {
    /// (F17.2 W2) What `InjuryResult::apply_to` writes to the game result for the result
    /// `injury` StepApothecary applies (`Res::Injury`): its injury type's flags and its serious
    /// injury come from its context (the one [`RecCarry::report_injury`] reported it with) or,
    /// when the coach took it, the apothecary's second roll.
    fn injury_applied(&mut self, injury: ffb_fast::injury::Injury, rolled: u32, choice: bool, turn: i16, half: i8) -> crate::host::carry::Applied {
        use ffb_engine::injury::InjuryTypeServer as _;
        use ffb_fast::pstate::{PState, KNOCKED_OUT, RESERVE, SERIOUS_INJURY};
        let is_casualty = |b: u32| PState(b).is_casualty();
        let of_key = |c: &InjuryCarry| {
            matches!(c.ctx, Rep::InjuryRolls { defender, mode, kind, .. }
                if defender == injury.defender && mode == injury.mode && result_kind(kind) == result_kind(injury.kind))
        };
        let at = self
            .injuries
            .iter()
            .position(|c| of_key(c) && c.bound == Some(injury.attacker))
            .or_else(|| self.injuries.iter().rposition(of_key));
        // The send-to-box turn and half of the context's roll (the apply's when not recorded).
        let (turn, half) = at.and_then(|i| self.injuries[i].at).unwrap_or((turn, half));
        let spot = at.and_then(|i| self.injuries[i].spot);
        // Kept after the apply: a result applied twice (the stalling rock's drop context applies
        // its result again, as the engine does) has one pre-regeneration report.
        let evaluated = self.evaluated.iter().find(|e| same_result(e, &injury)).map(|e| e.base);
        let ctx = at.map(|i| self.injuries[i].ctx);
        let apo = self.apo_rolls.iter().position(|a| a.0 == injury.defender).map(|i| self.apo_rolls.remove(i));
        let mut out = crate::host::carry::Applied {
            injury,
            rolled,
            choice,
            turn,
            half,
            spot,
            evaluated,
            typed: false,
            opponent: false,
            worth_spp: false,
            reason: None,
            serious: None,
        };
        if let Some(Rep::InjuryRolls { ty, cas_d16, cas_d6, cas_mods, reducible, .. }) = ctx {
            out.typed = true;
            if let Some(name) = INJURY_TYPES.iter().find(|(t, _)| *t == ty).map(|(_, n)| *n) {
                if let Some(t) = engine_injury_type(name) {
                    out.opponent = t.is_caused_by_opponent();
                    out.worth_spp = t.is_worth_spps();
                    if rolled == KNOCKED_OUT || rolled == RESERVE || is_casualty(rolled) {
                        out.reason = t.send_to_box_reason();
                    }
                }
            }
            if injury.base == SERIOUS_INJURY {
                let kept = at.and_then(|i| self.injuries[i].apo_serious);
                out.serious = match (apo, kept) {
                    (Some((_, Rep::ApothecaryRoll { d16, d6, cas_mods, reducible, .. }, true)), _) => {
                        let s = casualty_parts(d16, d6, cas_mods, reducible).ok().and_then(|p| p.1);
                        if let Some(i) = at {
                            self.injuries[i].apo_serious = Some(s);
                        }
                        s
                    }
                    (_, Some(s)) => s,
                    _ => casualty_parts(cas_d16, cas_d6, cas_mods, reducible).ok().and_then(|p| p.1),
                };
            }
        }
        out
    }
}

/// Two states of one injury result: the same defender, attacker, kind and mode.
fn same_result(a: &ffb_fast::injury::Injury, b: &ffb_fast::injury::Injury) -> bool {
    a.defender == b.defender && a.attacker == b.attacker && a.kind == b.kind && a.mode == b.mode
}

impl RecCarry {
    /// (F17.2 W2) The state the applied result `injury` rolled (its `Res::Rolled`, taken out),
    /// none when no step changed it on an earlier call.
    pub(crate) fn take_rolled(&mut self, injury: ffb_fast::injury::Injury) -> Option<u32> {
        let i = self.rolled.iter().position(|r| same_result(r, &injury))?;
        Some(self.rolled.remove(i).base)
    }
}

/// The engine's server injury type of an `injuryType` name (`getName()`, [`INJURY_TYPES`]): the
/// class `step_json` names, else `InjuryType` and the name capitalised; the one whose
/// `java_type_name` is the name (none: not found).
fn engine_injury_type(name: &str) -> Option<Box<dyn ffb_engine::injury::InjuryTypeServer>> {
    let j = serde_json::json!({ "t": name });
    let mapped = j.as_object().and_then(|o| ffb_engine::step::step_json::JsonIn(o).injury_type("t"));
    let mut cap = name.chars();
    let capitalised = cap.next().map(|c| format!("InjuryType{}{}", c.to_ascii_uppercase(), cap.as_str()));
    // The TTM hits: bb2025 StepInitScatterPlayer / StepPlaceCarriedPlayer build these types
    // directly (`make_injury_type`'s entry of the name is another type).
    use ffb_engine::injury::injuryType as ty;
    match name {
        "ttmHitPlayer" => return Some(Box::new(ty::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer::new())),
        "ttmHitPlayerForSpp" => return Some(Box::new(ty::injury_type_ttm_hit_player_for_spp::InjuryTypeTTMHitPlayerForSpp::new())),
        _ => {}
    }
    // The server class spelled otherwise.
    let other = (name == "foulWithChainsaw").then(|| "InjuryTypeFoulChainsaw".to_string());
    [mapped, capitalised, other].into_iter().flatten().map(|c| ffb_engine::injury::make_injury_type(&c)).find(|t| t.java_type_name() == name)
}

impl<D: Dice> Rec<D> {
    pub fn new(d: D) -> Rec<D> {
        Rec { d, recs: Vec::new(), carry: RecCarry::default() }
    }

    /// Recording dice that go on from `carry` (the comparison's copy, one apply after another).
    pub fn with_carry(d: D, carry: RecCarry) -> Rec<D> {
        Rec { d, recs: Vec::new(), carry }
    }

    /// The ChompRemovalObserver's records queued since the last record, into the records.
    fn take_chomps(&mut self) {
        for r in take_chomp_queue() {
            let r = self.carry.chomp_removed(r);
            self.recs.push(r);
        }
    }
}

impl<D: Dice + Clone> Dice for Rec<D> {
    const RECORDS: bool = true;

    #[inline]
    fn die(&mut self, sides: u32, kind: RollKind) -> i32 {
        self.d.die(sides, kind)
    }
    #[inline]
    fn collections_next_int(&mut self, bound: i32) -> i32 {
        self.d.collections_next_int(bound)
    }
    #[inline]
    fn main_calls(&self) -> u64 {
        self.d.main_calls()
    }
    /// The records go back with the dice (a step that puts its dice back takes its reports
    /// back too).
    fn snapshot(&self) -> Option<Self> {
        self.d.snapshot().map(|d| Rec { d, recs: self.recs.clone(), carry: self.carry.clone() })
    }
    /// The carried records go into the carry, and come out joined to the record that needs
    /// them.
    fn report(&mut self, r: Rep) {
        // The observer's removals since the last record come first (the engine's `ReportList::add`
        // flushes its chomp queue before the report it adds).
        self.take_chomps();
        match r {
            Rep::ChompAdded { chomper, chompee } => {
                if !self.carry.chomps.contains(&(chomper, chompee)) {
                    self.carry.chomps.push((chomper, chompee));
                }
            }
            Rep::ChompRemoved { .. } => {
                let r = self.carry.chomp_removed(r);
                self.recs.push(r);
            }
            Rep::OldProDice { defender, mode, .. } => {
                self.carry.old_pro.retain(|c| !matches!(*c, Rep::OldProDice { defender: d, mode: m, .. } if d == defender && m == mode));
                self.carry.old_pro.push(r);
            }
            Rep::OldPro { defender, mode, .. } => {
                // The modified context's report, when Old Pro made it (else none).
                let at = self.carry.old_pro.iter().position(|c| matches!(*c, Rep::OldProDice { defender: d, mode: m, .. } if d == defender && m == mode));
                if let Some(Rep::OldProDice { defender, mode, player, old, new, self_inflicted }) = at.map(|i| self.carry.old_pro.remove(i)) {
                    self.recs.push(Rep::OldPro { defender, mode, player, old, new, self_inflicted });
                }
            }
            Rep::BlockChoiceDice { dice } => self.carry.choice_dice.push_back(dice),
            Rep::BlockChoice { .. } => {
                if let Some(dice) = self.carry.choice_dice.pop_front() {
                    self.recs.push(Rep::BlockChoiceDice { dice });
                }
                self.recs.push(r);
            }
            Rep::KoBonusBugmans { team, n } => {
                let b = &mut self.carry.bugmans[team as usize & 1];
                *b = b.saturating_add(n);
            }
            Rep::InducementsBoughtSet { team, other, staff, stars, mercs } => {
                self.carry.bought[team as usize & 1] = Some([other, staff, stars, mercs]);
            }
            Rep::DoubleHiredStarPlayer | Rep::DoubleHiredStaff => {
                // `remove_duplicate_player_inducements` on both teams: one off the type's value,
                // the type gone at 0 or below.
                let k = if r == Rep::DoubleHiredStaff { 1 } else { 2 };
                for b in self.carry.bought.iter_mut().flatten() {
                    if b[k] > 0 {
                        b[k] -= 1;
                    }
                }
                self.recs.push(r);
            }
            Rep::Winnings { score, attendance, .. } => {
                // `stalledTeams`: `game_result.*.stalled`, the host carry's (`Res::Stalled`, with
                // every `throwAtStallingPlayer`; the engine's marks at the entry).
                self.recs.push(Rep::Winnings { score, attendance, stalled: self.carry.host.stalled });
            }
            Rep::PrayersAndInducementsBought { team, gold, new_tv, .. } => {
                let [other, staff, stars, mercs] = self.carry.bought[team as usize & 1].unwrap_or([0, -1, -1, 0]);
                self.recs.push(Rep::PrayersAndInducementsBought { team, inducements: other + staff.max(0), stars: stars.max(0), mercs, gold, new_tv });
            }
            Rep::TurnEndKo { slot, recovered, roll, bonus, .. } => {
                let bugmans = self.carry.bugmans[!ffb_fast::board::is_home_slot(slot) as usize];
                self.recs.push(Rep::TurnEndKo { slot, recovered, roll, bonus, bugmans });
            }
            Rep::InjuryRolls { alt, .. } => {
                let key = InjuryCarry::key(&r);
                if alt == 0 {
                    // A new context: it replaces the reported ones of its key and goes beside one
                    // not reported yet (two results of one key in flight).
                    self.carry.injuries.retain(|c| !(InjuryCarry::key(&c.ctx) == key && c.bound.is_some()));
                    self.carry.injuries.push(InjuryCarry { ctx: r, alt: None, modification: 0, reported: false, bound: None, at: None, spot: None, apo_serious: None });
                } else if let Some(c) = self.carry.injuries.iter_mut().rev().find(|c| InjuryCarry::key(&c.ctx) == key) {
                    // An alternate follows its context.
                    c.alt = Some(r);
                }
            }
            Rep::ProNotPublished => self.carry.pro_unpublished = true,
            Rep::Res(ffb_fast::report::Res::ApothecarySecond { slot }) => {
                for a in self.carry.apo_rolls.iter_mut().filter(|a| a.0 == slot) {
                    a.2 = true;
                }
            }
            Rep::Res(ffb_fast::report::Res::Rolled { injury }) => {
                self.carry.rolled.retain(|r| !same_result(r, &injury));
                self.carry.rolled.push(injury);
            }
            Rep::Res(ffb_fast::report::Res::RolledDone) => {
                self.carry.rolled.clear();
                self.carry.evaluated.clear();
            }
            Rep::Res(ffb_fast::report::Res::MultipleEnd { double, regen, pair_left }) => {
                crate::host::carry::count_multiple_end(double, regen, pair_left);
            }
            Rep::Res(ffb_fast::report::Res::InjuryTurn { turn, half, at }) => {
                // The context its `Rep::InjuryRolls` just pushed.
                if let Some(c) = self.carry.injuries.last_mut() {
                    c.at = Some((turn, half));
                    c.spot = Some(at);
                }
            }
            Rep::Res(ffb_fast::report::Res::Injury { injury, rolled, choice, turn, half, multi }) => {
                let taken = self.carry.take_rolled(injury);
                if multi {
                    crate::host::carry::count_multiple_apply(taken.is_some());
                }
                let applied = self.carry.injury_applied(injury, taken.unwrap_or(rolled), choice, turn, half);
                self.carry.host.apply_injury(applied);
            }
            Rep::Res(x) => {
                crate::host::carry::count_team_site(&x);
                crate::host::carry::count_prayer_site(&x, &self.carry.host);
                crate::host::carry::count_inducement_site(&x);
                self.carry.host.apply(x);
            }
            Rep::ApothecaryRoll { slot, .. } => {
                self.carry.apo_rolls.retain(|a| a.0 != slot);
                self.carry.apo_rolls.push((slot, r, false));
                self.recs.push(r);
            }
            Rep::InjuryAlternate { defender, mode, used } => {
                // A PRO sequence that published nothing: the engine keeps the modified context
                // (reported as a declined one later).
                let unpublished = std::mem::take(&mut self.carry.pro_unpublished);
                let keep = !used && unpublished;
                // The alternate is decided: its Old Pro dice are spent (reported or not).
                self.carry.old_pro.retain(|c| !matches!(*c, Rep::OldProDice { defender: d, mode: m, .. } if d == defender && m == mode));
                // (The context of the player and mode that holds an alternate.)
                let holds = |c: &InjuryCarry| matches!(c.ctx, Rep::InjuryRolls { defender: d, mode: m, .. } if d == defender && m == mode) && c.alt.is_some();
                if let Some(c) = self.carry.injuries.iter_mut().rev().find(|c| holds(c) && !keep) {
                    if let Some(alt) = c.alt.take() {
                        if used {
                            if let Rep::InjuryRolls { alt: m, .. } = alt {
                                c.modification = m;
                            }
                            c.ctx = alt;
                            c.reported = false;
                        }
                    }
                }
            }
            Rep::Injury { injury, pre_regen, reset, .. } => {
                self.carry.report_injury(injury, pre_regen, reset, &mut self.recs);
            }
            Rep::TurnEnd { .. } => {
                // A context never reported (its result's report not shown) does not outlive the
                // turn: no later result takes it.
                self.carry.injuries.retain(|c| c.bound.is_some());
                // Nor do Old Pro dice whose alternate was never decided.
                self.carry.old_pro.clear();
                self.recs.push(r);
            }
            Rep::ScatterRoll { roll } => self.carry.scatter_rolls.push(roll),
            Rep::ScatterBall { gust, carried: true, .. } => {
                // `rollList`: the rolls carried (at most three), taken.
                let mut rolls = [0i8; 3];
                let taken = std::mem::take(&mut self.carry.scatter_rolls);
                let n = taken.len().min(3);
                rolls[..n].copy_from_slice(&taken[..n]);
                self.recs.push(Rep::ScatterBall { rolls, n: n as u8, gust, carried: false });
            }
            _ => self.recs.push(r),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The engine's side: the reports of one apply.

/// One engine report: its id and its JSON (`IReport::to_json`; `None`: the report has no JSON
/// form).
pub type EngineReport = (String, Option<Value>);

/// The reports the engine adds in an apply: [`ReportSide::report_mark`] before it,
/// [`ReportSide::reports_since`] after it.
pub(crate) trait ReportSide {
    fn report_mark(&self) -> usize;
    fn reports_since(&mut self, mark: usize) -> Result<Vec<EngineReport>, Miss>;
}

/// The reports of a running engine's report list from `mark` on.
pub(crate) fn live_reports_since(g: &ffb_engine::step::GameState, mark: usize) -> Vec<EngineReport> {
    let reports = g.game.report_list.get_reports();
    reports[mark.min(reports.len())..].iter().map(|r| (r.get_id().get_name().to_string(), r.to_json())).collect()
}

impl ReportSide for Live<'_> {
    fn report_mark(&self) -> usize {
        self.g.game.report_list.size()
    }
    fn reports_since(&mut self, mark: usize) -> Result<Vec<EngineReport>, Miss> {
        Ok(live_reports_since(&self.g, mark))
    }
}

// ---------------------------------------------------------------------------------------------
// The fast side: the copy on recording dice.

/// The rule set on recording dice.
pub(crate) type RecRules = Bb25<Rec<SeededDice>>;

/// `f` with `a` applied on recording dice that go on from `carry` (the fast game itself is not
/// changed): the halt, the machine and context after it (its dice hold the new carry, which the
/// runner keeps for the next apply).
pub(crate) fn play(f: &Fast, a: Action, fx: &mut Fx, carry: &RecCarry) -> (Halt, Machine<Action>, Ctx<Rec<SeededDice>>) {
    let mut m = f.m;
    let mut ctx = Ctx { pos: f.ctx.pos, dice: Rec::with_carry(f.ctx.dice, carry.clone()), path: f.ctx.path };
    let h = record_chomps(|| m.apply::<RecRules>(&mut ctx, a, fx));
    // The observer's removals after the last record (the driver's flush at the step's end).
    ctx.dice.take_chomps();
    (h, m, ctx)
}

/// `f` run with the ChompRemovalObserver's records queued for the recorder (this thread's
/// board removals go to the queue while it runs).
pub(crate) fn record_chomps<T>(f: impl FnOnce() -> T) -> T {
    take_chomp_queue();
    ffb_fast::chomp_obs::set_sink(Some(chomp_sink));
    let out = f();
    ffb_fast::chomp_obs::set_sink(None);
    out
}

/// Whether the recording copy ended where the fast game did; `Some(what)` when not.
pub(crate) fn copy_differs(f: &Fast, h: Halt, m: &Machine<Action>, ctx: &Ctx<Rec<SeededDice>>, fh: Halt) -> Option<String> {
    if h != fh {
        return Some(format!("halt: fast {fh:?} recording copy {h:?}"));
    }
    if !ffb_fast::fastpath::same_position(&f.ctx.pos, &ctx.pos) {
        return Some("position".into());
    }
    if !ffb_fast::fastpath::same_machine(&f.m, m) {
        return Some("machine".into());
    }
    if f.ctx.path != ctx.path {
        return Some("path".into());
    }
    if f.ctx.dice != ctx.dice.d {
        return Some("dice".into());
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The records as the engine's reports.

fn player_id(map: &SlotMap, slot: ffb_fast::board::Slot) -> Option<String> {
    map.id(slot).map(str::to_string)
}

/// The engine's `PlayerAction` of a fast one (the same variant names).
fn engine_player_action(a: ffb_fast::enums::PlayerAction) -> Option<ffb_model::enums::PlayerAction> {
    serde_json::from_value(Value::String(format!("{a:?}"))).ok()
}

/// The names of a modifier set, by the roll's table.
fn mod_names(id: RollId, bits: u64) -> Result<Vec<String>, String> {
    let table: &[(u64, &str)] = match id {
        RollId::GoForIt => &[
            (ffb_fast::report::gfi_mod::BLIZZARD, "Blizzard"),
            (ffb_fast::report::gfi_mod::MOLES, "Moles under the Pitch"),
            (ffb_fast::report::gfi_mod::DRUNKARD, "Drunkard"),
        ],
        RollId::PickUp => &[
            (ffb_fast::report::pickup_mod::RAIN, "Pouring Rain"),
            (ffb_fast::report::pickup_mod::EXTRA_ARMS, "Extra Arms"),
            (ffb_fast::report::pickup_mod::BIG_HAND, "Big Hand"),
        ],
        RollId::Dodge => &[
            (ffb_fast::report::dodge_mod::TWO_HEADS, "Two Heads"),
            (ffb_fast::report::dodge_mod::TITCHY, "Titchy"),
            (ffb_fast::report::dodge_mod::DIVING_TACKLE, "Diving Tackle"),
        ],
        RollId::Pass => &[
            (ffb_fast::report::pass_mod::VERY_SUNNY, "Very Sunny"),
            (ffb_fast::report::pass_mod::ACCURATE, "Accurate"),
            (ffb_fast::report::pass_mod::CANNONEER, "Cannoneer"),
            (ffb_fast::report::pass_mod::NERVES_OF_STEEL, "Nerves of Steel"),
        ],
        RollId::Catch => &[
            (ffb_fast::report::catch_mod::RAIN, "Pouring Rain"),
            (ffb_fast::report::catch_mod::INACCURATE, "Inaccurate Pass or Scatter"),
            (ffb_fast::report::catch_mod::BLAST_IT, "Blast It!"),
            (ffb_fast::report::catch_mod::EXTRA_ARMS, "Extra Arms"),
            (ffb_fast::report::catch_mod::DIVING_CATCH, "Diving Catch"),
            (ffb_fast::report::catch_mod::NERVES_OF_STEEL, "Nerves of Steel"),
        ],
        RollId::Interception => &[
            (ffb_fast::report::intercept_mod::RAIN, "Pouring Rain"),
            (ffb_fast::report::intercept_mod::ACCURATE_PASS, "Accurate Pass"),
            (ffb_fast::report::intercept_mod::INACCURATE_PASS, "Inaccurate Pass"),
            (ffb_fast::report::intercept_mod::EXTRA_ARMS, "Extra Arms"),
            (ffb_fast::report::intercept_mod::VERY_LONG_LEGS, "Very Long Legs"),
            (ffb_fast::report::intercept_mod::NERVES_OF_STEEL, "Nerves of Steel"),
        ],
        RollId::ThrowTeamMate => &[
            (ffb_fast::report::ttm_mod::VERY_SUNNY, "Very Sunny"),
            (ffb_fast::report::ttm_mod::STRONG_ARM, "Strong Arm"),
        ],
        RollId::RightStuff => &[
            (ffb_fast::report::right_stuff_mod::SUBPAR, "Subpar Throw"),
            (ffb_fast::report::right_stuff_mod::FUMBLED, "Fumbled Throw"),
        ],
        RollId::Jump => &[
            (ffb_fast::report::jump_mod::VERY_LONG_LEGS, "Very Long Legs"),
            (ffb_fast::report::jump_mod::LEAP, "Leap"),
            (ffb_fast::report::jump_mod::DIVING_TACKLE, "Diving Tackle"),
        ],
        // The word holds report fields, no modifiers.
        RollId::Dauntless | RollId::FoulAppearance => return Ok(Vec::new()),
    };
    // The modifiers named by a number: (mask, shift, singular, plural).
    let counted: &[(u64, u32, &str, &str)] = match id {
        RollId::GoForIt | RollId::Dauntless | RollId::FoulAppearance => &[],
        RollId::ThrowTeamMate => {
            use ffb_fast::report::ttm_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::DP_MASK, m::DP_SHIFT, "Disturbing Presence", "Disturbing Presences")]
        }
        RollId::RightStuff => {
            use ffb_fast::report::right_stuff_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones")]
        }
        RollId::Jump => {
            use ffb_fast::report::jump_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::PT_MASK, m::PT_SHIFT, "Prehensile Tail", "Prehensile Tails")]
        }
        RollId::PickUp => {
            use ffb_fast::report::pickup_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones")]
        }
        RollId::Dodge => {
            use ffb_fast::report::dodge_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::PT_MASK, m::PT_SHIFT, "Prehensile Tail", "Prehensile Tails")]
        }
        RollId::Pass => {
            use ffb_fast::report::pass_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::DP_MASK, m::DP_SHIFT, "Disturbing Presence", "Disturbing Presences")]
        }
        RollId::Catch => {
            use ffb_fast::report::catch_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::DP_MASK, m::DP_SHIFT, "Disturbing Presence", "Disturbing Presences")]
        }
        RollId::Interception => {
            use ffb_fast::report::intercept_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::DP_MASK, m::DP_SHIFT, "Disturbing Presence", "Disturbing Presences")]
        }
    };
    let mut out = Vec::new();
    let mut left = bits;
    if id == RollId::PickUp {
        left &= !ffb_fast::report::pickup_mod::SECURE;
    }
    // The report's other fields, not modifiers.
    if id == RollId::Pass {
        left &= !ffb_fast::report::pass_mod::FIELDS;
    }
    if id == RollId::ThrowTeamMate {
        left &= !ffb_fast::report::ttm_mod::FIELDS;
    }
    if id == RollId::Catch {
        left &= !ffb_fast::report::catch_mod::BOMB;
    }
    if id == RollId::Interception {
        left &= !(ffb_fast::report::intercept_mod::BOMB | ffb_fast::report::intercept_mod::EASY);
    }
    for &(mask, shift, one, many) in counted {
        match (bits & mask) >> shift {
            0 => {}
            1 => out.push(format!("1 {one}")),
            n => out.push(format!("{n} {many}")),
        }
        left &= !mask;
    }
    for (bit, name) in table {
        if bits & bit != 0 {
            out.push(name.to_string());
            left &= !bit;
        }
    }
    if left != 0 {
        return Err(format!("{id:?}: modifier bits {left:#x} without a name"));
    }
    Ok(out)
}

/// The engine report kind (`ReportId` name) of a record.
pub fn kind(r: &Rep) -> &'static str {
    match r {
        Rep::PlayerAction { .. } => "playerAction",
        Rep::Roll { id: RollId::GoForIt, .. } => "goForItRoll",
        Rep::Roll { id: RollId::Dodge, .. } => "dodgeRoll",
        Rep::Roll { id: RollId::PickUp, .. } => "pickUpRoll",
        Rep::TurnEndKo { .. } => "turnEnd",
        Rep::TurnEndHeat { .. } => "turnEnd",
        Rep::TurnEnd { .. } => "turnEnd",
        Rep::Block { .. } => "block",
        Rep::BlockRoll { .. } => "blockRoll",
        Rep::BlockReRoll { .. } => "blockReRoll",
        Rep::BlockChoiceDice { .. } => "blockChoice",
        Rep::BlockChoice { .. } => "blockChoice",
        Rep::KoBonusBugmans { .. } => "turnEnd",
        Rep::InjuryRolls { .. } => "injury",
        Rep::Injury { .. } => "injury",
        Rep::InjuryAlternate { .. } | Rep::ProNotPublished => "injury",
        Rep::Roll { id: RollId::Pass, .. } => "passRoll",
        Rep::Roll { id: RollId::Catch, .. } => "catchRoll",
        Rep::ScatterBall { .. } => "scatterBall",
        Rep::ScatterRoll { .. } => "scatterBall",
        Rep::Roll { id: RollId::Interception, .. } => "interceptionRoll",
        Rep::Roll { id: RollId::Dauntless, .. } => "dauntlessRoll",
        Rep::Roll { id: RollId::FoulAppearance, .. } => "foulAppearanceRoll",
        Rep::HandOver { .. } => "handOver",
        Rep::ThrowIn { .. } => "throwIn",
        Rep::ConfusionRoll { .. } => "confusionRoll",
        Rep::SelectBlitzTarget { .. } => "selectBlitzTarget",
        Rep::ReRoll { .. } => "reRoll",
        Rep::MascotUsed { .. } => "mascotUsed",
        Rep::SkillUse { .. } => "skillUse",
        Rep::ApothecaryRoll { .. } => "apothecaryRoll",
        Rep::ApothecaryChoice { .. } => "apothecaryChoice",
        Rep::RegenerationRoll { .. } => "regenerationRoll",
        Rep::Pushback { .. } => "pushback",
        Rep::StandUpRoll { .. } => "standUpRoll",
        Rep::JumpUpRoll { .. } => "jumpUpRoll",
        Rep::BloodLustRoll { .. } => "bloodLustRoll",
        Rep::GettingEvenRoll { .. } => "gettingEvenRoll",
        Rep::TentaclesShadowingRoll { .. } => "tentaclesShadowingRoll",
        Rep::AnimalSavagery { .. } => "animalSavagery",
        Rep::Foul { .. } => "foul",
        Rep::Referee { .. } => "referee",
        Rep::ArgueTheCall { .. } => "argueTheCall",
        Rep::BriberyReRoll { .. } => "briberyAndCorruptionReRoll",
        Rep::SecretWeaponBanItem { .. } | Rep::SecretWeaponBan => "secretWeaponBan",
        Rep::KickoffResult { .. } => "kickoffResult",
        Rep::KickoffScatter { .. } => "kickoffScatter",
        Rep::StartHalf { .. } => "startHalf",
        Rep::CoinThrow { .. } => "coinThrow",
        Rep::ReceiveChoice { .. } => "receiveChoice",
        Rep::Weather { .. } => "weather",
        Rep::CheeringFans { .. } => "cheeringFans",
        Rep::ExtraReRoll { .. } => "extraReRoll",
        Rep::BrilliantCoachingLost { .. } => "brilliantCoachingReRoll",
        Rep::BlitzRoll { .. } => "blitzRoll",
        Rep::QuickSnapRoll { .. } => "quickSnapRoll",
        Rep::SolidDefenceRoll { .. } => "solidDefenceRoll",
        Rep::KickoffDodgySnack { .. } => "kickoffDodgySnack",
        Rep::DodgySnackRoll { .. } => "dodgySnackRoll",
        Rep::KickoffTimeout { .. } => "kickoffTimeout",
        Rep::PitchInvasionPlayer { .. } | Rep::KickoffPitchInvasion { .. } => "kickoffPitchInvasion",
        Rep::Event { .. } => "event",
        Rep::Roll { id: RollId::ThrowTeamMate, .. } => "throwTeamMateRoll",
        Rep::Roll { id: RollId::RightStuff, .. } => "rightStuffRoll",
        Rep::Roll { id: RollId::Jump, .. } => "leapRoll",
        Rep::MostValuablePlayers { .. } => "mostValuablePlayers",
        Rep::Leader { .. } => "leader",
        Rep::ThrowAtPlayer { .. } => "throwAtPlayer",
        Rep::RaiseDead { .. } => "raiseDead",
        Rep::ThrownKeg { .. } => "thrownKeg",
        Rep::DwarfenWisdomRoll { .. } => "dwarfenWisdomRoll",
        Rep::TrapDoor { .. } => "trapDoor",
        Rep::RaidingParty { .. } => "raidingParty",
        Rep::ThenIStartedBlastin { .. } => "thenIStartedBlastin",
        Rep::Indomitable { .. } => "indomitable",
        Rep::ScatterPlayer { .. } => "scatterPlayer",
        Rep::SwoopPlayer { .. } => "swoopPlayer",
        Rep::SwoopDirectionRoll { .. } => "swoopDirectionRoll",
        Rep::KickTeamMateFumble => "kickTeamMateFumble",
        Rep::PickMeUp { .. } => "pickMeUp",
        Rep::HitAndRun { .. } => "hitAndRun",
        Rep::BreatheFire { .. } => "breatheFire",
        Rep::SpecialEffectRoll { .. } => "spellEffectRoll",
        Rep::PuntDirection { .. } => "puntDirectionRoll",
        Rep::PuntDistance { .. } => "puntDistanceRoll",
        Rep::PlaceBallDirection { .. } => "placedBallDirection",
        Rep::SteadyFootingRoll { .. } => "steadyFootingRoll",
        Rep::StallerDetected { .. } => "stallerDetected",
        Rep::ThrowAtStallingPlayer { .. } => "throwAtStallingPlayer",
        Rep::SwarmingRoll { .. } => "swarmingPlayersRoll",
        Rep::BribesRoll { .. } => "bribesRoll",
        Rep::Fumblerooskie { .. } => "fumblerooskie",
        Rep::BombOutOfBounds => "bombOutOfBounds",
        Rep::SkillRoll { id, .. } => match id {
            ffb_fast::report::SkillRollId::AlwaysHungry => "alwaysHungryRoll",
            ffb_fast::report::SkillRollId::Escape => "escapeRoll",
            ffb_fast::report::SkillRollId::ProjectileVomit => "projectileVomit",
            ffb_fast::report::SkillRollId::HypnoticGaze => "hypnoticGazeRoll",
            ffb_fast::report::SkillRollId::Animosity => "animosityRoll",
            ffb_fast::report::SkillRollId::Chainsaw => "chainsawRoll",
            ffb_fast::report::SkillRollId::Chomp => "chompRoll",
            ffb_fast::report::SkillRollId::BalefulHex => "balefulHex",
            ffb_fast::report::SkillRollId::CatchOfTheDay => "catchOfTheDay",
            ffb_fast::report::SkillRollId::LookIntoMyEyes => "lookIntoMyEyesRoll",
            ffb_fast::report::SkillRollId::Saboteur => "saboteurRoll",
        },
        Rep::PlayerEvent { .. } => "playerEvent",
        Rep::FanFactor { .. } => "fanFactor",
        Rep::FreePettyCash { .. } => "freePettyCash",
        Rep::PrayerAmount { .. } => "prayerAmount",
        Rep::PrayerRoll { .. } => "prayerRoll",
        Rep::PrayerWasted { .. } => "prayerWasted",
        Rep::InducementsBoughtSet { .. } => "prayersAndInducementsBought",
        Rep::DoubleHiredStarPlayer => "doubleHiredStarPlayer",
        Rep::DoubleHiredStaff => "doubleHiredStaff",
        Rep::PrayersAndInducementsBought { .. } => "prayersAndInducementsBought",
        Rep::MasterChefRoll { .. } => "masterChefRoll",
        Rep::RiotousRookies { .. } => "riotousRookies",
        Rep::PenaltyShootout { .. } => "penaltyShootout",
        Rep::Winnings { .. } => "winnings",
        Rep::DedicatedFans { .. } => "dedicatedFans",
        Rep::KickoffActivationsCount { .. } => "kickoffSequenceActivationsCount",
        Rep::KickoffActivationsExhausted { .. } => "kickoffSequenceActivationsExhausted",
        Rep::BiasedRef { .. } => "biasedRef",
        Rep::WizardUse { .. } => "wizardUse",
        Rep::WeatherMageRoll { .. } => "weatherMageRoll",
        Rep::WeatherMageResult { .. } => "weatherMageResult",
        Rep::Inducement { .. } => "inducement",
        Rep::BretonnianPastriesRoll { .. } => "bretonnianPastriesRoll",
        Rep::PumpUpTheCrowdLost { .. } => "pumpUpTheCrowdReRollLost",
        Rep::ShowStarLost { .. } => "showStarReRollLost",
        Rep::PumpUpTheCrowdReRoll { .. } => "pumpUpTheCrowdReRoll",
        Rep::ShowStarReRoll { .. } => "showStarReRoll",
        Rep::AllYouCanEatRoll { .. } => "allYouCanEat",
        Rep::ModifiedPassResult { .. } => "modifiedPassResult",
        Rep::OldProDice { .. } | Rep::OldPro { .. } => "oldPro",
        Rep::ChompRemoved { .. } | Rep::ChompAdded { .. } => "chompRemoved",
        // (F17.2 W2) The host carry's, no report kind (the recorder keeps it in its carry).
        Rep::Res(_) => "hostCarry",
    }
}

/// The engine's `SkillId` of a fast one (the same discriminants and variant names; serde
/// writes the variant in camelCase).
fn engine_skill(s: ffb_fast::enums::SkillId) -> Option<ffb_model::enums::SkillId> {
    let name = format!("{s:?}");
    let mut c = name.chars();
    let first = c.next()?;
    let camel: String = first.to_lowercase().chain(c).collect();
    serde_json::from_value(Value::String(camel)).ok()
}

/// A skill's bb2025 name (`category_and_name_for(Bb2025).1`), as reports and re-roll sources
/// name it.
fn skill_name(s: ffb_fast::enums::SkillId) -> Result<&'static str, String> {
    let e = engine_skill(s).ok_or_else(|| format!("skill {s:?} without an engine skill"))?;
    Ok(e.category_and_name_for(ffb_model::enums::Rules::Bb2025).1)
}

/// The `ReRollSource` name of a [`Rep::ReRoll`] source (`report::rr_src`).
fn re_roll_source_name(source: u16) -> Result<String, String> {
    use ffb_fast::report::rr_src as r;
    Ok(match source {
        r::LONER => "Loner".into(),
        r::PRO => "Pro".into(),
        r::TEAM_RE_ROLL => "Team ReRoll".into(),
        r::LEADER => "Leader".into(),
        r::BRILLIANT_COACHING => "Brilliant Coaching ReRoll".into(),
        r::PUMP_UP_THE_CROWD => "Pump up the Crowd".into(),
        r::STAR_OF_THE_SHOW => "Star of the Show".into(),
        r::BLIND_RAGE => "Blind Rage".into(),
        s if s & !0xff == r::SKILL && ((s & 0xff) as usize) < ffb_fast::enums::SkillId::COUNT => {
            skill_name(ffb_fast::enums::SkillId::from_u8((s & 0xff) as u8))?.to_string()
        }
        s => return Err(format!("reRoll: source {s:#x}")),
    })
}

/// The engine's `SkillUse` of a [`Rep::SkillUse`] code (`report::su`: the discriminant + 1).
fn engine_skill_use(code: u8) -> Option<ffb_model::model::skill_use::SkillUse> {
    use ffb_model::model::skill_use::SkillUse as S;
    const ALL: [S; ffb_fast::report::su::COUNT as usize - 1] = [
        S::WOULD_NOT_HELP, S::NO_TEAM_MATE_IN_RANGE, S::STOP_OPPONENT, S::PUSH_BACK_OPPONENT,
        S::BRING_DOWN_OPPONENT, S::AVOID_PUSH, S::CANCEL_FEND, S::CANCEL_STAND_FIRM,
        S::STAY_AWAY_FROM_OPPONENT, S::CATCH_BALL, S::STEAL_BALL, S::CANCEL_STRIP_BALL,
        S::HALVE_KICKOFF_SCATTER, S::CANCEL_DODGE, S::CANCEL_WATCH_OUT, S::AVOID_FALLING,
        S::CANCEL_TACKLE, S::INCREASE_STRENGTH_BY_1, S::CANCEL_DIVING_CATCH, S::PLACE_BALL,
        S::RE_ROLL_SINGLE_ARMOUR_DIE, S::ADD_ARMOUR_MODIFIER, S::INCREASE_CHAINSAW_DAMAGE,
        S::ADD_INJURY_MODIFIER, S::RE_ROLL_INJURY, S::RE_ROLL_ARMOUR, S::FUMBLED_PLAYER_LANDS_SAFELY,
        S::GAIN_FRENZY_FOR_BLITZ, S::GAIN_GAZE, S::GAIN_HAIL_MARY, S::TREACHEROUS,
        S::RUSH_ADDITIONAL_SQUARE_ONCE, S::ADD_STRENGTH_TO_ROLL, S::GAIN_GRANTED_SKILL,
        S::IGNORE_SENT_OFF, S::MOVE_OPEN_TEAM_MATE, S::MOVE_SQUARE, S::ADD_BLOCK_DIE,
        S::PERFORM_SECOND_CHAINSAW_ATTACK, S::PERFORM_SECOND_TWO_BLOCKS, S::FORCE_BOMB_EXPLOSION,
        S::RE_ROLL_DIRECTION, S::GRANT_CATCH_BONUS, S::RE_ROLL_CATCH, S::LOOK_INTO_MY_EYES,
        S::MAKE_OPPONENT_MISS_TURN, S::LASH_OUT_AGAINST_OPPONENT, S::EASY_INTERCEPT,
        S::PERFORM_ADDITIONAL_ATTACK, S::CANCEL_WRESTLE, S::REMOVE_TACKLEZONE, S::GET_BALL_ON_GROUND,
        S::PASS_DODGE_WITHOUT_MODIFIERS, S::PASS_JUMP_WITHOUT_MODIFIERS, S::PASS_RUSH_WITHOUT_MODIFIERS,
        S::QUICK_BITE, S::STEADY_FOOTING, S::NO_TACKLEZONE, S::FORCE_FOLLOW_UP, S::EYE_GOUGED,
        S::DISTRACT_OPPONENT, S::BULLSEYE, S::SAVED_FUMBLE_BALL, S::SAVED_FUMBLE_BOMB,
        S::GAIN_CLAWS_FOR_BLITZ, S::RE_ROLL_PUNT_DIRECTION, S::RE_ROLL_PUNT_DISTANCE,
        S::AVOID_DODGING, S::GRANT_SKILL_TO_TEAM_MATE, S::ILL_CARRY_YOU, S::ADD_DODGE_MODIFIER,
        S::REDUCE_TTM_SCATTER, S::ADD_AGILITY_MODIFIER,
    ];
    ALL.get((code as usize).wrapping_sub(1)).copied()
}

/// The engine's `injuryType` names of `report::ity`.
const INJURY_TYPES: &[(u8, &str)] = {
    use ffb_fast::report::ity as t;
    &[
        (t::BLOCK, "block"),
        (t::DROP_GFI, "dropGfi"),
        (t::DROP_DODGE, "dropDodge"),
        (t::DROP_DODGE_FOR_SPP, "dropDodgeForSpp"),
        (t::DROP_LEAP, "dropLeap"),
        (t::FOUL, "foul"),
        (t::FOUL_WITH_CHAINSAW, "foulWithChainsaw"),
        (t::FOUL_FOR_SPP, "foulForSpp"),
        (t::CROWD_PUSH, "crowdpush"),
        (t::CROWD_PUSH_FOR_SPP, "crowdpushForSpp"),
        (t::TTM_LANDING, "ttmLanding"),
        (t::TTM_HIT_PLAYER, "ttmHitPlayer"),
        (t::KEG_HIT, "kegHit"),
        (t::TRAP_DOOR_FALL, "trapdoorFall"),
        (t::TRAP_DOOR_FALL_FOR_SPP, "trapdoorFallForSpp"),
        (t::FIREBALL, "fireball"),
        (t::BOMB, "bomb"),
        (t::BOMB_FOR_SPP, "bombForSpp"),
        (t::QUICK_BITE, "quickBite"),
        (t::PROJECTILE_VOMIT, "projectileVomit"),
        (t::BREATHE_FIRE, "breatheFire"),
        (t::BREATHE_FIRE_FOR_SPP, "breatheFireForSpp"),
        (t::STAB, "stab"),
        (t::STAB_FOR_SPP, "stabForSpp"),
        (t::THROW_A_ROCK, "throwARock"),
        (t::BLOCK_PRONE, "blockProne"),
        (t::BLOCK_STUNNED, "blockStunned"),
        (t::SABOTAGED, "sabotaged"),
        (t::SABOTEUR, "saboteur"),
        (t::EAT_PLAYER, "eatPlayer"),
        (t::KTM_FUMBLE_APO_KO, "ktmFumbleApoKoInjury"),
        (t::CHAINSAW, "chainsaw"),
        (t::CHAINSAW_FOR_SPP, "chainsawForSpp"),
        (t::BALL_AND_CHAIN, "ballAndChain"),
        (t::BLOCK_PRONE_FOR_SPP, "blockProneForSpp"),
        (t::BLOCK_STUNNED_FOR_SPP, "blockStunnedForSpp"),
        (t::TTM_HIT_PLAYER_FOR_SPP, "ttmHitPlayerForSpp"),
        (t::BITTEN, "bitten"),
        (t::STARTED_BLASTIN, "startedBlastin"),
    ]
};

/// The injury types whose reports the fast core makes at every site the engine does: the
/// `injury` reports compared (the others are counted as `injury:<type>`).
pub const PORTED_INJURY: &[&str] = &["block", "dropGfi", "dropDodge", "dropLeap", "crowdpush", "trapdoorFall", "trapdoorFallForSpp", "ttmLanding", "ttmHitPlayer", "kegHit", "foul", "foulWithChainsaw", "foulForSpp", "fireball", "bomb", "bombForSpp", "dropDodgeForSpp", "quickBite", "projectileVomit", "breatheFire", "breatheFireForSpp", "stab", "stabForSpp", "throwARock", "blockProne", "blockStunned", "sabotaged", "saboteur", "eatPlayer", "ktmFumbleApoKoInjury", "chainsaw", "chainsawForSpp", "ballAndChain", "blockProneForSpp", "blockStunnedForSpp", "crowdpushForSpp", "ttmHitPlayerForSpp", "bitten", "startedBlastin"];

/// The names of an injury modifier list (`report::imod`, in order).
fn injury_mod_names(list: u64) -> Result<Vec<String>, String> {
    use ffb_fast::report::imod as m;
    let mut out = Vec::new();
    for i in 0..8 {
        let c = (list >> (8 * i)) as u8;
        if c == 0 {
            break;
        }
        // The foul assists (`foul_assist_armor_modifier`).
        if (m::OFFENSIVE_ASSISTS + 1..=m::OFFENSIVE_ASSISTS + 7).contains(&c) {
            let n = c - m::OFFENSIVE_ASSISTS;
            out.push(format!("{n} Offensive Assist{}", if n == 1 { "" } else { "s" }));
            continue;
        }
        if (m::DEFENSIVE_ASSISTS + 1..=m::DEFENSIVE_ASSISTS + 5).contains(&c) {
            let n = c - m::DEFENSIVE_ASSISTS;
            out.push(format!("{n} Defensive Assist{}", if n == 1 { "" } else { "s" }));
            continue;
        }
        let name = match c {
            m::FOUL => "Foul",
            m::DIRTY_PLAYER => "Dirty Player",
            m::A_SNEAKY_PAIR => "A Sneaky Pair",
            m::FIREBALL => "Fireball",
            m::TOXIN_CONNOISSEUR => "Toxin Connoisseur",
            m::LETHAL_FLIGHT => "Lethal Flight",
            m::CHAINSAW => "Chainsaw",
            m::CLAWS => "Claws",
            m::MIGHTY_BLOW => "Mighty Blow",
            m::IRON_HARD_SKIN => "Iron Hard Skin",
            m::STUNTY => "Stunty",
            m::THICK_SKULL => "Thick Skull",
            m::ARM_BAR => "Arm Bar",
            m::CRUSHING_BLOW => "Crushing Blow",
            m::RAM => "Ram",
            m::SLAYER => "Slayer",
            m::DWARFEN_SCOURGE => "DwarfenScourge",
            m::DWARVEN_SCOURGE => "DwarvenScourge",
            m::BRUTAL_BLOCK => "Brutal Block",
            n => return Err(format!("injury: modifier code {n} without a name")),
        };
        out.push(name.to_string());
    }
    Ok(out)
}

/// The engine's `ReportInjury` of an injury context's record `ctx` and the report record `r`.
fn injury_report(ctx: &Rep, r: &Rep, map: &SlotMap) -> Result<ffb_model::report::mixed::report_injury::ReportInjury, String> {
    use ffb_model::enums::{PlayerState, SeriousInjuryKind};
    let Rep::InjuryRolls { ty, armour, armour_mods, injury: inj, injury_mods, cas_d16, cas_d6, cas_mods, reducible: red, .. } = *ctx else {
        return Err("injury: no context".into());
    };
    let Rep::Injury { injury, skip: s, .. } = *r else { return Err("injury: no report".into()) };
    let name = INJURY_TYPES.iter().find(|(t, _)| *t == ty).map(|(_, n)| *n).ok_or_else(|| format!("injury: type {ty}"))?;
    let dice = |w: u8| if w == 0 { Vec::new() } else { vec![(w >> 4) as i32, (w & 15) as i32] };
    let skip = match s {
        skip::NONE => ffb_model::report::skip_injury_parts::SkipInjuryParts::None,
        skip::ARMOUR => ffb_model::report::skip_injury_parts::SkipInjuryParts::Armour,
        skip::ARMOUR_AND_CAS => ffb_model::report::skip_injury_parts::SkipInjuryParts::ArmourAndCas,
        skip::ARMOUR_AND_INJURY => ffb_model::report::skip_injury_parts::SkipInjuryParts::ArmourAndInjury,
        skip::EVERYTHING_BUT_CAS => ffb_model::report::skip_injury_parts::SkipInjuryParts::EverythingButCas,
        skip::INJURY => ffb_model::report::skip_injury_parts::SkipInjuryParts::Injury,
        skip::CAS => ffb_model::report::skip_injury_parts::SkipInjuryParts::Cas,
        n => return Err(format!("injury: skip {n}")),
    };
    let (cas_names, serious, original) = casualty_parts(cas_d16, cas_d6, cas_mods, red)?;
    let si_name = |k: SeriousInjuryKind| ffb_engine::mechanic::state_mechanic::serious_injury_display_name(k, ffb_model::enums::Rules::Bb2025);
    Ok(ffb_model::report::mixed::report_injury::ReportInjury::new(
        player_id(map, injury.attacker),
        player_id(map, injury.defender),
        name.to_string(),
        injury.armor_broken,
        injury_mod_names(armour_mods)?,
        dice(armour),
        injury_mod_names(injury_mods)?,
        dice(inj),
        if cas_d16 != 0 { vec![cas_d16 as i32, cas_d6 as i32] } else { Vec::new() },
        serious.map(si_name),
        Vec::new(),
        None,
        original.map(si_name),
        (injury.base != 0).then(|| PlayerState::new(injury.base)),
        None,
        cas_names,
        skip.to_string(),
    ))
}

/// A casualty roll's report parts (bb2025): its modifier names (none for a zapped player or
/// no roll), the serious injury of a SERIOUS_INJURY total (`interpret_serious_injury_roll`) and
/// the rolled one it replaced when the player's stat cannot be reduced.
#[allow(clippy::type_complexity)]
fn casualty_parts(
    cas_d16: i8,
    cas_d6: i8,
    cas_mods: u8,
    red: u8,
) -> Result<(Vec<String>, Option<ffb_model::enums::SeriousInjuryKind>, Option<ffb_model::enums::SeriousInjuryKind>), String> {
    use ffb_fast::report::{cmod, reducible};
    use ffb_model::enums::SeriousInjuryKind;
    use ffb_model::model::injury_attribute::InjuryAttribute;
    let mut cas_names = Vec::new();
    let (mut serious, mut original) = (None, None);
    if cas_d16 != 0 && cas_mods & cmod::ZAPPED == 0 {
        let niggling = (cas_mods >> cmod::NIGGLING_SHIFT) & 15;
        if cas_mods & cmod::DECAY != 0 {
            cas_names.push("Decay".to_string());
        }
        if niggling > 0 {
            cas_names.push(if niggling == 1 { "1 Niggling Injury".to_string() } else { format!("{niggling} Niggling Injuries") });
        }
        let total = cas_d16 as i32 + (cas_mods & cmod::DECAY) as i32 + niggling as i32;
        if (9..15).contains(&total) {
            let kind = if ffb_mechanics::mechanics::requires_si_table_bb2020(total) {
                let mut rolled = ffb_mechanics::mechanics::serious_injury_bb2025(cas_d6 as i32).ok_or("injury: serious injury die")?;
                if rolled == SeriousInjuryKind::DislocatedShoulderSt {
                    rolled = SeriousInjuryKind::BrokenShoulderSt;
                }
                let bit = match rolled.injury_attribute() {
                    Some(InjuryAttribute::MA) => reducible::MA,
                    Some(InjuryAttribute::ST) => reducible::ST,
                    Some(InjuryAttribute::AG) => reducible::AG,
                    Some(InjuryAttribute::PA) => reducible::PA,
                    Some(InjuryAttribute::AV) => reducible::AV,
                    _ => 0,
                };
                if red & bit != 0 {
                    rolled
                } else {
                    original = Some(rolled);
                    SeriousInjuryKind::SeriouslyHurt
                }
            } else {
                match ffb_mechanics::mechanics::si_sub_type_bb2025(total) {
                    Some(ffb_mechanics::mechanics::SiSubType::SeriousInjury) => SeriousInjuryKind::SeriousInjuryNi,
                    _ => SeriousInjuryKind::SeriouslyHurt,
                }
            };
            serious = Some(kind);
        }
    }
    Ok((cas_names, serious, original))
}

/// The engine's `ReportApothecaryRoll` of a [`Rep::ApothecaryRoll`]: no roll (`d16` 0), or the
/// new casualty result interpreted (bb2025: BADLY HURT to 8, SERIOUS INJURY 9 to 14, RIP from 15),
/// its serious injury, and the casualty modifiers.
fn apothecary_roll_report(r: &Rep, map: &SlotMap) -> Result<ffb_model::report::mixed::report_apothecary_roll::ReportApothecaryRoll, String> {
    use ffb_fast::report::cmod;
    use ffb_model::report::mixed::report_apothecary_roll::ReportApothecaryRoll;
    let Rep::ApothecaryRoll { slot, d16, d6, cas_mods, reducible } = *r else { return Err("apothecaryRoll: no record".into()) };
    if d16 == 0 {
        return Ok(ReportApothecaryRoll::new(player_id(map, slot), Vec::new(), None, None, None, Vec::new()));
    }
    let (names, serious, original) = casualty_parts(d16, d6, cas_mods, reducible)?;
    let total = d16 as i32 + (cas_mods & cmod::DECAY) as i32 + ((cas_mods >> cmod::NIGGLING_SHIFT) & 15) as i32;
    let base = if total >= 15 {
        ffb_fast::pstate::RIP
    } else if total >= 9 {
        ffb_fast::pstate::SERIOUS_INJURY
    } else {
        ffb_fast::pstate::BADLY_HURT
    };
    let si_name = |k: ffb_model::enums::SeriousInjuryKind| ffb_engine::mechanic::state_mechanic::serious_injury_display_name(k, ffb_model::enums::Rules::Bb2025);
    Ok(ReportApothecaryRoll::new(
        player_id(map, slot),
        vec![d16 as i32, d6 as i32],
        Some(ffb_model::enums::PlayerState::new(base)),
        serious.map(si_name),
        original.map(si_name),
        names,
    ))
}

/// The engine's `ReportPassRoll` of a pass record: the fields `report::pass_mod` carries above
/// the modifiers (distance, result, bomb, Hail Mary, the Strong Passing Game ST).
fn pass_report(slot: ffb_fast::board::Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool, mods: u64, map: &SlotMap) -> Result<ffb_model::report::mixed::report_pass_roll::ReportPassRoll, String> {
    use ffb_fast::report::pass_mod as m;
    let distance = match (mods & m::DIST_MASK) >> m::DIST_SHIFT {
        0 => None,
        d => Some(match d - 1 {
            0 => "Quick Pass",
            1 => "Short Pass",
            2 => "Long Pass",
            3 => "Long Bomb",
            4 => "Pass to Partner",
            n => return Err(format!("passRoll: distance {n}")),
        }),
    };
    let result = match (mods & m::RESULT_MASK) >> m::RESULT_SHIFT {
        m::result::ACCURATE => "ACCURATE",
        m::result::INACCURATE => "INACCURATE",
        m::result::FUMBLE => "FUMBLE",
        m::result::SAVED_FUMBLE => "SAVED_FUMBLE",
        m::result::WILDLY_INACCURATE => "WILDLY_INACCURATE",
        n => return Err(format!("passRoll: result {n}")),
    };
    let mut report = ffb_model::report::mixed::report_pass_roll::ReportPassRoll::new(
        player_id(map, slot),
        ok,
        roll as i32,
        minimum as i32,
        re_rolled,
        mod_names(RollId::Pass, mods)?,
        distance.map(str::to_string),
        mods & m::BOMB != 0,
        Some(result.to_string()),
        mods & m::HAIL_MARY != 0,
        None,
    );
    let stat = ((mods & m::STAT_MASK) >> m::STAT_SHIFT) as i32;
    if stat != 0 {
        let name = ffb_model::enums::SkillId::StrongPassingGame.category_and_name_for(ffb_model::enums::Rules::Bb2025).1;
        report = report.with_stat_value(name.to_string(), stat);
    }
    Ok(report)
}

/// The engine's square of a fast one.
fn field_coordinate(c: ffb_fast::geom::Coord) -> ffb_model::types::FieldCoordinate {
    ffb_model::types::FieldCoordinate::new(c.x as i32, c.y as i32)
}

/// The dice of a `steps::pack_dice` word.
fn unpack_dice(w: i16, n: i8) -> Vec<i32> {
    (0..(n.max(0) as usize).min(5)).map(|i| ffb_fast::steps::packed_die(w, i)).collect()
}

/// The records rebuilt as the engine's report types, as their JSON (`IReport::to_json`). Item
/// records join the report that closes them.
pub fn engine_json(recs: &[Rep], map: &SlotMap) -> Result<Vec<EngineReport>, String> {
    use ffb_model::report::i_report::IReport;
    use ffb_model::report::mixed::report_turn_end::{HeatExhaustion, KnockoutRecovery, ReportTurnEnd};
    let mut out: Vec<EngineReport> = Vec::new();
    let mut kos: Vec<KnockoutRecovery> = Vec::new();
    let mut heats: Vec<HeatExhaustion> = Vec::new();
    let mut choice_dice: std::collections::VecDeque<i16> = std::collections::VecDeque::new();
    let mut injury_ctx: Option<Rep> = None;
    let mut bans: Vec<(String, i32, bool)> = Vec::new();
    let mut invaded: Vec<String> = Vec::new();
    for r in recs {
        let report: Box<dyn IReport> = match *r {
            Rep::Block { defender } => {
                let id = player_id(map, defender).ok_or("block: no defender")?;
                Box::new(ffb_model::report::report_block::ReportBlock::new(id))
            }
            Rep::BlockRoll { home_chooses, dice, n } => Box::new(ffb_model::report::report_block_roll::ReportBlockRoll::new(
                map.teams[!home_chooses as usize].clone(),
                unpack_dice(dice, n),
                None,
            )),
            Rep::BlockReRoll { slot, dice, n, source } => {
                let name = ffb_fast::steps::block_roll::SOURCE_NAMES
                    .get((source as usize).wrapping_sub(1))
                    .ok_or_else(|| format!("blockReRoll: source {source}"))?;
                Box::new(ffb_model::report::mixed::report_block_re_roll::ReportBlockReRoll::new(
                    unpack_dice(dice, n),
                    player_id(map, slot),
                    Some(ffb_model::enums::ReRollSource::new(*name)),
                ))
            }
            Rep::BlockChoiceDice { dice } => {
                choice_dice.push_back(dice);
                continue;
            }
            // (RecCarry only: the recorder keeps none in its records.)
            Rep::KoBonusBugmans { .. } | Rep::InjuryAlternate { .. } | Rep::InducementsBoughtSet { .. } | Rep::OldProDice { .. } | Rep::ChompAdded { .. } | Rep::ProNotPublished | Rep::Res(_) => continue,
            Rep::ModifiedPassResult { skill, result } => {
                use ffb_fast::report::pass_mod::result as c;
                let name = match result as u64 {
                    c::ACCURATE => "ACCURATE",
                    c::INACCURATE => "INACCURATE",
                    c::FUMBLE => "FUMBLE",
                    c::SAVED_FUMBLE => "SAVED_FUMBLE",
                    c::WILDLY_INACCURATE => "WILDLY_INACCURATE",
                    n => return Err(format!("modifiedPassResult: result {n}")),
                };
                Box::new(ffb_model::report::mixed::report_modified_pass_result::ReportModifiedPassResult::new(skill.and_then(engine_skill), name.to_string()))
            }
            Rep::OldPro { player, old, new, self_inflicted, .. } => Box::new(ffb_model::report::mixed::report_old_pro::ReportOldPro::new(
                player_id(map, player),
                old as i32,
                new as i32,
                self_inflicted,
            )),
            Rep::ChompRemoved { chompees, cleared, n, .. } => {
                // One report per chompee, in the Java HashMap order of the ids (the recorder put
                // them in the order of the chomper's list, which orders the ids of one bucket).
                let mut items = Vec::new();
                for (i, &c) in chompees.iter().take(n as usize).enumerate() {
                    items.push((player_id(map, c).ok_or("chompRemoved: no chompee")?, cleared >> i & 1 != 0));
                }
                for (id, ok) in ffb_model::util::java_hash_map::java_hash_map_order(items, |(id, _)| id.as_str()) {
                    let report = ffb_model::report::bb2025::report_chomp_removed::ReportChompRemoved::new(id, ok);
                    out.push((report.get_id().get_name().to_string(), report.to_json()));
                }
                continue;
            }
            Rep::InjuryRolls { .. } => {
                injury_ctx = Some(*r);
                continue;
            }
            Rep::Injury { skip: 0, .. } => {
                // A result whose context the recorder does not hold: an injury type not ported.
                out.push(("injury:?".to_string(), None));
                continue;
            }
            Rep::Injury { .. } => {
                // Its context's item: the recorder puts it right before the report.
                let ctx = injury_ctx.take().ok_or("injury: no context item")?;
                Box::new(injury_report(&ctx, r, map)?)
            }
            Rep::BlockChoice { nr, dice_index, result, defender, suppress, show_name, id } => {
                // Its dice item: the recorder carries it to the choice (`blockChoiceDice`).
                let dice = choice_dice.pop_front().ok_or("blockChoice: no dice item")?;
                let dice = unpack_dice(dice, nr.unsigned_abs() as i8);
                let name = ffb_fast::steps::block_roll::RESULT_NAMES.get((result as i32 + 1) as usize).ok_or("blockChoice: result")?;
                Box::new(ffb_model::report::report_block_choice::ReportBlockChoice::new(
                    nr as i32,
                    dice,
                    dice_index as i32,
                    name.to_string(),
                    player_id(map, defender).unwrap_or_default(),
                    suppress,
                    show_name,
                    id as i32,
                ))
            }
            Rep::TurnEndKo { slot, recovered, roll, bonus, bugmans } => {
                let id = player_id(map, slot).ok_or("turnEnd: a knock-out recovery of no player")?;
                // The position holds the team's bonus as one sum (Bloodweiser Babes and Bugman's
                // XXXXXX, `convert::turn_data`); the recorder carries the Bugman's part
                // (`koBonusSplit`). The newest revision writes the modifier, 0 included.
                let mut ko = KnockoutRecovery::with_roll(id, recovered, roll as i32, (bonus - bugmans) as i32);
                ko.bugmans_xxxxxx_modifier = Some(bugmans as i32);
                kos.push(ko);
                continue;
            }
            Rep::TurnEndHeat { slot } => {
                let id = player_id(map, slot).ok_or("turnEnd: a heat exhaustion of no player")?;
                heats.push(HeatExhaustion::new(id, 0));
                continue;
            }
            Rep::TurnEnd { scorer, fainting, unzapped } => {
                // `unzapPlayers` ([`MODEL_VIEW_NEEDS`]): the whole players are roster data the
                // records do not hold; a placeholder each, compared by [`model_view_need`].
                let unzap = (0..unzapped).map(|_| serde_json::json!({ MODEL_VIEW_KEY: "unzapPlayers" })).collect();
                Box::new(ReportTurnEnd::new(
                    player_id(map, scorer),
                    std::mem::take(&mut kos),
                    std::mem::take(&mut heats),
                    unzap,
                    fainting as i32,
                ))
            }
            Rep::PlayerAction { slot, action } => {
                let id = player_id(map, slot).ok_or("playerAction: no player")?;
                let a = engine_player_action(action).ok_or_else(|| format!("playerAction: {action:?}"))?;
                Box::new(ffb_model::report::report_player_action::ReportPlayerAction::new(id, a))
            }
            Rep::Roll { id: RollId::GoForIt, slot, ok, roll, minimum, re_rolled, mods } => {
                Box::new(ffb_model::report::report_go_for_it_roll::ReportGoForItRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::GoForIt, mods)?,
                ))
            }
            Rep::Roll { id: RollId::PickUp, slot, ok, roll, minimum, re_rolled, mods } => {
                Box::new(ffb_model::report::bb2025::report_pickup_roll::ReportPickupRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::PickUp, mods)?,
                    mods & ffb_fast::report::pickup_mod::SECURE != 0,
                ))
            }
            Rep::Roll { id: RollId::Dodge, slot, ok, roll, minimum, re_rolled, mods } => {
                Box::new(ffb_model::report::mixed::report_dodge_roll::ReportDodgeRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::Dodge, mods)?,
                    None,
                ))
            }
            Rep::Roll { id: RollId::Pass, slot, ok, roll, minimum, re_rolled, mods } => Box::new(pass_report(slot, ok, roll, minimum, re_rolled, mods, map)?),
            Rep::Roll { id: RollId::Catch, slot, ok, roll, minimum, re_rolled, mods } => {
                Box::new(ffb_model::report::report_catch_roll::ReportCatchRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::Catch, mods)?,
                    mods & ffb_fast::report::catch_mod::BOMB != 0,
                ))
            }
            Rep::Roll { id: RollId::Interception, slot, ok, roll, minimum, re_rolled, mods } => {
                use ffb_fast::report::intercept_mod as m;
                Box::new(ffb_model::report::report_interception_roll::ReportInterceptionRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::Interception, mods)?,
                    mods & m::BOMB != 0,
                    mods & m::EASY != 0,
                ))
            }
            Rep::Roll { id: id @ (RollId::Dauntless | RollId::FoulAppearance), slot, ok, roll, minimum, re_rolled, mods } => {
                use ffb_fast::report::dauntless_mod as m;
                let target = match (mods & m::TARGET_MASK) >> m::TARGET_SHIFT {
                    0 => None,
                    t => Some(map.id((t - 1) as ffb_fast::board::Slot).ok_or("dauntless/foul appearance: a target without an id")?.to_string()),
                };
                if id == RollId::Dauntless {
                    Box::new(ffb_model::report::report_dauntless_roll::ReportDauntlessRoll::new(
                        player_id(map, slot),
                        ok,
                        roll as i32,
                        minimum as i32,
                        re_rolled,
                        (mods & m::STRENGTH_MASK) as u8 as i8 as i32,
                        target,
                    ))
                } else {
                    Box::new(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
                        player_id(map, slot),
                        ok,
                        roll as i32,
                        minimum as i32,
                        re_rolled,
                        vec![],
                        target,
                    ))
                }
            }
            Rep::ScatterBall { carried: true, .. } => return Err("scatterBall: carried rolls the recorder did not fill".into()),
            Rep::ScatterBall { rolls, n, gust, .. } => {
                let rolls: Vec<i32> = rolls[..(n as usize).min(3)].iter().map(|&r| r as i32).collect();
                let directions = rolls
                    .iter()
                    .map(|&r| ffb_model::enums::Direction::for_roll(r).ok_or_else(|| format!("scatterBall: roll {r}")))
                    .collect::<Result<Vec<_>, String>>()?;
                Box::new(ffb_model::report::report_scatter_ball::ReportScatterBall::new(directions, rolls, gust))
            }
            // (RecCarry only.)
            Rep::ScatterRoll { .. } => continue,
            Rep::HandOver { catcher } => {
                let id = player_id(map, catcher).ok_or("handOver: no catcher")?;
                Box::new(ffb_model::report::report_hand_over::ReportHandOver::new(id))
            }
            Rep::ThrowIn { direction, roll, d1, d2 } => {
                let dir = ffb_model::enums::Direction::for_roll(direction as i32).ok_or_else(|| format!("throwIn: direction {direction}"))?;
                Box::new(ffb_model::report::report_throw_in::ReportThrowIn::new(dir, roll as i32, vec![d1 as i32, d2 as i32]))
            }
            Rep::ConfusionRoll { slot, ok, roll, minimum, re_rolled, skill } => {
                Box::new(ffb_model::report::report_confusion_roll::ReportConfusionRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    Some(skill_name(skill)?.to_string()),
                ))
            }
            Rep::SelectBlitzTarget { attacker, defender } => Box::new(
                ffb_model::report::mixed::report_select_blitz_target::ReportSelectBlitzTarget::new(player_id(map, attacker), player_id(map, defender)),
            ),
            Rep::ReRoll { slot, source, ok, roll } => Box::new(ffb_model::report::report_re_roll::ReportReRoll::new(
                player_id(map, slot),
                ffb_model::enums::ReRollSource::new(&re_roll_source_name(source)?),
                ok,
                roll as i32,
            )),
            Rep::MascotUsed { team, roll, ok, fallback } => Box::new(ffb_model::report::bb2025::report_mascot_used::ReportMascotUsed::new(
                map.teams[team as usize & 1].clone(),
                ffb_fast::reroll::MASCOT_MINIMUM_ROLL,
                roll as i32,
                ok,
                fallback,
            )),
            Rep::SkillUse { slot, skill, used, use_, null_skill } => {
                use ffb_model::report::report_skill_use::ReportSkillUse;
                let s = engine_skill(skill).ok_or_else(|| format!("skillUse: skill {skill:?}"))?;
                let mut report = if use_ == ffb_fast::report::su::NONE {
                    ReportSkillUse::new_without_skill_use(player_id(map, slot), s, used)
                } else {
                    let u = engine_skill_use(use_).ok_or_else(|| format!("skillUse: use {use_}"))?;
                    ReportSkillUse::new(player_id(map, slot), s, used, u)
                };
                if null_skill {
                    report = report.with_null_skill();
                }
                Box::new(report)
            }
            Rep::ApothecaryRoll { .. } => Box::new(apothecary_roll_report(r, map)?),
            Rep::ApothecaryChoice { slot, state } => {
                let id = player_id(map, slot).ok_or("apothecaryChoice: no player")?;
                Box::new(ffb_model::report::report_apothecary_choice::ReportApothecaryChoice::new(
                    id,
                    ffb_model::model::player_state::PlayerState::new(state),
                    None,
                ))
            }
            Rep::RegenerationRoll { slot, ok, roll, re_rolled } => Box::new(
                ffb_model::report::report_regeneration_roll::ReportRegenerationRoll::new(player_id(map, slot), ok, roll as i32, 4, re_rolled, Vec::new()),
            ),
            Rep::Pushback { defender, mode } => {
                use ffb_model::model::pushback_mode::PushbackMode;
                let id = player_id(map, defender).ok_or("pushback: no defender")?;
                let m = match mode {
                    ffb_fast::report::pushback_mode::REGULAR => PushbackMode::REGULAR,
                    ffb_fast::report::pushback_mode::SIDE_STEP => PushbackMode::SIDE_STEP,
                    ffb_fast::report::pushback_mode::GRAB => PushbackMode::GRAB,
                    n => return Err(format!("pushback: mode {n}")),
                };
                Box::new(ffb_model::report::report_pushback::ReportPushback::new(id, m))
            }
            Rep::StandUpRoll { slot, ok, roll, modifier, re_rolled } => Box::new(
                ffb_model::report::report_stand_up_roll::ReportStandUpRoll::new(player_id(map, slot), ok, roll as i32, modifier as i32, re_rolled),
            ),
            Rep::JumpUpRoll { slot, ok, roll, minimum, re_rolled } => Box::new(ffb_model::report::report_jump_up_roll::ReportJumpUpRoll::new(
                player_id(map, slot),
                ok,
                roll as i32,
                minimum as i32,
                re_rolled,
                vec!["Jump Up".to_string()],
            )),
            Rep::BloodLustRoll { slot, ok, roll, minimum, re_rolled } => Box::new(
                ffb_model::report::report_blood_lust_roll::ReportBloodLustRoll::new(player_id(map, slot), ok, roll as i32, minimum as i32, re_rolled, vec![]),
            ),
            Rep::GettingEvenRoll { slot, ok, roll, re_rolled, keyword } => {
                // An official keyword by its name, a custom one by its key in the match's custom
                // keywords (the spelling is `customKeywordSpelling` of MODEL_VIEW_NEEDS).
                use ffb_fast::state::keyword::{NAMES, OFFICIAL};
                let k = keyword as usize;
                let name: &str = if k < OFFICIAL { NAMES[k] } else { map.customs.get(k - OFFICIAL).ok_or("gettingEvenRoll: a keyword without a name")?.as_str() };
                Box::new(ffb_model::report::bb2025::report_getting_even_roll::ReportGettingEvenRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    4,
                    re_rolled,
                    name.to_string(),
                ))
            }
            Rep::TentaclesShadowingRoll { tentacles, defender, roll, ok, minimum, re_rolled } => {
                use ffb_model::enums::SkillId;
                Box::new(ffb_model::report::mixed::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll::new(
                    Some(if tentacles { SkillId::Tentacles } else { SkillId::Shadowing }),
                    player_id(map, defender),
                    roll as i32,
                    ok,
                    minimum as i32,
                    re_rolled,
                ))
            }
            Rep::AnimalSavagery { slot, target } => Box::new(ffb_model::report::mixed::report_animal_savagery::ReportAnimalSavagery::new(
                player_id(map, slot),
                if target == ffb_fast::board::NO_SLOT { None } else { player_id(map, target) },
            )),
            Rep::Foul { defender } => {
                let id = player_id(map, defender).ok_or("foul: no defender")?;
                Box::new(ffb_model::report::report_foul::ReportFoul::new(id))
            }
            Rep::Referee { banned, under_scrutiny } => Box::new(ffb_model::report::mixed::report_referee::ReportReferee::new(banned, under_scrutiny)),
            Rep::ArgueTheCall { slot, ok, coach_banned, roll, stays_on_pitch, friends, biased_refs } => {
                Box::new(ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll::new(
                    player_id(map, slot),
                    ok,
                    coach_banned,
                    roll as i32,
                    stays_on_pitch,
                    friends,
                    biased_refs as i32,
                ))
            }
            Rep::BriberyReRoll { team, used } => Box::new(
                ffb_model::report::mixed::report_bribery_and_corruption_re_roll::ReportBriberyAndCorruptionReRoll::new(
                    Some(map.teams[team as usize & 1].clone()),
                    if used { "USED" } else { "ADDED" }.to_string(),
                ),
            ),
            Rep::SecretWeaponBanItem { slot, roll, banned } => {
                let id = player_id(map, slot).ok_or("secretWeaponBan: a player without an id")?;
                bans.push((id, roll as i32, banned));
                continue;
            }
            Rep::SecretWeaponBan => {
                let mut report = ffb_model::report::report_secret_weapon_ban::ReportSecretWeaponBan::new();
                for (id, roll, banned) in std::mem::take(&mut bans) {
                    report.add(id, roll, banned);
                }
                Box::new(report)
            }
            Rep::KickoffResult { result, d1, d2 } => {
                use ffb_model::enums::KickoffResult as K;
                // The bb2025 table (`kickoff_result_for_roll_in`) of the fast core's result.
                let k = match result {
                    2 => K::GetTheRef,
                    3 => K::TimeOut,
                    4 => K::SolidDefence,
                    5 => K::HighKick,
                    6 => K::CheeringFans,
                    7 => K::BrilliantCoaching,
                    8 => K::WeatherChange,
                    9 => K::QuickSnap,
                    10 => K::Charge,
                    11 => K::DodgySnack,
                    12 => K::PitchInvasion,
                    n => return Err(format!("kickoffResult: result {n}")),
                };
                let roll = if d1 == 0 { vec![] } else { vec![d1 as i32, d2 as i32] };
                Box::new(ffb_model::report::report_kickoff_result::ReportKickoffResult::new(k, roll))
            }
            Rep::KickoffScatter { end_x, end_y, roll, distance } => {
                let dir = ffb_model::enums::Direction::for_roll(roll as i32).ok_or_else(|| format!("kickoffScatter: roll {roll}"))?;
                Box::new(ffb_model::report::report_kickoff_scatter::ReportKickoffScatter::new(
                    ffb_model::types::FieldCoordinate::new(end_x as i32, end_y as i32),
                    dir,
                    roll as i32,
                    distance as i32,
                ))
            }
            Rep::StartHalf { half } => Box::new(ffb_model::report::report_start_half::ReportStartHalf::new(half as i32)),
            Rep::CoinThrow { heads, team: _, called_heads } => {
                // `coachName` ([`MODEL_VIEW_NEEDS`]): the coach's name is roster data the records
                // do not hold; a placeholder, compared by [`model_view_need`].
                let report = ffb_model::report::report_coin_throw::ReportCoinThrow::new(heads, String::new(), called_heads);
                let mut json = report.to_json();
                if let Some(v) = json.as_mut() {
                    v["coach"] = serde_json::json!({ MODEL_VIEW_KEY: "coachName" });
                }
                out.push((report.get_id().get_name().to_string(), json));
                continue;
            }
            Rep::ReceiveChoice { team, receive } => {
                Box::new(ffb_model::report::report_receive_choice::ReportReceiveChoice::new(map.teams[team as usize & 1].clone(), receive))
            }
            Rep::Weather { d1, d2 } => Box::new(ffb_model::report::report_weather::ReportWeather::new(
                ffb_model::enums::Weather::for_roll(d1 as i32 + d2 as i32),
                vec![d1 as i32, d2 as i32],
            )),
            Rep::CheeringFans { roll_home, roll_away, winners, rerolled } => {
                let teams = |bits: u8| (0..2).filter(|t| bits >> t & 1 == 1).map(|t| map.teams[t].clone()).collect::<Vec<_>>();
                Box::new(ffb_model::report::bb2025::report_cheering_fans::ReportCheeringFans::new(
                    teams(winners),
                    roll_home as i32,
                    roll_away as i32,
                    teams(rerolled),
                ))
            }
            Rep::ExtraReRoll { roll_home, roll_away, team } => Box::new(
                ffb_model::report::mixed::report_kickoff_extra_re_roll::ReportKickoffExtraReRoll::new(
                    roll_home as i32,
                    roll_away as i32,
                    map.teams.get(team as usize).cloned(),
                ),
            ),
            Rep::BrilliantCoachingLost { team, amount } => Box::new(
                ffb_model::report::mixed::report_brilliant_coaching_re_rolls_lost::ReportBrilliantCoachingReRollsLost::new(
                    Some(map.teams[team as usize & 1].clone()),
                    amount as i32,
                ),
            ),
            Rep::PumpUpTheCrowdLost { team, amount } => Box::new(
                ffb_model::report::mixed::report_pump_up_the_crowd_re_rolls_lost::ReportPumpUpTheCrowdReRollsLost::new(Some(map.teams[team as usize & 1].clone()), amount as i32),
            ),
            Rep::ShowStarLost { team, amount } => Box::new(
                ffb_model::report::mixed::report_show_star_re_rolls_lost::ReportShowStarReRollsLost::new(Some(map.teams[team as usize & 1].clone()), amount as i32),
            ),
            Rep::PumpUpTheCrowdReRoll { attacker } => Box::new(
                ffb_model::report::mixed::report_pump_up_the_crowd_re_roll::ReportPumpUpTheCrowdReRoll::new(Some(player_id(map, attacker).unwrap_or_default())),
            ),
            Rep::ShowStarReRoll { scorer } => Box::new(ffb_model::report::mixed::report_show_star_re_roll::ReportShowStarReRoll::new(player_id(map, scorer))),
            Rep::AllYouCanEatRoll { slot, roll, re_rolled } => Box::new(
                ffb_model::report::mixed::report_all_you_can_eat_roll::ReportAllYouCanEatRoll::new(player_id(map, slot), roll >= 4, roll as i32, 4, re_rolled),
            ),
            Rep::BlitzRoll { team, roll, amount } => Box::new(ffb_model::report::mixed::report_blitz_roll::ReportBlitzRoll::new(
                Some(map.teams[team as usize & 1].clone()),
                amount as i32,
                roll as i32,
            )),
            Rep::QuickSnapRoll { team, roll, amount } => Box::new(ffb_model::report::mixed::report_quick_snap_roll::ReportQuickSnapRoll::new(
                Some(map.teams[team as usize & 1].clone()),
                roll as i32,
                amount as i32,
            )),
            Rep::SolidDefenceRoll { team, roll, amount } => Box::new(
                ffb_model::report::mixed::report_solid_defence_roll::ReportSolidDefenceRoll::new(Some(map.teams[team as usize & 1].clone()), roll as i32, amount as i32),
            ),
            Rep::KickoffDodgySnack { roll_home, roll_away, players } => {
                let ids = players.iter().filter(|&&s| s != ffb_fast::board::NO_SLOT).map(|&s| player_id(map, s).ok_or("kickoffDodgySnack: a player without an id")).collect::<Result<Vec<_>, _>>()?;
                Box::new(ffb_model::report::bb2025::report_kickoff_dodgy_snack::ReportKickoffDodgySnack::new(roll_home as i32, roll_away as i32, ids))
            }
            Rep::DodgySnackRoll { slot, roll } => {
                let id = player_id(map, slot).ok_or("dodgySnackRoll: no player")?;
                Box::new(ffb_model::report::bb2025::report_dodgy_snack_roll::ReportDodgySnackRoll::new(roll as i32, id))
            }
            Rep::KickoffTimeout { turn, modifier } => {
                Box::new(ffb_model::report::mixed::report_kickoff_timeout::ReportKickoffTimeout::new(modifier as i32, turn as i32))
            }
            Rep::PitchInvasionPlayer { slot } => {
                invaded.push(player_id(map, slot).ok_or("kickoffPitchInvasion: a player without an id")?);
                continue;
            }
            Rep::KickoffPitchInvasion { roll_home, roll_away } => {
                let ids = std::mem::take(&mut invaded);
                Box::new(ffb_model::report::mixed::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion::new(
                    roll_home as i32,
                    roll_away as i32,
                    ids.len() as i32,
                    ids,
                ))
            }
            Rep::Roll { id: RollId::ThrowTeamMate, slot, ok, roll, minimum, re_rolled, mods } => {
                use ffb_fast::report::{pass_mod::result as r, ttm_mod as m};
                let thrown = match (mods & m::THROWN_MASK) >> m::THROWN_SHIFT {
                    0 => None,
                    t => Some(map.id((t - 1) as ffb_fast::board::Slot).ok_or("throwTeamMateRoll: a thrown player without an id")?.to_string()),
                };
                let result = match (mods & m::RESULT_MASK) >> m::RESULT_SHIFT {
                    r::ACCURATE => "ACCURATE",
                    r::INACCURATE => "INACCURATE",
                    r::FUMBLE => "FUMBLE",
                    n => return Err(format!("throwTeamMateRoll: result {n}")),
                };
                Box::new(ffb_model::report::mixed::report_throw_team_mate_roll::ReportThrowTeamMateRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::ThrowTeamMate, mods)?,
                    Some(if mods & m::SHORT_PASS != 0 { "Short Pass" } else { "Quick Pass" }.to_string()),
                    thrown,
                    Some(result.to_string()),
                    mods & m::KICKED != 0,
                ))
            }
            Rep::Roll { id: RollId::Jump, slot, ok, roll, minimum, re_rolled, mods } => Box::new(ffb_model::report::report_jump_roll::ReportJumpRoll::new(
                player_id(map, slot),
                ok,
                roll as i32,
                minimum as i32,
                re_rolled,
                mod_names(RollId::Jump, mods)?,
            )),
            Rep::MostValuablePlayers { home, away } => {
                let ids = |s: [ffb_fast::board::Slot; 2]| -> Result<Vec<String>, String> {
                    s.iter().filter(|&&x| x != ffb_fast::board::NO_SLOT).map(|&x| map.id(x).map(str::to_string).ok_or_else(|| format!("mostValuablePlayers: slot {x}"))).collect()
                };
                Box::new(ffb_model::report::report_most_valuable_players::ReportMostValuablePlayers::new(ids(home)?, ids(away)?))
            }
            Rep::Leader { team, available } => {
                use ffb_model::enums::LeaderState as L;
                Box::new(ffb_model::report::report_leader::ReportLeader::new(map.teams[team as usize & 1].clone(), if available { L::Available } else { L::None }))
            }
            Rep::ThrowAtPlayer { slot, roll, ok } => {
                let id = map.id(slot).ok_or("throwAtPlayer: no player")?.to_string();
                Box::new(ffb_model::report::bb2025::report_throw_at_player::ReportThrowAtPlayer::new(id, roll as i32, ok))
            }
            Rep::RaiseDead { slot, nurgles_rot } => {
                let id = map.id(slot).ok_or("raiseDead: no player")?.to_string();
                // `raisePositionName` ([`MODEL_VIEW_NEEDS`]): the raised position's name is roster
                // data the records do not hold; a placeholder, compared by [`model_view_need`].
                let report = ffb_model::report::report_raise_dead::ReportRaiseDead::new(id, Some(String::new()), nurgles_rot);
                let mut json = report.to_json();
                if let Some(v) = json.as_mut() {
                    v["positionName"] = serde_json::json!({ MODEL_VIEW_KEY: "raisePositionName" });
                }
                out.push((report.get_id().get_name().to_string(), json));
                continue;
            }
            Rep::ThrownKeg { slot, target, roll, ok, fumble } => {
                let t = if target == ffb_fast::board::NO_SLOT { None } else { player_id(map, target) };
                Box::new(ffb_model::report::mixed::report_thrown_keg::ReportThrownKeg::new(player_id(map, slot), t, roll as i32, ok, fumble))
            }
            Rep::DwarfenWisdomRoll { team, roll, amount } => Box::new(ffb_model::report::bb2025::report_dwarfen_wisdom_roll::ReportDwarfenWisdomRoll::new(
                map.teams[team as usize & 1].clone(),
                roll as i32,
                amount as i32,
            )),
            Rep::TrapDoor { slot, roll, escaped } => Box::new(ffb_model::report::mixed::report_trap_door::ReportTrapDoor::new(player_id(map, slot), roll as i32, escaped)),
            Rep::RaidingParty { slot, other, dir } => {
                let d = if dir == 0 { None } else { Some(ffb_model::enums::Direction::for_roll(dir as i32).ok_or_else(|| format!("raidingParty: direction {dir}"))?) };
                Box::new(ffb_model::report::mixed::report_raiding_party::ReportRaidingParty::new(player_id(map, slot), player_id(map, other), d))
            }
            Rep::ThenIStartedBlastin { slot, target, roll, ok, fumble } => {
                let t = if target == ffb_fast::board::NO_SLOT { None } else { player_id(map, target) };
                Box::new(ffb_model::report::mixed::report_then_i_started_blastin::ReportThenIStartedBlastin::new(player_id(map, slot), t, roll as i32, ok, fumble))
            }
            Rep::Indomitable { slot, defender } => {
                let d = if defender == ffb_fast::board::NO_SLOT { None } else { player_id(map, defender) };
                let p = if slot == ffb_fast::board::NO_SLOT { None } else { player_id(map, slot) };
                Box::new(ffb_model::report::mixed::report_indomitable::ReportIndomitable::new(p, d))
            }
            Rep::Roll { id: RollId::RightStuff, slot, ok, roll, minimum, re_rolled, mods } => {
                Box::new(ffb_model::report::report_right_stuff_roll::ReportRightStuffRoll::new(
                    player_id(map, slot),
                    ok,
                    roll as i32,
                    minimum as i32,
                    re_rolled,
                    mod_names(RollId::RightStuff, mods)?,
                ))
            }
            Rep::ScatterPlayer { start, end, rolls, dirs, n, throw_scatter } => {
                let n = (n as usize).min(3);
                let rolls: Vec<i32> = rolls[..n].iter().map(|&r| r as i32).collect();
                let directions = dirs[..n]
                    .iter()
                    .map(|&d| ffb_model::enums::Direction::for_roll(d as i32).ok_or_else(|| format!("scatterPlayer: direction {d}")))
                    .collect::<Result<Vec<_>, String>>()?;
                let scatter = match throw_scatter {
                    0 => None,
                    1 => Some(false),
                    2 => Some(true),
                    t => return Err(format!("scatterPlayer: throwScatter {t}")),
                };
                Box::new(ffb_model::report::report_scatter_player::ReportScatterPlayer::new(
                    field_coordinate(start),
                    field_coordinate(end),
                    directions,
                    rolls,
                    scatter,
                ))
            }
            Rep::SwoopPlayer { start, end, direction, distance, out } => {
                let dir = ffb_model::enums::Direction::for_roll(direction as i32).ok_or_else(|| format!("swoopPlayer: direction {direction}"))?;
                Box::new(ffb_model::report::bb2025::report_swoop_player::ReportSwoopPlayer::new(
                    field_coordinate(start),
                    field_coordinate(end),
                    dir,
                    distance as i32,
                    out,
                ))
            }
            Rep::SwoopDirectionRoll { slot, direction, roll, out } => {
                let dir = ffb_model::enums::Direction::for_roll(direction as i32).ok_or_else(|| format!("swoopDirectionRoll: direction {direction}"))?;
                let id = player_id(map, slot).ok_or("swoopDirectionRoll: no player")?;
                Box::new(ffb_model::report::bb2025::report_swoop_direction::ReportSwoopDirection::new(Some(dir), roll as i32, id, out))
            }
            Rep::BreatheFire { slot, defender, roll, re_rolled, strong, result } => {
                use ffb_model::model::BreatheFireResult as B;
                let r = match result {
                    1 => B::FAILURE,
                    2 => B::NO_EFFECT,
                    3 => B::PRONE,
                    4 => B::KNOCK_DOWN,
                    _ => return Err(format!("breatheFire: result {result}")),
                };
                Box::new(ffb_model::report::mixed::report_breathe_fire::ReportBreatheFire::new(
                    player_id(map, slot),
                    result == 4,
                    roll as i32,
                    if strong { 3 } else { 2 },
                    re_rolled,
                    player_id(map, defender),
                    strong,
                    format!("{r:?}"),
                ))
            }
            Rep::SpecialEffectRoll { effect, slot, roll, ok } => {
                let name = (effect as usize).checked_sub(1).and_then(|i| ffb_fast::seqs::special_effect_key::NAMES.get(i)).ok_or_else(|| format!("spellEffectRoll: effect {effect}"))?;
                let effect = ffb_model::model::special_effect::SpecialEffect::for_name(name).ok_or_else(|| format!("spellEffectRoll: effect {name}"))?;
                Box::new(ffb_model::report::report_special_effect_roll::ReportSpecialEffectRoll::new(effect, player_id(map, slot), roll as i32, ok))
            }
            Rep::PuntDirection { slot, direction, roll, out } => {
                let dir = if direction == 0 {
                    None
                } else {
                    Some(ffb_model::enums::Direction::for_roll(direction as i32).ok_or_else(|| format!("puntDirectionRoll: direction {direction}"))?)
                };
                let id = map.id(slot).unwrap_or("").to_string();
                Box::new(ffb_model::report::bb2025::report_punt_direction::ReportPuntDirection::new(dir, roll as i32, id, out))
            }
            Rep::PlaceBallDirection { slot, dir } => {
                let d = if dir == 0 { None } else { Some(ffb_model::enums::Direction::for_roll(dir as i32).ok_or_else(|| format!("placedBallDirection: direction {dir}"))?) };
                Box::new(ffb_model::report::mixed::report_place_ball_direction::ReportPlaceBallDirection::new(player_id(map, slot), d))
            }
            Rep::PuntDistance { roll, out } => Box::new(ffb_model::report::bb2025::report_punt_distance::ReportPuntDistance::new(roll as i32, out)),
            Rep::HitAndRun { slot, dir } => {
                let dir =ffb_model::enums::Direction::for_roll(dir as i32).ok_or_else(|| format!("hitAndRun: direction {dir}"))?;
                Box::new(ffb_model::report::mixed::report_hit_and_run::ReportHitAndRun::new(player_id(map, slot), Some(dir)))
            }
            Rep::PickMeUp { slot, roll, ok } => Box::new(ffb_model::report::mixed::report_pick_me_up::ReportPickMeUp::new(player_id(map, slot), roll as i32, ok)),
            Rep::SteadyFootingRoll { slot, ok, roll, re_rolled } => Box::new(
                ffb_model::report::bb2025::report_steady_footing_roll::ReportSteadyFootingRoll::new(player_id(map, slot), ok, roll as i32, 6, re_rolled),
            ),
            Rep::StallerDetected { slot } => Box::new(ffb_model::report::mixed::report_staller_detected::ReportStallerDetected::new(player_id(map, slot))),
            Rep::ThrowAtStallingPlayer { slot, roll, ok } => Box::new(
                ffb_model::report::mixed::report_throw_at_stalling_player::ReportThrowAtStallingPlayer::new(player_id(map, slot), roll as i32, ok),
            ),
            Rep::SwarmingRoll { team, roll } => {
                Box::new(ffb_model::report::bb2025::report_swarming_roll::ReportSwarmingRoll::new(map.teams[team as usize & 1].clone(), roll as i32))
            }
            Rep::BribesRoll { slot, ok, roll } => {
                let id = player_id(map, slot).ok_or("bribesRoll: no player")?;
                Box::new(ffb_model::report::report_bribes_roll::ReportBribesRoll::new(id, ok, roll as i32))
            }
            Rep::Fumblerooskie { slot, used } => Box::new(ffb_model::report::mixed::report_fumblerooskie::ReportFumblerooskie::new(player_id(map, slot), used)),
            Rep::KickTeamMateFumble => Box::new(ffb_model::report::mixed::report_kick_team_mate_fumble::ReportKickTeamMateFumble::new()),
            Rep::BombOutOfBounds => Box::new(ffb_model::report::report_bomb_out_of_bounds::ReportBombOutOfBounds::new()),
            Rep::SkillRoll { id, slot, ok, roll, minimum, re_rolled, other } => {
                use ffb_fast::report::SkillRollId as S;
                use ffb_model::report as r;
                let (p, roll, minimum) = (player_id(map, slot), roll as i32, minimum as i32);
                let defender = if other == ffb_fast::board::NO_SLOT { None } else { player_id(map, other) };
                match id {
                    S::AlwaysHungry => Box::new(r::report_always_hungry_roll::ReportAlwaysHungryRoll::new(p, ok, roll, minimum, re_rolled, vec![])),
                    S::Escape => Box::new(r::report_escape_roll::ReportEscapeRoll::new(p, ok, roll, minimum, re_rolled, vec![])),
                    S::ProjectileVomit => Box::new(r::mixed::report_projectile_vomit::ReportProjectileVomit::new(p, ok, roll, minimum, re_rolled, defender)),
                    S::HypnoticGaze => Box::new(r::mixed::report_hypnotic_gaze_roll::ReportHypnoticGazeRoll::new(p, ok, roll, minimum, re_rolled, defender)),
                    S::Animosity => Box::new(r::report_animosity_roll::ReportAnimosityRoll::new(p, ok, roll, minimum, re_rolled, vec![])),
                    S::Chainsaw => Box::new(r::report_chainsaw_roll::ReportChainsawRoll::new(p, ok, roll, minimum, re_rolled, vec![], defender)),
                    S::Chomp => {
                        let chomper = map.id(slot).unwrap_or("").to_string();
                        let chompee = if other == ffb_fast::board::NO_SLOT { String::new() } else { map.id(other).unwrap_or("").to_string() };
                        Box::new(r::bb2025::report_chomp_roll::ReportChompRoll::new(p, ok, roll, minimum, re_rolled, chomper, chompee))
                    }
                    S::BalefulHex => Box::new(r::mixed::report_baleful_hex_roll::ReportBalefulHexRoll::new(p, ok, roll, minimum, re_rolled, defender)),
                    S::CatchOfTheDay => Box::new(r::mixed::report_catch_of_the_day_roll::ReportCatchOfTheDayRoll::new(p, ok, roll, minimum, re_rolled)),
                    S::LookIntoMyEyes => Box::new(r::mixed::report_look_into_my_eyes_roll::ReportLookIntoMyEyesRoll::new(p, ok, roll, minimum, re_rolled)),
                    S::Saboteur => Box::new(r::bb2025::report_saboteur_roll::ReportSaboteurRoll::new(p, ok, roll, minimum, re_rolled)),
                }
            }
            Rep::PlayerEvent { slot, code, skill } => {
                use ffb_fast::report::player_event as pe;
                let text = pe::TEXTS.get(code as usize).filter(|_| code != 0).ok_or_else(|| format!("playerEvent: code {code}"))?;
                let message = if code == pe::GAINS_SKILL || code == pe::TRAINED {
                    if skill as usize >= ffb_fast::enums::SkillId::COUNT {
                        return Err(format!("playerEvent: skill {skill}"));
                    }
                    let s = ffb_fast::enums::SkillId::from_u8(skill);
                    let e = engine_skill(s).ok_or_else(|| format!("playerEvent: skill {s:?} without an engine skill"))?;
                    if code == pe::GAINS_SKILL {
                        // Wisdom: `"gains " + skill.display_name()`.
                        format!("{text}{}", e.display_name())
                    } else {
                        // Intensive Training: `"gains " + SkillFactory::name_in(rules, skill)`,
                        // else the skill's bb2025 name.
                        let rules = ffb_model::enums::Rules::Bb2025;
                        let name = ffb_model::factory::skill_factory::SkillFactory::name_in(rules, e).unwrap_or_else(|| e.category_and_name_for(rules).1);
                        format!("{text}{name}")
                    }
                } else if code == pe::PRAYER {
                    let p = (skill as usize).checked_sub(1).and_then(|i| ffb_model::inducement::bb2025::prayer::Prayer::VALUES.get(i)).ok_or_else(|| format!("playerEvent: prayer {skill}"))?;
                    p.event_message().to_string()
                } else {
                    text.to_string()
                };
                Box::new(ffb_model::report::mixed::report_player_event::ReportPlayerEvent::new(player_id(map, slot), Some(message)))
            }
            Rep::Event { code } => {
                let text = ffb_fast::report::event::TEXTS.get(code as usize).filter(|_| code != 0).ok_or_else(|| format!("event: code {code}"))?;
                Box::new(ffb_model::report::mixed::report_event::ReportEvent::new(Some(text.to_string())))
            }
            Rep::FanFactor { team, roll, dedicated } => Box::new(ffb_model::report::mixed::report_fan_factor::ReportFanFactor::new(
                roll as i32,
                dedicated as i32,
                Some(map.teams[team as usize & 1].clone()),
            )),
            Rep::FreePettyCash { team, gold } => Box::new(ffb_model::report::mixed::report_free_petty_cash::ReportFreePettyCash::new(
                Some(map.teams[team as usize & 1].clone()),
                gold,
            )),
            Rep::PrayerAmount { tv_home, tv_away, amount, home } => Box::new(
                ffb_model::report::mixed::report_prayer_amount::ReportPrayerAmount::new(tv_home, tv_away, amount as i32, home),
            ),
            Rep::PrayerRoll { roll, home } => {
                // `teamName` ([`MODEL_VIEW_NEEDS`]): the team's name is roster data the records do
                // not hold; a placeholder, compared by [`model_view_need`].
                let report = ffb_model::report::bb2025::report_prayer_roll::ReportPrayerRoll::new(String::new(), roll as i32, home);
                let mut json = report.to_json();
                if let Some(v) = json.as_mut() {
                    v["teamName"] = serde_json::json!({ MODEL_VIEW_KEY: "teamName" });
                }
                out.push((report.get_id().get_name().to_string(), json));
                continue;
            }
            Rep::PrayerWasted { roll, blessing, slot } => {
                use ffb_model::inducement::bb2025::prayer::Prayer;
                let p = if blessing && roll == 8 {
                    Prayer::BLESSING_OF_NUFFLE
                } else {
                    *Prayer::VALUES.get((roll as usize).wrapping_sub(1)).ok_or_else(|| format!("prayerWasted: roll {roll}"))?
                };
                let player = if slot == ffb_fast::board::NO_SLOT { None } else { Some(player_id(map, slot).ok_or("prayerWasted: no player")?) };
                Box::new(ffb_model::report::mixed::report_prayer_wasted::ReportPrayerWasted::new(Some(p.get_name().to_string()), player))
            }
            Rep::PrayersAndInducementsBought { team, inducements, stars, mercs, gold, new_tv } => Box::new(
                ffb_model::report::bb2025::report_prayers_and_inducements_bought::ReportPrayersAndInducementsBought::new(
                    map.teams[team as usize & 1].clone(),
                    inducements as i32,
                    stars as i32,
                    mercs as i32,
                    gold,
                    new_tv,
                ),
            ),
            Rep::MasterChefRoll { team, dice, stolen } => Box::new(ffb_model::report::report_master_chef_roll::ReportMasterChefRoll::new(
                map.teams[team as usize & 1].clone(),
                dice.iter().map(|&d| d as i32).collect(),
                stolen as i32,
            )),
            Rep::RiotousRookies { team, d1, d2 } => Box::new(ffb_model::report::report_riotous_rookies::ReportRiotousRookies::new(
                vec![d1 as i32, d2 as i32],
                d1 as i32 + d2 as i32 + 1,
                map.teams[team as usize & 1].clone(),
            )),
            Rep::PenaltyShootout { roll_home, roll_away, home, away } => {
                let won = if roll_away > roll_home { Some(false) } else if roll_away < roll_home { Some(true) } else { None };
                let round = (home + away) as i32 + if won.is_some() { 0 } else { 1 };
                let ordinal = match round {
                    1 => "1st".to_string(),
                    2 => "2nd".to_string(),
                    3 => "3rd".to_string(),
                    n => format!("{n}th"),
                };
                let winner = (won.is_some() && home + away == 5).then(|| map.teams[(away > home) as usize].clone());
                Box::new(ffb_model::report::mixed::report_penalty_shootout::ReportPenaltyShootout::new(
                    roll_home as i32,
                    home as i32,
                    roll_away as i32,
                    away as i32,
                    won,
                    Some(ordinal),
                    winner,
                ))
            }
            Rep::Winnings { score, attendance, stalled } => {
                // bb2025 `StepWinnings` without a concession (refused at entry).
                let att = attendance as f64;
                let w = |t: usize| ((score[t] as f64 + if stalled >> t & 1 == 0 { 1.0 } else { 0.0 } + att / 2.0) * 10_000.0) as i32;
                Box::new(ffb_model::report::mixed::report_winnings::ReportWinnings::new(w(0), w(1)))
            }
            Rep::DedicatedFans { rolls, winner } => {
                let report = if winner == 0 {
                    ffb_model::report::mixed::report_dedicated_fans::ReportDedicatedFans::new(0, 0, 0, 0, None, false)
                } else {
                    ffb_model::report::mixed::report_dedicated_fans::ReportDedicatedFans::new(rolls[0] as i32, 0, rolls[1] as i32, 0, None, false)
                };
                let mut json = report.to_json();
                if winner != 0 {
                    // `dedicatedFans` ([`MODEL_VIEW_NEEDS`]): the modifiers compare the rolls with
                    // the teams' dedicated fans, roster data the records do not hold.
                    if let Some(v) = json.as_mut() {
                        v["dedicatedFansModifierHome"] = serde_json::json!({ MODEL_VIEW_KEY: "dedicatedFans" });
                        v["dedicatedFansModifierAway"] = serde_json::json!({ MODEL_VIEW_KEY: "dedicatedFans" });
                    }
                }
                out.push((report.get_id().get_name().to_string(), json));
                continue;
            }
            Rep::KickoffActivationsCount { amount, available, limit } => Box::new(
                ffb_model::report::mixed::report_kickoff_sequence_activations_count::ReportKickoffSequenceActivationsCount::new(
                    amount as i32,
                    available as i32,
                    limit as i32,
                ),
            ),
            Rep::KickoffActivationsExhausted { limit_reached } => Box::new(
                ffb_model::report::mixed::report_kickoff_sequence_activations_exhausted::ReportKickoffSequenceActivationsExhausted::new(limit_reached),
            ),
            Rep::BiasedRef { spotted, roll } => Box::new(ffb_model::report::mixed::report_biased_ref::ReportBiasedRef::new(spotted, roll as i32)),
            Rep::Inducement { team, kind, value } => {
                let name = ffb_fast::state::ity::NAMES.get(kind as usize).ok_or_else(|| format!("inducement: type {kind}"))?;
                Box::new(ffb_model::report::report_inducement::ReportInducement::new(map.teams[team as usize & 1].clone(), name.to_string(), value as i32))
            }
            Rep::BretonnianPastriesRoll { slot, roll } => Box::new(
                ffb_model::report::bb2025::report_bretonnian_pastries_roll::ReportBretonnianPastriesRoll::new(
                    Some(map.teams[!ffb_fast::board::is_home_slot(slot) as usize].clone()),
                    player_id(map, slot),
                    roll as i32,
                    roll >= 2,
                ),
            ),
            Rep::WeatherMageRoll { d1, d2 } => Box::new(ffb_model::report::mixed::report_weather_mage_roll::ReportWeatherMageRoll::new(vec![d1 as i32, d2 as i32])),
            Rep::WeatherMageResult { modifier, new, effect, old } => {
                use ffb_model::report::mixed::report_weather_mage_result::{ReportWeatherMageResult, WeatherMageEffect};
                // A fast `Weather` index as the engine's weather (by its roll).
                let weather = |w: u8| -> Result<String, String> {
                    let roll = match w {
                        0 => 2,
                        1 => 3,
                        2 => 7,
                        3 => 11,
                        4 => 12,
                        _ => return Err(format!("weatherMageResult: weather {w}")),
                    };
                    Ok(ffb_model::enums::Weather::for_roll(roll).name().to_string())
                };
                let effect = match effect {
                    0 => WeatherMageEffect::CHANGED,
                    1 => WeatherMageEffect::NO_CHANGE,
                    _ => WeatherMageEffect::NO_CHOICE,
                };
                Box::new(ReportWeatherMageResult::new(modifier as i32, Some(weather(new)?), Some(effect), Some(weather(old)?)))
            }
            Rep::WizardUse { team, spell } => {
                let name = (spell as usize).checked_sub(1).and_then(|i| ffb_fast::seqs::special_effect_key::NAMES.get(i)).ok_or_else(|| format!("wizardUse: spell {spell}"))?;
                let effect = ffb_model::model::special_effect::SpecialEffect::for_name(name).ok_or_else(|| format!("wizardUse: spell {name}"))?;
                Box::new(ffb_model::report::report_wizard_use::ReportWizardUse::new(map.teams[team as usize & 1].clone(), effect))
            }
            Rep::DoubleHiredStarPlayer | Rep::DoubleHiredStaff => {
                // `hireName` ([`MODEL_VIEW_NEEDS`]): the hired player's name is roster data the
                // records do not hold; a placeholder, compared by [`model_view_need`].
                let (report, field): (Box<dyn IReport>, &str) = if *r == Rep::DoubleHiredStaff {
                    (Box::new(ffb_model::report::mixed::report_double_hired_staff::ReportDoubleHiredStaff::new(Some(String::new()))), "name")
                } else {
                    (Box::new(ffb_model::report::report_double_hired_star_player::ReportDoubleHiredStarPlayer::new(String::new())), "starPlayerName")
                };
                let mut json = report.to_json();
                if let Some(v) = json.as_mut() {
                    v[field] = serde_json::json!({ MODEL_VIEW_KEY: "hireName" });
                }
                out.push((report.get_id().get_name().to_string(), json));
                continue;
            }
        };
        out.push((report.get_id().get_name().to_string(), report.to_json()));
    }
    if !kos.is_empty() || !heats.is_empty() {
        return Err("turnEnd: items without their report".into());
    }
    if !bans.is_empty() || !invaded.is_empty() {
        return Err("secretWeaponBan / kickoffPitchInvasion: items without their report".into());
    }
    // (Dice items left over are the choices of a multiple block that run in a later apply.)
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// The comparison and its tally.

static ON: AtomicBool = AtomicBool::new(false);

/// Turns the comparison on (`fast-bench --diff --reports`), before any game.
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

#[inline]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

static PREGAME_ON: AtomicBool = AtomicBool::new(false);

/// The window name of the pregame comparison (`compare_at`).
const PREGAME: &str = "pregame";

/// (`fast-bench --diff --reports --pregame-reports`) Turns the pregame window on, before any
/// game: per job, [`compare_pregame`].
pub fn enable_pregame() {
    PREGAME_ON.store(true, Ordering::Relaxed);
}

#[inline]
pub fn pregame_on() -> bool {
    PREGAME_ON.load(Ordering::Relaxed)
}

/// (F17.1) The pregame window of a job: the reports the engine makes from the game's creation to
/// its first decision (`GameState::new_full_pregame`: the bb2025 start sequence, InitStartGame,
/// Spectators, Weather, PettyCash, BuyInducements and what it runs before a dialog), which the
/// in-game comparison never sees (it enters the fast core at the first decision), against the
/// records of the fast core's own start of the same job (`ffb_fast_start::start_in_with` on
/// recording dice). The engine's side is always the live engine's start of the job (built here,
/// whatever `--cache` does: a recording keeps no interval before the first decision, so the
/// window never depends on one). The recording start must end where the plain start
/// (`start_in`, the search's dice) does: position, machine, dice. A job whose start the fast core
/// refuses, or whose recording start differs, is counted as refused with its reason, and any
/// refusal fails the run (`REPORTFAIL`): never a window silently not compared.
pub fn compare_pregame(seed: u64, spec: &crate::jobs::GameSpec) {
    let refuse = |why: String| {
        let key: String = why.chars().filter(|c| !c.is_ascii_digit()).take(160).collect();
        with_tally(|t| {
            t.pregame[2] += 1;
            *t.pregame_refusals.entry(key).or_default() += 1;
            if t.examples.len() < EXAMPLES {
                t.examples.push(format!("seed {seed} {PREGAME}: refused: {why}"));
            }
        });
    };
    let g = crate::jobs::new_oracle_game_with(seed, spec, &[]);
    let engine = live_reports_since(&g, 0);
    let map = match SlotMap::of(&g.game) {
        Ok(m) => m,
        Err(e) => return refuse(format!("no slot map: {e}")),
    };
    let (home, away, options) = match crate::start_run::pregame_inputs(spec) {
        Ok(x) => x,
        Err(e) => return refuse(format!("the job's teams: {e}")),
    };
    let pairs: Vec<(&str, &str)> = options.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut fx = Box::new(Fx::new());
    let recorded = ffb_fast_start::start_in_with(&home, &away, &pairs, Rec::new(SeededDice::new(seed)), &mut fx);
    let plain = ffb_fast_start::start_in(&home, &away, &pairs, seed, &mut fx);
    let ((rm, rctx, _), p) = match (recorded, plain) {
        (Ok(r), Ok(p)) => (r, p),
        (Err(e), _) | (_, Err(e)) => return refuse(format!("the fast start: {e}")),
    };
    let differs = if !ffb_fast::fastpath::same_position(&p.ctx.pos, &rctx.pos) {
        Some("position")
    } else if !ffb_fast::fastpath::same_machine(&p.m, &rm) {
        Some("machine")
    } else if p.ctx.dice != rctx.dice.d {
        Some("dice")
    } else {
        None
    };
    if let Some(what) = differs {
        with_tally(|t| t.copy_differs += 1);
        return refuse(format!("the recording start differs from the plain start: {what}"));
    }
    let _ = compare_at(seed, PREGAME, &rctx.dice.recs, &engine, &map, &mut StripState::default);
    // (F17.2 W2) The host carry of the fast start (from the empty carry: the pregame's records,
    // the team values of StepPettyCash) against the engine's game at its first decision.
    crate::host::carry::compare(seed, 0, &rctx.dice.carry.host, &g.game, &map);
}

#[derive(Default)]
struct Tally {
    /// Decisions whose apply the fast core played natively and whose reports were compared.
    decisions: u64,
    /// Decisions whose ported reports were all equal.
    equal: u64,
    /// Per ported kind: reports compared equal, decisions whose first difference was of it.
    ported: BTreeMap<String, [u64; 2]>,
    /// The engine's reports of kinds not ported, at the compared decisions.
    todo: BTreeMap<String, u64>,
    /// The fast core's records of kinds not in `PORTED` (a kind being ported).
    partial: BTreeMap<String, u64>,
    /// Recording copies that did not end where the fast game did.
    copy_differs: u64,
    /// Decisions whose records did not rebuild as the engine's reports.
    rebuild_failures: u64,
    /// Per injury type of [`PORTED_INJURY`]: the `injury` reports compared equal.
    injury_types: BTreeMap<String, u64>,
    /// Per injury type and modifier name of the equal `injury` reports (armour and injury
    /// modifiers): which modifier branches the runs reached.
    injury_mods: BTreeMap<String, u64>,
    /// Per need of [`MODEL_VIEW_NEEDS`]: the reports equal but for that data.
    model_view: BTreeMap<&'static str, u64>,
    /// Per kind: the reports equal but for model-view data (`REPORTKIND .. modelview=`).
    model_view_kinds: BTreeMap<String, u64>,
    /// Per message of the equal `event` reports: which of the event sites the runs reached.
    events: BTreeMap<String, u64>,
    /// (`--pregame-reports`) The pregame windows: compared, equal, refused (no comparison).
    pregame: [u64; 3],
    /// Per kind of the pregame windows: the engine's reports, the equal ones, the equal ones but
    /// for model-view data.
    pregame_kinds: BTreeMap<String, [u64; 3]>,
    /// Why a pregame window was not compared, with its count.
    pregame_refusals: BTreeMap<String, u64>,
    /// (m39d) Per kind: the reports of [`HASH_ORDER_PAIR`] accepted (`hashorder=`).
    hash_order: BTreeMap<String, u64>,
    /// (m39d) The decisions whose only difference was [`HASH_ORDER_PAIR`] (`REPORTHASHORDER`).
    hash_order_decisions: u64,
    /// (m39d) Per kind: the fast reports of [`hash_order_absent`] the engine did not write.
    hash_order_absent: BTreeMap<String, u64>,
    /// (m39d) The decisions whose only difference was that missing event.
    hash_order_absent_decisions: u64,
    examples: Vec<String>,
}

static TALLY: Mutex<Option<Tally>> = Mutex::new(None);

fn with_tally(f: impl FnOnce(&mut Tally)) {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    f(t.get_or_insert_with(Tally::default));
}

const EXAMPLES: usize = 40;

/// The recording copy of an apply did not end where the fast game did.
pub(crate) fn note_copy_difference(seed: u64, d: usize, what: &str) {
    with_tally(|t| {
        t.copy_differs += 1;
        if t.examples.len() < EXAMPLES {
            t.examples.push(format!("seed {seed} decision {d}: the recording copy differs: {what}"));
        }
    });
}

/// The carried data (`docs/fast/state_gaps.tsv`, rendered in `REPORT_LEDGER.md`): data a report
/// needs that `Position` does not keep from the apply that knows it to the apply that reports
/// it, carried by the recorder ([`RecCarry`]). Save/resume and the replacement's model view must
/// keep it.
pub const STATE_GAPS: &[&str] = &["koBonusSplit", "blockChoiceDice", "injuryContexts", "missedPassRolls", "inducementsBought", "stalledTeams", "oldProDice", "chompOrder"];

/// Data reports need that the replacement's model view holds (roster data, fixed per game) and
/// the records do not: F17.2. A report equal to the engine's but for such data is counted under
/// its name (`REPORTMODELVIEW`), apart from the equal ones; anything else that does not rebuild or
/// differs is a fault (`REPORTFAIL`). Listed in `docs/fast/REPORT_LEDGER.md`
/// (`docs/fast/model_view_needs.tsv`).
pub const MODEL_VIEW_NEEDS: &[&str] = &["unzapPlayers", "customKeywordSpelling", "coachName", "raisePositionName", "teamName", "hireName", "dedicatedFans"];

/// The key of a model-view placeholder in a rebuilt report.
const MODEL_VIEW_KEY: &str = "modelViewNeed";

/// `unzapPlayers`: the engine's `turnEnd` writes each unzapped player whole (`unzapArray`);
/// the fast report holds a placeholder per player. The need, when the two are equal but for
/// those entries (as many, every placeholder in place of a player object).
///
/// `customKeywordSpelling`: a custom keyword (`Keyword::CUSTOM`) is held by its key (trimmed,
/// lower case: `SlotMap::customs`); the spelling the engine's `gettingEvenRoll` writes is the
/// roster's. The need, when the two are equal but for a keyword whose key is the fast one.
///
/// `coachName`: the engine's `coinThrow` names the playing team's coach (`Team::coach`, roster
/// data); the fast report holds a placeholder. The need, when the two are equal but for it.
///
/// `raisePositionName`: the engine's `raiseDead` names the raised player's roster position
/// (`positionName`, roster data); the fast report holds a placeholder. The need, when the two
/// are equal but for it.
fn model_view_need(e: &EngineReport, f: &EngineReport) -> Option<&'static str> {
    if e.0 == "raiseDead" && f.0 == "raiseDead" {
        let (Some(ev), Some(fv)) = (e.1.as_ref(), f.1.as_ref()) else { return None };
        if fv["positionName"][MODEL_VIEW_KEY] != "raisePositionName" || !ev["positionName"].is_string() {
            return None;
        }
        let mut fixed = fv.clone();
        fixed["positionName"] = ev["positionName"].clone();
        return (*ev == fixed).then_some("raisePositionName");
    }
    if e.0 == "coinThrow" && f.0 == "coinThrow" {
        let (Some(ev), Some(fv)) = (e.1.as_ref(), f.1.as_ref()) else { return None };
        if fv["coach"][MODEL_VIEW_KEY] != "coachName" || !ev["coach"].is_string() {
            return None;
        }
        let mut fixed = fv.clone();
        fixed["coach"] = ev["coach"].clone();
        return (*ev == fixed).then_some("coachName");
    }
    if e.0 == "gettingEvenRoll" && f.0 == "gettingEvenRoll" {
        let (Some(ev), Some(fv)) = (e.1.as_ref(), f.1.as_ref()) else { return None };
        let (Some(ek), Some(fk)) = (ev["keyword"].as_str(), fv["keyword"].as_str()) else { return None };
        if ek == fk || ek.trim().to_lowercase() != fk {
            return None;
        }
        let mut fixed = fv.clone();
        fixed["keyword"] = Value::String(ek.to_string());
        return (*ev == fixed).then_some("customKeywordSpelling");
    }
    // (F17.1) The pregame and postgame needs: top-level fields of a placeholder each (the
    // engine's value present), equal once the engine's values stand in them.
    if e.0 == f.0 && e.0 != "turnEnd" {
        let (Some(ev), Some(fv)) = (e.1.as_ref(), f.1.as_ref()) else { return None };
        let (Some(eo), Some(fo)) = (ev.as_object(), fv.as_object()) else { return None };
        let mut need = None;
        let mut fixed = fv.clone();
        for (k, v) in fo {
            let Some(n) = v.get(MODEL_VIEW_KEY).and_then(|n| n.as_str()) else { continue };
            let n = MODEL_VIEW_NEEDS.iter().copied().find(|x| *x == n)?;
            fixed[k.as_str()] = eo.get(k)?.clone();
            need = Some(n);
        }
        return need.filter(|_| *ev == fixed);
    }
    if e.0 != "turnEnd" || f.0 != "turnEnd" {
        return None;
    }
    let (Some(ev), Some(fv)) = (e.1.as_ref(), f.1.as_ref()) else { return None };
    let (Some(ea), Some(fa)) = (ev["unzapArray"].as_array(), fv["unzapArray"].as_array()) else { return None };
    let placeholders = fa.iter().all(|x| x[MODEL_VIEW_KEY] == "unzapPlayers");
    if ea.is_empty() || ea.len() != fa.len() || !placeholders || ea.iter().any(|x| !x.is_object()) {
        return None;
    }
    let strip = |v: &Value| {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("unzapArray");
        }
        v
    };
    (strip(ev) == strip(fv)).then_some("unzapPlayers")
}

/// The kind a report is compared or counted under: its id; an `injury` report of a type not in
/// [`PORTED_INJURY`] `injury:<type>` (a kind still to do).
fn sub_kind(r: &EngineReport) -> String {
    if r.0 == "injury" {
        let ty = r.1.as_ref().and_then(|v| v["injuryType"].as_str()).unwrap_or("?");
        if !PORTED_INJURY.contains(&ty) {
            return format!("injury:{ty}");
        }
    }
    r.0.clone()
}

/// Compares the fast records of one apply with the engine's reports of it. `Err`: the first
/// difference (also tallied). No hash-order tolerance ([`compare_with_state`]).
pub(crate) fn compare(seed: u64, d: usize, recs: &[Rep], engine: &[EngineReport], map: &SlotMap) -> Result<(), String> {
    compare_at(seed, &format!("decision {d}"), recs, engine, map, &mut StripState::default)
}

/// [`compare`], with the state predicate of the one hash-order tolerance ([`hash_order_pair`],
/// [`hash_order_absent`]): `strip_state` gives the [`StripState`] of the position the hooks saw,
/// BEFORE the apply (the runner reads it from the engine's game when the engine is live, else
/// from the fast position, equal to the engine's at the last compared decision). It is asked only
/// when the reports differ in exactly one of the two shapes.
pub(crate) fn compare_with_state(seed: u64, d: usize, recs: &[Rep], engine: &[EngineReport], map: &SlotMap, strip_state: &mut dyn FnMut() -> StripState) -> Result<(), String> {
    compare_at(seed, &format!("decision {d}"), recs, engine, map, strip_state)
}

/// (m39d) The one report the engine writes in process-random order, and the only tolerance of
/// the comparison. A block on a ball carrier who is both rooted (Take Root) and chomped
/// (Monstrous Mouth): both skills' pushback hooks have the same priority, the engine runs them in
/// the iteration order of its `SkillRegistry` (a std `HashMap`, `skill_behaviour/registry.rs:45`,
/// `:67`), which changes from process to process, and the first one writes its strip-ball event
/// and stops the push; the fast core has one fixed order (`pushback.rs`: chomped). So the engine's
/// "rooted" text against the fast "chomped" text is accepted when (1) the two reports are exactly
/// these texts, (2) the state shows the ball carrier both rooted and chomped (from the state,
/// never from the text) and (3) every other ported report of the apply is equal. Counted as
/// `REPORTHASHORDER` (and `hashorder=` on the `event` kind), never as equal. m38 certificate,
/// section 4, observation 8.
pub(crate) const HASH_ORDER_PAIR: (&str, &str) = (
    "Strip ball is prevented as the player is rooted.",
    "Strip ball is prevented as the player is chomped.",
);

/// An `event` report with exactly the message `m`.
fn event_exactly(r: &EngineReport, m: &str) -> bool {
    r.0 == "event" && r.1.as_ref() == Some(&serde_json::json!({ "message": m, "reportId": "event" }))
}

/// The index of the one report pair of [`HASH_ORDER_PAIR`] when it is the only difference of the
/// apply: as many reports on both sides, every other one equal, and the pair exactly the engine's
/// "rooted" event against the fast "chomped" event.
fn hash_order_pair(engine: &[&EngineReport], fast: &[&EngineReport]) -> Option<usize> {
    if engine.len() != fast.len() {
        return None;
    }
    let mut diff = engine.iter().zip(fast).enumerate().filter(|(_, (e, f))| e != f);
    let (i, (e, f)) = diff.next()?;
    if diff.next().is_some() {
        return None;
    }
    (event_exactly(e, HASH_ORDER_PAIR.0) && event_exactly(f, HASH_ORDER_PAIR.1)).then_some(i)
}

/// (m39d) The second shape of the same cause, [`HASH_ORDER_PAIR`] with the ball moving: Take Root
/// writes its event only for a ball that is not moving (`take_root_behaviour.rs:84-87`), Monstrous
/// Mouth for any ball on the square (`monstrous_mouth_behaviour.rs:71-73`). When Take Root runs
/// first on a moving ball the engine writes no strip-ball event and the fast core (chomped first)
/// writes its one "chomped" event. Accepted, counted apart (`hash_order_absent`), when the engine
/// wrote no strip-ball-prevented event at all, the fast side has exactly one "chomped" event more
/// and is otherwise equal report by report, and the state shows the ball moving on a player
/// both rooted and chomped. The index of that fast report.
fn hash_order_absent(engine: &[&EngineReport], fast: &[&EngineReport]) -> Option<usize> {
    if fast.len() != engine.len() + 1 {
        return None;
    }
    let strip = |r: &EngineReport| r.0 == "event" && r.1.as_ref().and_then(|v| v["message"].as_str()).is_some_and(|m| m.starts_with("Strip ball is prevented"));
    if engine.iter().any(|r| strip(r)) {
        return None;
    }
    let mut chomped = fast.iter().enumerate().filter(|(_, f)| event_exactly(f, HASH_ORDER_PAIR.1));
    let (i, _) = chomped.next()?;
    if chomped.next().is_some() {
        return None;
    }
    let rest: Vec<&&EngineReport> = fast.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f).collect();
    (rest.len() == engine.len() && rest.iter().zip(engine).all(|(f, e)| **f == *e)).then_some(i)
}

/// The state conditions of the two hash-order shapes: `still`, the ball lies still on a player
/// both rooted and chomped ([`hash_order_pair`]); `moving`, the ball is moving on the square of a
/// player both rooted and chomped ([`hash_order_absent`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StripState {
    pub still: bool,
    pub moving: bool,
}

/// [`StripState`] on the engine's game.
pub(crate) fn strip_state_engine(g: &ffb_engine::step::GameState) -> StripState {
    let fm = &g.game.field_model;
    let Some(c) = fm.ball_coordinate else { return StripState::default() };
    let both = fm.player_at(c).and_then(|id| fm.player_state(id)).is_some_and(|s| s.is_rooted() && s.is_chomped());
    StripState { still: both && !fm.ball_moving, moving: both && fm.ball_moving }
}

/// [`StripState`] on a fast position.
pub(crate) fn strip_state_fast(pos: &ffb_fast::state::Position) -> StripState {
    if pos.g.ball.is_none() {
        return StripState::default();
    }
    let s = pos.board.player_at(pos.g.ball);
    let both = s != ffb_fast::board::NO_SLOT && pos.board.state(s).is_some_and(|st| st.is_rooted() && st.is_chomped());
    StripState { still: both && !pos.g.ball_moving, moving: both && pos.g.ball_moving }
}

/// [`compare`] of the reports of a window named `at` (`"decision D"`, `"pregame"`).
fn compare_at(seed: u64, at: &str, recs: &[Rep], engine: &[EngineReport], map: &SlotMap, strip_state: &mut dyn FnMut() -> StripState) -> Result<(), String> {
    let fast = engine_json(recs, map);
    let is_ported = |r: &EngineReport| PORTED.contains(&sub_kind(r).as_str());
    let engine_p: Vec<&EngineReport> = engine.iter().filter(|r| is_ported(r)).collect();
    let mut verdict = Ok(());
    let pregame = at == PREGAME;
    // The two hash-order shapes, decided before the tally is locked (the state predicate may read
    // the engine); never in the pregame window. `tolerated`: the index of the pair; `absent`: the
    // index of the fast report the engine did not write.
    let (shape_pair, shape_absent) = match (&fast, pregame) {
        (Ok(f), false) => {
            let fp: Vec<&EngineReport> = f.iter().filter(|r| is_ported(r)).collect();
            (hash_order_pair(&engine_p, &fp), hash_order_absent(&engine_p, &fp))
        }
        _ => (None, None),
    };
    let state = if shape_pair.is_some() || shape_absent.is_some() { strip_state() } else { StripState::default() };
    let tolerated = shape_pair.filter(|_| state.still);
    let absent = shape_absent.filter(|_| state.moving);
    with_tally(|t| {
        if pregame {
            t.pregame[0] += 1;
            for r in engine {
                t.pregame_kinds.entry(sub_kind(r)).or_default()[0] += 1;
            }
        } else {
            t.decisions += 1;
        }
        for r in engine.iter().filter(|r| !is_ported(r)) {
            *t.todo.entry(sub_kind(r)).or_default() += 1;
        }
        let fast = match fast {
            Ok(f) => f,
            Err(e) => {
                t.rebuild_failures += 1;
                verdict = Err(format!("a record does not rebuild: {e}"));
                return;
            }
        };
        for r in fast.iter().filter(|r| !is_ported(r)) {
            *t.partial.entry(sub_kind(r)).or_default() += 1;
        }
        let mut fast_p: Vec<&EngineReport> = fast.iter().filter(|r| is_ported(r)).collect();
        let mut hashed = false;
        // The second shape: the fast report the engine did not write goes, counted apart; the
        // rest is compared as usual (and is equal: `hash_order_absent`).
        if let Some(i) = absent {
            let r = fast_p.remove(i);
            *t.hash_order_absent.entry(r.0.clone()).or_default() += 1;
            hashed = true;
        }
        let n = engine_p.len().max(fast_p.len());
        let mut needs = false;
        for i in 0..n {
            match (engine_p.get(i), fast_p.get(i)) {
                (Some(e), Some(_)) if tolerated == Some(i) => {
                    *t.hash_order.entry(e.0.clone()).or_default() += 1;
                    hashed = true;
                }
                (Some(e), Some(f)) if e == f => {
                    t.ported.entry(e.0.clone()).or_default()[0] += 1;
                    if pregame {
                        t.pregame_kinds.entry(e.0.clone()).or_default()[1] += 1;
                    }
                    if e.0 == "event" {
                        let m = e.1.as_ref().and_then(|v| v["message"].as_str()).unwrap_or("?");
                        *t.events.entry(m.to_string()).or_default() += 1;
                    }
                    if e.0 == "injury" {
                        let ty = e.1.as_ref().and_then(|v| v["injuryType"].as_str()).unwrap_or("?");
                        *t.injury_types.entry(ty.to_string()).or_default() += 1;
                        for list in ["armorModifiers", "injuryModifiers"] {
                            let names = e.1.as_ref().and_then(|v| v[list].as_array().cloned()).unwrap_or_default();
                            for m in names.iter().filter_map(|m| m.as_str()) {
                                *t.injury_mods.entry(format!("{ty}\t{m}")).or_default() += 1;
                            }
                        }
                    }
                }
                (Some(e), Some(f)) if model_view_need(e, f).is_some() => {
                    *t.model_view.entry(model_view_need(e, f).unwrap_or_default()).or_default() += 1;
                    *t.model_view_kinds.entry(e.0.clone()).or_default() += 1;
                    if pregame {
                        t.pregame_kinds.entry(e.0.clone()).or_default()[2] += 1;
                    }
                    needs = true;
                }
                (e, f) => {
                    let k = e.or(f).map(|x| x.0.clone()).unwrap_or_default();
                    t.ported.entry(k).or_default()[1] += 1;
                    let show = |x: Option<&&EngineReport>| match x {
                        Some((k, Some(v))) => format!("{k} {v}"),
                        Some((k, None)) => format!("{k} (no JSON)"),
                        None => "none".into(),
                    };
                    verdict = Err(format!("report {i}: engine {} fast {}", show(e), show(f)));
                    return;
                }
            }
        }
        if pregame {
            t.pregame[1] += 1;
        } else if hashed {
            if absent.is_some() {
                t.hash_order_absent_decisions += 1;
            } else {
                t.hash_order_decisions += 1;
            }
        } else if !needs {
            t.equal += 1;
        }
    });
    if let Err(e) = &verdict {
        if std::env::var_os("FFB_FAST_REPORT_RECS").is_some() {
            eprintln!("REPORTRECS seed {seed} {at}: {recs:?}");
        }
        with_tally(|t| {
            if t.examples.len() < EXAMPLES {
                t.examples.push(format!("seed {seed} {at}: {e}"));
            }
        });
    }
    verdict
}

/// The comparison's lines: a `REPORTS` total, a `REPORTKIND` line per ported kind, a
/// `REPORTTODO` line per kind the engine made and the fast core does not report yet, and the
/// first differences.
pub fn report() -> String {
    use std::fmt::Write as _;
    let t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let empty = Tally::default();
    let t = t.as_ref().unwrap_or(&empty);
    let differences: u64 = t.ported.values().map(|v| v[1]).sum();
    let mut s = String::new();
    writeln!(
        s,
        "REPORTS decisions={} equal={} differences={} rebuild_failures={} copy_differs={} ported_kinds={} todo_kinds={} hash_order={} hash_order_absent={}",
        t.decisions,
        t.equal,
        differences,
        t.rebuild_failures,
        t.copy_differs,
        PORTED.len(),
        t.todo.len(),
        t.hash_order_decisions,
        t.hash_order_absent_decisions
    )
    .unwrap();
    writeln!(
        s,
        "REPORTHASHORDER decisions={} absent_decisions={} pair=rooted/chomped strip-ball event, absent=no engine event / fast chomped (ball moving)",
        t.hash_order_decisions, t.hash_order_absent_decisions
    )
    .unwrap();
    for k in PORTED {
        let v = t.ported.get(*k).copied().unwrap_or_default();
        let mv = t.model_view_kinds.get(*k).copied().unwrap_or_default();
        let ho = t.hash_order.get(*k).copied().unwrap_or_default();
        let ha = t.hash_order_absent.get(*k).copied().unwrap_or_default();
        writeln!(s, "REPORTKIND {k} equal={} differences={} modelview={mv} hashorder={ho} hashorderabsent={ha}", v[0], v[1]).unwrap();
    }
    for ty in PORTED_INJURY {
        writeln!(s, "REPORTINJURY {ty} equal={}", t.injury_types.get(*ty).copied().unwrap_or_default()).unwrap();
    }
    for (k, n) in &t.injury_mods {
        writeln!(s, "REPORTINJURYMOD {k}\tequal={n}").unwrap();
    }
    for k in MODEL_VIEW_NEEDS {
        writeln!(s, "REPORTMODELVIEW {k} reports={}", t.model_view.get(k).copied().unwrap_or_default()).unwrap();
    }
    for text in &ffb_fast::report::event::TEXTS[1..] {
        writeln!(s, "REPORTEVENT {text}\tequal={}", t.events.get(*text).copied().unwrap_or_default()).unwrap();
    }
    // (`--pregame-reports`) The pregame windows: a refused window, or a run that compared none,
    // fails the run.
    let pregame_fail = pregame_on() && (t.pregame[2] > 0 || t.pregame[0] == 0);
    if pregame_on() {
        writeln!(s, "REPORTPREGAME windows={} equal={} refused={}", t.pregame[0], t.pregame[1], t.pregame[2]).unwrap();
        for (k, v) in &t.pregame_kinds {
            let ported = PORTED.contains(&k.as_str());
            writeln!(s, "REPORTPREGAMEKIND {k} engine={} equal={} modelview={} {}", v[0], v[1], v[2], if ported { "ported" } else { "todo" }).unwrap();
        }
        for (why, n) in &t.pregame_refusals {
            writeln!(s, "REPORTPREGAMEREFUSED {n} {why}").unwrap();
        }
    }
    if differences + t.rebuild_failures + t.copy_differs > 0 || pregame_fail {
        let extra = if pregame_on() { format!(" pregame_refused={} pregame_windows={}", t.pregame[2], t.pregame[0]) } else { String::new() };
        writeln!(s, "REPORTFAIL differences={differences} rebuild_failures={} copy_differs={}{extra}", t.rebuild_failures, t.copy_differs).unwrap();
    }
    for (k, n) in &t.partial {
        writeln!(s, "REPORTPARTIAL {k} records={n}").unwrap();
    }
    let mut todo: Vec<(&String, &u64)> = t.todo.iter().collect();
    todo.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (k, n) in todo {
        writeln!(s, "REPORTTODO {k} engine={n}").unwrap();
    }
    for e in &t.examples {
        writeln!(s, "REPORTDIFF {e}").unwrap();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_fast::board::NO_SLOT;
    use ffb_model::report::i_report::IReport;

    /// (F17.2 W2) Every injury type the records name is an engine server type of that name (its
    /// flags feed the host carry's injury fields).
    #[test]
    fn every_recorded_injury_type_is_an_engine_type() {
        let missing: Vec<&str> = INJURY_TYPES.iter().map(|(_, n)| *n).filter(|n| engine_injury_type(n).is_none()).collect();
        assert!(missing.is_empty(), "no engine injury type for {missing:?}");
    }

    fn map() -> SlotMap {
        let mut ids = vec![String::new(); ffb_fast::board::SLOTS];
        ids[0] = "home_01".into();
        ids[40] = "away_01".into();
        SlotMap { ids, teams: ["teamHome".into(), "teamAway".into()], customs: Vec::new(), raise: [Vec::new(), Vec::new()] }
    }

    fn json(r: &dyn IReport) -> EngineReport {
        (r.get_id().get_name().to_string(), r.to_json())
    }

    /// A rush record is the engine's `ReportGoForItRoll` with the named modifiers.
    #[test]
    fn a_rush_record_is_the_engines_report() {
        use ffb_model::report::report_go_for_it_roll::ReportGoForItRoll;
        let rec = Rep::Roll { id: RollId::GoForIt, slot: 0, ok: false, roll: 2, minimum: 3, re_rolled: true, mods: ffb_fast::report::gfi_mod::BLIZZARD };
        let engine = ReportGoForItRoll::new(Some("home_01".into()), false, 2, 3, true, vec!["Blizzard".into()]);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
    }

    /// The dodge and pick-up tables name the counted modifiers as the engine's collections do.
    #[test]
    fn counted_modifiers_take_the_collections_names() {
        use ffb_fast::report::{dodge_mod, pickup_mod};
        let d = 2 << dodge_mod::TZ_SHIFT | 1 << dodge_mod::PT_SHIFT | dodge_mod::DIVING_TACKLE;
        let mut names = mod_names(RollId::Dodge, d).unwrap();
        names.sort();
        assert_eq!(names, ["1 Prehensile Tail", "2 Tacklezones", "Diving Tackle"]);
        let p = 1 << pickup_mod::TZ_SHIFT | pickup_mod::RAIN | pickup_mod::SECURE;
        let mut names = mod_names(RollId::PickUp, p).unwrap();
        names.sort();
        assert_eq!(names, ["1 Tacklezone", "Pouring Rain"]);
        assert!(mod_names(RollId::GoForIt, 1 << 40).is_err());
    }

    /// Turn-end items join their report; items without it are refused.
    #[test]
    fn turn_end_items_join_the_report() {
        let recs = [
            Rep::TurnEndKo { slot: 40, recovered: true, roll: 5, bonus: 0, bugmans: 0 },
            Rep::TurnEnd { scorer: NO_SLOT, fainting: 0, unzapped: 0 },
        ];
        let out = engine_json(&recs, &map()).unwrap();
        assert_eq!(out.len(), 1);
        let v = out[0].1.as_ref().unwrap();
        assert_eq!(v["knockoutRecoveryArray"][0]["playerId"], "away_01");
        assert_eq!(v["knockoutRecoveryArray"][0]["bugmansXXXXXXModifier"], 0);
        assert!(engine_json(&recs[..1], &map()).is_err());
    }

    /// The foul family's records are the engine's reports: foul, referee, the argue rolls (on the
    /// pitch and at the end of the drive), the Bribery and Corruption re-roll added and used.
    #[test]
    fn the_foul_records_are_the_engines_reports() {
        use ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll;
        use ffb_model::report::mixed::report_bribery_and_corruption_re_roll::ReportBriberyAndCorruptionReRoll;
        let recs = [
            Rep::Foul { defender: 40 },
            Rep::Referee { banned: true, under_scrutiny: false },
            Rep::ArgueTheCall { slot: 0, ok: false, coach_banned: true, roll: 1, stays_on_pitch: true, friends: true, biased_refs: 1 },
            Rep::BriberyReRoll { team: 0, used: true },
            Rep::BriberyReRoll { team: 1, used: false },
        ];
        let engine = vec![
            json(&ffb_model::report::report_foul::ReportFoul::new("away_01".into())),
            json(&ffb_model::report::mixed::report_referee::ReportReferee::new(true, false)),
            json(&ReportArgueTheCallRoll::new(Some("home_01".into()), false, true, 1, true, true, 1)),
            json(&ReportBriberyAndCorruptionReRoll::new(Some("teamHome".into()), "USED".into())),
            json(&ReportBriberyAndCorruptionReRoll::new(Some("teamAway".into()), "ADDED".into())),
        ];
        assert_eq!(engine_json(&recs, &map()).unwrap(), engine);
    }

    /// Secret-weapon ban items and pitch-invasion players join their reports; items without
    /// their report are refused.
    #[test]
    fn ban_and_invasion_items_join_their_reports() {
        use ffb_model::report::report_secret_weapon_ban::ReportSecretWeaponBan;
        let recs = [
            Rep::SecretWeaponBanItem { slot: 0, roll: 7, banned: false },
            Rep::SecretWeaponBanItem { slot: 40, roll: 0, banned: true },
            Rep::SecretWeaponBan,
            Rep::PitchInvasionPlayer { slot: 40 },
            Rep::KickoffPitchInvasion { roll_home: 5, roll_away: 2 },
        ];
        let mut ban = ReportSecretWeaponBan::new();
        ban.add("home_01".into(), 7, false);
        ban.add("away_01".into(), 0, true);
        let invasion = ffb_model::report::mixed::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion::new(5, 2, 1, vec!["away_01".into()]);
        assert_eq!(engine_json(&recs, &map()).unwrap(), vec![json(&ban), json(&invasion)]);
        assert!(engine_json(&recs[..1], &map()).is_err());
        assert!(engine_json(&recs[3..4], &map()).is_err());
    }

    /// The kick-off records are the engine's reports.
    #[test]
    fn the_kickoff_records_are_the_engines_reports() {
        use ffb_model::enums::{Direction, KickoffResult, Weather};
        use ffb_model::report::{bb2025, mixed};
        let t = |s: &str| Some(s.to_string());
        let recs = [
            Rep::StartHalf { half: 2 },
            Rep::ReceiveChoice { team: 1, receive: true },
            Rep::KickoffScatter { end_x: 27, end_y: 3, roll: 3, distance: 4 },
            Rep::Event { code: ffb_fast::report::event::KICKOFF_TOUCHBACK },
            Rep::KickoffResult { result: 8, d1: 5, d2: 3 },
            Rep::Weather { d1: 6, d2: 6 },
            Rep::KickoffResult { result: 10, d1: 0, d2: 0 },
            Rep::CheeringFans { roll_home: 1, roll_away: 4, winners: 3, rerolled: 1 },
            Rep::ExtraReRoll { roll_home: 3, roll_away: 3, team: 2 },
            Rep::ExtraReRoll { roll_home: 2, roll_away: 3, team: 1 },
            Rep::BrilliantCoachingLost { team: 0, amount: 1 },
            Rep::BlitzRoll { team: 0, roll: 2, amount: 4 },
            Rep::QuickSnapRoll { team: 1, roll: 3, amount: 6 },
            Rep::SolidDefenceRoll { team: 1, roll: 1, amount: 3 },
            Rep::KickoffDodgySnack { roll_home: 2, roll_away: 2, players: [0, 40] },
            Rep::DodgySnackRoll { slot: 40, roll: 1 },
            Rep::KickoffTimeout { turn: 6, modifier: -1 },
        ];
        let engine = vec![
            json(&ffb_model::report::report_start_half::ReportStartHalf::new(2)),
            json(&ffb_model::report::report_receive_choice::ReportReceiveChoice::new("teamAway".into(), true)),
            json(&ffb_model::report::report_kickoff_scatter::ReportKickoffScatter::new(
                ffb_model::types::FieldCoordinate::new(27, 3),
                Direction::for_roll(3).unwrap(),
                3,
                4,
            )),
            json(&mixed::report_event::ReportEvent::new(t("The ball lands out of bounds -> TOUCHBACK!!"))),
            json(&ffb_model::report::report_kickoff_result::ReportKickoffResult::new(KickoffResult::WeatherChange, vec![5, 3])),
            json(&ffb_model::report::report_weather::ReportWeather::new(Weather::Blizzard, vec![6, 6])),
            json(&ffb_model::report::report_kickoff_result::ReportKickoffResult::new(KickoffResult::Charge, vec![])),
            json(&bb2025::report_cheering_fans::ReportCheeringFans::new(vec!["teamHome".into(), "teamAway".into()], 1, 4, vec!["teamHome".into()])),
            json(&mixed::report_kickoff_extra_re_roll::ReportKickoffExtraReRoll::new(3, 3, None)),
            json(&mixed::report_kickoff_extra_re_roll::ReportKickoffExtraReRoll::new(2, 3, t("teamAway"))),
            json(&mixed::report_brilliant_coaching_re_rolls_lost::ReportBrilliantCoachingReRollsLost::new(t("teamHome"), 1)),
            json(&mixed::report_blitz_roll::ReportBlitzRoll::new(t("teamHome"), 4, 2)),
            json(&mixed::report_quick_snap_roll::ReportQuickSnapRoll::new(t("teamAway"), 3, 6)),
            json(&mixed::report_solid_defence_roll::ReportSolidDefenceRoll::new(t("teamAway"), 1, 3)),
            json(&bb2025::report_kickoff_dodgy_snack::ReportKickoffDodgySnack::new(2, 2, vec!["home_01".into(), "away_01".into()])),
            json(&bb2025::report_dodgy_snack_roll::ReportDodgySnackRoll::new(1, "away_01".into())),
            json(&mixed::report_kickoff_timeout::ReportKickoffTimeout::new(-1, 6)),
        ];
        assert_eq!(engine_json(&recs, &map()).unwrap(), engine);
        assert!(engine_json(&[Rep::Event { code: 0 }], &map()).is_err());
        assert!(engine_json(&[Rep::KickoffResult { result: 13, d1: 6, d2: 6 }], &map()).is_err());
    }

    /// The coin throw, the receive choice and the weather steps record their reports on
    /// recording dice, and only there.
    #[test]
    fn the_start_steps_record_on_recording_dice() {
        use ffb_fast::enums::StepId;
        use ffb_fast::machine::Fx;
        use ffb_fast::rules::{act, Action, Ctx};
        use ffb_fast::stack::Entry;
        use ffb_fast::steps::{coin_choice, receive_choice, weather};
        let mut c = Ctx { pos: ffb_fast::state::Position::blank(), dice: Rec::new(SeededDice::new(5)), path: ffb_fast::geom::Path::EMPTY };
        c.pos.g.home_playing = false;
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::CoinChoice);
        coin_choice::command(&mut c, &mut e, &Action::new(act::COIN_CHOICE, 1, 0), &mut fx);
        let mut e = Entry::new(StepId::ReceiveChoice);
        e.p[receive_choice::CHOOSING_TEAM] = 2;
        receive_choice::command(&mut c, &mut e, &Action::new(act::RECEIVE_CHOICE, 0, 0), &mut fx);
        weather::start(&mut c, &mut Entry::new(StepId::Weather), &mut fx);
        let [Rep::CoinThrow { team: 1, called_heads: true, .. }, Rep::ReceiveChoice { team: 0, receive: false }, Rep::Weather { d1, d2 }] = c.dice.recs[..] else {
            panic!("{:?}", c.dice.recs);
        };
        assert_eq!(weather::for_roll(d1 as i32 + d2 as i32), c.pos.g.weather);
    }

    /// (F17.1) The pregame and end-game steps record on recording dice: the fan factors (home,
    /// then away), the half's inducements (apothecaries at the first half only), the winnings and
    /// the dedicated fans (no rolls on a draw).
    #[test]
    fn the_pregame_and_end_game_steps_record_on_recording_dice() {
        use ffb_fast::enums::StepId;
        use ffb_fast::machine::Fx;
        use ffb_fast::rules::Ctx;
        use ffb_fast::stack::Entry;
        use ffb_fast::state::ity;
        use ffb_fast::steps::{end_game, spectators};
        let ctx = || Ctx { pos: ffb_fast::state::Position::blank(), dice: Rec::new(SeededDice::new(7)), path: ffb_fast::geom::Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        let mut c = ctx();
        let mut e = Entry::new(StepId::Spectators);
        e.p[spectators::DEDICATED_HOME] = 3;
        e.p[spectators::DEDICATED_AWAY] = 1;
        spectators::start(&mut c, &mut e, &mut fx);
        let [Rep::FanFactor { team: 0, roll: rh, dedicated: 3 }, Rep::FanFactor { team: 1, roll: ra, dedicated: 1 }] = c.dice.recs[..] else {
            panic!("{:?}", c.dice.recs);
        };
        assert_eq!((c.pos.g.fan_factor[0] as i32, c.pos.g.fan_factor[1] as i32), (3 + rh as i32, 1 + ra as i32));

        let mut c = ctx();
        c.pos.g.extra_apothecaries = [0, 1];
        c.pos.g.extra_rerolls = [2, 0];
        ffb_fast::steps::end_turn::report_half_inducements(&c.pos, &mut c.dice, true);
        ffb_fast::steps::end_turn::report_half_inducements(&c.pos, &mut c.dice, false);
        let i = |team, kind: usize, value| Rep::Inducement { team, kind: kind as u8, value };
        assert_eq!(
            c.dice.recs,
            vec![i(1, ity::WANDERING_APOTHECARIES, 1), i(0, ity::EXTRA_TEAM_TRAINING, 2), i(0, ity::EXTRA_TEAM_TRAINING, 2)]
        );

        let mut c = ctx();
        c.pos.g.score = [2, 1];
        c.pos.g.fan_factor = [5, 4];
        end_game::winnings::start(&mut c, &mut Entry::new(StepId::Winnings), &mut fx);
        end_game::dedicated_fans::start(&mut c, &mut Entry::new(StepId::DedicatedFans), &mut fx);
        let [Rep::Winnings { score: [2, 1], attendance: 9, stalled: 0 }, Rep::DedicatedFans { rolls: [h, a], winner: 1 }] = c.dice.recs[..] else {
            panic!("{:?}", c.dice.recs);
        };
        assert!((1..=6).contains(&h) && (1..=6).contains(&a));
        let mut c = ctx();
        end_game::dedicated_fans::start(&mut c, &mut Entry::new(StepId::DedicatedFans), &mut fx);
        assert_eq!(c.dice.recs, vec![Rep::DedicatedFans { rolls: [0, 0], winner: 0 }]);
    }

    /// The staller's rock records its roll right after the die (none after turn 6, roll 0), and
    /// the step's "did not stall after all" event comes for a staller who got rid of the ball.
    #[test]
    fn the_stalling_steps_record_on_recording_dice() {
        use ffb_fast::machine::Fx;
        use ffb_fast::report::player_event;
        use ffb_fast::rules::Ctx;
        use ffb_fast::steps::stalling_player;
        let ctx = |turn: u8| {
            let mut c = Ctx { pos: ffb_fast::state::Position::blank(), dice: Rec::new(SeededDice::new(3)), path: ffb_fast::geom::Path::EMPTY };
            c.pos.g.home_playing = true;
            c.pos.turn[0].turn_nr = turn as _;
            c
        };
        let mut c = ctx(7);
        stalling_player::handle_staller(&mut c, 0, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.recs, vec![Rep::ThrowAtStallingPlayer { slot: 0, roll: 0, ok: false }]);
        let mut c = ctx(1);
        stalling_player::handle_staller(&mut c, 0, &mut Box::new(Fx::new()));
        assert!(matches!(c.dice.recs[..], [Rep::ThrowAtStallingPlayer { slot: 0, ok: true, .. }]), "{:?}", c.dice.recs);
        // A staller (the flag) without the ball: the event, no roll.
        let mut c = ctx(1);
        c.pos.g.options |= ffb_fast::state::opt::ENABLE_STALLING_CHECK;
        c.pos.g.stalling = true;
        c.pos.acting.slot = 0;
        c.pos.board.set_coord(0, ffb_fast::geom::Coord::new(5, 5));
        c.pos.board.set_state(0, ffb_fast::pstate::PState(ffb_fast::pstate::MOVING));
        stalling_player::start(&mut c, &mut ffb_fast::stack::Entry::new(ffb_fast::enums::StepId::StallingPlayer), &mut Box::new(Fx::new()));
        assert_eq!(c.dice.recs, vec![Rep::PlayerEvent { slot: 0, code: player_event::DID_NOT_STALL, skill: 0 }]);
    }

    /// The coin throw names the coach, roster data: the placeholder is the `coachName` need, and
    /// a report that differs otherwise is a difference.
    #[test]
    fn the_coin_throw_coach_is_a_model_view_need() {
        use ffb_model::report::report_coin_throw::ReportCoinThrow;
        let fast = engine_json(&[Rep::CoinThrow { heads: true, team: 0, called_heads: false }], &map()).unwrap();
        let same = json(&ReportCoinThrow::new(true, "Coach A".into(), false));
        let other = json(&ReportCoinThrow::new(false, "Coach A".into(), false));
        assert_eq!(model_view_need(&same, &fast[0]), Some("coachName"));
        assert_eq!(model_view_need(&other, &fast[0]), None);
    }

    /// The comparison finds a changed field and a missing report, and passes an equal one; the
    /// engine's kinds that are not ported are only counted.
    #[test]
    fn the_comparison_finds_differences() {
        use ffb_model::report::report_go_for_it_roll::ReportGoForItRoll;
        let rec = Rep::Roll { id: RollId::GoForIt, slot: 0, ok: true, roll: 4, minimum: 2, re_rolled: false, mods: 0 };
        let same = json(&ReportGoForItRoll::new(Some("home_01".into()), true, 4, 2, false, vec![]));
        let other = json(&ReportGoForItRoll::new(Some("home_01".into()), true, 5, 2, false, vec![]));
        // (F17.1 L5: every kind is ported since oldPro; a name not in `PORTED`.)
        let unported = ("notPortedKind".to_string(), None);
        assert!(compare(1, 0, &[rec], &[same.clone(), unported.clone()], &map()).is_ok());
        assert!(compare(1, 1, &[rec], &[other], &map()).is_err());
        assert!(compare(1, 2, &[], &[same], &map()).is_err());
        assert!(compare(1, 3, &[rec], &[unported], &map()).is_err());
    }

    /// (m39d) The one hash-order tolerance (`HASH_ORDER_PAIR`): the engine's "rooted" strip-ball
    /// event against the fast "chomped" one passes only when the state shows the carrier rooted
    /// and chomped and nothing else in the apply differs. Every pair outside that still fails: the
    /// state not showing both, another text, the other direction, a second difference, and the
    /// plain `compare` (no state).
    #[test]
    fn the_hash_order_pair_passes_only_under_its_precondition() {
        use ffb_fast::report::event::{BALL_WOULD_LAND_OUT, KICKOFF_TOUCHBACK, STRIP_BALL_CHOMPED, STRIP_BALL_ROOTED, STRIP_BALL_STANDING_FIRM, TEXTS};
        let ev = |m: &str| ("event".to_string(), Some(serde_json::json!({ "message": m, "reportId": "event" })));
        let chomped = || Rep::Event { code: STRIP_BALL_CHOMPED };
        let rooted = ev(HASH_ORDER_PAIR.0);
        let still = StripState { still: true, moving: false };
        let moving = StripState { still: false, moving: true };
        let neither = StripState::default();
        assert_eq!(TEXTS[STRIP_BALL_ROOTED as usize], HASH_ORDER_PAIR.0);
        assert_eq!(TEXTS[STRIP_BALL_CHOMPED as usize], HASH_ORDER_PAIR.1);
        // The precondition holds: accepted.
        assert!(compare_with_state(1, 0, &[chomped()], &[rooted.clone()], &map(), &mut || still).is_ok());
        // The state does not show the carrier rooted and chomped with the ball still.
        assert!(compare_with_state(1, 1, &[chomped()], &[rooted.clone()], &map(), &mut || neither).is_err());
        assert!(compare_with_state(1, 1, &[chomped()], &[rooted.clone()], &map(), &mut || moving).is_err());
        // Another text against the fast "chomped".
        let firm = ev(TEXTS[STRIP_BALL_STANDING_FIRM as usize]);
        assert!(compare_with_state(1, 2, &[chomped()], &[firm.clone()], &map(), &mut || still).is_err());
        // The other direction (engine "chomped", fast "rooted").
        let reverse = ev(HASH_ORDER_PAIR.1);
        assert!(compare_with_state(1, 3, &[Rep::Event { code: STRIP_BALL_ROOTED }], &[reverse], &map(), &mut || still).is_err());
        // A second report of the apply differs too.
        let engine = [rooted.clone(), ev(TEXTS[KICKOFF_TOUCHBACK as usize])];
        let recs = [chomped(), Rep::Event { code: BALL_WOULD_LAND_OUT }];
        assert!(compare_with_state(1, 4, &recs, &engine, &map(), &mut || still).is_err());
        // A report more on one side.
        assert!(compare_with_state(1, 5, &[chomped()], &[rooted.clone(), ev(TEXTS[KICKOFF_TOUCHBACK as usize])], &map(), &mut || still).is_err());
        // The plain comparison never accepts it.
        assert!(compare(1, 6, &[chomped()], &[rooted.clone()], &map()).is_err());

        // The second shape (ball moving): the engine wrote no strip-ball event, the fast side
        // its one "chomped" event; the rest equal.
        let other = ev(TEXTS[KICKOFF_TOUCHBACK as usize]);
        let other_rec = || Rep::Event { code: KICKOFF_TOUCHBACK };
        assert!(compare_with_state(1, 7, &[chomped()], &[], &map(), &mut || moving).is_ok());
        assert!(compare_with_state(1, 8, &[other_rec(), chomped()], &[other.clone()], &map(), &mut || moving).is_ok());
        // The state does not show the ball moving on a player rooted and chomped.
        assert!(compare_with_state(1, 9, &[chomped()], &[], &map(), &mut || neither).is_err());
        assert!(compare_with_state(1, 9, &[chomped()], &[], &map(), &mut || still).is_err());
        // The engine wrote a strip-ball event (any of the three).
        assert!(compare_with_state(1, 10, &[chomped(), chomped()], &[rooted.clone()], &map(), &mut || moving).is_err());
        assert!(compare_with_state(1, 10, &[other_rec(), chomped()], &[firm], &map(), &mut || moving).is_err());
        // Two "chomped" events on the fast side, or another extra fast report.
        assert!(compare_with_state(1, 11, &[chomped(), chomped()], &[], &map(), &mut || moving).is_err());
        assert!(compare_with_state(1, 11, &[other_rec()], &[], &map(), &mut || moving).is_err());
        // Another report of the apply differs too.
        assert!(compare_with_state(1, 12, &[chomped(), Rep::Event { code: BALL_WOULD_LAND_OUT }], &[other], &map(), &mut || moving).is_err());
        // The plain comparison never accepts it.
        assert!(compare(1, 13, &[chomped()], &[], &map()).is_err());
    }

    /// The replacement records directly: one game on recording dice for its whole length, its
    /// records taken after each apply. That gives, at every decision, the records of the
    /// comparison's way (a copy of the normal game, applied once more on recording dice), and
    /// the same game. Lineman games and team files, random codes on the legal lists.
    #[test]
    fn recording_directly_gives_the_reports_of_the_copy() {
        use crate::legal_selfplay::Bufs;
        use ffb_fast::game::Status as GameStatus;
        use ffb_fast::legal::selfplay::{pick_at, Pick, Rng};
        use ffb_fast::legal::Status;
        let options = ffb_fast_start::data25::BASELINE_OPTIONS;
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/teams"));
        let team = |n: &str, s: &str| ffb_fast_io::team(n, s, &[dir.clone()], None).expect("team file");
        let mut games = vec![(ffb_fast_start::TeamSpec::lineman("home", "lineman"), ffb_fast_start::TeamSpec::lineman("away", "lineman"))];
        for (h, a) in [("human", "orc"), ("skaven", "lizardman"), ("undead", "chaos")] {
            games.push((team(h, "home"), team(a, "away")));
        }
        let mut b = Bufs::new();
        let (mut decisions, mut records) = (0u64, 0u64);
        for (home, away) in &games {
            for seed in 1..=2u64 {
                let Ok((mut g, _)) = ffb_fast_start::start_game(home, away, options, seed) else { continue };
                let d0 = g.ctx().dice;
                let mut direct = g.with_dice(Rec::new(d0));
                let mut copy_carry = RecCarry::default();
                let mut rng = Rng(seed ^ 0x7e9a_11c3);
                for _ in 0..4_000 {
                    let step = match g.status() {
                        GameStatus::Decision(d) => d.step,
                        _ => break,
                    };
                    let action = match g.legal(&mut b.buf, &mut b.s) {
                        Status::Listed if b.buf.n > 0 => {
                            let code = pick_at(b.buf.as_slice(), g.pos(), step, Pick::Guided, &mut rng);
                            ffb_fast::legal::decode(code, &b.buf)
                        }
                        Status::Unsupported(ffb_fast::enums::StepId::BuyInducements) => {
                            ffb_fast::rules::Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0)
                        }
                        _ => break,
                    };
                    let dice = SeededDice::new(rng.next());
                    *g.dice_mut() = dice;
                    direct.dice_mut().d = dice;
                    // The comparison's way: a copy on recording dice that go on from the carry
                    // the last copy left.
                    let mut copy = g.with_dice(Rec::with_carry(dice, copy_carry.clone()));
                    copy.apply(action, &mut b.fx);
                    copy_carry = copy.dice_mut().carry.clone();
                    g.apply(action, &mut b.fx);
                    direct.apply(action, &mut b.fx);
                    let got = std::mem::take(&mut direct.dice_mut().recs);
                    assert_eq!(got, copy.dice_mut().recs, "seed {seed} decision {decisions}: the records differ");
                    assert!(ffb_fast::fastpath::same_position(g.pos(), direct.pos()), "seed {seed} decision {decisions}: the position differs");
                    assert!(ffb_fast::fastpath::same_machine(g.machine(), direct.machine()), "seed {seed} decision {decisions}: the machine differs");
                    assert_eq!(*g.dice_mut(), direct.dice_mut().d, "seed {seed} decision {decisions}: the dice differ");
                    assert_eq!(copy_carry, direct.dice_mut().carry, "seed {seed} decision {decisions}: the carry differs");
                    decisions += 1;
                    records += got.len() as u64;
                }
            }
        }
        eprintln!("decisions {decisions}, records {records}");
        assert!(decisions > 1_000 && records > 300, "decisions {decisions} records {records}");
    }

    /// The block records: the choosing team, the dice, and the choice's dice item joined to it;
    /// a choice without its item does not rebuild.
    #[test]
    fn block_records_are_the_engines_reports() {
        use ffb_fast::steps::pack_dice;
        let dice = pack_dice(&[6, 2]);
        let out = engine_json(&[Rep::BlockRoll { home_chooses: false, dice, n: 2 }], &map()).unwrap();
        assert_eq!(out[0].1.as_ref().unwrap()["choosingTeamId"], "teamAway");
        assert_eq!(out[0].1.as_ref().unwrap()["blockRoll"], serde_json::json!([6, 2]));
        let choice = Rep::BlockChoice { nr: -2, dice_index: 1, result: 4, defender: 40, suppress: false, show_name: false, id: 0 };
        let with = engine_json(&[Rep::BlockChoiceDice { dice }, choice], &map()).unwrap();
        assert_eq!(with[0].1.as_ref().unwrap()["blockRoll"], serde_json::json!([6, 2]));
        assert_eq!(with[0].1.as_ref().unwrap()["blockResult"], "POW");
        assert!(engine_json(&[choice], &map()).is_err());
    }

    /// The carry: a choice's dice published in one apply reach the choice in a later one (the
    /// copy way: a new recorder from the carry), first first; the Bugman's XXXXXX a team gained
    /// split its knock-out recoveries.
    #[test]
    fn the_carry_joins_what_a_later_apply_reports() {
        use ffb_fast::steps::pack_dice;
        let (a, b) = (pack_dice(&[6, 2]), pack_dice(&[3, 1]));
        let mut first = Rec::new(SeededDice::new(1));
        first.report(Rep::BlockChoiceDice { dice: a });
        first.report(Rep::BlockChoiceDice { dice: b });
        first.report(Rep::KoBonusBugmans { team: 1, n: 1 });
        assert!(first.recs.is_empty());
        let choice = Rep::BlockChoice { nr: 2, dice_index: 0, result: 4, defender: 40, suppress: false, show_name: false, id: 0 };
        let mut later = Rec::with_carry(SeededDice::new(2), first.carry.clone());
        later.report(choice);
        later.report(Rep::TurnEndKo { slot: 40, recovered: true, roll: 3, bonus: 2, bugmans: 0 });
        later.report(Rep::TurnEnd { scorer: ffb_fast::board::NO_SLOT, fainting: 0, unzapped: 0 });
        assert_eq!(later.recs[0], Rep::BlockChoiceDice { dice: a });
        assert_eq!(later.carry.choice_dice, [b]);
        let out = engine_json(&later.recs, &map()).unwrap();
        let ko = &out[1].1.as_ref().unwrap()["knockoutRecoveryArray"][0];
        assert_eq!((ko["bloodweiserBabes"].as_i64(), ko["bugmansXXXXXXModifier"].as_i64()), (Some(1), Some(1)));
    }

    fn block_rolls(alt: u8) -> Rep {
        use ffb_fast::report::{cmod, imod, ity, mods_add, reducible};
        Rep::InjuryRolls {
            defender: 40,
            mode: ffb_fast::enums::ApothecaryMode::Defender,
            kind: ffb_fast::injury::kind::BLOCK,
            ty: ity::BLOCK,
            alt,
            armour: 5 << 4 | 4,
            armour_mods: mods_add(0, imod::MIGHTY_BLOW),
            injury: 6 << 4 | 5,
            injury_mods: mods_add(mods_add(0, imod::STUNTY), imod::THICK_SKULL),
            cas_d16: 13,
            cas_d6: 3,
            cas_mods: cmod::DECAY,
            reducible: reducible::ST | reducible::AG,
        }
    }

    fn block_injury() -> ffb_fast::injury::Injury {
        ffb_fast::injury::Injury {
            defender: 40,
            mode: ffb_fast::enums::ApothecaryMode::Defender,
            base: ffb_fast::pstate::SERIOUS_INJURY,
            armor_broken: true,
            attacker: 0,
            request: true,
            kind: ffb_fast::injury::kind::BLOCK,
        }
    }

    /// An injury record with its context item rebuilds as the engine's `ReportInjury`: the
    /// named modifiers in order, the dice, the casualty modifiers, the serious injury (a 13
    /// plus Decay on the table: a smashed knee the player's MA cannot take, so seriously hurt
    /// with the rolled one kept as the old), the skip.
    #[test]
    fn an_injury_record_is_the_engines_report() {
        use ffb_model::enums::PlayerState;
        use ffb_model::report::mixed::report_injury::ReportInjury;
        let r = Rep::Injury { injury: block_injury(), pre_regen: true, reset: true, skip: skip::CAS };
        let out = engine_json(&[block_rolls(0), r], &map()).unwrap();
        let engine = ReportInjury::new(
            Some("home_01".into()),
            Some("away_01".into()),
            "block".into(),
            true,
            vec!["Mighty Blow".into()],
            vec![5, 4],
            vec!["Stunty".into(), "Thick Skull".into()],
            vec![6, 5],
            vec![13, 3],
            Some("Seriously Hurt (MNG)".into()),
            vec![],
            None,
            Some("Smashed Knee (-MA)".into()),
            Some(PlayerState::new(ffb_model::enums::PS_SERIOUS_INJURY)),
            None,
            vec!["Decay".into()],
            "CAS".into(),
        );
        assert_eq!(out, vec![json(&engine)]);
        // A report without its context item does not rebuild; one the recorder could not join
        // (skip 0) is the unported kind.
        assert!(engine_json(&[r], &map()).is_err());
        let unjoined = Rep::Injury { injury: block_injury(), pre_regen: true, reset: true, skip: 0 };
        assert_eq!(engine_json(&[unjoined], &map()).unwrap()[0].0, "injury:?");
    }

    /// The carry: an injury context rolled in one apply reaches its reports in later ones; the
    /// report before regeneration skips CAS and resets `alreadyReported`, the one after skips
    /// everything but CAS; a reported result is not reported again. A declined armour
    /// modification: the question reports the original (skip INJURY), the apothecary's report
    /// before regeneration again (ARMOUR_AND_CAS); a used one reports the alternate.
    #[test]
    fn the_carry_joins_injury_rolls_to_later_reports() {
        let mut first = Rec::new(SeededDice::new(1));
        first.report(block_rolls(0));
        assert!(first.recs.is_empty());
        let mut later = Rec::with_carry(SeededDice::new(2), first.carry.clone());
        let injury = block_injury();
        later.report(Rep::Injury { injury, pre_regen: true, reset: true, skip: 0 });
        later.report(Rep::Injury { injury, pre_regen: false, reset: false, skip: 0 });
        later.report(Rep::Injury { injury, pre_regen: false, reset: false, skip: 0 });
        let skips: Vec<u8> = later.recs.iter().filter_map(|r| if let Rep::Injury { skip, .. } = r { Some(*skip) } else { None }).collect();
        assert_eq!(skips, [skip::CAS, skip::EVERYTHING_BUT_CAS]);
        assert_eq!(later.recs.len(), 4, "each report after its context item");
        assert_eq!(engine_json(&later.recs, &map()).unwrap().len(), 2);

        // The declined alternate.
        let mut asked = Rec::new(SeededDice::new(3));
        asked.report(block_rolls(0));
        asked.report(block_rolls(1));
        asked.report(Rep::Injury { injury, pre_regen: true, reset: false, skip: 0 });
        let mut apo = Rec::with_carry(SeededDice::new(4), asked.carry.clone());
        apo.report(Rep::Injury { injury, pre_regen: true, reset: true, skip: 0 });
        let skip_of = |recs: &[Rep]| recs.iter().filter_map(|r| if let Rep::Injury { skip, .. } = r { Some(*skip) } else { None }).collect::<Vec<u8>>();
        assert_eq!(skip_of(&asked.recs), [skip::INJURY]);
        assert_eq!(skip_of(&apo.recs), [skip::ARMOUR_AND_CAS]);

        // The used alternate: its record is the context now, reported again.
        let mut used = Rec::with_carry(SeededDice::new(5), asked.carry.clone());
        used.report(Rep::InjuryAlternate { defender: 40, mode: ffb_fast::enums::ApothecaryMode::Defender, used: true });
        used.report(Rep::Injury { injury, pre_regen: true, reset: true, skip: 0 });
        assert_eq!(used.recs[0], block_rolls(1));
        assert_eq!(skip_of(&used.recs), [skip::CAS]);
    }

    /// A PRO sequence that published no SUCCESSFUL_PRO (a failed first Pro roll, no re-roll
    /// offered; F17.1 L5 oldPro run seed 49816): the engine keeps the modified context, so the
    /// alternate not used stays and the report before regeneration is the declined one's
    /// (ARMOUR_AND_CAS); a published false drops it (no report, the result reported already).
    #[test]
    fn an_unpublished_pro_keeps_the_alternate() {
        let injury = block_injury();
        let skip_of = |recs: &[Rep]| recs.iter().filter_map(|r| if let Rep::Injury { skip, .. } = r { Some(*skip) } else { None }).collect::<Vec<u8>>();
        let mut asked = Rec::new(SeededDice::new(3));
        asked.report(block_rolls(0));
        asked.report(block_rolls(1));
        asked.report(Rep::Injury { injury, pre_regen: true, reset: false, skip: 0 });
        let not_used = Rep::InjuryAlternate { defender: 40, mode: ffb_fast::enums::ApothecaryMode::Defender, used: false };
        let mut kept = Rec::with_carry(SeededDice::new(4), asked.carry.clone());
        kept.report(Rep::ProNotPublished);
        kept.report(not_used);
        kept.report(Rep::Injury { injury, pre_regen: true, reset: true, skip: 0 });
        assert_eq!(skip_of(&kept.recs), [skip::ARMOUR_AND_CAS]);
        assert!(!kept.carry.pro_unpublished);
        let mut dropped = Rec::with_carry(SeededDice::new(5), asked.carry.clone());
        dropped.report(not_used);
        dropped.report(Rep::Injury { injury, pre_regen: true, reset: true, skip: 0 });
        assert!(skip_of(&dropped.recs).is_empty());
    }

    /// A modified pass result record is the engine's `ReportModifiedPassResult`: the skill that
    /// adds strength to the pass (none: null) and the result's name.
    #[test]
    fn a_modified_pass_result_record_is_the_engines_report() {
        use ffb_model::report::mixed::report_modified_pass_result::ReportModifiedPassResult;
        use ffb_fast::report::pass_mod::result as c;
        let recs = [
            Rep::ModifiedPassResult { skill: Some(ffb_fast::enums::SkillId::StrongPassingGame), result: c::ACCURATE as u8 },
            Rep::ModifiedPassResult { skill: None, result: c::SAVED_FUMBLE as u8 },
        ];
        let engine = [
            json(&ReportModifiedPassResult::new(Some(ffb_model::enums::SkillId::StrongPassingGame), "ACCURATE".into())),
            json(&ReportModifiedPassResult::new(None, "SAVED_FUMBLE".into())),
        ];
        assert_eq!(engine_json(&recs, &map()).unwrap(), engine);
        assert_eq!(kind(&recs[0]), "modifiedPassResult");
        assert!(engine_json(&[Rep::ModifiedPassResult { skill: None, result: 0 }], &map()).is_err());
    }

    /// The carry (`oldProDice`): Old Pro's dice, rolled in one apply, reach the modified
    /// context's report in the apply of the successful PRO (`ReportOldPro`, before the swap); a
    /// newer modification of the key replaces them; an alternate decided without the report, or
    /// a report without dice, reports nothing.
    #[test]
    fn the_carry_joins_old_pro_dice_to_the_report() {
        use ffb_fast::enums::ApothecaryMode::{Attacker, Defender};
        use ffb_model::report::mixed::report_old_pro::ReportOldPro;
        let dice = |old, new| Rep::OldProDice { defender: 40, mode: Defender, player: 0, old, new, self_inflicted: false };
        let key = Rep::OldPro { defender: 40, mode: Defender, player: NO_SLOT, old: 0, new: 0, self_inflicted: false };
        let mut rolled = Rec::new(SeededDice::new(1));
        rolled.report(dice(1, 3));
        rolled.report(dice(2, 5));
        rolled.report(Rep::OldProDice { defender: 40, mode: Attacker, player: 40, old: 6, new: 4, self_inflicted: true });
        assert!(rolled.recs.is_empty());
        let mut pro = Rec::with_carry(SeededDice::new(2), rolled.carry.clone());
        pro.report(key);
        pro.report(Rep::InjuryAlternate { defender: 40, mode: Defender, used: true });
        assert_eq!(pro.recs, [Rep::OldPro { defender: 40, mode: Defender, player: 0, old: 2, new: 5, self_inflicted: false }]);
        assert_eq!(engine_json(&pro.recs, &map()).unwrap(), vec![json(&ReportOldPro::new(Some("home_01".into()), 2, 5, false))]);
        assert_eq!(kind(&pro.recs[0]), "oldPro");
        // The key's dice are spent; the other key's stay until its alternate is decided.
        pro.report(key);
        assert_eq!(pro.recs.len(), 1);
        pro.report(Rep::InjuryAlternate { defender: 40, mode: Attacker, used: false });
        pro.report(Rep::OldPro { defender: 40, mode: Attacker, player: NO_SLOT, old: 0, new: 0, self_inflicted: false });
        assert_eq!(pro.recs.len(), 1);
        assert!(pro.carry.old_pro.is_empty());
    }

    /// The ChompRemoved records: the observer's (from the board, through [`record_chomps`])
    /// come out before the next record and at the end of the apply; each is put in the order of
    /// the chomper's list (`chompOrder`, the ChompAdded items) and rebuilt as one
    /// `ReportChompRemoved` a chompee in the Java HashMap order of the ids, which keeps that
    /// order for ids of one bucket ("Aa" and "BB"); `release_all` takes the released player off
    /// every list.
    #[test]
    fn chomp_removals_are_the_engines_reports_in_its_order() {
        use ffb_model::report::bb2025::report_chomp_removed::ReportChompRemoved;
        let mut m = map();
        m.ids[41] = "Aa".into();
        m.ids[42] = "BB".into();
        m.ids[43] = "a".into();
        let mut chompees = [NO_SLOT; ffb_fast::board::CHOMPS];
        chompees[..3].copy_from_slice(&[41, 42, 43]);
        let removed = Rep::ChompRemoved { chomper: 0, chompees, cleared: 0b101, n: 3, release_all: false };
        // Without the order ("Aa" added first, or not known): the slot order in the bucket.
        let plain = engine_json(&[removed], &m).unwrap();
        let reports = |ids: [(&str, bool); 3]| ids.map(|(id, ok)| json(&ReportChompRemoved::new(id.into(), ok))).to_vec();
        assert_eq!(plain, reports([("Aa", true), ("BB", false), ("a", true)]));
        // "BB" chomped before "Aa": the engine's list and so its order.
        let mut d = Rec::new(SeededDice::new(1));
        for c in [42, 41, 43] {
            d.report(Rep::ChompAdded { chomper: 0, chompee: c });
        }
        d.report(Rep::ChompAdded { chomper: 1, chompee: 0 });
        assert!(d.recs.is_empty());
        d.report(removed);
        assert_eq!(engine_json(&d.recs, &m).unwrap(), reports([("BB", false), ("Aa", true), ("a", true)]));
        assert_eq!(d.carry.chomps, [(1, 0)]);
        // release_all: the released player off every list.
        let mut released = [NO_SLOT; ffb_fast::board::CHOMPS];
        released[0] = 0;
        d.report(Rep::ChompRemoved { chomper: 0, chompees: released, cleared: 1, n: 1, release_all: true });
        assert!(d.carry.chomps.is_empty());
        assert_eq!(kind(&d.recs[1]), "chompRemoved");
        // The observer's queue: out before the next record, and at the end of the apply.
        let mut q = Rec::new(SeededDice::new(2));
        record_chomps(|| {
            queue_chomp(removed);
            q.report(Rep::TurnEnd { scorer: NO_SLOT, fainting: 0, unzapped: 0 });
            queue_chomp(removed);
        });
        q.take_chomps();
        assert!(matches!(q.recs[..], [Rep::ChompRemoved { .. }, Rep::TurnEnd { .. }, Rep::ChompRemoved { .. }]));
        assert!(take_chomp_queue().is_empty());
    }

    /// Two contexts of one key in flight (a Multiple Block's attacker falling against both
    /// defenders, options2 seed 47046): each result takes the context rolled for it, the first
    /// not reported yet whose armour agrees, and keeps it by its attacker; a new roll of the key
    /// replaces the reported ones; a context never reported does not outlive the turn.
    #[test]
    fn two_contexts_of_one_key_go_to_their_results() {
        let held_rolls = match block_rolls(0) {
            Rep::InjuryRolls { defender, mode, kind, ty, alt, cas_mods, reducible, .. } => Rep::InjuryRolls {
                defender,
                mode,
                kind,
                ty,
                alt,
                armour: 1 << 4 | 5,
                armour_mods: 0,
                injury: 0,
                injury_mods: 0,
                cas_d16: 0,
                cas_d6: 0,
                cas_mods,
                reducible,
            },
            r => r,
        };
        let mut d = Rec::new(SeededDice::new(1));
        d.report(held_rolls);
        d.report(block_rolls(0));
        let saved = ffb_fast::injury::Injury { base: ffb_fast::pstate::PRONE, armor_broken: false, attacker: 6, ..block_injury() };
        let hurt = ffb_fast::injury::Injury { attacker: 9, ..block_injury() };
        d.report(Rep::Injury { injury: saved, pre_regen: true, reset: true, skip: 0 });
        d.report(Rep::Injury { injury: hurt, pre_regen: true, reset: true, skip: 0 });
        d.report(Rep::Injury { injury: saved, pre_regen: false, reset: false, skip: 0 });
        let ctxs: Vec<Rep> = d.recs.iter().filter(|r| matches!(r, Rep::InjuryRolls { .. })).copied().collect();
        assert_eq!(ctxs, [held_rolls, block_rolls(0), held_rolls]);
        d.report(block_rolls(0));
        assert_eq!(d.carry.injuries.len(), 1, "the new roll replaced both reported contexts");
        d.report(Rep::TurnEnd { scorer: 255, fainting: 0, unzapped: 0 });
        assert!(d.carry.injuries.is_empty());
    }

    /// The types the two first sets never reached carry the engine's names: the crowd push with a
    /// pusher, the thrown player's hit with an attacker, the bite, the blast; Lethal Flight's
    /// modifier is named as the engine names it.
    #[test]
    fn the_rare_injury_types_have_the_engines_names() {
        use ffb_fast::report::{imod, ity, mods_add};
        let name = |t: u8| INJURY_TYPES.iter().find(|(c, _)| *c == t).map(|(_, n)| *n);
        assert_eq!(name(ity::CROWD_PUSH_FOR_SPP), Some("crowdpushForSpp"));
        assert_eq!(name(ity::TTM_HIT_PLAYER_FOR_SPP), Some("ttmHitPlayerForSpp"));
        assert_eq!(name(ity::BITTEN), Some("bitten"));
        assert_eq!(name(ity::STARTED_BLASTIN), Some("startedBlastin"));
        for n in ["crowdpushForSpp", "ttmHitPlayerForSpp", "bitten", "startedBlastin"] {
            assert!(PORTED_INJURY.contains(&n), "{n}");
        }
        assert_eq!(injury_mod_names(mods_add(0, imod::LETHAL_FLIGHT)).unwrap(), ["Lethal Flight"]);
        // Every code has one name.
        let mut codes: Vec<u8> = INJURY_TYPES.iter().map(|(c, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), INJURY_TYPES.len());
    }

    /// An engine injury report of a type not ported is counted under `injury:<type>`.
    #[test]
    fn unported_injury_types_are_counted_apart() {
        // (Every type the bb2025 runs reach is ported; the wizard's lightning is not.)
        let lightning = ("injury".to_string(), Some(serde_json::json!({"injuryType": "lightning"})));
        let block = ("injury".to_string(), Some(serde_json::json!({"injuryType": "block"})));
        assert_eq!(sub_kind(&lightning), "injury:lightning");
        assert_eq!(sub_kind(&block), "injury");
        assert!(compare(1, 0, &[], &[lightning], &map()).is_ok());
    }

    /// The carry is the recorder's alone: the fast core's dice trait gives nothing back from a
    /// report (`report` returns nothing, no method names the carry), and no fast-core source
    /// names it, so no step's behaviour can depend on it.
    #[test]
    fn no_step_can_read_the_carry() {
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../ffb-fast/src");
        let dice = std::fs::read_to_string(format!("{src}/dice.rs")).expect("dice.rs");
        assert!(dice.contains("fn report(&mut self, _r: crate::report::Rep) {}"), "Dice::report must stay a no-op that returns nothing");
        let mut stack = vec![std::path::PathBuf::from(src)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("dir") {
                let p = e.expect("entry").path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&p).expect("source");
                    assert!(!text.contains("RecCarry") && !text.contains(".carry"), "{} names the recorder's carry", p.display());
                }
            }
        }
    }

    /// A pass record is the engine's `ReportPassRoll`: the named modifiers, the distance, the
    /// result, the bomb and Hail Mary flags and the Strong Passing Game ST from the fields above
    /// the modifiers; a Hail Mary record reads as the engine's.
    #[test]
    fn a_pass_record_is_the_engines_report() {
        use ffb_fast::report::pass_mod as m;
        use ffb_model::report::mixed::report_pass_roll::ReportPassRoll;
        let mods = 2 << m::TZ_SHIFT | 1 << m::DP_SHIFT | m::ACCURATE | 2 << m::DIST_SHIFT | m::result::INACCURATE << m::RESULT_SHIFT | 4 << m::STAT_SHIFT;
        let rec = Rep::Roll { id: RollId::Pass, slot: 0, ok: false, roll: 3, minimum: 5, re_rolled: false, mods };
        let engine = ReportPassRoll::new(
            Some("home_01".into()),
            false,
            3,
            5,
            false,
            vec!["Accurate".into(), "2 Tacklezones".into(), "1 Disturbing Presence".into()],
            Some("Short Pass".into()),
            false,
            Some("INACCURATE".into()),
            false,
            None,
        )
        .with_stat_value("Strong Passing Game".into(), 4);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let hail_mary = 4 << m::DIST_SHIFT | m::result::FUMBLE << m::RESULT_SHIFT | m::HAIL_MARY | m::BOMB | m::VERY_SUNNY;
        let rec = Rep::Roll { id: RollId::Pass, slot: 40, ok: false, roll: 1, minimum: 5, re_rolled: true, mods: hail_mary };
        let engine = ReportPassRoll::new(Some("away_01".into()), false, 1, 5, true, vec!["Very Sunny".into()], Some("Long Bomb".into()), true, Some("FUMBLE".into()), true, None);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        // Out of range: no distance.
        let rec = Rep::Roll { id: RollId::Pass, slot: 0, ok: false, roll: 0, minimum: 0, re_rolled: false, mods: m::result::FUMBLE << m::RESULT_SHIFT };
        assert_eq!(engine_json(&[rec], &map()).unwrap()[0].1.as_ref().unwrap()["passingDistance"], Value::Null);
        // A record without a result does not rebuild.
        let rec = Rep::Roll { id: RollId::Pass, slot: 0, ok: false, roll: 2, minimum: 3, re_rolled: false, mods: 1 << m::DIST_SHIFT };
        assert!(engine_json(&[rec], &map()).is_err());
    }

    /// Catch and interception records are the engine's reports, their flags kept out of the
    /// modifier names.
    #[test]
    fn catch_and_interception_records_are_the_engines_reports() {
        use ffb_fast::report::{catch_mod as c, intercept_mod as i};
        use ffb_model::report::report_catch_roll::ReportCatchRoll;
        use ffb_model::report::report_interception_roll::ReportInterceptionRoll;
        let rec = Rep::Roll { id: RollId::Catch, slot: 40, ok: true, roll: 4, minimum: 3, re_rolled: true, mods: c::INACCURATE | c::NERVES_OF_STEEL | 1 << c::TZ_SHIFT | c::BOMB };
        let engine = ReportCatchRoll::new(Some("away_01".into()), true, 4, 3, true, vec!["Inaccurate Pass or Scatter".into(), "Nerves of Steel".into(), "1 Tacklezone".into()], true);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::Roll { id: RollId::Interception, slot: 0, ok: false, roll: 2, minimum: 6, re_rolled: false, mods: i::ACCURATE_PASS | i::VERY_LONG_LEGS | 3 << i::DP_SHIFT };
        let engine = ReportInterceptionRoll::new(Some("home_01".into()), false, 2, 6, false, vec!["Accurate Pass".into(), "Very Long Legs".into(), "3 Disturbing Presences".into()], false, false);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let easy = Rep::Roll { id: RollId::Interception, slot: 0, ok: true, roll: 2, minimum: 2, re_rolled: false, mods: i::EASY | i::BOMB };
        let engine = ReportInterceptionRoll::new(Some("home_01".into()), true, 2, 2, false, vec![], true, true);
        assert_eq!(engine_json(&[easy], &map()).unwrap(), vec![json(&engine)]);
    }

    /// Scatter, hand-over and throw-in records are the engine's reports; the missed pass's
    /// carried rolls (`missedPassRolls`) reach its report in a later apply, and a carried report
    /// the recorder did not fill does not rebuild.
    #[test]
    fn scatter_records_and_the_carried_rolls() {
        use ffb_model::enums::Direction;
        use ffb_model::report::report_scatter_ball::ReportScatterBall;
        let gust = Rep::ScatterBall { rolls: [1, 3, 8], n: 3, gust: true, carried: false };
        let engine = ReportScatterBall::new(vec![Direction::North, Direction::East, Direction::Northwest], vec![1, 3, 8], true);
        assert_eq!(engine_json(&[gust], &map()).unwrap(), vec![json(&engine)]);
        let mut first = Rec::new(SeededDice::new(1));
        first.report(Rep::ScatterRoll { roll: 2 });
        first.report(Rep::ScatterBall { rolls: [5, 0, 0], n: 1, gust: false, carried: false });
        assert_eq!(first.carry.scatter_rolls, [2]);
        let mut later = Rec::with_carry(SeededDice::new(2), first.carry.clone());
        later.report(Rep::ScatterRoll { roll: 7 });
        later.report(Rep::ScatterBall { rolls: [0; 3], n: 0, gust: false, carried: true });
        assert!(later.carry.scatter_rolls.is_empty());
        let engine = ReportScatterBall::new(vec![Direction::Northeast, Direction::West], vec![2, 7], false);
        assert_eq!(engine_json(&later.recs, &map()).unwrap(), vec![json(&engine)]);
        assert!(engine_json(&[Rep::ScatterBall { rolls: [0; 3], n: 0, gust: false, carried: true }], &map()).is_err());
        let out = engine_json(&[Rep::HandOver { catcher: 40 }, Rep::ThrowIn { direction: 3, roll: 4, d1: 2, d2: 6 }], &map()).unwrap();
        assert_eq!(out[0], json(&ffb_model::report::report_hand_over::ReportHandOver::new("away_01".into())));
        assert_eq!(out[1], json(&ffb_model::report::report_throw_in::ReportThrowIn::new(Direction::East, 4, vec![2, 6])));
    }

    /// A negative trait's record is the engine's `ReportConfusionRoll`, the skill by its bb2025
    /// name.
    #[test]
    fn a_confusion_record_is_the_engines_report() {
        use ffb_model::report::report_confusion_roll::ReportConfusionRoll;
        let rec = Rep::ConfusionRoll { slot: 0, ok: false, roll: 1, minimum: 2, re_rolled: true, skill: ffb_fast::enums::SkillId::BoneHead };
        let engine = ReportConfusionRoll::new(Some("home_01".into()), false, 1, 2, true, Some("Bone Head".into()));
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::ConfusionRoll { slot: 40, ok: true, roll: 4, minimum: 4, re_rolled: false, skill: ffb_fast::enums::SkillId::ReallyStupid };
        let engine = ReportConfusionRoll::new(Some("away_01".into()), true, 4, 4, false, Some("Really Stupid".into()));
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
    }

    /// Re-roll records name their sources as the engine's `ReRollSource`s (a skill by its bb2025
    /// name); the mascot record names the re-roll team.
    #[test]
    fn re_roll_and_mascot_records_are_the_engines_reports() {
        use ffb_fast::report::rr_src;
        use ffb_model::enums::ReRollSource;
        use ffb_model::report::bb2025::report_mascot_used::ReportMascotUsed;
        use ffb_model::report::report_re_roll::ReportReRoll;
        let cases: [(u16, &str); 9] = [
            (rr_src::LONER, "Loner"),
            (rr_src::PRO, "Pro"),
            (rr_src::TEAM_RE_ROLL, "Team ReRoll"),
            (rr_src::LEADER, "Leader"),
            (rr_src::BRILLIANT_COACHING, "Brilliant Coaching ReRoll"),
            (rr_src::PUMP_UP_THE_CROWD, "Pump up the Crowd"),
            (rr_src::STAR_OF_THE_SHOW, "Star of the Show"),
            (rr_src::BLIND_RAGE, "Blind Rage"),
            (rr_src::skill(ffb_fast::enums::SkillId::SureFeet), "Sure Feet"),
        ];
        for (source, name) in cases {
            let rec = Rep::ReRoll { slot: 0, source, ok: true, roll: 3 };
            let engine = ReportReRoll::new(Some("home_01".into()), ReRollSource::new(name), true, 3);
            assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)], "{name}");
        }
        assert!(engine_json(&[Rep::ReRoll { slot: 0, source: 0, ok: false, roll: 0 }], &map()).is_err());
        let rec = Rep::MascotUsed { team: 1, roll: 2, ok: false, fallback: true };
        let engine = ReportMascotUsed::new("teamAway".into(), 4, 2, false, true);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
    }

    /// The apothecary choice, regeneration and pushback records are the engine's reports; the
    /// apothecary roll without a roll writes nulls.
    #[test]
    fn apothecary_regeneration_and_pushback_records_are_the_engines_reports() {
        use ffb_model::model::player_state::PlayerState;
        use ffb_model::model::pushback_mode::PushbackMode;
        let state = ffb_fast::pstate::STUNNED;
        let rec = Rep::ApothecaryChoice { slot: 40, state };
        let engine = ffb_model::report::report_apothecary_choice::ReportApothecaryChoice::new("away_01".into(), PlayerState::new(state), None);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::RegenerationRoll { slot: 0, ok: false, roll: 3, re_rolled: true };
        let engine = ffb_model::report::report_regeneration_roll::ReportRegenerationRoll::new(Some("home_01".into()), false, 3, 4, true, vec![]);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        for (mode, engine_mode) in [
            (ffb_fast::report::pushback_mode::REGULAR, PushbackMode::REGULAR),
            (ffb_fast::report::pushback_mode::SIDE_STEP, PushbackMode::SIDE_STEP),
            (ffb_fast::report::pushback_mode::GRAB, PushbackMode::GRAB),
        ] {
            let rec = Rep::Pushback { defender: 40, mode };
            let engine = ffb_model::report::report_pushback::ReportPushback::new("away_01".into(), engine_mode);
            assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        }
        assert!(engine_json(&[Rep::Pushback { defender: 40, mode: 9 }], &map()).is_err());
        let rec = Rep::ApothecaryRoll { slot: 40, d16: 0, d6: 0, cas_mods: 0, reducible: 0 };
        let engine = ffb_model::report::mixed::report_apothecary_roll::ReportApothecaryRoll::new(Some("away_01".into()), vec![], None, None, None, vec![]);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        // A roll: the result follows the total (8 badly hurt, 15 dead).
        let mut states = Vec::new();
        for d16 in [8, 12, 15] {
            let rec = Rep::ApothecaryRoll { slot: 40, d16, d6: 2, cas_mods: 0, reducible: 0 };
            let v = engine_json(&[rec], &map()).unwrap()[0].1.clone().unwrap();
            assert!(!v["playerState"].is_null(), "{d16}");
            states.push(v["playerState"].clone());
        }
        assert!(states[0] != states[1] && states[1] != states[2] && states[0] != states[2]);
    }

    /// (F17.2 W2) The serious injury of the apothecary's casualty roll the coach took stays on its
    /// context: a second apply of that context (the stalling rock, star seed 612) reuses it. It
    /// does not go back to the context's first roll (the engine's `handle_apothecary_choice` wrote
    /// it into the context).
    #[test]
    fn a_second_apply_keeps_the_apothecary_roll_the_coach_took() {
        use ffb_fast::pstate::SERIOUS_INJURY;
        let injury = ffb_fast::injury::Injury {
            defender: 5,
            mode: ffb_fast::enums::ApothecaryMode::Defender,
            base: SERIOUS_INJURY,
            armor_broken: true,
            attacker: NO_SLOT,
            request: true,
            kind: ffb_fast::injury::kind::THROW_A_ROCK,
        };
        let ctx = Rep::InjuryRolls {
            defender: 5,
            mode: ffb_fast::enums::ApothecaryMode::Defender,
            kind: ffb_fast::injury::kind::THROW_A_ROCK,
            ty: 0,
            alt: 0,
            armour: 0,
            armour_mods: 0,
            injury: 0,
            injury_mods: 0,
            cas_d16: 12,
            cas_d6: 2,
            cas_mods: 0,
            reducible: 0,
        };
        let first = casualty_parts(12, 2, 0, 0).unwrap().1;
        let taken = casualty_parts(9, 2, 0, 0).unwrap().1;
        assert!(first.is_some() && taken.is_some() && first != taken);
        let mut c = RecCarry::default();
        c.injuries.push(InjuryCarry { ctx, alt: None, modification: 0, reported: true, bound: Some(NO_SLOT), at: None, spot: None, apo_serious: None });
        c.apo_rolls.push((5, Rep::ApothecaryRoll { slot: 5, d16: 9, d6: 2, cas_mods: 0, reducible: 0 }, true));
        assert_eq!(c.injury_applied(injury, SERIOUS_INJURY, true, 2, 1).serious, taken);
        assert!(c.apo_rolls.is_empty());
        assert_eq!(c.injury_applied(injury, SERIOUS_INJURY, true, 2, 1).serious, taken);
        // A context the apothecary did not roll for reads its own roll.
        c.injuries[0].apo_serious = None;
        assert_eq!(c.injury_applied(injury, SERIOUS_INJURY, true, 2, 1).serious, first);
    }

    /// Dauntless and Foul Appearance records: the single block's form without a target, the
    /// multiple block's with the target (and his strength for Dauntless).
    #[test]
    fn dauntless_and_foul_appearance_records_are_the_engines_reports() {
        use ffb_fast::report::{dauntless_mod, RollId};
        use ffb_model::report::report_dauntless_roll::ReportDauntlessRoll;
        use ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll;
        let rec = Rep::Roll { id: RollId::Dauntless, slot: 0, ok: false, roll: 2, minimum: 4, re_rolled: true, mods: dauntless_mod::of(5, NO_SLOT) };
        let engine = ReportDauntlessRoll::new(Some("home_01".into()), false, 2, 4, true, 5, None);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::Roll { id: RollId::Dauntless, slot: 0, ok: true, roll: 6, minimum: 3, re_rolled: false, mods: dauntless_mod::of(4, 40) };
        let engine = ReportDauntlessRoll::new(Some("home_01".into()), true, 6, 3, false, 4, Some("away_01".into()));
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::Roll { id: RollId::FoulAppearance, slot: 40, ok: false, roll: 1, minimum: 2, re_rolled: false, mods: dauntless_mod::of(0, NO_SLOT) };
        let engine = ReportFoulAppearanceRoll::new(Some("away_01".into()), false, 1, 2, false, vec![], None);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::Roll { id: RollId::FoulAppearance, slot: 40, ok: true, roll: 5, minimum: 2, re_rolled: false, mods: dauntless_mod::of(0, 0) };
        let engine = ReportFoulAppearanceRoll::new(Some("away_01".into()), true, 5, 2, false, vec![], Some("home_01".into()));
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
    }

    /// The activation roll records are the engine's reports.
    #[test]
    fn activation_roll_records_are_the_engines_reports() {
        use ffb_model::report as r;
        let cases: Vec<(Rep, Box<dyn IReport>)> = vec![
            (
                Rep::StandUpRoll { slot: 0, ok: false, roll: 3, modifier: 0, re_rolled: true },
                Box::new(r::report_stand_up_roll::ReportStandUpRoll::new(Some("home_01".into()), false, 3, 0, true)),
            ),
            (
                Rep::JumpUpRoll { slot: 40, ok: true, roll: 4, minimum: 2, re_rolled: false },
                Box::new(r::report_jump_up_roll::ReportJumpUpRoll::new(Some("away_01".into()), true, 4, 2, false, vec!["Jump Up".into()])),
            ),
            (
                Rep::BloodLustRoll { slot: 0, ok: false, roll: 1, minimum: 2, re_rolled: false },
                Box::new(r::report_blood_lust_roll::ReportBloodLustRoll::new(Some("home_01".into()), false, 1, 2, false, vec![])),
            ),
            (
                Rep::GettingEvenRoll { slot: 40, ok: true, roll: 5, re_rolled: true, keyword: 17 },
                Box::new(r::bb2025::report_getting_even_roll::ReportGettingEvenRoll::new(Some("away_01".into()), true, 5, 4, true, "Human".into())),
            ),
            (
                Rep::TentaclesShadowingRoll { tentacles: true, defender: 40, roll: 2, ok: false, minimum: 5, re_rolled: true },
                Box::new(r::mixed::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll::new(
                    Some(ffb_model::enums::SkillId::Tentacles),
                    Some("away_01".into()),
                    2,
                    false,
                    5,
                    true,
                )),
            ),
            (
                Rep::TentaclesShadowingRoll { tentacles: false, defender: 0, roll: 4, ok: true, minimum: 4, re_rolled: false },
                Box::new(r::mixed::report_tentacles_shadowing_roll::ReportTentaclesShadowingRoll::new(
                    Some(ffb_model::enums::SkillId::Shadowing),
                    Some("home_01".into()),
                    4,
                    true,
                    4,
                    false,
                )),
            ),
            (
                Rep::AnimalSavagery { slot: 0, target: 40 },
                Box::new(r::mixed::report_animal_savagery::ReportAnimalSavagery::new(Some("home_01".into()), Some("away_01".into()))),
            ),
            (
                Rep::AnimalSavagery { slot: 0, target: NO_SLOT },
                Box::new(r::mixed::report_animal_savagery::ReportAnimalSavagery::new(Some("home_01".into()), None)),
            ),
        ];
        for (rec, engine) in cases {
            assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(engine.as_ref())], "{rec:?}");
        }
    }

    /// `customKeywordSpelling`: a custom keyword rebuilds by its key; the engine's spelling of
    /// that key is the model-view need, another keyword is a difference.
    #[test]
    fn a_custom_keyword_is_held_by_its_key() {
        use ffb_model::report::bb2025::report_getting_even_roll::ReportGettingEvenRoll;
        let mut m = map();
        m.customs = vec!["dark elf".into()];
        let rec = Rep::GettingEvenRoll { slot: 0, ok: true, roll: 6, re_rolled: false, keyword: ffb_fast::state::keyword::OFFICIAL as u8 };
        let fast = engine_json(&[rec], &m).unwrap();
        assert_eq!(fast[0].1.as_ref().unwrap()["keyword"], "dark elf");
        let engine = json(&ReportGettingEvenRoll::new(Some("home_01".into()), true, 6, 4, false, "Dark Elf".into()));
        assert_eq!(model_view_need(&engine, &fast[0]), Some("customKeywordSpelling"));
        let other = json(&ReportGettingEvenRoll::new(Some("home_01".into()), true, 6, 4, false, "Slann".into()));
        assert_eq!(model_view_need(&other, &fast[0]), None);
        let rolled = json(&ReportGettingEvenRoll::new(Some("home_01".into()), true, 5, 4, false, "Dark Elf".into()));
        assert_eq!(model_view_need(&rolled, &fast[0]), None);
        assert!(engine_json(&[Rep::GettingEvenRoll { slot: 0, ok: true, roll: 6, re_rolled: false, keyword: 60 }], &m).is_err());
    }

    /// The blitz target and skill-use records are the engine's reports; a skill use without a
    /// use writes null, a null skill writes null.
    #[test]
    fn select_blitz_target_and_skill_use_records_are_the_engines_reports() {
        use ffb_fast::report::su;
        use ffb_model::model::skill_use::SkillUse;
        use ffb_model::report::mixed::report_select_blitz_target::ReportSelectBlitzTarget;
        use ffb_model::report::report_skill_use::ReportSkillUse;
        let rec = Rep::SelectBlitzTarget { attacker: 0, defender: 40 };
        let engine = ReportSelectBlitzTarget::new(Some("home_01".into()), Some("away_01".into()));
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let skill = ffb_fast::enums::SkillId::FrenziedRush;
        let rec = Rep::SkillUse { slot: 0, skill, used: true, use_: su::GAIN_FRENZY_FOR_BLITZ, null_skill: false };
        let engine = ReportSkillUse::new(Some("home_01".into()), ffb_model::enums::SkillId::FrenziedRush, true, SkillUse::GAIN_FRENZY_FOR_BLITZ);
        assert_eq!(engine_json(&[rec], &map()).unwrap(), vec![json(&engine)]);
        let rec = Rep::SkillUse { slot: NO_SLOT, skill, used: false, use_: su::NONE, null_skill: true };
        let v = engine_json(&[rec], &map()).unwrap()[0].1.clone().unwrap();
        assert_eq!((v["playerId"].is_null(), v["skill"].is_null(), v["skillUse"].is_null()), (true, true, true));
    }

    /// `report::su` holds the engine's `SkillUse` discriminants + 1; every fast skill has its
    /// engine skill.
    #[test]
    fn skill_use_codes_and_skills_match_the_engine() {
        use ffb_fast::report::su;
        use ffb_model::model::skill_use::SkillUse as S;
        for (code, s) in [
            (su::WOULD_NOT_HELP, S::WOULD_NOT_HELP),
            (su::CANCEL_TACKLE, S::CANCEL_TACKLE),
            (su::GAIN_FRENZY_FOR_BLITZ, S::GAIN_FRENZY_FOR_BLITZ),
            (su::STEADY_FOOTING, S::STEADY_FOOTING),
            (su::GAIN_CLAWS_FOR_BLITZ, S::GAIN_CLAWS_FOR_BLITZ),
            (su::AVOID_DODGING, S::AVOID_DODGING),
            (su::ADD_AGILITY_MODIFIER, S::ADD_AGILITY_MODIFIER),
        ] {
            assert_eq!(code, s as u8 + 1, "{s:?}");
            assert_eq!(engine_skill_use(code), Some(s));
        }
        for code in 1..su::COUNT {
            assert_eq!(engine_skill_use(code).map(|s| s as u8 + 1), Some(code));
        }
        assert_eq!(engine_skill_use(su::NONE), None);
        assert_eq!(engine_skill_use(su::COUNT), None);
        for &s in ffb_fast::enums::SkillId::ALL.iter() {
            assert_eq!(engine_skill(s).map(|e| e as u8), Some(s as u8), "{s:?}");
        }
    }

    /// `unzapPlayers`: a turnEnd that gives players back rebuilds with a placeholder each; it is
    /// the model-view need when all else is equal, and a difference otherwise.
    #[test]
    fn unzapped_players_are_a_model_view_need() {
        let recs = [Rep::TurnEnd { scorer: NO_SLOT, fainting: 0, unzapped: 1 }];
        let fast = engine_json(&recs, &map()).unwrap();
        let mut engine = fast[0].clone();
        engine.1.as_mut().unwrap()["unzapArray"] = serde_json::json!([{"playerId": "home_01", "playerKind": "rosterPlayer"}]);
        assert_eq!(model_view_need(&engine, &fast[0]), Some("unzapPlayers"));
        let mut two = engine.clone();
        two.1.as_mut().unwrap()["unzapArray"] = serde_json::json!([{"playerId": "a"}, {"playerId": "b"}]);
        assert_eq!(model_view_need(&two, &fast[0]), None);
        let mut other = engine.clone();
        other.1.as_mut().unwrap()["heatRoll"] = serde_json::json!(3);
        assert_eq!(model_view_need(&other, &fast[0]), None);
        assert!(compare(1, 0, &recs, &[engine], &map()).is_ok());
    }

    /// The team-mate throw family's records are the engine's reports: the throw roll with its
    /// counted modifiers and fields, the Right Stuff landing, the three scatter forms (bounce,
    /// throw, Ball and Chain), the swoop, the Always Hungry and escape rolls, the kick fumble.
    #[test]
    fn the_ttm_records_are_the_engines_reports() {
        use ffb_fast::geom::Coord;
        use ffb_fast::report::{pass_mod, right_stuff_mod, ttm_mod, SkillRollId};
        use ffb_model::enums::Direction;
        use ffb_model::report::{bb2025, mixed};
        let fc = |x, y| ffb_model::types::FieldCoordinate::new(x, y);
        let ttm = 1 << ttm_mod::TZ_SHIFT | ttm_mod::STRONG_ARM | 41 << ttm_mod::THROWN_SHIFT | ttm_mod::SHORT_PASS | (pass_mod::result::INACCURATE as u64) << ttm_mod::RESULT_SHIFT;
        let recs = [
            Rep::Roll { id: RollId::ThrowTeamMate, slot: 0, ok: true, roll: 4, minimum: 3, re_rolled: false, mods: ttm },
            Rep::Roll { id: RollId::RightStuff, slot: 40, ok: false, roll: 2, minimum: 4, re_rolled: true, mods: 2 << right_stuff_mod::TZ_SHIFT | right_stuff_mod::SUBPAR },
            Rep::ScatterPlayer { start: Coord::new(5, 5), end: Coord::new(6, 6), rolls: [4, 0, 0], dirs: [4, 0, 0], n: 1, throw_scatter: 1 },
            Rep::ScatterPlayer { start: Coord::new(5, 5), end: Coord::new(5, 8), rolls: [5, 5, 5], dirs: [5, 5, 5], n: 3, throw_scatter: 2 },
            Rep::ScatterPlayer { start: Coord::new(5, 5), end: Coord::new(4, 5), rolls: [3, 0, 0], dirs: [7, 0, 0], n: 1, throw_scatter: 0 },
            Rep::SwoopDirectionRoll { slot: 40, direction: 3, roll: 2, out: false },
            Rep::SwoopPlayer { start: Coord::new(5, 5), end: Coord::new(8, 5), direction: 3, distance: 3, out: false },
            Rep::SkillRoll { id: SkillRollId::AlwaysHungry, slot: 0, ok: false, roll: 1, minimum: 2, re_rolled: true, other: NO_SLOT },
            Rep::SkillRoll { id: SkillRollId::Escape, slot: 40, ok: true, roll: 5, minimum: 2, re_rolled: false, other: NO_SLOT },
            Rep::KickTeamMateFumble,
        ];
        let out = engine_json(&recs, &map()).unwrap();
        assert_eq!(out.len(), recs.len());
        let names: Vec<&str> = out.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, recs.iter().map(kind).collect::<Vec<_>>());
        let t = out[0].1.as_ref().unwrap();
        assert_eq!(t["thrownPlayerId"], "away_01");
        assert_eq!(t["passingDistance"], "Short Pass");
        let mut mods: Vec<String> = serde_json::from_value(t["rollModifiers"].clone()).unwrap();
        mods.sort();
        assert_eq!(mods, ["1 Tacklezone", "Strong Arm"]);
        let r = out[1].1.as_ref().unwrap();
        let mut mods: Vec<String> = serde_json::from_value(r["rollModifiers"].clone()).unwrap();
        mods.sort();
        assert_eq!(mods, ["2 Tacklezones", "Subpar Throw"]);
        let bounce = ffb_model::report::report_scatter_player::ReportScatterPlayer::new(fc(5, 5), fc(6, 6), vec![Direction::Southeast], vec![4], Some(false));
        assert_eq!(out[2], json(&bounce));
        let chain = ffb_model::report::report_scatter_player::ReportScatterPlayer::new(fc(5, 5), fc(4, 5), vec![Direction::West], vec![3], None);
        assert_eq!(out[4], json(&chain));
        assert_eq!(out[5], json(&bb2025::report_swoop_direction::ReportSwoopDirection::new(Some(Direction::East), 2, "away_01".into(), false)));
        assert_eq!(out[6], json(&bb2025::report_swoop_player::ReportSwoopPlayer::new(fc(5, 5), fc(8, 5), Direction::East, 3, false)));
        assert_eq!(out[9], json(&mixed::report_kick_team_mate_fumble::ReportKickTeamMateFumble::new()));
    }

    /// The skill rolls, the player events and the other single records are the engine's reports.
    #[test]
    fn the_skill_and_event_records_are_the_engines_reports() {
        use ffb_fast::report::{player_event as pe, SkillRollId};
        use ffb_model::report as r;
        let p = |s: &str| Some(s.to_string());
        let recs = [
            Rep::SkillRoll { id: SkillRollId::ProjectileVomit, slot: 0, ok: true, roll: 3, minimum: 2, re_rolled: false, other: 40 },
            Rep::SkillRoll { id: SkillRollId::HypnoticGaze, slot: 0, ok: false, roll: 2, minimum: 3, re_rolled: true, other: 40 },
            Rep::SkillRoll { id: SkillRollId::Animosity, slot: 40, ok: true, roll: 2, minimum: 2, re_rolled: false, other: NO_SLOT },
            Rep::SkillRoll { id: SkillRollId::Chainsaw, slot: 0, ok: false, roll: 1, minimum: 2, re_rolled: false, other: NO_SLOT },
            Rep::SteadyFootingRoll { slot: 40, ok: true, roll: 6, re_rolled: false },
            Rep::PickMeUp { slot: 40, roll: 5, ok: true },
            Rep::StallerDetected { slot: 0 },
            Rep::ThrowAtStallingPlayer { slot: 0, roll: 0, ok: false },
            Rep::SwarmingRoll { team: 1, roll: 2 },
            Rep::HitAndRun { slot: 0, dir: 8 },
            Rep::BreatheFire { slot: 0, defender: 40, roll: 3, re_rolled: false, strong: true, result: 2 },
            Rep::SpecialEffectRoll { effect: 4, slot: 40, roll: 4, ok: true },
            Rep::Fumblerooskie { slot: 0, used: true },
            Rep::BombOutOfBounds,
            Rep::PlayerEvent { slot: 0, code: pe::IS_STALLING, skill: 0 },
            Rep::PlayerEvent { slot: 40, code: pe::GAINS_SKILL, skill: ffb_fast::enums::SkillId::BreakTackle as u8 },
            Rep::PlayerEvent { slot: 40, code: pe::PRAYER, skill: 3 },
        ];
        let out = engine_json(&recs, &map()).unwrap();
        let engine = vec![
            json(&r::mixed::report_projectile_vomit::ReportProjectileVomit::new(p("home_01"), true, 3, 2, false, p("away_01"))),
            json(&r::mixed::report_hypnotic_gaze_roll::ReportHypnoticGazeRoll::new(p("home_01"), false, 2, 3, true, p("away_01"))),
            json(&r::report_animosity_roll::ReportAnimosityRoll::new(p("away_01"), true, 2, 2, false, vec![])),
            json(&r::report_chainsaw_roll::ReportChainsawRoll::new(p("home_01"), false, 1, 2, false, vec![], None)),
            json(&r::bb2025::report_steady_footing_roll::ReportSteadyFootingRoll::new(p("away_01"), true, 6, 6, false)),
            json(&r::mixed::report_pick_me_up::ReportPickMeUp::new(p("away_01"), 5, true)),
            json(&r::mixed::report_staller_detected::ReportStallerDetected::new(p("home_01"))),
            json(&r::mixed::report_throw_at_stalling_player::ReportThrowAtStallingPlayer::new(p("home_01"), 0, false)),
            json(&r::bb2025::report_swarming_roll::ReportSwarmingRoll::new("teamAway".into(), 2)),
            json(&r::mixed::report_hit_and_run::ReportHitAndRun::new(p("home_01"), Some(ffb_model::enums::Direction::Northwest))),
            json(&r::mixed::report_breathe_fire::ReportBreatheFire::new(p("home_01"), false, 3, 3, false, p("away_01"), true, "NO_EFFECT".into())),
            json(&r::report_special_effect_roll::ReportSpecialEffectRoll::new(ffb_model::model::special_effect::SpecialEffect::BOMB, p("away_01"), 4, true)),
            json(&r::mixed::report_fumblerooskie::ReportFumblerooskie::new(p("home_01"), true)),
            json(&r::report_bomb_out_of_bounds::ReportBombOutOfBounds::new()),
            json(&r::mixed::report_player_event::ReportPlayerEvent::new(p("home_01"), p("is stalling"))),
            json(&r::mixed::report_player_event::ReportPlayerEvent::new(p("away_01"), p("gains Break Tackle"))),
            json(&r::mixed::report_player_event::ReportPlayerEvent::new(p("away_01"), p(" gains Stab"))),
        ];
        assert_eq!(out, engine);
        for (rec, (name, _)) in recs.iter().zip(&out) {
            assert_eq!(kind(rec), name, "{rec:?}");
            assert!(PORTED.contains(&kind(rec)), "{rec:?}");
        }
    }

    /// The F17.1 star, inducement and end-game records (MVPs, Leader, jump, rock, keg, chomp,
    /// Dwarfen Wisdom, trap door, Raiding Party, Saboteur, Baleful Hex, Blastin', Indomitable,
    /// Catch of the Day, Look Into My Eyes) are the engine's reports.
    #[test]
    fn the_star_inducement_and_end_game_records_are_the_engines_reports() {
        use ffb_fast::report::{jump_mod as jm, RollId, SkillRollId};
        use ffb_model::report as r;
        let p = |s: &str| Some(s.to_string());
        let recs = [
            Rep::MostValuablePlayers { home: [0, NO_SLOT], away: [41, 40] },
            Rep::Leader { team: 1, available: true },
            Rep::Leader { team: 0, available: false },
            Rep::Roll { id: RollId::Jump, slot: 0, ok: true, roll: 4, minimum: 3, re_rolled: false, mods: 2 << jm::TZ_SHIFT | 1 << jm::PT_SHIFT | jm::VERY_LONG_LEGS | jm::LEAP | jm::DIVING_TACKLE },
            Rep::Roll { id: RollId::Jump, slot: 40, ok: false, roll: 1, minimum: 2, re_rolled: true, mods: 0 },
            Rep::ThrowAtPlayer { slot: 40, roll: 5, ok: true },
            Rep::ThrownKeg { slot: 0, target: NO_SLOT, roll: 1, ok: false, fumble: true },
            Rep::ThrownKeg { slot: 0, target: 40, roll: 4, ok: true, fumble: false },
            Rep::SkillRoll { id: SkillRollId::Chomp, slot: 0, ok: true, roll: 3, minimum: 3, re_rolled: true, other: 40 },
            Rep::SkillRoll { id: SkillRollId::Chomp, slot: 0, ok: false, roll: 2, minimum: 3, re_rolled: false, other: NO_SLOT },
            Rep::DwarfenWisdomRoll { team: 0, roll: 3, amount: 2 },
            Rep::TrapDoor { slot: 40, roll: 1, escaped: false },
            Rep::RaidingParty { slot: 0, other: 1, dir: 3 },
            Rep::RaidingParty { slot: 0, other: 1, dir: 0 },
            Rep::SkillRoll { id: SkillRollId::Saboteur, slot: 40, ok: true, roll: 4, minimum: 4, re_rolled: false, other: NO_SLOT },
            Rep::SkillRoll { id: SkillRollId::BalefulHex, slot: 0, ok: false, roll: 1, minimum: 2, re_rolled: false, other: 40 },
            Rep::ThenIStartedBlastin { slot: 0, target: 40, roll: 1, ok: false, fumble: true },
            Rep::ThenIStartedBlastin { slot: 0, target: 41, roll: 0, ok: true, fumble: false },
            Rep::Indomitable { slot: 0, defender: 40 },
            Rep::SkillRoll { id: SkillRollId::CatchOfTheDay, slot: 0, ok: false, roll: 2, minimum: 3, re_rolled: true, other: NO_SLOT },
            Rep::SkillRoll { id: SkillRollId::LookIntoMyEyes, slot: 40, ok: true, roll: 2, minimum: 2, re_rolled: false, other: NO_SLOT },
        ];
        let mut m = map();
        m.ids[1] = "home_02".into();
        m.ids[41] = "away_02".into();
        let out = engine_json(&recs, &m).unwrap();
        let engine = vec![
            json(&r::report_most_valuable_players::ReportMostValuablePlayers::new(vec!["home_01".into()], vec!["away_02".into(), "away_01".into()])),
            json(&r::report_leader::ReportLeader::new("teamAway".into(), ffb_model::enums::LeaderState::Available)),
            json(&r::report_leader::ReportLeader::new("teamHome".into(), ffb_model::enums::LeaderState::None)),
            json(&r::report_jump_roll::ReportJumpRoll::new(
                p("home_01"),
                true,
                4,
                3,
                false,
                ["2 Tacklezones", "1 Prehensile Tail", "Very Long Legs", "Leap", "Diving Tackle"].map(String::from).to_vec(),
            )),
            json(&r::report_jump_roll::ReportJumpRoll::new(p("away_01"), false, 1, 2, true, vec![])),
            json(&r::bb2025::report_throw_at_player::ReportThrowAtPlayer::new("away_01".into(), 5, true)),
            json(&r::mixed::report_thrown_keg::ReportThrownKeg::new(p("home_01"), None, 1, false, true)),
            json(&r::mixed::report_thrown_keg::ReportThrownKeg::new(p("home_01"), p("away_01"), 4, true, false)),
            json(&r::bb2025::report_chomp_roll::ReportChompRoll::new(p("home_01"), true, 3, 3, true, "home_01".into(), "away_01".into())),
            json(&r::bb2025::report_chomp_roll::ReportChompRoll::new(p("home_01"), false, 2, 3, false, "home_01".into(), String::new())),
            json(&r::bb2025::report_dwarfen_wisdom_roll::ReportDwarfenWisdomRoll::new("teamHome".into(), 3, 2)),
            json(&r::mixed::report_trap_door::ReportTrapDoor::new(p("away_01"), 1, false)),
            json(&r::mixed::report_raiding_party::ReportRaidingParty::new(p("home_01"), p("home_02"), Some(ffb_model::enums::Direction::East))),
            json(&r::mixed::report_raiding_party::ReportRaidingParty::new(p("home_01"), p("home_02"), None)),
            json(&r::bb2025::report_saboteur_roll::ReportSaboteurRoll::new(p("away_01"), true, 4, 4, false)),
            json(&r::mixed::report_baleful_hex_roll::ReportBalefulHexRoll::new(p("home_01"), false, 1, 2, false, p("away_01"))),
            json(&r::mixed::report_then_i_started_blastin::ReportThenIStartedBlastin::new(p("home_01"), p("away_01"), 1, false, true)),
            json(&r::mixed::report_then_i_started_blastin::ReportThenIStartedBlastin::new(p("home_01"), p("away_02"), 0, true, false)),
            json(&r::mixed::report_indomitable::ReportIndomitable::new(p("home_01"), p("away_01"))),
            json(&r::mixed::report_catch_of_the_day_roll::ReportCatchOfTheDayRoll::new(p("home_01"), false, 2, 3, true)),
            json(&r::mixed::report_look_into_my_eyes_roll::ReportLookIntoMyEyesRoll::new(p("away_01"), true, 2, 2, false)),
        ];
        assert_eq!(out, engine);
        for (rec, (name, _)) in recs.iter().zip(&out) {
            assert_eq!(kind(rec), name, "{rec:?}");
            assert!(PORTED.contains(&kind(rec)), "{rec:?}");
        }
    }

    /// (F17.1 pregame/postgame window) The pregame, inducement and end-game records are the
    /// engine's reports.
    #[test]
    fn the_pregame_and_postgame_records_are_the_engines_reports() {
        use ffb_fast::state::ity;
        use ffb_model::report as r;
        let p = |s: &str| Some(s.to_string());
        let recs = [
            Rep::FanFactor { team: 0, roll: 4, dedicated: 3 },
            Rep::FreePettyCash { team: 1, gold: 120_000 },
            Rep::PrayerAmount { tv_home: 1_000, tv_away: 1_250, amount: 1, home: true },
            Rep::PrayerWasted { roll: 3, blessing: false, slot: NO_SLOT },
            Rep::MasterChefRoll { team: 1, dice: [4, 2, 6], stolen: 2 },
            Rep::RiotousRookies { team: 0, d1: 2, d2: 3 },
            Rep::PenaltyShootout { roll_home: 5, roll_away: 3, home: 1, away: 0 },
            Rep::PenaltyShootout { roll_home: 2, roll_away: 2, home: 1, away: 0 },
            Rep::PenaltyShootout { roll_home: 1, roll_away: 4, home: 2, away: 3 },
            Rep::Winnings { score: [2, 1], attendance: 10, stalled: 0b10 },
            Rep::KickoffActivationsCount { amount: 2, available: 5, limit: 3 },
            Rep::KickoffActivationsExhausted { limit_reached: true },
            Rep::BiasedRef { spotted: true, roll: 5 },
            Rep::Inducement { team: 0, kind: ity::WANDERING_APOTHECARIES as u8, value: 1 },
            Rep::Inducement { team: 1, kind: ity::EXTRA_TEAM_TRAINING as u8, value: 2 },
            Rep::Inducement { team: 1, kind: ity::BRETONNIAN_PASTRIES as u8, value: 1 },
            Rep::BretonnianPastriesRoll { slot: 40, roll: 1 },
            Rep::WeatherMageRoll { d1: 3, d2: 5 },
            Rep::WeatherMageResult { modifier: 2, new: 2, effect: 0, old: 0 },
            Rep::WeatherMageResult { modifier: 0, new: 4, effect: 2, old: 4 },
            Rep::PumpUpTheCrowdLost { team: 0, amount: 1 },
            Rep::ShowStarLost { team: 1, amount: 1 },
            Rep::PumpUpTheCrowdReRoll { attacker: 0 },
            Rep::ShowStarReRoll { scorer: 40 },
            Rep::ShowStarReRoll { scorer: NO_SLOT },
            Rep::AllYouCanEatRoll { slot: 0, roll: 3, re_rolled: true },
        ];
        let out = engine_json(&recs, &map()).unwrap();
        // Fast weather 0 / 2 / 4: the engine's weathers of rolls 2 / 7 / 12.
        let w = |roll: i32| p(ffb_model::enums::Weather::for_roll(roll).name());
        use r::mixed::report_weather_mage_result::{ReportWeatherMageResult, WeatherMageEffect};
        let engine = vec![
            json(&r::mixed::report_fan_factor::ReportFanFactor::new(4, 3, p("teamHome"))),
            json(&r::mixed::report_free_petty_cash::ReportFreePettyCash::new(p("teamAway"), 120_000)),
            json(&r::mixed::report_prayer_amount::ReportPrayerAmount::new(1_000, 1_250, 1, true)),
            json(&r::mixed::report_prayer_wasted::ReportPrayerWasted::new(p(ffb_model::inducement::bb2025::prayer::Prayer::VALUES[2].get_name()), None)),
            json(&r::report_master_chef_roll::ReportMasterChefRoll::new("teamAway".into(), vec![4, 2, 6], 2)),
            json(&r::report_riotous_rookies::ReportRiotousRookies::new(vec![2, 3], 6, "teamHome".into())),
            json(&r::mixed::report_penalty_shootout::ReportPenaltyShootout::new(5, 1, 3, 0, Some(true), p("1st"), None)),
            json(&r::mixed::report_penalty_shootout::ReportPenaltyShootout::new(2, 1, 2, 0, None, p("2nd"), None)),
            json(&r::mixed::report_penalty_shootout::ReportPenaltyShootout::new(1, 2, 4, 3, Some(false), p("5th"), p("teamAway"))),
            // (2 + 1 + 5) and (1 + 0 + 5) times 10,000: the away team stalled.
            json(&r::mixed::report_winnings::ReportWinnings::new(80_000, 60_000)),
            json(&r::mixed::report_kickoff_sequence_activations_count::ReportKickoffSequenceActivationsCount::new(2, 5, 3)),
            json(&r::mixed::report_kickoff_sequence_activations_exhausted::ReportKickoffSequenceActivationsExhausted::new(true)),
            json(&r::mixed::report_biased_ref::ReportBiasedRef::new(true, 5)),
            json(&r::report_inducement::ReportInducement::new("teamHome".into(), "wanderingApothecaries".into(), 1)),
            json(&r::report_inducement::ReportInducement::new("teamAway".into(), "extraTeamTraining".into(), 2)),
            json(&r::report_inducement::ReportInducement::new("teamAway".into(), "bretonnianPastries".into(), 1)),
            json(&r::bb2025::report_bretonnian_pastries_roll::ReportBretonnianPastriesRoll::new(p("teamAway"), p("away_01"), 1, false)),
            json(&r::mixed::report_weather_mage_roll::ReportWeatherMageRoll::new(vec![3, 5])),
            json(&ReportWeatherMageResult::new(2, w(7), Some(WeatherMageEffect::CHANGED), w(2))),
            json(&ReportWeatherMageResult::new(0, w(12), Some(WeatherMageEffect::NO_CHOICE), w(12))),
            json(&r::mixed::report_pump_up_the_crowd_re_rolls_lost::ReportPumpUpTheCrowdReRollsLost::new(p("teamHome"), 1)),
            json(&r::mixed::report_show_star_re_rolls_lost::ReportShowStarReRollsLost::new(p("teamAway"), 1)),
            json(&r::mixed::report_pump_up_the_crowd_re_roll::ReportPumpUpTheCrowdReRoll::new(p("home_01"))),
            json(&r::mixed::report_show_star_re_roll::ReportShowStarReRoll::new(p("away_01"))),
            json(&r::mixed::report_show_star_re_roll::ReportShowStarReRoll::new(None)),
            json(&r::mixed::report_all_you_can_eat_roll::ReportAllYouCanEatRoll::new(p("home_01"), false, 3, 4, true)),
        ];
        assert_eq!(out, engine);
        for (rec, (name, _)) in recs.iter().zip(&out) {
            assert_eq!(kind(rec), name, "{rec:?}");
            assert!(PORTED.contains(&kind(rec)), "{rec:?}");
        }
    }

    /// The roster data of the pregame records (the team's name, the hired player's name, the
    /// dedicated fans) are model-view needs: the placeholder matches whatever the engine says,
    /// and any other field that differs is a difference.
    #[test]
    fn the_pregame_roster_fields_are_model_view_needs() {
        use ffb_model::report as r;
        for need in ["teamName", "hireName", "dedicatedFans"] {
            assert!(MODEL_VIEW_NEEDS.contains(&need), "{need}");
        }
        let fast = engine_json(&[Rep::PrayerRoll { roll: 5, home: false }], &map()).unwrap();
        let engine = json(&r::bb2025::report_prayer_roll::ReportPrayerRoll::new("Away Team".into(), 5, false));
        assert_eq!(model_view_need(&engine, &fast[0]), Some("teamName"));
        let other = json(&r::bb2025::report_prayer_roll::ReportPrayerRoll::new("Away Team".into(), 4, false));
        assert_eq!(model_view_need(&other, &fast[0]), None);
        let fast = engine_json(&[Rep::DoubleHiredStarPlayer, Rep::DoubleHiredStaff], &map()).unwrap();
        let star = json(&r::report_double_hired_star_player::ReportDoubleHiredStarPlayer::new("Griff Oberwald".into()));
        let staff = json(&r::mixed::report_double_hired_staff::ReportDoubleHiredStaff::new(Some("Ayleen Andar".into())));
        assert_eq!((model_view_need(&star, &fast[0]), model_view_need(&staff, &fast[1])), (Some("hireName"), Some("hireName")));
        let fast = engine_json(&[Rep::DedicatedFans { rolls: [4, 2], winner: 1 }], &map()).unwrap();
        let fans = json(&r::mixed::report_dedicated_fans::ReportDedicatedFans::new(4, 1, 2, -1, None, false));
        assert_eq!(model_view_need(&fans, &fast[0]), Some("dedicatedFans"));
        let wrong = json(&r::mixed::report_dedicated_fans::ReportDedicatedFans::new(3, 1, 2, -1, None, false));
        assert_eq!(model_view_need(&wrong, &fast[0]), None);
        // A draw: no rolls, nothing from the roster.
        let draw = engine_json(&[Rep::DedicatedFans { rolls: [0, 0], winner: 0 }], &map()).unwrap();
        assert_eq!(draw[0], json(&r::mixed::report_dedicated_fans::ReportDedicatedFans::new(0, 0, 0, 0, None, false)));
    }

    /// The carry: the counts of a purchase join the bought report (a double hire takes one off
    /// both teams' stars or staff), and a stalling throw marks the staller's team in the winnings.
    #[test]
    fn the_carry_fills_the_bought_and_winnings_reports() {
        let mut d = Rec::new(SeededDice::new(1));
        d.report(Rep::InducementsBoughtSet { team: 0, other: 2, staff: 1, stars: 1, mercs: 0 });
        d.report(Rep::InducementsBoughtSet { team: 1, other: 0, staff: -1, stars: 2, mercs: 1 });
        d.report(Rep::DoubleHiredStarPlayer);
        let bought = |team| Rep::PrayersAndInducementsBought { team, inducements: 0, stars: 0, mercs: 0, gold: 50_000, new_tv: 1_100 };
        d.report(bought(0));
        d.report(bought(1));
        d.report(Rep::ThrowAtStallingPlayer { slot: 40, roll: 6, ok: true });
        d.report(Rep::Res(ffb_fast::report::Res::Stalled { home: false }));
        d.report(Rep::Winnings { score: [1, 1], attendance: 8, stalled: 0 });
        assert_eq!(
            d.recs,
            vec![
                Rep::DoubleHiredStarPlayer,
                Rep::PrayersAndInducementsBought { team: 0, inducements: 3, stars: 0, mercs: 0, gold: 50_000, new_tv: 1_100 },
                Rep::PrayersAndInducementsBought { team: 1, inducements: 0, stars: 1, mercs: 1, gold: 50_000, new_tv: 1_100 },
                Rep::ThrowAtStallingPlayer { slot: 40, roll: 6, ok: true },
                Rep::Winnings { score: [1, 1], attendance: 8, stalled: 0b10 },
            ]
        );
        assert!(STATE_GAPS.contains(&"inducementsBought") && STATE_GAPS.contains(&"stalledTeams"));
    }

    /// (m39 t_bncrush) A fast game entered again: a rock the engine threw before the entry is
    /// carried into the winnings (the engine's `stalled` marks seed the host carry at the entry
    /// only), and a rock the fast game throws itself sets its team without help.
    #[test]
    fn a_stall_before_an_entry_is_carried_and_a_native_one_needs_no_help() {
        let mut result = ffb_model::model::game_result::GameResult::default();
        result.away.stalled = true;
        let prayers = ffb_model::model::prayer_state::PrayerState::default();
        let winnings = Rep::Winnings { score: [1, 1], attendance: 8, stalled: 0 };
        // Before the entry: the away team stalled in the engine.
        let entered = RecCarry { host: crate::host::carry::HostCarry::from_parts(&result, &prayers, &map()), ..RecCarry::default() };
        let mut d = Rec::with_carry(SeededDice::new(1), entered);
        d.report(winnings);
        assert_eq!(d.recs, vec![Rep::Winnings { score: [1, 1], attendance: 8, stalled: 0b10 }]);
        // Natively: an entry with nothing from the engine, the fast game's own throw at home.
        let mut d = Rec::with_carry(SeededDice::new(1), RecCarry::default());
        d.report(Rep::ThrowAtStallingPlayer { slot: 0, roll: 1, ok: false });
        d.report(Rep::Res(ffb_fast::report::Res::Stalled { home: true }));
        d.report(winnings);
        assert_eq!(d.recs[1], Rep::Winnings { score: [1, 1], attendance: 8, stalled: 0b01 });
    }

    /// The raised player's position name is roster data: the placeholder is the
    /// `raisePositionName` need, and anything else that differs is not.
    #[test]
    fn the_raise_dead_record_names_its_position_by_the_model_view() {
        let mut m = map();
        m.ids[41] = "away_02".into();
        let fast = engine_json(&[Rep::RaiseDead { slot: 41, nurgles_rot: true }], &m).unwrap();
        assert_eq!(kind(&Rep::RaiseDead { slot: 41, nurgles_rot: true }), "raiseDead");
        assert!(PORTED.contains(&"raiseDead") && MODEL_VIEW_NEEDS.contains(&"raisePositionName"));
        let engine = json(&ffb_model::report::report_raise_dead::ReportRaiseDead::new("away_02".into(), Some("Rotter".into()), true));
        assert_eq!(model_view_need(&engine, &fast[0]), Some("raisePositionName"));
        let other = json(&ffb_model::report::report_raise_dead::ReportRaiseDead::new("away_02".into(), Some("Rotter".into()), false));
        assert_eq!(model_view_need(&other, &fast[0]), None);
    }

    /// The punt, the placed ball and the bribe records are the engine's reports.
    #[test]
    fn the_punt_place_and_bribe_records_are_the_engines_reports() {
        use ffb_model::enums::Direction;
        use ffb_model::report as r;
        let recs = [
            Rep::PuntDirection { slot: 0, direction: 0, roll: 0, out: true },
            Rep::PuntDirection { slot: 0, direction: 3, roll: 4, out: false },
            Rep::PuntDistance { roll: 5, out: true },
            Rep::PlaceBallDirection { slot: 40, dir: 6 },
            Rep::BribesRoll { slot: 40, ok: false, roll: 1 },
        ];
        let engine = vec![
            json(&r::bb2025::report_punt_direction::ReportPuntDirection::new(None, 0, "home_01".into(), true)),
            json(&r::bb2025::report_punt_direction::ReportPuntDirection::new(Some(Direction::East), 4, "home_01".into(), false)),
            json(&r::bb2025::report_punt_distance::ReportPuntDistance::new(5, true)),
            json(&r::mixed::report_place_ball_direction::ReportPlaceBallDirection::new(Some("away_01".into()), Some(Direction::Southwest))),
            json(&r::report_bribes_roll::ReportBribesRoll::new("away_01".into(), false, 1)),
        ];
        let out = engine_json(&recs, &map()).unwrap();
        assert_eq!(out, engine);
        for (rec, (name, _)) in recs.iter().zip(&out) {
            assert_eq!(kind(rec), name, "{rec:?}");
            assert!(PORTED.contains(&kind(rec)), "{rec:?}");
        }
    }

    /// `dir_code` is the engine's direction of a step (`Direction::from_coords`, North for none).
    #[test]
    fn dir_code_is_the_engines_direction() {
        use ffb_model::enums::Direction;
        for (dx, dy) in [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, 0)] {
            let want = Direction::from_coords(5, 5, 5 + dx, 5 + dy).unwrap_or(Direction::North);
            assert_eq!(Direction::for_roll(ffb_fast::report::dir_code(dx, dy) as i32), Some(want), "{dx},{dy}");
        }
    }
}
