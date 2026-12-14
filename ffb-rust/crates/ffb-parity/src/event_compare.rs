//! FINISH_BACKLOG R2.2: the `GameEvent` stream in the gate.
//!
//! Java has no `GameEvent`; it is the Rust engine's output channel for what Java sends with
//! `server.sendXxx` / reports, read by the GUI server and the coverage census. Its Java counterpart
//! is the report stream. An event kind that the engine emits exactly once per Java report of one
//! id is checked here: per game, the number of Rust events of the kind must equal the number of
//! Java reports of the id. Nothing else did check it: a bb2016 `heatExhaustion` event fell from
//! 39,407 to 0 with every gate green.
//!
//! `PAIRS` holds only kinds measured 1:1 (equal counts in every game of the 2026-12-05 sample, 32
//! games over three editions) whose names say the same thing. A kind whose count differs from a
//! same-named report is listed in `NOT_PAIRED` with the reason, so a new kind is a decision, not
//! an accident.
use crate::log_format::{java_reports_path_for, rust_events_path_for, rust_reports_path_for};
use std::collections::HashMap;

/// (GameEvent `type`, Java `reportId`).
pub const PAIRS: &[(&str, &str)] = &[
    // R2.2b: bb2016's Always Hungry step emitted neither this nor escapeRoll.
    ("alwaysHungry", "alwaysHungryRoll"),
    ("animosityRoll", "animosityRoll"),
    ("apothecaryRoll", "apothecaryRoll"),
    // R2.2b: bridged from every argue report (StepEndTurn's argue had no event).
    ("argueTheCall", "argueTheCall"),
    // R2.2b: bb2016's Dodge-skill re-roll dropped the first roll's event.
    ("dodgeRoll", "dodgeRoll"),
    // R2.2b: bridged from the report (bb2016 / bb2025 had no event).
    ("blitzRoll", "blitzRoll"),
    ("bloodLustRoll", "bloodLustRoll"),
    ("bombOutOfBounds", "bombOutOfBounds"),
    ("catchRoll", "catchRoll"),
    ("chainsawRoll", "chainsawRoll"),
    ("cheeringFans", "cheeringFans"),
    ("coinThrow", "coinThrow"),
    // R2.2b: bridged from every report (Take Root and Animal Savagery had no event; the no-roll
    // re-entry after a declined re-roll invented one).
    ("confusionRoll", "confusionRoll"),
    ("dodgySnackRoll", "dodgySnackRoll"),
    ("escapeRoll", "escapeRoll"),
    ("foul", "foul"),
    ("foulAppearanceRoll", "foulAppearanceRoll"),
    ("goForItRoll", "goForItRoll"),
    ("handOver", "handOver"),
    ("hitAndRun", "hitAndRun"),
    ("hypnoticGazeRoll", "hypnoticGazeRoll"),
    // R2.2b: bb2025 StepApothecary's DO_REQUEST return dropped the pre-regeneration event.
    ("injury", "injury"),
    ("interceptionRoll", "interceptionRoll"),
    ("jumpUpRoll", "jumpUpRoll"),
    ("kickoffDodgySnack", "kickoffDodgySnack"),
    ("kickoffOfficiousRef", "kickoffOfficiousRef"),
    // R2.2b: the mixed report is bridged; bb2016 keeps its own per-player event variant.
    ("kickoffPitchInvasion|kickoffPitchInvasionBb2016", "kickoffPitchInvasion"),
    ("kickoffResultEvent", "kickoffResult"),
    ("kickoffRiot", "kickoffRiot"),
    ("kickoffScatter", "kickoffScatter"),
    ("kickoffThrowARock", "kickoffThrowARock"),
    ("kickoffTimeout", "kickoffTimeout"),
    ("passDeviate", "passDeviate"),
    ("passRoll", "passRoll"),
    ("pettyCash", "pettyCash"),
    ("pickMeUpRoll", "pickMeUp"),
    ("pickupRoll", "pickUpRoll"),
    ("playerAction", "playerAction"),
    ("prayerRoll", "prayerRoll"),
    ("projectileVomitRoll", "projectileVomit"),
    ("quickSnapRoll", "quickSnapRoll"),
    ("reRoll", "reRoll"),
    ("receiveChoice", "receiveChoice"),
    ("refereeSpotsFoul", "referee"),
    // R2.2b: bridged from the reports (bb2016 Right Stuff, some regeneration paths had none).
    ("regenerationRoll", "regenerationRoll"),
    ("rightStuffRoll", "rightStuffRoll"),
    // R2.2b: kickoff gust, missed pass and bomb bounce scattered with no event.
    ("scatterBall", "scatterBall"),
    // R2.2b: the TTM scatter reported without an event (Ball & Chain had one per square).
    ("scatterPlayer", "scatterPlayer"),
    ("selectBlitzTarget", "selectBlitzTarget"),
    ("selectGazeTarget", "selectGazeTarget"),
    // R2.2b: StepBlockChoice's hand-built SkillUse events (Dodge / Tackle) doubled the bridged
    // ones from the reports, landing in another apply; removed, the bridge alone is Java's set.
    ("skillUse", "skillUse"),
    ("solidDefenceRoll", "solidDefenceRoll"),
    // R2.2b: bridged from ReportSpecialEffectRoll.
    ("spellEffectRoll", "spellEffectRoll"),
    ("standUpRoll", "standUpRoll"),
    ("startHalf", "startHalf"),
    ("throwIn", "throwIn"),
    ("throwTeamMateRoll", "throwTeamMateRoll"),
    ("turnEnd", "turnEnd"),
];

/// Same-named kinds whose counts differ from Java's reports in the sample. "R2.2b" = still open
/// in FINISH_BACKLOG R2.2b (a Rust emit gap to fix, or not 1:1 by design, to be decided per kind).
pub const NOT_PAIRED: &[(&str, &str)] = &[
    // Not 1:1 by design: one event per Animal Savagery roll (the roll is also a confusionRoll
    // report and event); Java's animalSavagery report names the lash-out target only.
    ("animalSavagery", "one event per roll; Java reports the lash-out target"),
    // Not 1:1 by design: the event is one per block ACTION (the coverage census counts block
    // actions with it); Java writes ReportBlock on every roll, re-rolls included.
    ("block", "one event per block action; Java reports every roll"),
    // Not 1:1 by design: one event per push; Java's ReportPushback marks only special push modes.
    ("pushback", "one event per push; Java reports special push modes only"),
    // Not 1:1 by design: one event per banned player; Java's report lists every rolled weapon.
    ("secretWeaponBan", "one event per banned player; one Java report lists all"),
    // Not 1:1 by design: one result event per team in every edition; Java reports a winnings ROLL
    // only in bb2016 (bb2020 / bb2025 winnings have no die), both teams in one report.
    ("winningsRoll", "one result event per team; Java: one bb2016 report for both"),
];

#[derive(Debug)]
pub struct EventCompare {
    /// (event kind, rust events, java reports) for every pair whose counts differ.
    pub differ: Vec<(&'static str, usize, usize)>,
    /// UPSTREAM_BACKLOG U6.1: the first step whose paired events differ from the Rust reports of
    /// that step, as (step index, event kind, rust events, rust reports). The Rust reports stand
    /// for Java's here: the REPORTS line proves them equal in order and payload; Java's own `i`
    /// is one higher on about half the reports, so it cannot anchor a step. `None` when equal, or
    /// when the event file has no `i` (written before U6.1).
    pub step_differ: Option<(u64, &'static str, usize, usize)>,
}

impl EventCompare {
    pub fn is_clean(&self) -> bool {
        self.differ.is_empty() && self.step_differ.is_none()
    }
}

fn steps(path: &str, key: &str) -> Option<Vec<(u64, String)>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = Vec::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: serde_json::Value = serde_json::from_str(l).ok()?;
        let (Some(k), Some(i)) = (v.get(key).and_then(|x| x.as_str()), v.get("i").and_then(|x| x.as_u64())) else {
            return None;
        };
        out.push((i, k.to_string()));
    }
    Some(out)
}

/// Per step, the count of every pair's events against its reports; the first difference in step
/// order, then pair order. Kinds that are not paired are ignored on both sides.
pub fn compare_steps(events: &[(u64, String)], reports: &[(u64, String)]) -> Option<(u64, &'static str, usize, usize)> {
    use std::collections::BTreeMap;
    let mut tally: BTreeMap<(u64, usize), (usize, usize)> = BTreeMap::new();
    for (i, k) in events {
        if let Some(p) = PAIRS.iter().position(|(e, _)| e.split('|').any(|x| x == k)) {
            tally.entry((*i, p)).or_default().0 += 1;
        }
    }
    for (i, k) in reports {
        if let Some(p) = PAIRS.iter().position(|(_, r)| r == k) {
            tally.entry((*i, p)).or_default().1 += 1;
        }
    }
    tally.into_iter().find(|(_, (a, b))| a != b).map(|((i, p), (a, b))| (i, PAIRS[p].0, a, b))
}

fn count(path: &str, key: &str) -> Option<HashMap<String, usize>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut m = HashMap::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
            if let Some(k) = v.get(key).and_then(|x| x.as_str()) {
                *m.entry(k.to_string()).or_insert(0) += 1;
            }
        }
    }
    Some(m)
}

/// `None` when either file is missing (the seed is then skipped, as for reports).
pub fn compare_events(seed: u64, edition: &str, home: &str, away: &str) -> Option<EventCompare> {
    let events = count(&rust_events_path_for(seed, edition, home, away), "type")?;
    let reports = count(&java_reports_path_for(seed, edition, home, away), "reportId")?;
    let mut c = compare_counts(&events, &reports);
    if let (Some(ev), Some(rr)) = (steps(&rust_events_path_for(seed, edition, home, away), "type"),
                                   steps(&rust_reports_path_for(seed, edition, home, away), "reportId")) {
        c.step_differ = compare_steps(&ev, &rr);
    }
    Some(c)
}

/// An event entry may name several kinds joined by `|`; their counts are summed (one Java report
/// id that Rust splits by edition, e.g. bb2016's per-player pitch invasion).
pub fn compare_counts(events: &HashMap<String, usize>, reports: &HashMap<String, usize>) -> EventCompare {
    let differ = PAIRS.iter()
        .map(|(e, r)| (*e, e.split('|').map(|k| events.get(k).copied().unwrap_or(0)).sum::<usize>(),
                       reports.get(*r).copied().unwrap_or(0)))
        .filter(|(_, a, b)| a != b)
        .collect();
    EventCompare { differ, step_differ: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(v: &[(&str, usize)]) -> HashMap<String, usize> {
        v.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn equal_counts_agree_and_a_lost_event_is_a_difference() {
        // pushback is not paired: its count does not matter.
        let reports = m(&[("goForItRoll", 3), ("pickUpRoll", 1), ("pushback", 9)]);
        assert!(compare_counts(&m(&[("goForItRoll", 3), ("pickupRoll", 1)]), &reports).differ.is_empty());
        // The heatExhaustion case: the engine stops emitting a kind, the reports stay.
        let c = compare_counts(&m(&[("pickupRoll", 1)]), &reports);
        assert_eq!(c.differ, vec![("goForItRoll", 0, 3)]);
    }

    #[test]
    fn a_kind_is_paired_or_listed_never_both() {
        for (e, _) in PAIRS {
            for k in e.split('|') {
                assert!(!NOT_PAIRED.iter().any(|(n, _)| *n == k), "{k}");
            }
        }
    }

    fn s(v: &[(u64, &str)]) -> Vec<(u64, String)> {
        v.iter().map(|(i, k)| (*i, k.to_string())).collect()
    }

    #[test]
    fn an_event_in_the_wrong_step_is_a_step_difference() {
        let reports = s(&[(3, "goForItRoll"), (3, "pushback"), (4, "pickUpRoll")]);
        assert_eq!(compare_steps(&s(&[(3, "goForItRoll"), (4, "pickupRoll")]), &reports), None);
        // Same counts over the game, one roll a step late: found, at the first step.
        assert_eq!(compare_steps(&s(&[(4, "goForItRoll"), (4, "pickupRoll")]), &reports),
                   Some((3, "goForItRoll", 0, 1)));
    }

    #[test]
    fn a_split_kind_is_summed() {
        let reports = m(&[("kickoffPitchInvasion", 2)]);
        let c = compare_counts(&m(&[("kickoffPitchInvasion", 1), ("kickoffPitchInvasionBb2016", 1)]), &reports);
        assert!(c.differ.is_empty(), "{:?}", c.differ);
    }
}
