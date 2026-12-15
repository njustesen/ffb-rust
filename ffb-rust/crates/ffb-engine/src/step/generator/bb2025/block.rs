/// BB2025 block action step sequence.
/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.Block`.
use ffb_model::enums::{ApothecaryMode, Rules};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::sequence::{Sequence, SequenceStep, labels};
use super::activation_sequence_builder::ActivationSequenceBuilder;

/// Parameters for the Block sequence — mirrors Java `Block.SequenceParams`.
#[derive(Debug, Clone)]
pub struct BlockParams {
    pub block_defender_id: Option<String>,
    pub using_stab: bool,
    pub using_chainsaw: bool,
    pub using_vomit: bool,
    pub using_breathe_fire: bool,
    pub using_chomp: bool,
    pub ask_for_block_kind: bool,
    pub publish_defender: bool,
    /// Ruleset this sequence is being built for — see `bb2025::BlitzBlockParams::rules`, which
    /// gates the same entry in the sibling BlitzBlock sequence for the same reason:
    /// `bb2025/Block.java:43` adds PICK_UP between TRICKSTER and CATCH_SCATTER_THROW_IN and
    /// `bb2020/Block.java` does not.
    pub rules: Rules,
    /// The game's upstream server revision (`game.server_revision`, §U1.5): from
    /// JUMP_UP_BEFORE_FOUL_APPEARANCE the sequence runs JUMP_UP before FOUL_APPEARANCE and has
    /// no STAND_UP.
    pub server_revision: ffb_model::model::server_revision::ServerRevision,
}

impl Default for BlockParams {
    fn default() -> Self {
        Self {
            block_defender_id: None,
            using_stab: false,
            using_chainsaw: false,
            using_vomit: false,
            using_breathe_fire: false,
            using_chomp: false,
            ask_for_block_kind: false,
            publish_defender: false,
            rules: Rules::Bb2025,
            server_revision: ffb_model::model::server_revision::ServerRevision::base(),
        }
    }
}

pub struct Block;

impl Block {
    pub fn new() -> Self { Self }

    /// Build the block step sequence (Java `pushSequence`).
    /// Returns steps in authored order; the stack reverses them on push.
    pub fn build_sequence(params: &BlockParams) -> Vec<SequenceStep> {
        // Java asks the game's SequenceGeneratorFactory: a BB2020 game builds `bb2020/Block`.
        if matches!(params.rules, Rules::Bb2020) {
            return crate::step::generator::bb2020::block::Block::build_sequence(
                &crate::step::generator::bb2020::block::BlockParams {
                    block_defender_id: params.block_defender_id.clone(),
                    using_stab: params.using_stab,
                    using_chainsaw: params.using_chainsaw,
                    using_vomit: params.using_vomit,
                    using_breathe_fire: params.using_breathe_fire,
                    ask_for_block_kind: params.ask_for_block_kind,
                    publish_defender: params.publish_defender,
                });
        }
        let mut seq = Sequence::new();
        let fl = labels::END_BLOCKING;

        // 1 INIT_BLOCKING
        let mut init_params = vec![
            StepParameter::GotoLabelOnEnd(fl.into()),
            StepParameter::UsingStab(params.using_stab),
            StepParameter::UsingChainsaw(params.using_chainsaw),
            StepParameter::UsingVomit(params.using_vomit),
            StepParameter::UsingBreatheFire(params.using_breathe_fire),
            StepParameter::UsingChomp(params.using_chomp),
            StepParameter::AskForBlockKind(params.ask_for_block_kind),
            StepParameter::PublishDefender(params.publish_defender),
        ];
        if let Some(ref id) = params.block_defender_id {
            init_params.push(StepParameter::BlockDefenderId(id.clone()));
        }
        seq.add(StepId::InitBlocking, init_params);

        // 2 [ACTIVATION(END_BLOCKING; SET_DEFENDER)]
        // `generator/bb2020/Block.java:30-39`: the hand-written activation has no
        // STEADY_FOOTING and lists SET_DEFENDER(blockDefenderId) unconditionally. The builder
        // was not told the edition here, so a BB2020 block got the BB2025 activation.
        ActivationSequenceBuilder::new()
            .with_rules(params.rules)
            .with_failure_label(fl)
            .with_old_defender(params.block_defender_id.clone())
            .with_eventual_defender(params.block_defender_id.clone())
            .add_to(&mut seq);

        // From JUMP_UP_BEFORE_FOUL_APPEARANCE (upstream ef74589d0, 0909 bb2025/Block.java:36-38):
        // JUMP_UP, FOUL_APPEARANCE, DUMP_OFF and no STAND_UP.
        let jump_up_first = params.server_revision
            .is_on(ffb_model::model::server_revision::sw::JUMP_UP_BEFORE_FOUL_APPEARANCE);
        if params.server_revision.is_on(ffb_model::model::server_revision::sw::JUMP_UP_BEFORE_FOUL_APPEARANCE) {
            seq.add(StepId::JumpUp, vec![
                StepParameter::GotoLabelOnFailure(fl.into()),
            ]);
        }
        // 3 FOUL_APPEARANCE
        seq.add(StepId::FoulAppearance, vec![
            StepParameter::GotoLabelOnFailure(fl.into()),
        ]);
        // 4 DUMP_OFF
        seq.add(StepId::DumpOff, vec![]);
        if !jump_up_first {
            // 5 JUMP_UP
            seq.add(StepId::JumpUp, vec![
                StepParameter::GotoLabelOnFailure(fl.into()),
            ]);
            // 6 STAND_UP
            seq.add(StepId::StandUp, vec![
                StepParameter::GotoLabelOnFailure(fl.into()),
            ]);
        }
        // 7 BLOCK_STATISTICS
        seq.add(StepId::BlockStatistics, vec![]);
        // 8 DAUNTLESS
        seq.add(StepId::Dauntless, vec![]);
        // 9 TRICKSTER
        seq.add(StepId::Trickster, vec![]);
        // 10 PICK_UP — BB2025 only; see `BlockParams::rules`.
        seq.add(StepId::PickUp, vec![
            StepParameter::GotoLabelOnFailure(labels::DROP_FALLING_PLAYERS.into()),
        ]);
        // 11 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 12 STAB
        seq.add(StepId::Stab, vec![
            StepParameter::GotoLabelOnSuccess(labels::DEFENDER_DROPPED.into()),
        ]);
        // 13 BLOCK_CHAINSAW
        seq.add(StepId::BlockChainsaw, vec![
            StepParameter::GotoLabelOnSuccess(labels::DEFENDER_DROPPED.into()),
            StepParameter::GotoLabelOnFailure(labels::ATTACKER_DROPPED.into()),
        ]);
        // 14 STEADY_FOOTING (chainsaw attacker — goto END on success)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::GotoLabelOnSuccess(fl.into()),
        ]);
        // 15 PROJECTILE_VOMIT
        seq.add(StepId::ProjectileVomit, vec![
            StepParameter::GotoLabelOnSuccess(labels::DEFENDER_DROPPED.into()),
            StepParameter::GotoLabelOnFailure(labels::ATTACKER_DROPPED.into()),
        ]);
        // 16 BREATHE_FIRE
        seq.add(StepId::BreatheFire, vec![
            StepParameter::GotoLabelOnSuccess(labels::DEFENDER_DROPPED.into()),
            StepParameter::GotoLabelOnFailure(labels::ATTACKER_DROPPED.into()),
            StepParameter::GotoLabelOnEnd(fl.into()),
        ]);
        // 17 STEADY_FOOTING (attacker — goto END on success)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Attacker),
            StepParameter::GotoLabelOnSuccess(fl.into()),
        ]);
        // 18 STEADY_FOOTING (defender — goto END on success)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
            StepParameter::GotoLabelOnSuccess(fl.into()),
        ]);
        // 19 HANDLE_DROP_PLAYER_CONTEXT
        seq.add(StepId::HandleDropPlayerContext, vec![]);
        // 20 CHOMP
        seq.add(StepId::Chomp, vec![
            StepParameter::GotoLabelOnEnd(fl.into()),
        ]);
        // 21 GO_FOR_IT (ball-and-chain GFI)
        // Java generator/bb2020/Block.java:63 fails this GO_FOR_IT straight to NEXT and has no
        // STEADY_FOOTING step (the bb2020 StepGoForIt publishes INJURY_TYPE, not a
        // SteadyFootingContext); bb2025/Block.java goes through STEADY_FOOTING.
        seq.add(StepId::GoForIt, vec![
            StepParameter::GotoLabelOnFailure(
                { labels::STEADY_FOOTING }.into()),
            StepParameter::BallAndChainGfi(true),
        ]);
        // 22 STEADY_FOOTING [STEADY_FOOTING] (goto NEXT label on failure)
        seq.add_labelled(StepId::SteadyFooting, labels::STEADY_FOOTING, vec![
            StepParameter::GotoLabelOnFailure(labels::NEXT.into()),
        ]);
        // 23 BLOCK_BALL_AND_CHAIN [NEXT]
        seq.add_labelled(StepId::BlockBallAndChain, labels::NEXT, vec![
            StepParameter::GotoLabelOnPushback(labels::PUSHBACK.into()),
        ]);
        // 24 BLOCK_ROLL
        seq.add(StepId::BlockRoll, vec![]);
        // 25 BLOCK_CHOICE
        seq.add(StepId::BlockChoice, vec![
            StepParameter::GotoLabelOnDodge(labels::DODGE_BLOCK.into()),
            StepParameter::GotoLabelOnJuggernaut(labels::JUGGERNAUT.into()),
            StepParameter::GotoLabelOnPushback(labels::PUSHBACK.into()),
        ]);
        // 26 GOTO_LABEL → DROP_FALLING_PLAYERS
        seq.jump(labels::DROP_FALLING_PLAYERS);
        // 27 JUGGERNAUT [JUGGERNAUT]
        seq.add_labelled(StepId::Juggernaut, labels::JUGGERNAUT, vec![
            StepParameter::GotoLabelOnSuccess(labels::PUSHBACK.into()),
        ]);
        // 28 BOTH_DOWN
        seq.add(StepId::BothDown, vec![]);
        // 29 WRESTLE
        seq.add(StepId::Wrestle, vec![]);
        // 30 GOTO_LABEL → DROP_FALLING_PLAYERS
        seq.jump(labels::DROP_FALLING_PLAYERS);
        // 31 BLOCK_DODGE [DODGE_BLOCK]
        seq.add_labelled(StepId::BlockDodge, labels::DODGE_BLOCK, vec![]);
        // 32 PUSHBACK [PUSHBACK]
        seq.add_labelled(StepId::Pushback, labels::PUSHBACK, vec![]);
        // 33 APOTHECARY (crowd push)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::CrowdPush),
        ]);
        // 34 FOLLOWUP
        seq.add(StepId::Followup, vec![]);
        // BB2020 ONLY: `bb2020/Block.java:86-89` runs TENTACLES, SHADOWING and PICK_UP between
        // FOLLOWUP and DROP_FALLING_PLAYERS; `bb2025/Block.java:90-93` goes straight from one to
        // the other. That PICK_UP is what makes an attacker who ends up on a loose ball try to
        // pick it up — and a No Hands attacker (goblin Fanatic, Ball & Chain) fails it WITHOUT a
        // roll, which bounces the ball (goblin bb2020 seed 98 i=10, rng 20).
        //
        // It is only correct alongside `StepFollowup` republishing FOLLOWUP_CHOICE, which is what
        // sets `StepPickUp::ignore`: a DECLINED follow-up must disable this pick-up entirely
        // (goblin bb2020 seed 50 — otherwise it rolls a d6 Java never rolls).
        //
        // Java's `sequence.jump(DROP_FALLING_PLAYERS)` after PICK_UP is a no-op here: the very
        // next entry IS the DROP_FALLING_PLAYERS-labelled step, so falling through is equivalent.
        // 35 DROP_FALLING_PLAYERS [DROP_FALLING_PLAYERS]
        seq.add_labelled(StepId::DropFallingPlayers, labels::DROP_FALLING_PLAYERS, vec![]);
        // 36 STEADY_FOOTING (defender)
        seq.add(StepId::SteadyFooting, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]);
        // 37 HANDLE_DROP_PLAYER_CONTEXT
        seq.add(StepId::HandleDropPlayerContext, vec![]);
        // 38 PLACE_BALL [DEFENDER_DROPPED]
        seq.add_labelled(StepId::PlaceBall, labels::DEFENDER_DROPPED, vec![]);
        // 39 APOTHECARY (defender)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]);
        // 40 STEADY_FOOTING [ATTACKER_DROPPED] (attacker)
        seq.add_labelled(StepId::SteadyFooting, labels::ATTACKER_DROPPED, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Attacker),
        ]);
        // §U1.5 DWARFEN_GRIT, n130 (upstream 47cdda727, PR #273; 0909 generator/bb2025/Block.java:101):
        // HANDLE_DROP_PLAYER_CONTEXT for StepDropFallingPlayers' attacker DropPlayerContext.
        if params.rules == ffb_model::enums::Rules::Bb2025
            && params.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
        {
            seq.add(StepId::HandleDropPlayerContext, vec![]);
        }
        // 41 PLACE_BALL
        seq.add(StepId::PlaceBall, vec![]);
        // 42 APOTHECARY (attacker)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Attacker),
        ]);
        // 43 TRAP_DOOR [SCATTER_BALL]
        seq.add_labelled(StepId::TrapDoor, labels::SCATTER_BALL, vec![]);
        // 44 APOTHECARY (trap door)
        seq.add(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::TrapDoor),
        ]);
        // 45 CATCH_SCATTER_THROW_IN
        seq.add(StepId::CatchScatterThrowIn, vec![]);
        // 46 END_BLOCKING [END_BLOCKING]
        seq.add_labelled(StepId::EndBlocking, fl, vec![]);

        seq.build_logged("push blockSequence onto stack")
    }
}

impl Default for Block {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_sequence_starts_with_init_blocking() {
        let steps = Block::build_sequence(&BlockParams::default());
        assert_eq!(steps[0].step_id, StepId::InitBlocking);
    }

    /// §U1.5 DWARFEN_GRIT, n130 (upstream 47cdda727): 0909 generator/bb2025/Block.java:101 adds
    /// HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING[ATTACKER_DROPPED]; 3.2.0 has none there.
    #[test]
    fn the_attacker_drop_context_is_handled_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let next = |rev| {
            let steps = Block::build_sequence(&BlockParams { server_revision: rev, ..Default::default() });
            let i = steps.iter().position(|s| s.step_id == StepId::SteadyFooting
                && s.label.as_deref() == Some(labels::ATTACKER_DROPPED)).unwrap();
            steps[i + 1].step_id
        };
        assert_eq!(next(ServerRevision::base()), StepId::PlaceBall);
        assert_eq!(next(ServerRevision::at("0909").unwrap()), StepId::HandleDropPlayerContext);
    }

    /// 3.2.0 bb2025/Block.java:36-39: FOUL_APPEARANCE, DUMP_OFF, JUMP_UP, STAND_UP. 0909
    /// (upstream ef74589d0, switch JUMP_UP_BEFORE_FOUL_APPEARANCE) :36-38: JUMP_UP,
    /// FOUL_APPEARANCE, DUMP_OFF, no STAND_UP.
    #[test]
    fn jump_up_moves_before_foul_appearance_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let order = |rev: ServerRevision| -> Vec<StepId> {
            Block::build_sequence(&BlockParams { server_revision: rev, ..Default::default() })
                .into_iter().map(|s| s.step_id)
                .filter(|id| matches!(id, StepId::JumpUp | StepId::FoulAppearance | StepId::DumpOff | StepId::StandUp))
                .collect()
        };
        assert_eq!(order(ServerRevision::base()),
            vec![StepId::FoulAppearance, StepId::DumpOff, StepId::JumpUp, StepId::StandUp]);
        assert_eq!(order(ServerRevision::at("0909").unwrap()),
            vec![StepId::JumpUp, StepId::FoulAppearance, StepId::DumpOff]);
    }

    #[test]
    fn block_sequence_ends_with_end_blocking() {
        let steps = Block::build_sequence(&BlockParams::default());
        let last = steps.last().unwrap();
        assert_eq!(last.step_id, StepId::EndBlocking);
        assert_eq!(last.label.as_deref(), Some(labels::END_BLOCKING));
    }

    #[test]
    fn block_sequence_contains_block_roll() {
        let steps = Block::build_sequence(&BlockParams::default());
        assert!(steps.iter().any(|s| s.step_id == StepId::BlockRoll));
    }

    #[test]
    fn block_sequence_contains_pushback_labelled() {
        let steps = Block::build_sequence(&BlockParams::default());
        let pushback = steps.iter().find(|s| s.step_id == StepId::Pushback).unwrap();
        assert_eq!(pushback.label.as_deref(), Some(labels::PUSHBACK));
    }

    #[test]
    fn block_sequence_contains_drop_falling_players_labelled() {
        let steps = Block::build_sequence(&BlockParams::default());
        let dfp = steps.iter().find(|s| s.step_id == StepId::DropFallingPlayers).unwrap();
        assert_eq!(dfp.label.as_deref(), Some(labels::DROP_FALLING_PLAYERS));
    }

    #[test]
    fn block_sequence_defender_id_in_init_params() {
        let params = BlockParams { block_defender_id: Some("p42".into()), ..Default::default() };
        let steps = Block::build_sequence(&params);
        let init = &steps[0];
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "p42")));
    }

    /// The BLOCK twin of `bb2025::blitz_block`'s gate: `bb2025/Block.java:43` runs PICK_UP between
    /// TRICKSTER and CATCH_SCATTER_THROW_IN, `bb2020/Block.java` does not (its only PICK_UP is
    /// after SHADOWING, in the pushback branch). The stray attempt drew a d6 Java never rolls,
    /// shifting the injury and casualty rolls by one (goblin bb2020 seed 50 i=13).
    #[test]
    fn pick_up_before_catch_scatter_is_bb2025_only() {
        let count_between = |rules: Rules| {
            let steps = Block::build_sequence(&BlockParams { rules, ..Default::default() });
            let trickster = steps.iter().position(|s| s.step_id == StepId::Trickster).unwrap();
            let catch = steps.iter().skip(trickster)
                .position(|s| s.step_id == StepId::CatchScatterThrowIn).unwrap() + trickster;
            steps[trickster..catch].iter().filter(|s| s.step_id == StepId::PickUp).count()
        };
        assert_eq!(count_between(Rules::Bb2025), 1);
        assert_eq!(count_between(Rules::Bb2020), 0);
    }

    /// The other direction: `bb2020/Block.java:86-89` runs TENTACLES, SHADOWING and PICK_UP
    /// between FOLLOWUP and DROP_FALLING_PLAYERS where `bb2025/Block.java:90-93` goes straight
    /// from one to the other. That PICK_UP bounces a loose ball off a No Hands attacker who ends
    /// up standing on it (goblin bb2020 seed 98 i=10).
    #[test]
    fn followup_pick_up_is_bb2020_only() {
        let after_followup = |rules: Rules| {
            let steps = Block::build_sequence(&BlockParams { rules, ..Default::default() });
            let followup = steps.iter().position(|s| s.step_id == StepId::Followup).unwrap();
            let drop = steps.iter().skip(followup)
                .position(|s| s.step_id == StepId::DropFallingPlayers).unwrap() + followup;
            steps[followup + 1..drop].iter().map(|s| s.step_id).collect::<Vec<_>>()
        };
        assert_eq!(after_followup(Rules::Bb2025), Vec::<StepId>::new());
        assert_eq!(
            after_followup(Rules::Bb2020),
            // `bb2020/Block.java:86-91`: ..., jump(DROP_FALLING_PLAYERS), FALL_DOWN, jump(ATTACKER_DROPPED)
            vec![StepId::Tentacles, StepId::Shadowing, StepId::PickUp,
                 StepId::GotoLabel, StepId::FallDown, StepId::GotoLabel]);
    }

    /// A BB2020 game gets the bb2020 generator's sequence, whole (Java's SequenceGeneratorFactory).
    #[test]
    fn a_bb2020_game_gets_the_bb2020_generator() {
        let served = Block::build_sequence(&BlockParams {
            rules: Rules::Bb2020, block_defender_id: Some("d".into()), using_stab: true, ..Default::default() });
        let own = crate::step::generator::bb2020::block::Block::build_sequence(
            &crate::step::generator::bb2020::block::BlockParams {
                block_defender_id: Some("d".into()), using_stab: true, ..Default::default() });
        assert_eq!(format!("{served:?}"), format!("{own:?}"));
    }

    /// Java `generator/bb2020/Block.java:63`: the ball-and-chain GO_FOR_IT fails straight to NEXT.
    #[test]
    fn bb2020_ball_and_chain_go_for_it_fails_to_next() {
        let bb2020 = Block::build_sequence(&BlockParams { rules: Rules::Bb2020, ..Default::default() });
        let gfi = bb2020.iter().find(|s| s.step_id == StepId::GoForIt).unwrap();
        assert!(gfi.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnFailure(l) if l == labels::NEXT)));
        assert!(!bb2020.iter().any(|s| s.label.as_deref() == Some(labels::STEADY_FOOTING)));
    }
}
