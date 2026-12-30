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
pub const PORTED: &[&str] = &["goForItRoll", "pickUpRoll", "dodgeRoll", "playerAction", "turnEnd", "block", "blockRoll", "blockReRoll", "blockChoice"];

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
}

impl<D: Dice> Rec<D> {
    pub fn new(d: D) -> Rec<D> {
        Rec { d, recs: Vec::new(), carry: RecCarry::default() }
    }

    /// Recording dice that go on from `carry` (the comparison's copy, one apply after another).
    pub fn with_carry(d: D, carry: RecCarry) -> Rec<D> {
        Rec { d, recs: Vec::new(), carry }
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
        match r {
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
            Rep::TurnEndKo { slot, recovered, roll, bonus, .. } => {
                let bugmans = self.carry.bugmans[!ffb_fast::board::is_home_slot(slot) as usize];
                self.recs.push(Rep::TurnEndKo { slot, recovered, roll, bonus, bugmans });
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
    let h = m.apply::<RecRules>(&mut ctx, a, fx);
    (h, m, ctx)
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
    };
    // The modifiers named by a number: (mask, shift, singular, plural).
    let counted: &[(u64, u32, &str, &str)] = match id {
        RollId::GoForIt => &[],
        RollId::PickUp => {
            use ffb_fast::report::pickup_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones")]
        }
        RollId::Dodge => {
            use ffb_fast::report::dodge_mod as m;
            &[(m::TZ_MASK, m::TZ_SHIFT, "Tacklezone", "Tacklezones"), (m::PT_MASK, m::PT_SHIFT, "Prehensile Tail", "Prehensile Tails")]
        }
    };
    let mut out = Vec::new();
    let mut left = bits;
    if id == RollId::PickUp {
        left &= !ffb_fast::report::pickup_mod::SECURE;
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
    }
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
            Rep::KoBonusBugmans { .. } => continue,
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
                if unzapped != 0 {
                    return Err(format!("turnEnd: {unzapped} unzapped players (their whole players are not rebuilt)"));
                }
                Box::new(ReportTurnEnd::new(
                    player_id(map, scorer),
                    std::mem::take(&mut kos),
                    std::mem::take(&mut heats),
                    Vec::new(),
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
        };
        out.push((report.get_id().get_name().to_string(), report.to_json()));
    }
    if !kos.is_empty() || !heats.is_empty() {
        return Err("turnEnd: items without their report".into());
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
pub const STATE_GAPS: &[&str] = &["koBonusSplit", "blockChoiceDice"];

/// Compares the fast records of one apply with the engine's reports of it. `Err`: the first
/// difference (also tallied).
pub(crate) fn compare(seed: u64, d: usize, recs: &[Rep], engine: &[EngineReport], map: &SlotMap) -> Result<(), String> {
    let fast = engine_json(recs, map);
    let is_ported = |k: &str| PORTED.contains(&k);
    let engine_p: Vec<&EngineReport> = engine.iter().filter(|(k, _)| is_ported(k)).collect();
    let mut verdict = Ok(());
    with_tally(|t| {
        t.decisions += 1;
        for (k, _) in engine.iter().filter(|(k, _)| !is_ported(k)) {
            *t.todo.entry(k.clone()).or_default() += 1;
        }
        let fast = match fast {
            Ok(f) => f,
            Err(e) => {
                t.rebuild_failures += 1;
                verdict = Err(format!("a record does not rebuild: {e}"));
                return;
            }
        };
        for (k, _) in fast.iter().filter(|(k, _)| !is_ported(k)) {
            *t.partial.entry(k.clone()).or_default() += 1;
        }
        let fast_p: Vec<&EngineReport> = fast.iter().filter(|(k, _)| is_ported(k)).collect();
        let n = engine_p.len().max(fast_p.len());
        for i in 0..n {
            match (engine_p.get(i), fast_p.get(i)) {
                (Some(e), Some(f)) if e == f => {
                    t.ported.entry(e.0.clone()).or_default()[0] += 1;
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
        t.equal += 1;
    });
    if let Err(e) = &verdict {
        with_tally(|t| {
            if t.examples.len() < EXAMPLES {
                t.examples.push(format!("seed {seed} decision {d}: {e}"));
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
        "REPORTS decisions={} equal={} differences={} rebuild_failures={} copy_differs={} ported_kinds={} todo_kinds={}",
        t.decisions,
        t.equal,
        differences,
        t.rebuild_failures,
        t.copy_differs,
        PORTED.len(),
        t.todo.len()
    )
    .unwrap();
    for k in PORTED {
        let v = t.ported.get(*k).copied().unwrap_or_default();
        writeln!(s, "REPORTKIND {k} equal={} differences={}", v[0], v[1]).unwrap();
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

    /// The comparison finds a changed field and a missing report, and passes an equal one; the
    /// engine's kinds that are not ported are only counted.
    #[test]
    fn the_comparison_finds_differences() {
        use ffb_model::report::report_go_for_it_roll::ReportGoForItRoll;
        let rec = Rep::Roll { id: RollId::GoForIt, slot: 0, ok: true, roll: 4, minimum: 2, re_rolled: false, mods: 0 };
        let same = json(&ReportGoForItRoll::new(Some("home_01".into()), true, 4, 2, false, vec![]));
        let other = json(&ReportGoForItRoll::new(Some("home_01".into()), true, 5, 2, false, vec![]));
        let unported = ("passRoll".to_string(), None);
        assert!(compare(1, 0, &[rec], &[same.clone(), unported.clone()], &map()).is_ok());
        assert!(compare(1, 1, &[rec], &[other], &map()).is_err());
        assert!(compare(1, 2, &[], &[same], &map()).is_err());
        assert!(compare(1, 3, &[rec], &[unported], &map()).is_err());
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
}
