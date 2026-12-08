/// Step sequence builder — mirrors Java `generator/Sequence.java`.
///
/// Generators call `Sequence::add` / `add_labelled` / `jump` to describe the ordered list of
/// steps for an action, then `build()` returns the `Vec<SequenceStep>`. The stack's
/// `push_sequence` reverses the vec so the first-authored step ends on top and runs first,
/// matching Java's `StepStack.push(List<IStep>)` iterating back-to-front.

use ffb_model::enums::Rules;
use crate::skill_behaviour::step_hook::{hooked_steps, HookPoint};
use crate::step::framework::{StepId, StepParameter};
pub use crate::step::framework::SequenceStep;

/// Builder that accumulates step entries in authored order.
/// Java API: `sequence.add(stepId, params...)` and `sequence.jump(label)`.
#[derive(Default)]
pub struct Sequence {
    steps: Vec<SequenceStep>,
}

impl Sequence {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a step without a label (Java `sequence.add(stepId, params...)`).
    pub fn add(&mut self, step_id: StepId, params: Vec<StepParameter>) {
        self.steps.push(SequenceStep { push_log: None, step_id, label: None, params });
    }

    /// Add a step with a goto-target label (Java `sequence.add(stepId, label, params...)`).
    pub fn add_labelled(&mut self, step_id: StepId, label: impl Into<String>, params: Vec<StepParameter>) {
        self.steps.push(SequenceStep { push_log: None, step_id, label: Some(label.into()), params });
    }

    /// Push a `GOTO_LABEL` step targeting `target_label` (Java `sequence.jump(label)`).
    pub fn jump(&mut self, target_label: impl Into<String>) {
        let target = target_label.into();
        self.add(StepId::GotoLabel, vec![StepParameter::GotoLabel(target)]);
    }

    /// Java `sequence.insertHooks(HookPoint, params...)` — inserts every step registered for
    /// this edition/hook-point combination (see `skill_behaviour::step_hook::hooked_steps`),
    /// each carrying the same `params`, in registration order.
    pub fn insert_hooks(&mut self, rules: Rules, hook_point: HookPoint, params: Vec<StepParameter>) {
        for &step_id in hooked_steps(rules, hook_point) {
            self.add(step_id, params.clone());
        }
    }

    /// Consume the builder and return the accumulated steps in authored order.
    pub fn build(self) -> Vec<SequenceStep> {
        self.steps
    }

    /// `build()` for a generator whose Java `pushSequence` writes a DEBUG line first
    /// (`debugLog.log(DEBUG, gameId, line)`): the line rides on the sequence's first step and the
    /// driver writes it at the push (R5.5b5d).
    pub fn build_logged(mut self, line: impl Into<String>) -> Vec<SequenceStep> {
        if let Some(first) = self.steps.first_mut() {
            first.push_log = Some(line.into());
        }
        self.steps
    }
}

/// Standard step labels — mirrors Java `IStepLabel`.
pub mod labels {
    pub const END_BLOCKING: &str = "END_BLOCKING";
    pub const END_MOVING: &str = "END_MOVING";
    pub const END_FOULING: &str = "END_FOULING";
    pub const END_PASSING: &str = "END_PASSING";
    pub const END_SELECTING: &str = "END_SELECTING";
    pub const END_KICKOFF: &str = "END_KICKOFF";
    pub const END_FEEDING: &str = "END_FEEDING";
    pub const NEXT: &str = "NEXT";
    pub const FALL_DOWN: &str = "FALL_DOWN";
    pub const PUSHBACK: &str = "PUSHBACK";
    pub const BOTH_DOWN: &str = "BOTH_DOWN";
    pub const DODGE_BLOCK: &str = "DODGE_BLOCK";
    pub const RETRY_DODGE: &str = "RETRY_DODGE";
    pub const SHADOWING: &str = "SHADOWING";
    pub const SCATTER_BALL: &str = "SCATTER_BALL";
    pub const DEFENDER_DROPPED: &str = "DEFENDER_DROPPED";
    pub const ATTACKER_DROPPED: &str = "ATTACKER_DROPPED";
    pub const DROP_FALLING_PLAYERS: &str = "DROP_FALLING_PLAYERS";
    pub const JUGGERNAUT: &str = "JUGGERNAUT";
    pub const STEADY_FOOTING: &str = "STEADY_FOOTING";
    pub const HYPNOTIC_GAZE: &str = "HYPNOTIC_GAZE";
    pub const MOVE_START: &str = "MOVE_START";
    pub const BLITZ_TURN: &str = "BLITZ_TURN";
    pub const KICKOFF_ANIMATION: &str = "KICKOFF_ANIMATION";
    pub const PASS: &str = "PASS";
    pub const HAIL_MARY_PASS: &str = "HAIL_MARY_PASS";
    pub const MISSED_PASS: &str = "MISSED_PASS";
    pub const INTERCEPT: &str = "INTERCEPT";
    pub const RESOLVE_PASS: &str = "RESOLVE_PASS";
    pub const HAND_OVER: &str = "HAND_OVER";
    pub const APOTHECARY_ATTACKER: &str = "APOTHECARY_ATTACKER";
    pub const END: &str = "END";
    // Bomb
    pub const END_BOMB: &str = "END_BOMB";
    // EndGame
    pub const END_GAME: &str = "END_GAME";
    // ScatterPlayer / ThrowTeamMate
    pub const APOTHECARY_HIT_PLAYER: &str = "APOTHECARY_HIT_PLAYER";
    pub const END_SCATTER_PLAYER: &str = "END_SCATTER_PLAYER";
    pub const APOTHECARY_THROWN_PLAYER: &str = "APOTHECARY_THROWN_PLAYER";
    pub const END_THROW_TEAM_MATE: &str = "END_THROW_TEAM_MATE";
    pub const END_KICK_TEAM_MATE: &str = "END_KICK_TEAM_MATE";
    pub const EAT_TEAM_MATE: &str = "EAT_TEAM_MATE";
    pub const RIGHT_STUFF: &str = "RIGHT_STUFF";
    // SelectBlitzTarget
    pub const SELECT: &str = "SELECT";
    pub const END_BLITZING: &str = "END_BLITZING";
    // SpecialEffect
    pub const END_SPECIAL_EFFECT: &str = "END_SPECIAL_EFFECT";
    // BB2016-specific
    pub const APOTHECARY_DEFENDER: &str = "APOTHECARY_DEFENDER";
    pub const KICK_TM_DOUBLE_ROLLED: &str = "KICK_TM_DOUBLE_ROLLED";
    pub const APOTHECARY_KICKED_PLAYER: &str = "APOTHECARY_KICKED_PLAYER";
    pub const FUMBLE_TTM_PASS: &str = "FUMBLE_TTM_PASS";
    pub const SKIP_PILE_DRIVER: &str = "SKIP_PILE_DRIVER";

    /// The Rust label of a Java `IStepLabel` value (the inverse of `to_java`, R5.4c):
    /// "endSelecting" -> "END_SELECTING", "kickTeamMateDoubleRolled" -> KICK_TM_DOUBLE_ROLLED,
    /// "dodgeAgain" -> RETRY_DODGE.
    pub fn from_java(label: &str) -> String {
        match label {
            "kickTeamMateDoubleRolled" => return KICK_TM_DOUBLE_ROLLED.into(),
            "dodgeAgain" => return RETRY_DODGE.into(),
            _ => {}
        }
        let mut out = String::with_capacity(label.len() + 4);
        for c in label.chars() {
            if c.is_ascii_uppercase() {
                out.push('_');
            }
            out.extend(c.to_uppercase());
        }
        out
    }

    /// The Java `IStepLabel` value of a Rust label: the constant's name in camel case, except
    /// `KICK_TM_DOUBLE_ROLLED` = "kickTeamMateDoubleRolled" and `RETRY_DODGE` = "dodgeAgain"
    /// (IStepLabel.java:44,49). Used where Java writes a label into JSON (FINISH_BACKLOG R5.4).
    pub fn to_java(label: &str) -> String {
        match label {
            KICK_TM_DOUBLE_ROLLED => return "kickTeamMateDoubleRolled".into(),
            RETRY_DODGE => return "dodgeAgain".into(),
            _ => {}
        }
        let mut out = String::with_capacity(label.len());
        let mut upper_next = false;
        for c in label.chars() {
            if c == '_' {
                upper_next = true;
            } else if upper_next {
                out.extend(c.to_uppercase());
                upper_next = false;
            } else {
                out.extend(c.to_lowercase());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IStepLabel.java:9-56, every constant with its value.
    #[test]
    fn labels_map_to_the_java_istep_label_values() {
        use labels::*;
        let java = [
            (APOTHECARY_ATTACKER, "apothecaryAttacker"), (APOTHECARY_DEFENDER, "apothecaryDefender"),
            (APOTHECARY_HIT_PLAYER, "apothecaryHitPlayer"), (APOTHECARY_THROWN_PLAYER, "apothecaryThrownPlayer"),
            (APOTHECARY_KICKED_PLAYER, "apothecaryKickedPlayer"), (ATTACKER_DROPPED, "attackerDropped"),
            (BLITZ_TURN, "blitzTurn"), (BOTH_DOWN, "bothDown"), (DEFENDER_DROPPED, "defenderDropped"),
            (DODGE_BLOCK, "dodgeBlock"), (DROP_FALLING_PLAYERS, "dropFallingPlayers"),
            (EAT_TEAM_MATE, "eatTeamMate"), (END, "end"), (END_BLITZING, "endBlitzing"),
            (END_BLOCKING, "endBlocking"), (END_BOMB, "endBomb"), (END_FEEDING, "endFeeding"),
            (END_FOULING, "endFouling"), (END_GAME, "endGame"), (END_KICK_TEAM_MATE, "endKickTeamMate"),
            (END_KICKOFF, "endKickoff"), (END_MOVING, "endMoving"), (END_PASSING, "endPassing"),
            (END_SCATTER_PLAYER, "endScatterPlayer"), (END_SELECTING, "endSelecting"),
            (END_SPECIAL_EFFECT, "endSpecialEffect"), (END_THROW_TEAM_MATE, "endThrowTeamMate"),
            (FALL_DOWN, "fallDown"), (FUMBLE_TTM_PASS, "fumbleTtmPass"), (HAIL_MARY_PASS, "hailMaryPass"),
            (HAND_OVER, "handOver"), (HYPNOTIC_GAZE, "hypnoticGaze"), (INTERCEPT, "intercept"),
            (JUGGERNAUT, "juggernaut"), (KICKOFF_ANIMATION, "kickoffAnimation"),
            (KICK_TM_DOUBLE_ROLLED, "kickTeamMateDoubleRolled"), (MISSED_PASS, "missedPass"),
            (NEXT, "next"), (PASS, "pass"), (PUSHBACK, "pushback"), (RETRY_DODGE, "dodgeAgain"),
            (RESOLVE_PASS, "resolvePass"), (RIGHT_STUFF, "rightStuff"), (SCATTER_BALL, "scatterBall"),
            (SELECT, "select"), (SHADOWING, "shadowing"), (SKIP_PILE_DRIVER, "skipPileDriver"),
            (STEADY_FOOTING, "steadyFooting"),
        ];
        assert_eq!(java.len(), 48);
        for (rust, value) in java {
            assert_eq!(to_java(rust), value, "{rust}");
            assert_eq!(from_java(value), rust, "{value}");
        }
    }

    #[test]
    fn add_creates_unlabelled_step() {
        let mut seq = Sequence::new();
        seq.add(StepId::Apothecary, vec![]);
        let steps = seq.build();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].step_id, StepId::Apothecary);
        assert!(steps[0].label.is_none());
        assert!(steps[0].params.is_empty());
    }

    #[test]
    fn add_labelled_creates_step_with_label() {
        let mut seq = Sequence::new();
        seq.add_labelled(StepId::Apothecary, "MY_LABEL", vec![]);
        let steps = seq.build();
        assert_eq!(steps[0].label.as_deref(), Some("MY_LABEL"));
    }

    #[test]
    fn jump_creates_goto_label_step() {
        let mut seq = Sequence::new();
        seq.jump("END");
        let steps = seq.build();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].step_id, StepId::GotoLabel);
        assert!(matches!(steps[0].params[0], StepParameter::GotoLabel(ref s) if s == "END"));
    }

    #[test]
    fn build_returns_steps_in_authored_order() {
        let mut seq = Sequence::new();
        seq.add(StepId::Apothecary, vec![]);
        seq.add(StepId::GotoLabel, vec![]);
        let steps = seq.build();
        assert_eq!(steps[0].step_id, StepId::Apothecary);
        assert_eq!(steps[1].step_id, StepId::GotoLabel);
    }
    #[test]
    fn insert_hooks_bb2016_adds_safe_throw() {
        let mut seq = Sequence::new();
        seq.insert_hooks(Rules::Bb2016, HookPoint::PassIntercept, vec![StepParameter::GotoLabelOnFailure("END".into())]);
        let steps = seq.build();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].step_id, StepId::SafeThrow);
        assert!(matches!(steps[0].params[0], StepParameter::GotoLabelOnFailure(ref s) if s == "END"));
    }

    #[test]
    fn insert_hooks_bb2020_adds_cloud_burster() {
        let mut seq = Sequence::new();
        seq.insert_hooks(Rules::Bb2020, HookPoint::PassIntercept, vec![]);
        let steps = seq.build();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].step_id, StepId::CloudBurster);
    }

    #[test]
    fn insert_hooks_bb2025_adds_nothing() {
        let mut seq = Sequence::new();
        seq.insert_hooks(Rules::Bb2025, HookPoint::PassIntercept, vec![]);
        assert!(seq.build().is_empty());
    }

    #[test]
    fn build_returns_multiple_steps_in_order() {
        let mut seq = Sequence::new();
        seq.add(StepId::Apothecary, vec![]);
        seq.add(StepId::GotoLabel, vec![]);
        let steps = seq.build();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].step_id, StepId::Apothecary);
        assert_eq!(steps[1].step_id, StepId::GotoLabel);
    }
}
