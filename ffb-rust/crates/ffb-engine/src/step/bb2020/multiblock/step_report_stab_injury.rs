/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.multiblock.StepReportStabInjury`.
///
/// Reports a stab injury result in the multi-block context.
///
/// Initialisation (mandatory):
///   - `target` (PLAYER_ID): the stabbed player's ID.
///
/// Start:
///   - If `injury_result` is set, calls `injuryResult.report(this)` to emit the injury report.
///   - Always → NEXT_STEP.
///
/// setParameter:
///   - INJURY_RESULT: stores the incoming InjuryResult.
///
/// This step does not handle any commands — it runs once on start().
///
/// StepException when PLAYER_ID not provided: not ported — headless engine trusts callers set this.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::InjuryResult;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepReportStabInjury` (bb2020/multiblock).
pub struct StepReportStabInjury {
    /// Java: `target` — the stabbed player's ID (mandatory init param).
    pub target: Option<String>,
    /// Java: `injuryResult` — the injury that was sustained.
    pub injury_result: Option<Box<InjuryResult>>,
}

impl StepReportStabInjury {
    pub fn new() -> Self {
        Self {
            target: None,
            injury_result: None,
        }
    }
}

impl Default for StepReportStabInjury {
    fn default() -> Self { Self::new() }
}

impl Step for StepReportStabInjury {
    fn id(&self) -> StepId { StepId::ReportStabInjury }

    /// Java bb2020 `StepReportStabInjury.toJsonValue` (:60-67): INJURY_RESULT (only when set),
    /// PLAYER_ID (target).
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(result) = &self.injury_result {
            obj.insert("injuryResult".into(), result.to_json_value(rules));
        }
        obj.insert("playerId".into(), self.target.as_deref().into());
    }

    /// Java bb2020 `StepReportStabInjury.initFrom` (:70-82): INJURY_RESULT when present, PLAYER_ID.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        if let Some(result) = obj.get("injuryResult").filter(|v| !v.is_null())
            .and_then(|v| InjuryResult::from_json(rules, v)) {
            self.injury_result = Some(Box::new(result));
        }
        self.target = crate::step::step_json::JsonIn(obj).opt_str("playerId");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let mut out = StepOutcome::next();
        if let Some(ref mut ir) = self.injury_result {
            if let Some(ev) = ir.report(game) {
                out = out.with_event(ev);
            }
        }
        out
    }

    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // This step does not handle commands — Java has no handleCommand override.
        StepOutcome::next()
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: StepParameterKey.PLAYER_ID (init via StepParameterSet in init())
            StepParameter::PlayerId(id) => {
                self.target = Some(id.clone());
                true
            }
            // Java StepReportStabInjury has no setParameter override (AbstractStep.setParameter
            // :172-175 returns false): a published INJURY_RESULT never reaches it, so it reports
            // only an injury restored by initFrom. Taking the HandleDropPlayerContext's result
            // here reported a Multiple Block stab twice (U4.3, dark_elf_stabmb_sk seed 1199662).
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{ApothecaryMode, Rules};

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java bb2020 `StepReportStabInjury.toJsonValue` (:60-67) and `initFrom` (:70-82).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepReportStabInjury::new();
        step.target = Some("p2".into());
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().defender_id = Some("p2".into());
        ir.set_already_reported(true);
        step.injury_result = Some(Box::new(ir));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["playerId"], "p2");
        assert_eq!(obj["injuryResult"], step.injury_result.as_ref().unwrap().to_json_value(Rules::Bb2020));
        assert_eq!(obj["injuryResult"]["alreadyReported"], true);
        let mut back = StepReportStabInjury::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.target.as_deref(), Some("p2"));
        let r = back.injury_result.unwrap();
        assert!(r.is_already_reported());
        assert_eq!(r.injury_context().defender_id.as_deref(), Some("p2"));

        // :62 no INJURY_RESULT key while unset
        let mut obj = serde_json::Map::new();
        StepReportStabInjury::new().json_fields(Rules::Bb2020, &mut obj);
        assert!(!obj.contains_key("injuryResult"));
    }

    #[test]
    fn start_returns_next_step_when_no_injury() {
        let mut game = make_game();
        let mut step = StepReportStabInjury::new();
        step.target = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn start_returns_next_step_with_injury() {
        let mut game = make_game();
        let mut step = StepReportStabInjury::new();
        step.target = Some("p2".into());
        step.injury_result = Some(Box::new(InjuryResult::new(ApothecaryMode::HitPlayer)));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_player_id() {
        let mut step = StepReportStabInjury::new();
        assert!(step.set_parameter(&StepParameter::PlayerId("target_p".into())));
        assert_eq!(step.target, Some("target_p".into()));
    }

    /// Java bb2020 StepReportStabInjury does not override setParameter (AbstractStep :172-175):
    /// a published INJURY_RESULT is not taken, so the step reports nothing.
    #[test]
    fn a_published_injury_result_is_not_taken() {
        let mut step = StepReportStabInjury::new();
        let ir = Box::new(InjuryResult::new(ApothecaryMode::HitPlayer));
        assert!(!step.set_parameter(&StepParameter::InjuryResult(ir)));
        assert!(step.injury_result.is_none());
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepReportStabInjury::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn handle_command_returns_next_step() {
        let mut game = make_game();
        let mut step = StepReportStabInjury::new();
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }
}
