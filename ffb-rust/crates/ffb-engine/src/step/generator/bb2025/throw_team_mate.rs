/// BB2025 Throw Team-Mate step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.ThrowTeamMate`.
use ffb_model::enums::ApothecaryMode;
use ffb_model::types::FieldCoordinate;
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};
use super::activation_sequence_builder::ActivationSequenceBuilder;

#[derive(Debug, Clone)]
pub struct ThrowTeamMateParams {
    pub thrown_player_id: Option<String>,
    pub is_kicked: bool,
    pub target_coordinate: Option<FieldCoordinate>,
    /// The driver runs this BB2025 generator for BB2020 games too, and the two editions' TTM tails
    /// genuinely differ (`bb2020/ThrowTeamMate.java:56` has a PICK_UP where BB2025 has
    /// STEADY_FOOTING, and the END_SCATTER_PLAYER / SCATTER_BALL labels sit on different steps).
    pub rules: ffb_model::enums::Rules,
    /// The game's upstream server revision (`game.server_revision`, §U1.5); base by default.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for ThrowTeamMateParams {
    fn default() -> Self {
        Self {
            thrown_player_id: None,
            is_kicked: false,
            target_coordinate: None,
            // `Rules` has no `Default`; BB2025 matches the other generator param structs
            // (`BlitzBlockParams`, `BlockParams`) so an un-set `rules` keeps the BB2025 shape.
            rules: ffb_model::enums::Rules::Bb2025,
            server_revision: ffb_model::model::server_revision::ServerRevision::base(),
        }
    }
}

pub struct ThrowTeamMate;

impl ThrowTeamMate {
    pub fn new() -> Self { Self }

    pub fn build_sequence(params: &ThrowTeamMateParams) -> Vec<SequenceStep> {
        // Java asks the game's SequenceGeneratorFactory: a BB2020 game builds `bb2020/ThrowTeamMate`.
        if matches!(params.rules, ffb_model::enums::Rules::Bb2020) {
            return crate::step::generator::bb2020::throw_team_mate::ThrowTeamMate::build_sequence(
                &crate::step::generator::bb2020::throw_team_mate::ThrowTeamMateParams {
                    thrown_player_id: params.thrown_player_id.clone(),
                    is_kicked: params.is_kicked,
                    target_coordinate: params.target_coordinate,
                });
        }
        let mut seq = Sequence::new();
        // 1 INIT_THROW_TEAM_MATE
        let mut init_p = vec![
            StepParameter::GotoLabelOnEnd(labels::END_THROW_TEAM_MATE.into()),
            StepParameter::IsKickedPlayer(params.is_kicked),
        ];
        if let Some(ref id) = params.thrown_player_id {
            init_p.push(StepParameter::ThrownPlayerId(Some(id.clone())));
        }
        if let Some(coord) = params.target_coordinate {
            init_p.push(StepParameter::TargetCoordinate(coord));
        }
        seq.add(StepId::InitThrowTeamMate, init_p);

        // 2-14 [ACTIVATION(END_THROW_TEAM_MATE; eventual defender = thrown player)]
        // `generator/bb2020/ThrowTeamMate.java`: the hand-written activation has no
        // STEADY_FOOTING and lists SET_DEFENDER(thrownPlayerId) unconditionally. The builder
        // was not told the edition here, so a BB2020 throw got the BB2025 activation.
        ActivationSequenceBuilder::new()
            .with_rules(params.rules)
            .with_failure_label(labels::END_THROW_TEAM_MATE)
            .with_eventual_defender(params.thrown_player_id.clone())
            .add_to(&mut seq);

        // ALWAYS_HUNGRY (failure → EAT_TEAM_MATE, success → RESOLVE_PASS)
        seq.add(StepId::AlwaysHungry, vec![
            StepParameter::IsKickedPlayer(params.is_kicked),
            StepParameter::GotoLabelOnFailure(labels::EAT_TEAM_MATE.into()),
            StepParameter::GotoLabelOnSuccess(labels::RESOLVE_PASS.into()),
        ]);
        // THROW_TEAM_MATE
        seq.add(StepId::ThrowTeamMate, vec![
            StepParameter::IsKickedPlayer(params.is_kicked),
        ]);
        // DISPATCH_SCATTER_PLAYER [RESOLVE_PASS]
        seq.add_labelled(StepId::DispatchScatterPlayer, labels::RESOLVE_PASS, vec![
            StepParameter::IsKickedPlayer(params.is_kicked),
        ]);
        // RIGHT_STUFF [RIGHT_STUFF]
        seq.add_labelled(StepId::RightStuff, labels::RIGHT_STUFF, vec![
            StepParameter::IsKickedPlayer(params.is_kicked),
            StepParameter::GotoLabelOnSuccess(labels::END_SCATTER_PLAYER.into()),
        ]);

        // STEADY_FOOTING (goto END_SCATTER_PLAYER on success)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::GotoLabelOnSuccess(labels::END_SCATTER_PLAYER.into()),
        ]);
        // §U1.5 DWARFEN_GRIT, n124 (upstream 902d80e24, PR #273; 0909
        // generator/bb2025/ThrowTeamMate.java:44): HANDLE_DROP_PLAYER_CONTEXT for the failed
        // landing's DropPlayerContext (StepRightStuff).
        if params.rules == ffb_model::enums::Rules::Bb2025
            && params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
        {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // GOTO_LABEL → APOTHECARY_THROWN_PLAYER
        seq.jump(labels::APOTHECARY_THROWN_PLAYER);
        // EAT_TEAM_MATE [EAT_TEAM_MATE]
        seq.add_labelled(StepId::EatTeamMate, labels::EAT_TEAM_MATE, vec![]);
        // APOTHECARY [APOTHECARY_THROWN_PLAYER] (THROWN_PLAYER)
        seq.add_labelled(StepId::Apothecary, labels::APOTHECARY_THROWN_PLAYER, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::ThrownPlayer),
        ]);
        // CATCH_SCATTER_THROW_IN [END_SCATTER_PLAYER]
        seq.add_labelled(StepId::CatchScatterThrowIn, labels::END_SCATTER_PLAYER, vec![]);
        // RESET_TO_MOVE [END_THROW_TEAM_MATE]
        seq.add_labelled(StepId::ResetToMove, labels::END_THROW_TEAM_MATE, vec![]);
        // END_THROW_TEAM_MATE
        seq.add(StepId::EndThrowTeamMate, vec![]);
        seq.build_logged("push throwTeamMateSequence onto stack")
    }
}

impl Default for ThrowTeamMate {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §U1.5 DWARFEN_GRIT, n124 (upstream 902d80e24): 0909 generator/bb2025/ThrowTeamMate.java:44
    /// adds HANDLE_DROP_PLAYER_CONTEXT after the RIGHT_STUFF STEADY_FOOTING; 3.2.0 jumps straight
    /// to APOTHECARY_THROWN_PLAYER.
    #[test]
    fn the_landing_context_is_handled_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let next = |rev| {
            let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams { server_revision: rev, ..Default::default() });
            let i = steps.iter().position(|s| s.step_id == StepId::RightStuff).unwrap();
            assert_eq!(steps[i + 1].step_id, StepId::SteadyFooting);
            steps[i + 2].step_id
        };
        assert_eq!(next(ServerRevision::base()), StepId::GotoLabel);
        assert_eq!(next(ServerRevision::at("0909").unwrap()), StepId::HandleDropPlayerContext);
    }

    /// `bb2020/ThrowTeamMate.java:56` ends the scatter with a PICK_UP carrying the
    /// END_SCATTER_PLAYER label (a successful RIGHT_STUFF landing goes to a pick-up), failing to
    /// SCATTER_BALL -- which labels CATCH_SCATTER_THROW_IN. BB2025 replaced that PICK_UP with
    /// STEADY_FOOTING and moved END_SCATTER_PLAYER onto CATCH_SCATTER_THROW_IN. The driver runs this
    /// BB2025 generator for BB2020 games, so the difference has to be edition-gated here.
    #[test]
    fn bb2020_ttm_ends_the_scatter_with_pick_up_not_steady_footing() {
        use ffb_model::enums::Rules;
        let bb2025 = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        assert!(!bb2025.iter().any(|s| s.step_id == StepId::PickUp),
            "BB2025 has no PICK_UP in the TTM tail");
        assert!(bb2025.iter().any(|s| s.step_id == StepId::SteadyFooting));
        let csti = bb2025.iter().find(|s| s.step_id == StepId::CatchScatterThrowIn
            && s.label.as_deref() == Some(labels::END_SCATTER_PLAYER));
        assert!(csti.is_some(), "BB2025 puts END_SCATTER_PLAYER on CATCH_SCATTER_THROW_IN");

        let bb2020 = ThrowTeamMate::build_sequence(&ThrowTeamMateParams {
            rules: Rules::Bb2020, ..Default::default() });
        let pick_up = bb2020.iter().find(|s| s.step_id == StepId::PickUp)
            .expect("BB2020 resolves the landing with a PICK_UP");
        assert_eq!(pick_up.label.as_deref(), Some(labels::END_SCATTER_PLAYER),
            "the PICK_UP is what RIGHT_STUFF's success jumps to");
        assert!(pick_up.params.iter().any(|p| matches!(
            p, StepParameter::GotoLabelOnFailure(l) if l == labels::SCATTER_BALL)));
        // Scope this to the TAIL: the shared `ActivationSequenceBuilder` also emits a
        // STEADY_FOOTING near the top, which BB2020's Java activation block does not have. That is
        // a separate, unrelated edition difference in the ACTIVATION (noted in the ledger), not
        // something this gate touches — so assert only about the region after RIGHT_STUFF.
        let rs = bb2020.iter().position(|s| s.step_id == StepId::RightStuff).unwrap();
        assert!(!bb2020[rs..].iter().any(|s| s.step_id == StepId::SteadyFooting),
            "BB2020 has no STEADY_FOOTING in the TTM tail");
        assert!(bb2020.iter().any(|s| s.step_id == StepId::CatchScatterThrowIn
            && s.label.as_deref() == Some(labels::SCATTER_BALL)),
            "BB2020 puts SCATTER_BALL on CATCH_SCATTER_THROW_IN");
    }

    #[test]
    fn throw_team_mate_has_25_steps_with_activation() {
        // Java pushSequence: INIT_THROW_TEAM_MATE (1) + ActivationSequenceBuilder w/o eventual
        // defender (13, no SET_DEFENDER since thrown_player_id is None) + 11 own steps = 25.
        let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        assert_eq!(steps.len(), 25);
        assert_eq!(steps[1].step_id, StepId::InitActivation);
    }

    #[test]
    fn throw_team_mate_sets_eventual_defender_when_thrown_player_id_present() {
        // Java: ActivationSequenceBuilder.create()...withEventualDefender(params.getThrownPlayerId())
        // adds a SET_DEFENDER step when the thrown player id is known.
        let params = ThrowTeamMateParams { thrown_player_id: Some("p9".into()), ..Default::default() };
        let steps = ThrowTeamMate::build_sequence(&params);
        assert_eq!(steps.len(), 26);
        let sd = steps.iter().find(|s| s.step_id == StepId::SetDefender).unwrap();
        assert!(sd.params.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "p9")));
    }

    #[test]
    fn throw_team_mate_ends_with_end_throw_team_mate() {
        let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        assert_eq!(steps.last().unwrap().step_id, StepId::EndThrowTeamMate);
    }

    #[test]
    fn throw_team_mate_eat_team_mate_is_labelled() {
        let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        let etm = steps.iter().find(|s| s.step_id == StepId::EatTeamMate).unwrap();
        assert_eq!(etm.label.as_deref(), Some(labels::EAT_TEAM_MATE));
    }

    #[test]
    fn throw_team_mate_apothecary_thrown_player_is_labelled() {
        let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        let apo = steps.iter().find(|s| s.label.as_deref() == Some(labels::APOTHECARY_THROWN_PLAYER)).unwrap();
        assert_eq!(apo.step_id, StepId::Apothecary);
    }

    #[test]
    fn throw_team_mate_resolve_pass_is_labelled() {
        let steps = ThrowTeamMate::build_sequence(&ThrowTeamMateParams::default());
        let rp = steps.iter().find(|s| s.label.as_deref() == Some(labels::RESOLVE_PASS)).unwrap();
        assert_eq!(rp.step_id, StepId::DispatchScatterPlayer);
    }
}
