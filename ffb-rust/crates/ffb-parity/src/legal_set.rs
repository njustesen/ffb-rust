//! U6.2: the legal-choice set at each decision, in one vocabulary both harnesses write
//! (`ParityRunner.activationSet` / `ParityRunner.dialogDecision` are the Java twins; any change
//! here is made there too).
//!
//! Two kinds of decision are logged:
//!
//! * **Activation** (`INIT_SELECTING`, every `step` line): the players of the side whose turn it
//!   is with the actions they may declare, one element `"<jersey>:<action>"` per pair, e.g.
//!   `"H8:move"`, `"A3:blitz"`. Java's side is `ParityRunner.computeEligiblePlayers` (the client's
//!   `SelectLogicModule` / `LogicModule.is...ActionAvailable` rules, one by one), Rust's the
//!   engine's `ActivatePlayer` prompt (`legal_actions::eligible_players_for_activation`). The action
//!   is Java's `PlayerAction.getName()`.
//! * **Dialog** (a `decision` line): whenever the game carries a dialog parameter (Java
//!   `game.getDialogParameter()`, Rust `game.dialog_parameter`, set by `UtilServerDialog.showDialog`
//!   in both engines), the dialog id and its fields as the client receives them
//!   (`IDialogParameter.toJsonValue()`), flattened to `"<path>=<value>"` leaves: the dice, the
//!   re-roll sources offered, the players to choose from, the skill asked about, and so on. Player
//!   ids become jerseys and team ids `home` / `away`, as values and as object keys (a map keyed by
//!   player, e.g. `minimumRolls`), so the two engines' naming does not matter.
//!   Dialogs whose JSON the two engines do not yet write alike are listed in `NULL_DIALOGS` and
//!   logged with `actions: null` on both sides (counted, not compared beyond their id).
//!
//! Each set is sorted. Both harnesses look at the game once per loop iteration where a dialog
//! waits for its answer (Java: where its loop calls `handleDialog`; Rust: at a prompt that answers
//! a dialog, `prompt_answers_a_dialog`) and log it under the stamp `i` (the index of the next
//! activation step, as the reports' `i`), once per distinct (id, set) and stamp: Java's loop may
//! visit a dialog more than once before it is answered.

use ffb_model::enums::{PlayerAction, Rules};
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use serde_json::Value;

/// Dialog ids (Java `DialogId.getName()`) logged with `actions: null`: their `toJsonValue` is
/// not yet written alike by the two engines, so their offered set is not compared.
pub const NULL_DIALOGS: &[&str] = &[];

/// The jersey of a player: `H<nr>` / `A<nr>` (the FFB_STEPTRACE ids), or `None` for an unknown id.
pub fn jersey(game: &Game, id: &str) -> Option<String> {
    for (team, side) in [(&game.team_home, 'H'), (&game.team_away, 'A')] {
        if let Some(p) = team.players.iter().find(|p| p.id == id) {
            return Some(format!("{side}{}", p.nr));
        }
    }
    None
}

/// Java's `PlayerAction.getName()` for an action of the engine's activation list. Rust lists a
/// declared Hypnotic Gaze as `Gaze` in every edition; Java's harness lists `GAZE_MOVE` in bb2020 and
/// bb2025 (the client's `isHypnoticGazeActionAvailable`) and `GAZE` in bb2016 (`canGazeDuringMove`).
pub fn action_name(rules: Rules, pa: PlayerAction) -> &'static str {
    match pa {
        PlayerAction::Gaze if rules != Rules::Bb2016 => PlayerAction::GazeMove.name(),
        other => other.name(),
    }
}

/// The activation set: every (player, declarable action) of the side whose turn it is.
pub fn activation_set(game: &Game, eligible: &[(String, Vec<PlayerAction>)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (pid, actions) in eligible {
        let who = jersey(game, pid).unwrap_or_else(|| pid.clone());
        for a in actions {
            out.push(format!("{who}:{}", action_name(game.rules, *a)));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// A JSON value flattened to sorted `"<path>=<value>"` leaves. Objects add `.<key>` to the path,
/// arrays `[]` (set semantics: the order of a list is not part of the set); nulls, empty arrays
/// and empty objects add nothing (Java's minimal-json omits what Rust may write as null).
/// Strings naming a player become its jersey, the teams' ids `home` / `away`. The root's
/// `dialogId` is the decision's kind and is left out.
pub fn json_leaves(game: &Game, v: &Value) -> Vec<String> {
    /// A team id as `home` / `away`, a player id as its jersey, anything else as it is.
    fn name(game: &Game, s: &str) -> String {
        if s == game.team_home.id {
            "home".to_string()
        } else if s == game.team_away.id {
            "away".to_string()
        } else {
            jersey(game, s).unwrap_or_else(|| s.to_string())
        }
    }
    fn walk(game: &Game, path: &str, v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Null => {}
            Value::Bool(b) => out.push(format!("{path}={b}")),
            Value::Number(n) => out.push(format!("{path}={n}")),
            Value::String(s) => {
                let s = name(game, s);
                out.push(format!("{path}={s}"));
            }
            Value::Array(a) => {
                for e in a {
                    walk(game, &format!("{path}[]"), e, out);
                }
            }
            Value::Object(m) => {
                for (k, e) in m {
                    if path.is_empty() && k == "dialogId" {
                        continue;
                    }
                    // A map keyed by player (DialogReRollForTargetsParameter's minimumRolls) names
                    // the player by jersey too: the two engines' player ids differ.
                    let k = name(game, k);
                    let p = if path.is_empty() { k } else { format!("{path}.{k}") };
                    walk(game, &p, e, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(game, "", v, &mut out);
    out.sort();
    out
}

/// The dialog decision pending on the game: (dialog id, its offered set, or `None` for a dialog in
/// `NULL_DIALOGS` or one whose JSON cannot be written).
pub fn dialog_decision(game: &Game) -> Option<(String, Option<Vec<String>>)> {
    let d = game.dialog_parameter.as_ref()?;
    let id = d.get_id().get_name().to_string();
    if NULL_DIALOGS.contains(&id.as_str()) {
        return Some((id, None));
    }
    // The set is order-free, so a list Java writes from a HashSet is written in any order here
    // (`to_json_value_as_set`; cert33h khemri_sk bb2025 seed 1312775).
    let set = d.to_json_value_as_set(game.rules).ok().map(|v| json_leaves(game, &v));
    Some((id, set))
}

/// The dialog decisions of one game, deduplicated per step stamp (see the module doc).
#[derive(Default)]
pub struct DecisionLog {
    pub lines: Vec<(u64, String, Option<Vec<String>>)>,
}

/// Whether the engine's prompt is the wait for an answer to a dialog. The prompts listed here
/// stand for Java waits that carry no dialog (a turn mode, published move squares, a command the
/// client sends unasked: see each variant's doc in `agent_prompt.rs`); at them a dialog on the
/// game is one the engine left there after it was answered (Java's server clears a dialog only
/// where a step calls `hideDialog`), which ParityRunner has cleared when it answered it.
/// `DumpOffTarget` is not one of them: it is the wait on the DEFENDER_ACTION dialog StepDumpOff
/// showed (DumpOffBehaviour bb2016 :69, bb2020 :86, bb2025), which ParityRunner's loop hands to
/// `handleDialog` (its DEFENDER_ACTION arm sends the Dump-Off pass) and so logs.
pub fn prompt_answers_a_dialog(prompt: &AgentPrompt) -> bool {
    !matches!(prompt,
        AgentPrompt::ActivatePlayer { .. } | AgentPrompt::Move { .. } | AgentPrompt::BlockTarget { .. }
        | AgentPrompt::ReBlockTarget { .. } | AgentPrompt::Pushback { .. }
        | AgentPrompt::ThrowTeamMateTarget { .. } | AgentPrompt::PuntTarget { .. }
        | AgentPrompt::SwoopTarget { .. } | AgentPrompt::HitAndRun { .. }
        | AgentPrompt::FuriousOutburstSquare { .. } | AgentPrompt::RaidingParty { .. }
        | AgentPrompt::PlaceCarriedPlayer { .. }
        | AgentPrompt::BlastinTarget { .. } | AgentPrompt::TricksterMove { .. }
        | AgentPrompt::PlaceBallSquare { .. } | AgentPrompt::KickoffEventPlacement { .. }
        | AgentPrompt::BombRethrow { .. }
        | AgentPrompt::BlitzBlockSkill { .. } | AgentPrompt::BlockKind { .. }
        | AgentPrompt::MultiBlockTargets { .. } | AgentPrompt::TeamSetup { .. }
        | AgentPrompt::KickBall | AgentPrompt::IllegalSubstitution { .. })
}

impl DecisionLog {
    /// Log the dialog on `game` under the stamp `i` when `prompt` is the wait for its answer
    /// (`prompt_answers_a_dialog`; ParityRunner looks where it hands a dialog to `handleDialog`),
    /// unless the same (id, set) was logged under `i` already.
    pub fn observe(&mut self, i: u64, game: &Game, prompt: Option<&AgentPrompt>) {
        if !prompt.is_some_and(prompt_answers_a_dialog) {
            return;
        }
        let Some((id, set)) = dialog_decision(game) else { return };
        self.push(i, id, set);
    }

    pub fn push(&mut self, i: u64, id: String, set: Option<Vec<String>>) {
        let seen = self.lines.iter().rev().take_while(|(j, _, _)| *j == i)
            .any(|(_, d, s)| *d == id && *s == set);
        if !seen {
            self.lines.push((i, id, set));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::team::Team;

    fn game(rules: Rules) -> Game {
        let mut home = Team::new();
        home.id = "teamHumanHome".into();
        let mut away = Team::new();
        away.id = "teamOrcAway".into();
        for (team, prefix) in [(&mut home, "home"), (&mut away, "away")] {
            for nr in [3, 8] {
                let mut p = Player::default();
                p.id = format!("{prefix}_{nr:02}");
                p.nr = nr;
                team.players.push(p);
            }
        }
        Game::new(home, away, rules)
    }

    /// The activation vocabulary: one `<jersey>:<getName()>` per pair, sorted; a gaze is Java's
    /// GAZE_MOVE outside bb2016 (ParityRunner.computeEligiblePlayers adds GAZE_MOVE for the bb2020 /
    /// bb2025 `isHypnoticGazeActionAvailable` and GAZE for bb2016 `canGazeDuringMove`).
    #[test]
    fn activation_set_names_jerseys_and_java_action_names() {
        let g = game(Rules::Bb2025);
        let eligible = vec![
            ("home_08".to_string(), vec![PlayerAction::Move, PlayerAction::Blitz, PlayerAction::Gaze]),
            ("home_03".to_string(), vec![PlayerAction::HandOver]),
        ];
        assert_eq!(activation_set(&g, &eligible),
            vec!["H3:handOver", "H8:blitz", "H8:gazeMove", "H8:move"]);
        let g16 = game(Rules::Bb2016);
        assert_eq!(activation_set(&g16, &[("away_03".to_string(), vec![PlayerAction::Gaze])]),
            vec!["A3:gaze"]);
    }

    /// The dialog vocabulary on Java's `DialogBlockRollPropertiesParameter.toJsonValue`
    /// (ffb-common/.../dialog/DialogBlockRollPropertiesParameter.java:88-98): choosingTeamId,
    /// nrOfDice, blockRoll, reRollProperties, rrActionToSourceMap -- team ids become home/away,
    /// lists are sets, the dialogId is the kind.
    #[test]
    fn dialog_json_flattens_to_sorted_leaves() {
        let g = game(Rules::Bb2025);
        let v = serde_json::json!({
            "dialogId": "blockRollProperties",
            "choosingTeamId": "teamOrcAway",
            "nrOfDice": 2,
            "blockRoll": [6, 1],
            "reRollProperties": [],
            "reRollActionToSourceMap": { "brawler": "brawler" },
            "defenderId": "home_08",
            "skip": null,
        });
        assert_eq!(json_leaves(&g, &v), vec![
            "blockRoll[]=1", "blockRoll[]=6", "choosingTeamId=away", "defenderId=H8",
            "nrOfDice=2", "reRollActionToSourceMap.brawler=brawler",
        ]);
    }

    /// DialogReRollForTargetsParameter.toJsonValue writes `minimumRolls` as an object keyed by
    /// player id (ffb-common/.../dialog/DialogReRollForTargetsParameter.java); the key is a
    /// jersey on both sides (cert25 star, ogre_vs_dwarf bb2025 seed 1201139: Java
    /// "teamDwarfParity25Away11", Rust "away_11").
    #[test]
    fn a_map_keyed_by_player_names_the_jersey() {
        let g = game(Rules::Bb2025);
        let v = serde_json::json!({ "minimumRolls": { "away_08": 2, "home_03": 5, "other": 1 } });
        assert_eq!(json_leaves(&g, &v), vec!["minimumRolls.A8=2", "minimumRolls.H3=5", "minimumRolls.other=1"]);
    }

    /// `UtilServerDialog.showDialog` puts the parameter on the game; Java's
    /// `DialogWithoutParameter.toJsonValue` writes the id alone (COIN_CHOICE), an empty set.
    #[test]
    fn a_dialog_on_the_game_is_a_decision_with_its_id() {
        let mut g = game(Rules::Bb2025);
        assert_eq!(dialog_decision(&g), None);
        g.dialog_parameter = Some(DialogParameter::CoinChoice(Default::default()));
        let (id, set) = dialog_decision(&g).unwrap();
        assert_eq!(id, "coinChoice");
        assert_eq!(set, Some(vec![]));
    }

    /// One log line per (stamp, id, set): Java's loop sees an unanswered dialog on several
    /// iterations, Rust's runner once per prompt.
    #[test]
    fn a_dialog_seen_twice_under_one_stamp_is_logged_once() {
        let mut log = DecisionLog::default();
        log.push(3, "reRoll".into(), Some(vec!["a".into()]));
        log.push(3, "reRoll".into(), Some(vec!["a".into()]));
        log.push(3, "reRoll".into(), Some(vec!["b".into()]));
        log.push(4, "reRoll".into(), Some(vec!["a".into()]));
        assert_eq!(log.lines.len(), 3);
    }

    /// A dialog is logged at the prompt that answers it; one the engine left on the game is not
    /// logged at a wait that carries no dialog in Java (the activation, a move, a push).
    #[test]
    fn a_dialog_is_logged_at_its_own_prompt_only() {
        let mut g = game(Rules::Bb2025);
        let mut log = DecisionLog::default();
        g.dialog_parameter = Some(DialogParameter::CoinChoice(Default::default()));
        log.observe(1, &g, Some(&AgentPrompt::CoinChoice { is_home: true }));
        log.observe(2, &g, Some(&AgentPrompt::ActivatePlayer { eligible_players: vec![] }));
        log.observe(2, &g, Some(&AgentPrompt::Move { player_id: "home_03".into(), squares: vec![] }));
        log.observe(2, &g, None);
        assert_eq!(log.lines.iter().map(|l| l.0).collect::<Vec<_>>(), vec![1]);
        log.observe(3, &g, Some(&AgentPrompt::CoinChoice { is_home: true }));
        assert_eq!(log.lines.iter().map(|l| l.0).collect::<Vec<_>>(), vec![1, 3]);
    }

    /// The Dump-Off throw waits on the DEFENDER_ACTION dialog StepDumpOff showed (bb2020
    /// DumpOffBehaviour.java:86 `showDialog(new DialogDefenderActionParameter())`); ParityRunner's
    /// loop hands it to handleDialog (its DEFENDER_ACTION arm sends the pass), so it is a decision
    /// (cert25 star, khemri_vs_dark_elf bb2020 seed 1200741 record 186).
    #[test]
    fn the_dump_off_throw_answers_the_defender_action_dialog() {
        let mut g = game(Rules::Bb2020);
        let mut log = DecisionLog::default();
        g.dialog_parameter = Some(DialogParameter::DefenderAction(Default::default()));
        log.observe(7, &g, Some(&AgentPrompt::DumpOffTarget { thrower_id: "away_03".into() }));
        assert_eq!(log.lines, vec![(7, "defenderAction".to_string(), Some(vec![]))]);
    }

    /// bb2025 StepBlockRollMultiple's attacker dialog carries each roll's reRollProperties, a
    /// HashSet that BlockRollProperties.toJsonValue writes as a list (u14head
    /// BlockRollProperties.java:32, :226-227). With two members (DRIVE_BONUS and TRR) Rust cannot
    /// write Java's order, but the log takes lists as sets: the dialog is logged with its members,
    /// and the next target's dialog (one roll selected) is a second decision under the same stamp,
    /// as ParityRunner logs one per answer (ParityRunner.java:2207-2227; cert33h skill khemri_sk
    /// bb2025 seed 1312775 i=108: Rust logged one decision with `actions: null`).
    #[test]
    fn a_multi_block_dialog_with_two_re_roll_properties_is_logged_per_target() {
        use ffb_model::dialog::dialog_re_roll_block_for_targets_properties_parameter::DialogReRollBlockForTargetsPropertiesParameter;
        use ffb_model::enums::ReRollProperty;
        use ffb_model::model::block_roll_properties::BlockRollProperties;
        let mut g = game(Rules::Bb2025);
        let roll = |target: &str, id: i32| {
            let mut r = BlockRollProperties::new_with(target, None, id);
            r.nr_of_dice = 3;
            r.block_roll = Some(vec![1, 4, 5]);
            r.add(ReRollProperty::DriveBonus);
            r.add(ReRollProperty::Trr);
            r
        };
        let mut p = DialogReRollBlockForTargetsPropertiesParameter {
            player_id: Some("home_03".into()),
            block_rolls: vec![roll("away_03", 0), roll("away_08", 1)],
        };
        let mut log = DecisionLog::default();
        let prompt = AgentPrompt::BlockRollsForTargets { team_id: "teamHumanHome".into(), attacker: true,
            targets: vec![("away_03".into(), true), ("away_08".into(), true)] };
        g.dialog_parameter = Some(DialogParameter::ReRollBlockForTargetsProperties(p.clone()));
        log.observe(108, &g, Some(&prompt));
        p.block_rolls[0].selected_index = 0;
        g.dialog_parameter = Some(DialogParameter::ReRollBlockForTargetsProperties(p));
        log.observe(108, &g, Some(&prompt));
        assert_eq!(log.lines.len(), 2, "{:?}", log.lines);
        let first = log.lines[0].2.as_ref().expect("the dialog's set, not null");
        assert!(first.contains(&"blockRolls[].reRollProperties[]=DRIVE_BONUS".to_string()), "{first:?}");
        assert!(first.contains(&"blockRolls[].reRollProperties[]=TRR".to_string()), "{first:?}");
        assert!(first.contains(&"playerId=H3".to_string()), "{first:?}");
        let second = log.lines[1].2.as_ref().expect("the dialog's set, not null");
        assert!(second.contains(&"blockRolls[].selectedIndex=0".to_string()), "{second:?}");
    }
}
