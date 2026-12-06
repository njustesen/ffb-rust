use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.StepStateMultipleRolls` (BB2020).
///
/// This class is a **data struct** (implements IJsonSerializable and SingleReRollUseState)
/// that holds shared mutable roll-sequence state. In Java it is embedded into other BB2020
/// steps (e.g. StepBlockRollMultiple, StepDauntlessMultiple) by composition.
///
/// In Rust it also acts as a no-op Step (id=StateMultipleRolls) for the driver — the real
/// logic is carried by the enclosing step. The fields exactly mirror the Java fields.
pub struct StepStateMultipleRolls {
    /// Java: goToLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: reRollAvailableAgainst
    pub re_roll_available_against: Vec<String>,
    /// Java: blockTargets
    pub block_targets: Vec<String>,
    /// Java: firstRun
    pub first_run: bool,
    /// Java: teamReRollAvailable
    pub team_re_roll_available: bool,
    /// Java: proReRollAvailable
    pub pro_re_roll_available: bool,
    /// Java: consummateAvailable
    pub consummate_available: bool,
    /// Java: reRollSource (stored as name string; full enum porting deferred)
    pub re_roll_source: Option<String>,
    /// Java: singleUseReRollSource
    pub single_use_re_roll_source: Option<String>,
    /// Java: reRollTarget
    pub re_roll_target: Option<String>,
    /// Java: minimumRolls (player-id → minimum required roll)
    pub minimum_rolls: std::collections::HashMap<String, i32>,
    /// Java: initialCount
    pub initial_count: i32,
    /// Java: playerIdForSingleUseReRoll (implements SingleReRollUseState.getId)
    pub player_id_for_single_use_re_roll: Option<String>,
}

impl StepStateMultipleRolls {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            re_roll_available_against: Vec::new(),
            block_targets: Vec::new(),
            first_run: true,
            team_re_roll_available: false,
            pro_re_roll_available: false,
            consummate_available: false,
            re_roll_source: None,
            single_use_re_roll_source: None,
            re_roll_target: None,
            minimum_rolls: std::collections::HashMap::new(),
            initial_count: 0,
            player_id_for_single_use_re_roll: None,
        }
    }

    // ── SingleReRollUseState interface (Java) ────────────────────────────────

    /// Java: SingleReRollUseState.getId()
    pub fn get_id(&self) -> Option<&str> {
        self.player_id_for_single_use_re_roll.as_deref()
    }

    /// Java: SingleReRollUseState.setId(String)
    pub fn set_id(&mut self, player_id: String) {
        self.player_id_for_single_use_re_roll = Some(player_id);
    }

    /// Java: SingleReRollUseState.setReRollSource(ReRollSource)
    pub fn set_re_roll_source(&mut self, source: Option<String>) {
        self.re_roll_source = source;
    }
}

impl Default for StepStateMultipleRolls {
    fn default() -> Self { Self::new() }
}

impl Step for StepStateMultipleRolls {
    fn id(&self) -> StepId { StepId::StateMultipleRolls }

    /// Java bb2020 `StepStateMultipleRolls.toJsonValue` (:32-48). Java's class is an
    /// IJsonSerializable state, not an AbstractStep, so its object has only these keys:
    /// GOTO_LABEL_ON_FAILURE, PLAYER_IDS (blockTargets), PLAYER_ID (reRollTarget), FIRST_RUN,
    /// PRO_RE_ROLL_OPTION, TEAM_RE_ROLL_OPTION, CONSUMMATE_OPTION, RE_ROLL_AVAILABLE_AGAINST
    /// ("reRollAvailableFor"), RE_ROLL_SOURCE, MINIMUM_ROLLS (player id -> int object), NUMBER
    /// (initialCount), RE_ROLL_SOURCE_SINGLE_USE, PLAYER_ID_SINGLE_USE_RE_ROLL. Re-roll sources
    /// are written under their Java names (`re_roll_sources::java_name`).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        use ffb_model::model::re_roll_sources;
        let source = |s: &Option<String>| -> serde_json::Value {
            s.as_deref().map(|s| re_roll_sources::java_name(s).unwrap_or(s)).into()
        };
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("playerIds".into(), step_json::strings(Some(&self.block_targets)));
        obj.insert("playerId".into(), self.re_roll_target.as_deref().into());
        obj.insert("firstRun".into(), self.first_run.into());
        obj.insert("proReRollOption".into(), self.pro_re_roll_available.into());
        obj.insert("teamReRollOption".into(), self.team_re_roll_available.into());
        obj.insert("consummateOption".into(), self.consummate_available.into());
        obj.insert("reRollAvailableFor".into(), step_json::strings(Some(&self.re_roll_available_against)));
        obj.insert("reRollSource".into(), source(&self.re_roll_source));
        obj.insert("minimumRolls".into(), serde_json::Value::Object(
            self.minimum_rolls.iter().map(|(k, v)| (k.clone(), serde_json::Value::from(*v))).collect()));
        obj.insert("number".into(), self.initial_count.into());
        obj.insert("reRollSourceSingleUse".into(), source(&self.single_use_re_roll_source));
        obj.insert("playerIdSingleUseReRoll".into(), self.player_id_for_single_use_re_roll.as_deref().into());
    }

    /// Java bb2020 `StepStateMultipleRolls.initFrom` (:51-67): every key back (re-roll sources in
    /// the engine's spelling, `re_roll_sources::engine_name`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        use ffb_model::model::re_roll_sources;
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.block_targets = j.strings("playerIds").unwrap_or_default();
        self.re_roll_target = j.opt_str("playerId");
        self.first_run = j.bool("firstRun");
        self.pro_re_roll_available = j.bool("proReRollOption");
        self.team_re_roll_available = j.bool("teamReRollOption");
        self.re_roll_available_against = j.strings("reRollAvailableFor").unwrap_or_default();
        self.re_roll_source = j.opt_str("reRollSource").map(|s| re_roll_sources::engine_name(&s));
        self.minimum_rolls = obj.get("minimumRolls").and_then(serde_json::Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| v.as_i64().map(|i| (k.clone(), i as i32))).collect())
            .unwrap_or_default();
        self.initial_count = j.i32("number");
        self.single_use_re_roll_source = j.opt_str("reRollSourceSingleUse").map(|s| re_roll_sources::engine_name(&s));
        self.player_id_for_single_use_re_roll = j.opt_str("playerIdSingleUseReRoll");
        self.consummate_available = j.bool("consummateOption");
    }

    fn start(&mut self, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }

    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java bb2020 `StepStateMultipleRolls.toJsonValue` (:32-48) and `initFrom` (:51-67).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut s = StepStateMultipleRolls::new();
        s.goto_label_on_failure = "END_BLOCKING".into();
        s.block_targets = vec!["d1".into(), "d2".into()];
        s.re_roll_target = Some("d2".into());
        s.first_run = false;
        s.pro_re_roll_available = true;
        s.team_re_roll_available = true;
        s.consummate_available = true;
        s.re_roll_available_against = vec!["d1".into()];
        s.re_roll_source = Some("TRR".into());
        s.minimum_rolls.insert("d1".into(), 3);
        s.initial_count = 2;
        s.single_use_re_roll_source = Some("TRR".into());
        s.player_id_for_single_use_re_roll = Some("p5".into());
        let mut obj = serde_json::Map::new();
        s.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["gotoLabelOnFailure"], "endBlocking");
        assert_eq!(obj["playerIds"], serde_json::json!(["d1", "d2"]));
        assert_eq!(obj["playerId"], "d2");
        assert_eq!(obj["firstRun"], false);
        assert_eq!(obj["proReRollOption"], true);
        assert_eq!(obj["teamReRollOption"], true);
        assert_eq!(obj["consummateOption"], true);
        assert_eq!(obj["reRollAvailableFor"], serde_json::json!(["d1"]));
        assert_eq!(obj["reRollSource"], "Team ReRoll");
        assert_eq!(obj["minimumRolls"], serde_json::json!({"d1": 3}));
        assert_eq!(obj["number"], 2);
        assert_eq!(obj["reRollSourceSingleUse"], "Team ReRoll");
        assert_eq!(obj["playerIdSingleUseReRoll"], "p5");
        assert_eq!(obj.len(), 13);

        let mut back = StepStateMultipleRolls::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.goto_label_on_failure, "END_BLOCKING");
        assert_eq!(back.block_targets, vec!["d1".to_string(), "d2".to_string()]);
        assert_eq!(back.re_roll_target.as_deref(), Some("d2"));
        assert!(!back.first_run && back.pro_re_roll_available && back.team_re_roll_available && back.consummate_available);
        assert_eq!(back.re_roll_available_against, vec!["d1".to_string()]);
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
        assert_eq!(back.minimum_rolls.get("d1"), Some(&3));
        assert_eq!(back.initial_count, 2);
        assert_eq!(back.single_use_re_roll_source.as_deref(), Some("TRR"));
        assert_eq!(back.player_id_for_single_use_re_roll.as_deref(), Some("p5"));
    }

    #[test]
    fn default_fields() {
        let s = StepStateMultipleRolls::new();
        assert!(s.first_run, "firstRun defaults to true (Java)");
        assert!(!s.team_re_roll_available);
        assert!(!s.pro_re_roll_available);
        assert!(!s.consummate_available);
        assert_eq!(s.initial_count, 0);
        assert!(s.block_targets.is_empty());
        assert!(s.minimum_rolls.is_empty());
    }

    #[test]
    fn single_use_re_roll_state_get_set() {
        let mut s = StepStateMultipleRolls::new();
        assert!(s.get_id().is_none());
        s.set_id("player42".into());
        assert_eq!(s.get_id(), Some("player42"));
    }

    #[test]
    fn set_re_roll_source() {
        let mut s = StepStateMultipleRolls::new();
        s.set_re_roll_source(Some("PRO".into()));
        assert_eq!(s.re_roll_source.as_deref(), Some("PRO"));
        s.set_re_roll_source(None);
        assert!(s.re_roll_source.is_none());
    }

    #[test]
    fn step_start_returns_next() {
        let mut step = StepStateMultipleRolls::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepStateMultipleRolls::new();
        assert!(!step.set_parameter(&StepParameter::NrOfDice(3)));
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }
}
