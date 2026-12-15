use crate::log_format::{GameLog, LogEntry, LogLine, java_log_path_for, rust_log_path_for};

/// Result of comparing a Java log against a Rust log for one seed.
#[derive(Debug)]
pub struct CompareResult {
    pub matches: bool,
    /// Index of the first divergent line (0-based), or total line count if all match.
    pub divergence_index: usize,
    pub java_event: Option<LogEntry>,
    pub rust_event: Option<LogEntry>,
    pub java_event_count: usize,
    pub rust_event_count: usize,
    pub java_hash: String,
    pub rust_hash: String,
    /// Set when either game did not end normally (§Q1.2): e.g. "java java_crash", "rust stalled",
    /// "java cleared 2 dialog loop(s)". An aborted game never counts as a match, with one
    /// exception: a Java exception that Rust mirrors by stopping (`MIRRORED_JAVA_CRASH`), where
    /// both logs agree step for step up to the stop.
    pub abort: Option<String>,
    /// U6.2: the first decision whose legal-choice set differs (`first_actions_diff`), printed
    /// under PARITY FAIL; a game with one never matches.
    pub actions_diff: Option<String>,
    /// U6.2: (activation sets compared, dialog decisions compared, dialog decisions logged null).
    pub actions_counted: (usize, usize, usize),
}

/// The aborts of a game in which stock Java threw (a documented defect, `docs/JAVA_DEFECTS.md`) and
/// Rust, which ports the defect, stopped: by the harness's no-progress guard ("stalled", JD-002) or
/// with the step left waiting and nothing to ask ("no_prompt", JD-001). The third pair is a Java
/// HANG that Rust mirrors: a step that executes nothing and sets no next action ("stuck_step",
/// JD-011), which Rust ports as the same step left waiting ("no_prompt"); decided 2026-12-07
/// under the user's "prioritise correctness" (FINISH_BACKLOG Decisions). A Java hang met by a
/// Rust no-progress stop ("stalled") is still a failure.
pub const MIRRORED_JAVA_CRASH: [&str; 3] = [
    "java java_crash, rust stalled",
    "java java_crash, rust no_prompt",
    "java stuck_step, rust no_prompt",
];

impl CompareResult {
    /// The abort was a Java engine exception (a stock-Java defect, `docs/JAVA_DEFECTS.md`).
    pub fn is_java_crash(&self) -> bool {
        self.abort.as_deref().map_or(false, |a| a.contains("java_crash"))
    }

    /// A Rust panic is a parity divergence: Java played the game, Rust could not. `main` records the
    /// seed with this so the sweep keeps running and the summary counts it, instead of the process
    /// aborting and leaving a "PARITY FAIL"-counting caller to read zero failures as success.
    pub fn rust_panic(msg: String) -> Self {
        Self {
            matches: false,
            divergence_index: 0,
            java_event: None,
            rust_event: None,
            java_event_count: 0,
            rust_event_count: 0,
            java_hash: String::new(),
            rust_hash: format!("<rust panicked: {msg}>"),
            abort: Some("rust panic".into()),
            actions_diff: None,
            actions_counted: (0, 0, 0),
        }
    }
}

/// Compare the Java and Rust parity JSONL logs for `seed` and a specific matchup.
///
/// Reads both log files from disk. Returns a `CompareResult` describing the
/// outcome. If either file is missing, the result is a failure.
pub fn compare_logs(seed: u64, edition: &str, home: &str, away: &str) -> CompareResult {
    let java_path = java_log_path_for(seed, edition, home, away);
    let rust_path = rust_log_path_for(seed, edition, home, away);

    let java_lines = match GameLog::read_from_file(&java_path) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("Could not read Java log for seed {seed} at {java_path}: {e}");
            return failure(0, 0, String::new(), String::new());
        }
    };

    let rust_lines = match GameLog::read_from_file(&rust_path) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("Could not read Rust log for seed {seed} at {rust_path}: {e}");
            let java_hash = GameLog::final_hash(&java_lines).unwrap_or("").to_string();
            return failure(java_lines.len(), 0, java_hash, String::new());
        }
    };

    compare_lines(&java_lines, &rust_lines)
}

/// FINISH_BACKLOG R2.3 for one game: `None` when a log is missing or either side carries no
/// step-stack digests (skipped), `Some(None)` when every shared step agrees, otherwise the first
/// difference.
pub fn compare_stacks(seed: u64, edition: &str, home: &str, away: &str) -> Option<Option<(u64, String, String)>> {
    let java = GameLog::read_from_file(&java_log_path_for(seed, edition, home, away)).ok()?;
    let rust = GameLog::read_from_file(&rust_log_path_for(seed, edition, home, away)).ok()?;
    if !has_stacks(&java) || !has_stacks(&rust) {
        return None;
    }
    Some(first_stack_diff(&java, &rust))
}

/// The verdict for one game from its two parsed logs.
///
/// A game matches only when EVERY step agrees (state hash entering the step, post hash, turn, half,
/// active team), both logs hold the same number of steps, the start states agree, and the final
/// hashes agree. Before §Q1.1 the final hash alone decided: a mid-game difference that converged
/// again, or an extra or missing activation, could never fail a game.
pub fn compare_lines(java_lines: &[LogLine], rust_lines: &[LogLine]) -> CompareResult {
    let java_hash = GameLog::final_hash(java_lines).unwrap_or("").to_string();
    let rust_hash = GameLog::final_hash(rust_lines).unwrap_or("").to_string();

    // Only compare Step lines here (game_start / game_end are checked below).
    let java_steps: Vec<(usize, &LogLine)> = java_lines.iter().enumerate()
        .filter(|(_, l)| matches!(l, LogLine::Step { .. }))
        .collect();
    let rust_steps: Vec<(usize, &LogLine)> = rust_lines.iter().enumerate()
        .filter(|(_, l)| matches!(l, LogLine::Step { .. }))
        .collect();

    let min_len = java_steps.len().min(rust_steps.len());
    let first_step_diff = (0..min_len).find(|&i| steps_differ(java_steps[i].1, rust_steps[i].1));
    let start_hash = |lines: &[LogLine]| lines.iter().find_map(|l| match l {
        LogLine::GameStart { state_hash, .. } => Some(state_hash.clone()),
        _ => None,
    });
    let starts_agree = start_hash(java_lines) == start_hash(rust_lines);
    let abort = abort_reason(java_lines, rust_lines);
    // A stock-Java exception (docs/JAVA_DEFECTS.md) that Rust mirrors by stopping is parity: the
    // defect is ported, and every step up to the stop is compared below like any other game. The
    // defect itself is asserted by the Java-defect tests (JavaDefectsTest, `java_defects/`), not here.
    let mirrored_crash = abort.as_deref().map_or(false, |a| MIRRORED_JAVA_CRASH.contains(&a));
    // U6.2: the legal-choice sets, beside the states.
    // FFB_PARITY_LEAN (a timing switch, runner::lean_mode): no legal-choice sets compared.
    let actions_diff = if crate::runner::lean_mode() { None } else { first_actions_diff(java_lines, rust_lines) };
    let actions_counted = count_actions(java_lines);

    if first_step_diff.is_none()
        && actions_diff.is_none()
        && java_steps.len() == rust_steps.len()
        && starts_agree
        && !java_hash.is_empty()
        && java_hash == rust_hash
        && (abort.is_none() || mirrored_crash)
    {
        let n = java_lines.len();
        return CompareResult {
            matches: true,
            divergence_index: n,
            java_event: None,
            rust_event: None,
            java_event_count: n,
            rust_event_count: rust_lines.len(),
            java_hash,
            rust_hash,
            abort,
            actions_diff,
            actions_counted,
        };
    }

    // The first differing step; with every shared step equal, the first step one side lacks
    // (min_len), which points at the extra activation.
    let divergence_index = first_step_diff.unwrap_or(min_len);

    let java_event = java_steps.get(divergence_index).map(|(idx, line)| LogEntry {
        index: *idx as u64,
        line: (*line).clone(),
    });
    let rust_event = rust_steps.get(divergence_index).map(|(idx, line)| LogEntry {
        index: *idx as u64,
        line: (*line).clone(),
    });

    CompareResult {
        matches: false,
        divergence_index,
        java_event,
        rust_event,
        java_event_count: java_lines.len(),
        rust_event_count: rust_lines.len(),
        java_hash,
        rust_hash,
        abort,
        actions_diff,
        actions_counted,
    }
}

/// Why a game is an abort rather than a played game, or None. A log without `end_reason`
/// (written before §Q1.2) is not judged on it.
fn abort_reason(java_lines: &[LogLine], rust_lines: &[LogLine]) -> Option<String> {
    let end = |lines: &[LogLine]| lines.iter().rev().find_map(|l| match l {
        LogLine::GameEnd { end_reason, loops_cleared, .. } => Some((end_reason.clone(), *loops_cleared)),
        _ => None,
    });
    let mut why = Vec::new();
    if let Some((reason, loops)) = end(java_lines) {
        if let Some(r) = reason.filter(|r| r != "finished") { why.push(format!("java {r}")); }
        if let Some(n) = loops.filter(|&n| n > 0) { why.push(format!("java cleared {n} dialog loop(s)")); }
    }
    if let Some((reason, _)) = end(rust_lines) {
        if let Some(r) = reason.filter(|r| r != "finished") { why.push(format!("rust {r}")); }
    }
    if why.is_empty() { None } else { Some(why.join(", ")) }
}

/// FINISH_BACKLOG R2.3: the first step whose step-stack digest differs, as (step index, java,
/// rust). `None` when every shared step agrees; steps without a digest on either side (older
/// logs) are skipped. Reported beside the parity verdict.
pub fn first_stack_diff(java_lines: &[LogLine], rust_lines: &[LogLine]) -> Option<(u64, String, String)> {
    let stacks = |lines: &[LogLine]| -> Vec<(u64, Option<String>)> {
        lines.iter().filter_map(|l| match l {
            LogLine::Step { i, stack, .. } => Some((*i, stack.clone())),
            _ => None,
        }).collect()
    };
    let (j, r) = (stacks(java_lines), stacks(rust_lines));
    j.iter().zip(r.iter()).find_map(|((i, a), (_, b))| match (a, b) {
        (Some(a), Some(b)) if a != b => Some((*i, a.clone(), b.clone())),
        _ => None,
    })
}

/// Whether both logs carry step-stack digests at all.
pub fn has_stacks(lines: &[LogLine]) -> bool {
    lines.iter().any(|l| matches!(l, LogLine::Step { stack: Some(_), .. }))
}

fn steps_differ(a: &LogLine, b: &LogLine) -> bool {
    match (a, b) {
        (LogLine::Step { state_hash: ha, turn: ta, half: ha2, active: aa, post_hash: pa, .. },
         LogLine::Step { state_hash: hb, turn: tb, half: hb2, active: ab, post_hash: pb, .. }) => {
            // Compare the state hashes (entering and after the step) and turn metadata.
            // `chosen` is a log annotation (player IDs differ between Java/Rust naming
            // conventions) and does not affect game correctness — state hashes verify that.
            ha != hb || pa != pb || ta != tb || ha2 != hb2 || aa != ab
        }
        _ => true,
    }
}

fn failure(java_count: usize, rust_count: usize, java_hash: String, rust_hash: String) -> CompareResult {
    CompareResult {
        matches: false,
        divergence_index: 0,
        java_event: None,
        rust_event: None,
        java_event_count: java_count,
        rust_event_count: rust_count,
        java_hash,
        rust_hash,
        abort: None,
        actions_diff: None,
        actions_counted: (0, 0, 0),
    }
}

/// U6.2: the first decision at which the two engines offer different legal choices, as a printable
/// detail (the step or dialog, then both sets), or `None` when every shared decision agrees.
///
/// Activation sets are compared step by step (the `actions` of each shared `step` line, as sets).
/// Dialog decisions are compared per stamp `i`: the (dialog id, set) pairs logged under one `i`,
/// as a set, so a dialog one engine shows and the other does not, or a choice one offers and the
/// other does not, is a difference. A `null` set (`legal_set::NULL_DIALOGS`) compares its id only.
/// Stamps past the last shared step are compared too (the decisions after the last activation).
pub fn first_actions_diff(java_lines: &[LogLine], rust_lines: &[LogLine]) -> Option<String> {
    let steps = |lines: &[LogLine]| -> Vec<(u64, Option<Vec<String>>)> {
        lines.iter().filter_map(|l| match l {
            LogLine::Step { i, actions, .. } => Some((*i, actions.clone())),
            _ => None,
        }).collect()
    };
    for ((i, a), (_, b)) in steps(java_lines).iter().zip(steps(rust_lines).iter()) {
        if a != b {
            return Some(format!("step {i} activation set:\n    java={}\n    rust={}", show(a), show(b)));
        }
    }
    let decisions = |lines: &[LogLine]| -> std::collections::BTreeMap<u64, Vec<(String, Option<Vec<String>>)>> {
        let mut m: std::collections::BTreeMap<u64, Vec<_>> = std::collections::BTreeMap::new();
        for l in lines {
            if let LogLine::Decision { i, dialog, actions } = l {
                m.entry(*i).or_default().push((dialog.clone(), actions.clone()));
            }
        }
        for v in m.values_mut() { v.sort(); }
        m
    };
    let (j, r) = (decisions(java_lines), decisions(rust_lines));
    let stamps: std::collections::BTreeSet<u64> = j.keys().chain(r.keys()).copied().collect();
    let empty = Vec::new();
    for i in stamps {
        let (a, b) = (j.get(&i).unwrap_or(&empty), r.get(&i).unwrap_or(&empty));
        if a != b {
            let only = |x: &Vec<(String, Option<Vec<String>>)>, y: &Vec<(String, Option<Vec<String>>)>| -> String {
                let v: Vec<String> = x.iter().filter(|e| !y.contains(e))
                    .map(|(d, s)| format!("{d} {}", show(s))).collect();
                if v.is_empty() { "-".into() } else { v.join(" | ") }
            };
            return Some(format!("dialog decisions before step {i}:\n    java only={}\n    rust only={}",
                only(a, b), only(b, a)));
        }
    }
    None
}

fn show(s: &Option<Vec<String>>) -> String {
    match s {
        None => "null".into(),
        Some(v) => format!("[{}]", v.join(", ")),
    }
}

/// U6.2: (activation sets, dialog decisions, null dialog decisions) in one log.
pub fn count_actions(lines: &[LogLine]) -> (usize, usize, usize) {
    let mut c = (0, 0, 0);
    for l in lines {
        match l {
            LogLine::Step { actions: Some(_), .. } => c.0 += 1,
            LogLine::Decision { actions, .. } => {
                c.1 += 1;
                if actions.is_none() { c.2 += 1; }
            }
            _ => {}
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(h: &str) -> LogLine {
        LogLine::GameStart { i: 0, home: "h".into(), away: "a".into(), seed: 1, state_hash: h.into() }
    }
    fn step(i: u64, h: &str, post: &str) -> LogLine {
        LogLine::Step {
            i, turn: 1, half: 1, active: "home".into(), dialog: String::new(), state_hash: h.into(),
            actions: Some(vec![]), chosen: String::new(), dice: vec![], post_hash: post.into(), state: None,
            stack: None,
        }
    }
    fn end(h: &str) -> LogLine {
        end_with(h, Some("finished"), None)
    }

    /// R2.3: the first differing step-stack digest is found; equal digests and missing ones pass.
    #[test]
    fn the_first_differing_step_stack_is_reported() {
        let with = |i: u64, s: Option<&str>| match step(i, "a", "b") {
            LogLine::Step { i, turn, half, active, dialog, state_hash, actions, chosen, dice, post_hash, state, .. } =>
                LogLine::Step { i, turn, half, active, dialog, state_hash, actions, chosen, dice, post_hash, state,
                    stack: s.map(|s| s.to_string()) },
            other => other,
        };
        let java = vec![with(0, Some("initselecting:-;endturn:-")), with(1, Some("initselecting:-"))];
        let same = vec![with(0, Some("initselecting:-;endturn:-")), with(1, Some("initselecting:-"))];
        assert_eq!(first_stack_diff(&java, &same), None);
        let other = vec![with(0, Some("initselecting:-;endturn:-")), with(1, Some("initselecting:-;bonehead:-"))];
        assert_eq!(first_stack_diff(&java, &other),
            Some((1, "initselecting:-".to_string(), "initselecting:-;bonehead:-".to_string())));
        assert_eq!(first_stack_diff(&java, &[with(0, None)]), None);
    }
    fn end_with(h: &str, reason: Option<&str>, loops: Option<u32>) -> LogLine {
        LogLine::GameEnd { i: 9, home_score: 0, away_score: 0, state_hash: h.into(),
            end_reason: reason.map(Into::into), loops_cleared: loops }
    }

    #[test]
    fn an_aborted_game_fails_even_when_both_sides_agree() {
        let java = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stuck_step"), Some(0))];
        let rust = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stalled"), None)];
        let r = compare_lines(&java, &rust);
        assert!(!r.matches);
        assert_eq!(r.abort.as_deref(), Some("java stuck_step, rust stalled"));
    }

    #[test]
    fn a_cleared_dialog_loop_fails_and_a_java_crash_is_named() {
        let log = vec![start("s"), step(1, "a", "b"), end_with("b", Some("finished"), Some(2))];
        let r = compare_lines(&log, &vec![start("s"), step(1, "a", "b"), end("b")]);
        assert!(!r.matches);
        let java = vec![start("s"), step(1, "a", "b"), end_with("b", Some("java_crash"), Some(0))];
        let rust = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stalled"), None)];
        assert!(compare_lines(&java, &rust).is_java_crash());
    }

    /// A Java exception that Rust mirrors by stopping is a match when every step agrees; it is not
    /// one when Rust played on, when the states differ, or when Java also cleared a dialog loop.
    #[test]
    fn a_mirrored_java_crash_matches_only_when_every_step_agrees() {
        let java = vec![start("s"), step(1, "a", "b"), end_with("b", Some("java_crash"), Some(0))];
        let rust = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stalled"), None)];
        let r = compare_lines(&java, &rust);
        assert!(r.matches && r.is_java_crash());
        let waiting = vec![start("s"), step(1, "a", "b"), end_with("b", Some("no_prompt"), None)];
        assert!(compare_lines(&java, &waiting).matches);

        let played_on = vec![start("s"), step(1, "a", "b"), end("b")];
        assert!(!compare_lines(&java, &played_on).matches, "Rust finished a game Java could not");
        let other_state = vec![start("s"), step(1, "a", "X"), end_with("X", Some("stalled"), None)];
        assert!(!compare_lines(&java, &other_state).matches);
        let extra_step = vec![start("s"), step(1, "a", "b"), step(2, "b", "b"), end_with("b", Some("stalled"), None)];
        assert!(!compare_lines(&java, &extra_step).matches);
        let looped = vec![start("s"), step(1, "a", "b"), end_with("b", Some("java_crash"), Some(1))];
        assert!(!compare_lines(&looped, &rust).matches);
    }

    /// JD-011: a Java step that hangs (`stuck_step`) mirrored by the same Rust step left waiting
    /// (`no_prompt`) matches when every step agrees; a Rust `stalled` or a differing state fails.
    #[test]
    fn a_mirrored_java_hang_matches_only_when_every_step_agrees() {
        let java = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stuck_step"), Some(0))];
        let waiting = vec![start("s"), step(1, "a", "b"), end_with("b", Some("no_prompt"), None)];
        assert!(compare_lines(&java, &waiting).matches);
        let stalled = vec![start("s"), step(1, "a", "b"), end_with("b", Some("stalled"), None)];
        assert!(!compare_lines(&java, &stalled).matches);
        let other_state = vec![start("s"), step(1, "a", "X"), end_with("X", Some("no_prompt"), None)];
        assert!(!compare_lines(&java, &other_state).matches);
    }

    #[test]
    fn old_logs_without_an_end_reason_are_not_judged_on_it() {
        let log = vec![start("s"), step(1, "a", "b"), end_with("b", None, None)];
        assert!(compare_lines(&log, &log.clone()).matches);
    }

    #[test]
    fn identical_logs_match() {
        let log = vec![start("s"), step(1, "a", "b"), step(2, "b", "c"), end("c")];
        let r = compare_lines(&log, &log.clone());
        assert!(r.matches);
    }

    #[test]
    fn a_mid_game_difference_that_converges_fails() {
        let java = vec![start("s"), step(1, "a", "b"), step(2, "b", "c"), end("c")];
        let rust = vec![start("s"), step(1, "a", "X"), step(2, "X", "c"), end("c")];
        let r = compare_lines(&java, &rust);
        assert!(!r.matches, "same final hash, different middle must fail");
        assert_eq!(r.divergence_index, 0);
    }

    #[test]
    fn an_extra_activation_fails() {
        let java = vec![start("s"), step(1, "a", "b"), end("b")];
        let rust = vec![start("s"), step(1, "a", "b"), step(2, "b", "b"), end("b")];
        let r = compare_lines(&java, &rust);
        assert!(!r.matches, "one more step on one side must fail");
        assert_eq!(r.divergence_index, 1);
    }

    #[test]
    fn a_different_start_state_fails() {
        let java = vec![start("s"), step(1, "a", "b"), end("b")];
        let rust = vec![start("t"), step(1, "a", "b"), end("b")];
        assert!(!compare_lines(&java, &rust).matches);
    }

    #[test]
    fn a_different_final_hash_fails() {
        let java = vec![start("s"), step(1, "a", "b"), end("b")];
        let rust = vec![start("s"), step(1, "a", "b"), end("z")];
        assert!(!compare_lines(&java, &rust).matches);
    }

    fn step_with(i: u64, actions: &[&str]) -> LogLine {
        match step(i, "a", "a") {
            LogLine::Step { i, turn, half, active, dialog, state_hash, chosen, dice, post_hash, state, stack, .. } =>
                LogLine::Step { i, turn, half, active, dialog, state_hash, chosen, dice, post_hash, state, stack,
                    actions: Some(actions.iter().map(|s| s.to_string()).collect()) },
            other => other,
        }
    }
    fn decision(i: u64, dialog: &str, actions: Option<&[&str]>) -> LogLine {
        LogLine::Decision { i, dialog: dialog.into(),
            actions: actions.map(|a| a.iter().map(|s| s.to_string()).collect()) }
    }

    /// U6.2: equal activation sets pass; an action one engine offers and the other does not is red,
    /// with the step and both sets in the detail.
    #[test]
    fn an_activation_set_missing_an_element_is_red() {
        let java = vec![start("s"), step_with(1, &["H3:move", "H8:blitz", "H8:move"]), end("a")];
        assert!(compare_lines(&java, &java.clone()).matches);
        let rust = vec![start("s"), step_with(1, &["H3:move", "H8:move"]), end("a")];
        let r = compare_lines(&java, &rust);
        assert!(!r.matches);
        let d = r.actions_diff.unwrap();
        assert!(d.starts_with("step 1 activation set") && d.contains("H8:blitz"), "{d}");
    }

    /// U6.2: dialog decisions compare per stamp as a set (their order within one stamp is free); a
    /// missing choice, a missing dialog or an extra one is red; a null set compares its id only.
    #[test]
    fn dialog_decisions_compare_as_sets_per_stamp() {
        let base = |ds: Vec<LogLine>| {
            let mut v = vec![start("s"), step_with(1, &["H3:move"])];
            v.extend(ds);
            v.push(end("a"));
            v
        };
        let java = base(vec![decision(1, "coinChoice", Some(&[])),
            decision(2, "reRoll", Some(&["reRollSource=teamReRoll", "playerId=H3"])),
            decision(2, "skillUse", None)]);
        let reordered = base(vec![decision(1, "coinChoice", Some(&[])),
            decision(2, "skillUse", None),
            decision(2, "reRoll", Some(&["reRollSource=teamReRoll", "playerId=H3"]))]);
        assert!(compare_lines(&java, &reordered).matches);
        assert_eq!(count_actions(&java), (1, 3, 1));

        let fewer = base(vec![decision(1, "coinChoice", Some(&[])),
            decision(2, "reRoll", Some(&["playerId=H3"])), decision(2, "skillUse", None)]);
        let d = compare_lines(&java, &fewer).actions_diff.unwrap();
        assert!(d.contains("before step 2") && d.contains("reRollSource=teamReRoll"), "{d}");

        let missing = base(vec![decision(1, "coinChoice", Some(&[])), decision(2, "skillUse", None)]);
        assert!(!compare_lines(&java, &missing).matches);
        let other_stamp = base(vec![decision(1, "coinChoice", Some(&[])), decision(2, "skillUse", None),
            decision(3, "reRoll", Some(&["reRollSource=teamReRoll", "playerId=H3"]))]);
        assert!(!compare_lines(&java, &other_stamp).matches);
    }
}
