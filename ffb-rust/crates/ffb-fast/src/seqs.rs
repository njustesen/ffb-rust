//! The BB2025 sequence generators (`ffb-engine/src/step/generator/bb2025/`), for the newest
//! server revision (every switch on). One function per generator; each pushes its sequence
//! through the effects of the running step (`Fx::push`).
//!
//! Parameter values: a label is `Label as i32`, a boolean 0 / 1, a player a slot
//! (`steps::NO_PLAYER` for none), a coordinate `Coord::pack`, an enum its discriminant
//! (`steps::NONE` for none). A MOVE_STACK parameter says only that there is a path (its
//! length); the squares are in `Ctx::path`.

use crate::board::Slot;
use crate::enums::{ApothecaryMode, Label, ParamKey as K, PlayerAction, StepId};
use crate::geom::Coord;
use crate::machine::Fx;
use crate::seq::{emit, Builder, Template};
use crate::steps::{NONE, NO_PLAYER};

/// `TricksterTrigger`, in the engine's order.
pub mod trickster_trigger {
    pub const BLOCK: i32 = 0;
    pub const HYPNOTIC_GAZE: i32 = 1;
    pub const STAR_PLAYER_RULE: i32 = 2;
}

/// The templates of a generator, one per shape (`seq::emit`).
///
/// Every generator here is three items: `NAME_shape` (which template a parameter set uses:
/// whatever decides which steps there are, or a parameter of a step added as fixed),
/// `NAME_build` (the sequence, over a [`Builder`]) and `NAME` (the push). The test
/// `every_generator_patches_to_what_it_builds_whole` holds the fast path equal to the whole
/// build.
macro_rules! templates {
    ($n:expr) => {{
        #[allow(clippy::declare_interior_mutable_const)]
        const NEW: Template = Template::new();
        static T: [Template; $n] = [NEW; $n];
        &T
    }};
}

/// `ActivationSequenceBuilder::add_to`.
pub struct Activation {
    pub failure_label: Label,
    /// `with_old_defender`.
    pub old_defender: Slot,
    /// `with_eventual_defender`.
    pub eventual_defender: Slot,
    pub prevent_null_defender: bool,
    /// `with_target_coordinate`.
    pub target_coordinate: Coord,
}

impl Activation {
    pub const fn new(failure_label: Label) -> Activation {
        Activation {
            failure_label,
            old_defender: crate::board::NO_SLOT,
            eventual_defender: crate::board::NO_SLOT,
            prevent_null_defender: false,
            target_coordinate: Coord::NONE,
        }
    }

    /// Fixed within a shape: the failure label, whether there is an eventual defender. Varying:
    /// the defenders, `prevent_null_defender`, the target coordinate.
    pub fn add_to(&self, seq: &mut Builder) {
        let fl = self.failure_label as i32;
        seq.add(StepId::InitActivation, &[]);
        // The engine gives ANIMAL_SAVAGERY the old defender and the target only when there is
        // one.
        let mut savagery = [(K::GotoLabelOnFailure, fl); 3];
        let mut n = 1;
        if self.old_defender != crate::board::NO_SLOT {
            savagery[n] = (K::BlockDefenderId, self.old_defender as i32);
            n += 1;
        }
        if self.target_coordinate.is_some() {
            savagery[n] = (K::TargetCoordinate, self.target_coordinate.pack() as i32);
            n += 1;
        }
        seq.var(StepId::AnimalSavagery, &savagery[..n]);
        seq.add(StepId::SteadyFooting, &[]);
        seq.add(StepId::HandleDropPlayerContext, &[]);
        seq.add(StepId::PlaceBall, &[]);
        seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::AnimalSavagery as i32)]);
        seq.add(StepId::CatchScatterThrowIn, &[]);
        if self.eventual_defender != crate::board::NO_SLOT {
            seq.var(
                StepId::SetDefender,
                &[(K::BlockDefenderId, self.eventual_defender as i32), (K::IgnoreNullValue, self.prevent_null_defender as i32)],
            );
        }
        seq.add(StepId::GotoLabel, &[(K::GotoLabel, Label::NEXT as i32), (K::AlternateGotoLabel, fl)]);
        seq.add_labelled(StepId::BoneHead, Label::NEXT, &[(K::GotoLabelOnFailure, fl)]);
        seq.add(StepId::ReallyStupid, &[(K::GotoLabelOnFailure, fl)]);
        seq.add(StepId::TakeRoot, &[]);
        seq.add(StepId::UnchannelledFury, &[(K::GotoLabelOnFailure, fl)]);
        seq.add(StepId::BloodLust, &[(K::GotoLabelOnFailure, fl)]);
    }
}

/// `generator/bb2025/select.rs` `SelectParams`. Block targets (a list) are not held: the
/// sequence is built with none.
pub struct SelectParams {
    pub update_persistence: bool,
    pub is_blitz_move: bool,
}

/// `Select::build_sequence`.
pub fn select(fx: &mut Fx, params: &SelectParams) {
    emit(fx, &templates!(4)[select_shape(params)], |seq| select_build(seq, params));
}

fn select_shape(params: &SelectParams) -> usize {
    params.update_persistence as usize | (params.is_blitz_move as usize) << 1
}

fn select_build(seq: &mut Builder, params: &SelectParams) {
    let fl = Label::END_SELECTING;
    seq.add(
        StepId::InitSelecting,
        &[(K::GotoLabelOnEnd, fl as i32), (K::UpdatePersistence, params.update_persistence as i32)],
    );
    Activation::new(fl).add_to(seq);
    seq.add(StepId::GotoLabel, &[(K::GotoLabel, Label::NEXT as i32), (K::AlternateGotoLabel, fl as i32)]);
    seq.add_labelled(StepId::JumpUp, Label::NEXT, &[(K::GotoLabelOnFailure, fl as i32)]);
    seq.add(StepId::StandUp, &[(K::GotoLabelOnFailure, fl as i32)]);
    seq.add_labelled(
        StepId::ResetFumblerooskie,
        fl,
        &[(K::InSelect, 1), (K::ResetForFailedBlock, params.is_blitz_move as i32)],
    );
    seq.add(StepId::EndSelecting, &[(K::BlockTargets, 0)]);
}

/// `generator/bb2025/move_.rs` `MoveParams`. The path itself is `Ctx::path`; the ball and
/// chain re-roll setting (a string) is not held.
pub struct MoveParams {
    /// The path has squares (`!move_stack.is_empty()`); its length.
    pub move_stack_len: usize,
    pub gaze_victim: Slot,
    pub move_start: Coord,
    pub bloodlust_action: Option<PlayerAction>,
}

/// `Move::build_sequence`.
pub fn move_(fx: &mut Fx, params: &MoveParams) {
    emit(fx, &templates!(2)[move_shape(params)], |seq| move_build(seq, params));
}

/// With a gaze victim the activation block has its SET_DEFENDER.
fn move_shape(params: &MoveParams) -> usize {
    (params.gaze_victim != crate::board::NO_SLOT) as usize
}

fn move_build(seq: &mut Builder, params: &MoveParams) {
    let fl = Label::END_MOVING as i32;
    let fall = Label::STEADY_FOOTING as i32;
    let victim = if params.gaze_victim == crate::board::NO_SLOT { NO_PLAYER as i32 } else { params.gaze_victim as i32 };
    let init = [
        (K::GotoLabelOnEnd, fl),
        (K::GazeVictimId, victim),
        (K::BallAndChainRrSetting, NONE as i32),
        (K::MoveStack, params.move_stack_len as i32),
    ];
    seq.var(StepId::InitMoving, if params.move_stack_len > 0 { &init[..] } else { &init[..3] });
    let mut activation = Activation::new(Label::END_MOVING);
    activation.eventual_defender = params.gaze_victim;
    activation.prevent_null_defender = true;
    activation.add_to(seq);
    seq.add(StepId::FoulAppearance, &[(K::GotoLabelOnFailure, fl)]);
    seq.add(StepId::DumpOff, &[]);
    seq.add(StepId::Trickster, &[(K::TricksterTrigger, trickster_trigger::HYPNOTIC_GAZE)]);
    seq.add_labelled(StepId::HypnoticGaze, Label::HYPNOTIC_GAZE, &[(K::GotoLabelOnEnd, fl)]);
    seq.add(
        StepId::MoveBallAndChain,
        &[(K::GotoLabelOnEnd, fl), (K::GotoLabelOnFallDown, Label::FALL_DOWN as i32)],
    );
    seq.add(StepId::Move, &[]);
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, fall)]);
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, fall), (K::BallAndChainGfi, 1)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::Tentacles, &[(K::GotoLabelOnSuccess, fl)]);
    let jump = [(K::GotoLabelOnFailure, fall), (K::MoveStart, params.move_start.pack() as i32)];
    seq.var(StepId::Jump, if params.move_start.is_some() { &jump[..] } else { &jump[..1] });
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::MoveDodge, &[(K::GotoLabelOnFailure, fall)]);
    seq.add(StepId::DivingTackle, &[(K::GotoLabelOnSuccess, Label::RETRY_DODGE as i32)]);
    seq.jump(Label::SHADOWING);
    seq.add_labelled(StepId::MoveDodge, Label::RETRY_DODGE, &[(K::GotoLabelOnFailure, fall)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::DropDivingTackler, &[]);
    seq.add_labelled(StepId::Shadowing, Label::SHADOWING, &[]);
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::SCATTER_BALL as i32)]);
    seq.jump(Label::SCATTER_BALL);
    seq.add_labelled(StepId::DropDivingTackler, Label::FALL_DOWN, &[]);
    seq.add(StepId::Shadowing, &[]);
    seq.add(StepId::FallDown, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::TrapDoor, Label::SCATTER_BALL, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::TrapDoor as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    match params.bloodlust_action {
        Some(a) => seq.var_labelled(StepId::EndMoving, Label::END_MOVING, &[(K::BloodLustAction, a as i32)]),
        None => seq.var_labelled(StepId::EndMoving, Label::END_MOVING, &[]),
    }
}

/// `generator/bb2025/block.rs` `BlockParams` for a regular block: the five block kinds (stab,
/// chainsaw, vomit, breathe fire, chomp), `ask_for_block_kind` and `publish_defender` are false.
pub struct BlockParams {
    /// `block_defender_id`; `NO_SLOT` for none.
    pub block_defender: Slot,
}

/// `Block::build_sequence` (JUMP_UP before FOUL_APPEARANCE, no STAND_UP; with the
/// HANDLE_DROP_PLAYER_CONTEXT of the attacker's fall).
pub fn block(fx: &mut Fx, params: &BlockParams) {
    block_with_kinds(fx, params, 0);
}

/// The block kinds of `BlockParams` / `BlitzBlockParams` (`using_stab`, `using_chainsaw`,
/// `using_vomit`, `using_breathe_fire`, `using_chomp`), one bit each.
pub mod kinds {
    pub const STAB: u8 = 1 << 0;
    pub const CHAINSAW: u8 = 1 << 1;
    pub const VOMIT: u8 = 1 << 2;
    pub const BREATHE_FIRE: u8 = 1 << 3;
    pub const CHOMP: u8 = 1 << 4;
}

/// [`block`] with the block kinds `k` ([`kinds`]).
pub fn block_with_kinds(fx: &mut Fx, params: &BlockParams, k: u8) {
    emit(fx, &templates!(2)[block_shape(params)], |seq| block_build(seq, params, k, false, false));
}

/// `Block::build_sequence` with `publish_defender` and no defender (the second chainsaw attack
/// of `StepEndBlocking`), with the block kinds `k`.
pub fn block_publishing_defender(fx: &mut Fx, k: u8) {
    let params = BlockParams { block_defender: crate::board::NO_SLOT };
    emit(fx, &templates!(1)[0], |seq| block_build(seq, &params, k, true, false));
}

/// [`block`] with `ask_for_block_kind` (the Ball & Chain block of `StepEndMoving` under
/// `allowSpecialBlocksWithBallAndChain`).
pub fn block_asking_kind(fx: &mut Fx, params: &BlockParams) {
    emit(fx, &templates!(2)[block_shape(params)], |seq| block_build(seq, params, 0, false, true));
}

/// The INIT_BLOCKING parameters of the five block kinds.
fn kind_params(k: u8) -> [(K, i32); 5] {
    [
        (K::UsingStab, (k & kinds::STAB != 0) as i32),
        (K::UsingChainsaw, (k & kinds::CHAINSAW != 0) as i32),
        (K::UsingVomit, (k & kinds::VOMIT != 0) as i32),
        (K::UsingBreatheFire, (k & kinds::BREATHE_FIRE != 0) as i32),
        (K::UsingChomp, (k & kinds::CHOMP != 0) as i32),
    ]
}

/// With a defender the activation block has its SET_DEFENDER.
fn block_shape(params: &BlockParams) -> usize {
    (params.block_defender != crate::board::NO_SLOT) as usize
}

fn block_build(seq: &mut Builder, params: &BlockParams, k: u8, publish_defender: bool, ask_for_block_kind: bool) {
    let fl = Label::END_BLOCKING as i32;
    let defender_dropped = Label::DEFENDER_DROPPED as i32;
    let attacker_dropped = Label::ATTACKER_DROPPED as i32;
    let using = kind_params(k);
    let init = [
        (K::GotoLabelOnEnd, fl),
        using[0],
        using[1],
        using[2],
        using[3],
        using[4],
        (K::AskForBlockKind, ask_for_block_kind as i32),
        (K::PublishDefender, publish_defender as i32),
        (K::BlockDefenderId, params.block_defender as i32),
    ];
    let has_defender = params.block_defender != crate::board::NO_SLOT;
    seq.var(StepId::InitBlocking, if has_defender { &init[..] } else { &init[..8] });
    let mut activation = Activation::new(Label::END_BLOCKING);
    activation.old_defender = params.block_defender;
    activation.eventual_defender = params.block_defender;
    activation.add_to(seq);
    seq.add(StepId::JumpUp, &[(K::GotoLabelOnFailure, fl)]);
    seq.add(StepId::FoulAppearance, &[(K::GotoLabelOnFailure, fl)]);
    seq.add(StepId::DumpOff, &[]);
    seq.add(StepId::BlockStatistics, &[]);
    seq.add(StepId::Dauntless, &[]);
    seq.add(StepId::Trickster, &[]);
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::DROP_FALLING_PLAYERS as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::Stab, &[(K::GotoLabelOnSuccess, defender_dropped)]);
    seq.add(StepId::BlockChainsaw, &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped)]);
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::ProjectileVomit, &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped)]);
    seq.add(
        StepId::BreatheFire,
        &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped), (K::GotoLabelOnEnd, fl)],
    );
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32), (K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32), (K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Chomp, &[(K::GotoLabelOnEnd, fl)]);
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, Label::STEADY_FOOTING as i32), (K::BallAndChainGfi, 1)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::NEXT as i32)]);
    seq.add_labelled(StepId::BlockBallAndChain, Label::NEXT, &[(K::GotoLabelOnPushback, Label::PUSHBACK as i32)]);
    seq.add(StepId::BlockRoll, &[]);
    seq.add(
        StepId::BlockChoice,
        &[
            (K::GotoLabelOnDodge, Label::DODGE_BLOCK as i32),
            (K::GotoLabelOnJuggernaut, Label::JUGGERNAUT as i32),
            (K::GotoLabelOnPushback, Label::PUSHBACK as i32),
        ],
    );
    seq.jump(Label::DROP_FALLING_PLAYERS);
    seq.add_labelled(StepId::Juggernaut, Label::JUGGERNAUT, &[(K::GotoLabelOnSuccess, Label::PUSHBACK as i32)]);
    seq.add(StepId::BothDown, &[]);
    seq.add(StepId::Wrestle, &[]);
    seq.jump(Label::DROP_FALLING_PLAYERS);
    seq.add_labelled(StepId::BlockDodge, Label::DODGE_BLOCK, &[]);
    seq.add_labelled(StepId::Pushback, Label::PUSHBACK, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::CrowdPush as i32)]);
    seq.add(StepId::Followup, &[]);
    seq.add_labelled(StepId::DropFallingPlayers, Label::DROP_FALLING_PLAYERS, &[]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add_labelled(StepId::PlaceBall, Label::DEFENDER_DROPPED, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add_labelled(StepId::SteadyFooting, Label::ATTACKER_DROPPED, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::TrapDoor, Label::SCATTER_BALL, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::TrapDoor as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndBlocking, Label::END_BLOCKING, &[]);
}

/// `generator/bb2025/select_blitz_target.rs` `SelectBlitzTarget::build_sequence`.
pub fn select_blitz_target(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], select_blitz_target_build);
}

fn select_blitz_target_build(seq: &mut Builder) {
    let fl = Label::END_BLITZING;
    seq.add_labelled(StepId::SelectBlitzTarget, Label::SELECT, &[(K::GotoLabelOnEnd, fl as i32)]);
    Activation::new(fl).add_to(seq);
    seq.add(StepId::JumpUp, &[(K::GotoLabelOnFailure, fl as i32)]);
    seq.add(StepId::StandUp, &[(K::GotoLabelOnFailure, fl as i32)]);
    seq.add_labelled(StepId::SelectBlitzTargetEnd, fl, &[]);
}

/// The one-step sequence of a failed blitz target selection (`StepSelectBlitzTargetEnd`):
/// END_MOVING with END_PLAYER_ACTION.
pub fn end_moving_ending_the_action(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], end_moving_ending_the_action_build);
}

fn end_moving_ending_the_action_build(seq: &mut Builder) {
    seq.add(StepId::EndMoving, &[(K::EndPlayerAction, 1)]);
}

/// `generator/bb2025/blitz_move.rs` `BlitzMoveParams`. The path itself is `Ctx::path`.
pub struct BlitzMoveParams {
    /// The path has squares (`!move_stack.is_empty()`); its length.
    pub move_stack_len: usize,
    pub gaze_victim: Slot,
    pub move_start: Coord,
}

/// `BlitzMove::build_sequence`: the Move sequence without the activation block, the foul
/// appearance, the dump-off and the gaze.
pub fn blitz_move(fx: &mut Fx, params: &BlitzMoveParams) {
    emit(fx, &templates!(1)[0], |seq| blitz_move_build(seq, params));
}

fn blitz_move_build(seq: &mut Builder, params: &BlitzMoveParams) {
    let fl = Label::END_MOVING as i32;
    let fall = Label::STEADY_FOOTING as i32;
    let victim = if params.gaze_victim == crate::board::NO_SLOT { NO_PLAYER as i32 } else { params.gaze_victim as i32 };
    let init = [(K::GotoLabelOnEnd, fl), (K::GazeVictimId, victim), (K::MoveStack, params.move_stack_len as i32)];
    seq.var(StepId::InitMoving, if params.move_stack_len > 0 { &init[..] } else { &init[..2] });
    seq.add(
        StepId::MoveBallAndChain,
        &[(K::GotoLabelOnEnd, fl), (K::GotoLabelOnFallDown, Label::FALL_DOWN as i32)],
    );
    seq.add(StepId::Move, &[]);
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, fall)]);
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, fall), (K::BallAndChainGfi, 1)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::Tentacles, &[(K::GotoLabelOnSuccess, fl)]);
    let jump = [(K::GotoLabelOnFailure, fall), (K::MoveStart, params.move_start.pack() as i32)];
    seq.var(StepId::Jump, if params.move_start.is_some() { &jump[..] } else { &jump[..1] });
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::MoveDodge, &[(K::GotoLabelOnFailure, fall)]);
    seq.add(StepId::DivingTackle, &[(K::GotoLabelOnSuccess, Label::RETRY_DODGE as i32)]);
    seq.jump(Label::SHADOWING);
    seq.add_labelled(StepId::MoveDodge, Label::RETRY_DODGE, &[(K::GotoLabelOnFailure, fall)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::DropDivingTackler, &[]);
    seq.add_labelled(StepId::Shadowing, Label::SHADOWING, &[]);
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::SCATTER_BALL as i32)]);
    seq.jump(Label::SCATTER_BALL);
    seq.add_labelled(StepId::DropDivingTackler, Label::FALL_DOWN, &[]);
    seq.add(StepId::Shadowing, &[]);
    seq.add(StepId::FallDown, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::TrapDoor, Label::SCATTER_BALL, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::TrapDoor as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndMoving, Label::END_MOVING, &[]);
}

/// `generator/bb2025/blitz_block.rs` `BlitzBlockParams` for a regular block: the five block
/// kinds and `ask_for_block_kind` are false. (`frenzy_block` changes the bb2020 sequence only.)
pub struct BlitzBlockParams {
    /// `block_defender_id`; `NO_SLOT` for none.
    pub block_defender: Slot,
    /// `publish_defender`: the Frenzy block of `StepEndBlocking`.
    pub publish_defender: bool,
}

/// `BlitzBlock::build_sequence`: no activation block; the rush of the blitz and HORNS first,
/// REMOVE_TARGET_SELECTION_STATE (retaining the model data) after the pushback, after the
/// falls and at the end.
pub fn blitz_block(fx: &mut Fx, params: &BlitzBlockParams) {
    blitz_block_with_kinds(fx, params, 0);
}

/// [`blitz_block`] with the block kinds `k` ([`kinds`]).
pub fn blitz_block_with_kinds(fx: &mut Fx, params: &BlitzBlockParams, k: u8) {
    emit(fx, &templates!(1)[0], |seq| blitz_block_build(seq, params, k));
}

fn blitz_block_build(seq: &mut Builder, params: &BlitzBlockParams, k: u8) {
    let fl = Label::END_BLOCKING as i32;
    let defender_dropped = Label::DEFENDER_DROPPED as i32;
    let attacker_dropped = Label::ATTACKER_DROPPED as i32;
    let drop_falling = Label::DROP_FALLING_PLAYERS;
    let using = kind_params(k);
    let init = [
        (K::GotoLabelOnEnd, fl),
        using[0],
        using[1],
        using[2],
        using[3],
        using[4],
        (K::AskForBlockKind, 0),
        (K::PublishDefender, params.publish_defender as i32),
        (K::BlockDefenderId, params.block_defender as i32),
    ];
    let has_defender = params.block_defender != crate::board::NO_SLOT;
    seq.var(StepId::InitBlocking, if has_defender { &init[..] } else { &init[..8] });
    seq.add(StepId::GoForIt, &[(K::GotoLabelOnFailure, Label::STEADY_FOOTING as i32)]);
    seq.add_labelled(StepId::SteadyFooting, Label::STEADY_FOOTING, &[(K::GotoLabelOnFailure, Label::FALL_DOWN as i32)]);
    seq.add(StepId::FoulAppearance, &[(K::GotoLabelOnFailure, fl)]);
    seq.add(StepId::DumpOff, &[]);
    seq.add(StepId::BlockStatistics, &[]);
    seq.add(StepId::Dauntless, &[]);
    seq.add(StepId::Horns, &[]);
    seq.add(StepId::Trickster, &[]);
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, drop_falling as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::Stab, &[(K::GotoLabelOnSuccess, defender_dropped)]);
    seq.add(StepId::BlockChainsaw, &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped)]);
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::ProjectileVomit, &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped)]);
    seq.add(
        StepId::BreatheFire,
        &[(K::GotoLabelOnSuccess, defender_dropped), (K::GotoLabelOnFailure, attacker_dropped), (K::GotoLabelOnEnd, fl)],
    );
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32), (K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32), (K::GotoLabelOnSuccess, fl)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Chomp, &[(K::GotoLabelOnEnd, fl)]);
    seq.add(StepId::BlockRoll, &[]);
    seq.add(
        StepId::BlockChoice,
        &[
            (K::GotoLabelOnDodge, Label::DODGE_BLOCK as i32),
            (K::GotoLabelOnJuggernaut, Label::JUGGERNAUT as i32),
            (K::GotoLabelOnPushback, Label::PUSHBACK as i32),
        ],
    );
    seq.jump(drop_falling);
    seq.add_labelled(StepId::Juggernaut, Label::JUGGERNAUT, &[(K::GotoLabelOnSuccess, Label::PUSHBACK as i32)]);
    seq.add(StepId::BothDown, &[]);
    seq.add(StepId::Wrestle, &[]);
    seq.jump(drop_falling);
    seq.add_labelled(StepId::BlockDodge, Label::DODGE_BLOCK, &[]);
    seq.add_labelled(StepId::Pushback, Label::PUSHBACK, &[]);
    seq.add(StepId::RemoveTargetSelectionState, &[(K::Retain, 1)]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::CrowdPush as i32)]);
    seq.add(StepId::Followup, &[]);
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, drop_falling as i32)]);
    seq.jump(drop_falling);
    seq.add_labelled(StepId::FallDown, Label::FALL_DOWN, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.jump(Label::ATTACKER_DROPPED);
    seq.add_labelled(StepId::DropFallingPlayers, drop_falling, &[]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::RemoveTargetSelectionState, &[(K::Retain, 1)]);
    seq.add(StepId::ResetFumblerooskie, &[(K::ResetForFailedBlock, 1)]);
    seq.add_labelled(StepId::PlaceBall, Label::DEFENDER_DROPPED, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add_labelled(StepId::SteadyFooting, Label::ATTACKER_DROPPED, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add_labelled(StepId::PlaceBall, Label::ATTACKER_DROPPED, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::TrapDoor, Label::SCATTER_BALL, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::TrapDoor as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::RemoveTargetSelectionState, Label::END_BLOCKING, &[(K::Retain, 1)]);
    seq.add(StepId::EndBlocking, &[]);
}

/// `generator/bb2025/pass.rs` `PassParams`.
pub struct PassParams {
    pub target_coordinate: Coord,
}

/// `Pass::build_sequence`. BB2025 registers no step at the PASS_INTERCEPT hook.
pub fn pass(fx: &mut Fx, params: &PassParams) {
    emit(fx, &templates!(1)[0], |seq| pass_build(seq, params));
}

fn pass_build(seq: &mut Builder, params: &PassParams) {
    let end = Label::END_PASSING;
    let init = [(K::GotoLabelOnEnd, end as i32), (K::TargetCoordinate, params.target_coordinate.pack() as i32)];
    seq.var(StepId::InitPassing, &init[..if params.target_coordinate.is_some() { 2 } else { 1 }]);
    Activation { target_coordinate: params.target_coordinate, ..Activation::new(end) }.add_to(seq);
    seq.add(StepId::Bombardier, &[]);
    seq.add(StepId::Animosity, &[(K::GotoLabelOnFailure, end as i32)]);
    seq.add(StepId::PassBlock, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(
        StepId::DispatchPassing,
        &[
            (K::GotoLabelOnEnd, end as i32),
            (K::GotoLabelOnHandOver, Label::HAND_OVER as i32),
            (K::GotoLabelOnHailMaryPass, Label::HAIL_MARY_PASS as i32),
        ],
    );
    seq.add_labelled(
        StepId::Pass,
        Label::PASS,
        &[
            (K::GotoLabelOnEnd, Label::INTERCEPT as i32),
            (K::GotoLabelOnMissedPass, Label::MISSED_PASS as i32),
            (K::GotoLabelOnSavedFumble, end as i32),
        ],
    );
    seq.jump(Label::SCATTER_BALL);
    seq.add_labelled(StepId::HailMaryPass, Label::HAIL_MARY_PASS, &[(K::GotoLabelOnFailure, Label::SCATTER_BALL as i32)]);
    seq.add_labelled(StepId::MissedPass, Label::MISSED_PASS, &[]);
    seq.add_labelled(StepId::Intercept, Label::INTERCEPT, &[(K::GotoLabelOnFailure, Label::RESOLVE_PASS as i32)]);
    seq.add_labelled(StepId::ResolvePass, Label::RESOLVE_PASS, &[]);
    seq.jump(Label::SCATTER_BALL);
    seq.add_labelled(StepId::HandOver, Label::HAND_OVER, &[]);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL, &[]);
    seq.add_labelled(StepId::ResetToMove, end, &[]);
    seq.add(StepId::EndPassing, &[]);
}

/// `generator/bb2025/bomb.rs` `BombParams`: the catcher (`NO_SLOT` for none).
pub struct BombParams {
    pub catcher: Slot,
    pub pass_fumble: bool,
    pub dont_drop_fumble: bool,
}

/// `Bomb::build_sequence` (with RECHECK_EXPLODE_SKILL, BOMB_RECHECK_EXPLODE_SKILL on).
pub fn bomb(fx: &mut Fx, params: &BombParams) {
    emit(fx, &templates!(2)[bomb_shape(params)], |seq| bomb_build(seq, params));
}

/// With a catcher INIT_BOMB has its CATCHER_ID.
fn bomb_shape(params: &BombParams) -> usize {
    (params.catcher != crate::board::NO_SLOT) as usize
}

fn bomb_build(seq: &mut Builder, params: &BombParams) {
    let init = [
        (K::GotoLabelOnEnd, Label::END_BOMB as i32),
        (K::PassFumble, params.pass_fumble as i32),
        (K::DontDropFumble, params.dont_drop_fumble as i32),
        (K::CatcherId, params.catcher as i32),
    ];
    seq.var(StepId::InitBomb, &init[..if params.catcher == crate::board::NO_SLOT { 3 } else { 4 }]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::RecheckExplodeSkill, &[]);
    seq.add(StepId::ResolveBomb, &[]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndBomb, Label::END_BOMB, &[]);
}

/// `SpecialEffect` (the model enum) as SPECIAL_EFFECT_KEY values and the step's JSON names.
pub mod special_effect_key {
    pub const NAMES: &[&str] = &["lightning", "fireball", "zap", "bomb"];
    pub const LIGHTNING: i32 = 0;
    pub const FIREBALL: i32 = 1;
    pub const ZAP: i32 = 2;
    pub const BOMB: i32 = 3;
}

/// `generator/bb2025/special_effect.rs` `SpecialEffectParams` for the bomb (the only effect
/// the fast core plays).
pub struct SpecialEffectParams {
    pub player: Slot,
    pub roll_for_effect: bool,
}

/// `SpecialEffect::build_sequence` (REVERT_END_TURN false: BOMB_TURNOVER_WHEN_DOWN on;
/// HANDLE_DROP_PLAYER_CONTEXT: DWARFEN_GRIT on).
pub fn special_effect(fx: &mut Fx, params: &SpecialEffectParams) {
    special_effect_of(fx, special_effect_key::BOMB, params);
}

/// [`special_effect`] for the effect `key` (a [`special_effect_key`] value): the wizard's
/// spells (`StepWizard::build_spell_seq`).
pub fn special_effect_of(fx: &mut Fx, key: i32, params: &SpecialEffectParams) {
    emit(fx, &templates!(1)[0], |seq| special_effect_build(seq, key, params));
}

fn special_effect_build(seq: &mut Builder, key: i32, params: &SpecialEffectParams) {
    let end = Label::END_SPECIAL_EFFECT as i32;
    seq.var(
        StepId::SpecialEffect,
        &[
            (K::SpecialEffectKey, key),
            (K::PlayerId, params.player as i32),
            (K::RollForEffect, params.roll_for_effect as i32),
            (K::GotoLabelOnFailure, end),
        ],
    );
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, end), (K::RevertEndTurn, 0)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::SpecialEffect as i32)]);
    seq.add_labelled(StepId::NextStep, Label::END_SPECIAL_EFFECT, &[]);
}

/// `generator/bb2025/throw_team_mate.rs` `ThrowTeamMateParams`. The target coordinate is never
/// held by the step that builds the sequence: none.
pub struct ThrowTeamMateParams {
    pub thrown_player: Slot,
    pub is_kicked: bool,
}

/// `ThrowTeamMate::build_sequence`.
pub fn throw_team_mate(fx: &mut Fx, params: &ThrowTeamMateParams) {
    emit(fx, &templates!(4)[throw_team_mate_shape(params)], |seq| throw_team_mate_build(seq, params));
}

/// The kicked flag is a parameter of five fixed steps; with a thrown player the activation
/// block has its SET_DEFENDER.
fn throw_team_mate_shape(params: &ThrowTeamMateParams) -> usize {
    params.is_kicked as usize | ((params.thrown_player != crate::board::NO_SLOT) as usize) << 1
}

fn throw_team_mate_build(seq: &mut Builder, params: &ThrowTeamMateParams) {
    let end = Label::END_THROW_TEAM_MATE;
    let kicked = params.is_kicked as i32;
    let landed = Label::END_SCATTER_PLAYER as i32;
    let init = [(K::GotoLabelOnEnd, end as i32), (K::IsKickedPlayer, kicked), (K::ThrownPlayerId, params.thrown_player as i32)];
    let n = if params.thrown_player == crate::board::NO_SLOT { 2 } else { 3 };
    seq.var(StepId::InitThrowTeamMate, &init[..n]);
    Activation { eventual_defender: params.thrown_player, ..Activation::new(end) }.add_to(seq);
    seq.add(
        StepId::AlwaysHungry,
        &[
            (K::IsKickedPlayer, kicked),
            (K::GotoLabelOnFailure, Label::EAT_TEAM_MATE as i32),
            (K::GotoLabelOnSuccess, Label::RESOLVE_PASS as i32),
        ],
    );
    seq.add(StepId::ThrowTeamMate, &[(K::IsKickedPlayer, kicked)]);
    seq.add_labelled(StepId::DispatchScatterPlayer, Label::RESOLVE_PASS, &[(K::IsKickedPlayer, kicked)]);
    seq.add_labelled(StepId::RightStuff, Label::RIGHT_STUFF, &[(K::IsKickedPlayer, kicked), (K::GotoLabelOnSuccess, landed)]);
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, landed)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.jump(Label::APOTHECARY_THROWN_PLAYER);
    seq.add_labelled(StepId::EatTeamMate, Label::EAT_TEAM_MATE, &[]);
    seq.add_labelled(
        StepId::Apothecary,
        Label::APOTHECARY_THROWN_PLAYER,
        &[(K::ApothecaryMode, ApothecaryMode::ThrownPlayer as i32)],
    );
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::END_SCATTER_PLAYER, &[]);
    seq.add_labelled(StepId::ResetToMove, end, &[]);
    seq.add(StepId::EndThrowTeamMate, &[]);
}

/// `generator/bb2025/foul.rs` `FoulParams`: the fouled player (`NO_SLOT` for none) and the
/// chainsaw flag.
pub struct FoulParams {
    pub defender: Slot,
    pub using_chainsaw: bool,
}

/// `Foul::build_sequence`.
pub fn foul(fx: &mut Fx, params: &FoulParams) {
    emit(fx, &templates!(2)[foul_shape(params)], |seq| foul_build(seq, params));
}

/// With a defender the activation block has its SET_DEFENDER.
fn foul_shape(params: &FoulParams) -> usize {
    (params.defender != crate::board::NO_SLOT) as usize
}

fn foul_build(seq: &mut Builder, params: &FoulParams) {
    let end = Label::END_FOULING;
    let init = [(K::GotoLabelOnEnd, end as i32), (K::UsingChainsaw, params.using_chainsaw as i32), (K::FoulDefenderId, params.defender as i32)];
    let n = if params.defender == crate::board::NO_SLOT { 2 } else { 3 };
    seq.var(StepId::InitFouling, &init[..n]);
    Activation { eventual_defender: params.defender, ..Activation::new(end) }.add_to(seq);
    seq.add(StepId::FoulChainsaw, &[(K::GotoLabelOnFailure, Label::APOTHECARY_ATTACKER as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Foul, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Referee, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(StepId::Bribes, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(StepId::EjectPlayer, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.jump(end);
    seq.add_labelled(StepId::Apothecary, Label::APOTHECARY_ATTACKER, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::CatchScatterThrowIn, end, &[]);
    seq.add(StepId::EndFouling, &[]);
}

/// `generator/mixed/pile_driver.rs` `PileDriver::build_sequence` with its target (a slot):
/// PILE_DRIVER (end SKIP_PILE_DRIVER), the foul's steps, the acting player dropped at
/// END_FOULING, CATCH_SCATTER_THROW_IN (SKIP_PILE_DRIVER), END_FOULING.
pub fn pile_driver(fx: &mut Fx, target: Slot) {
    emit(fx, &templates!(1)[0], |seq| pile_driver_build(seq, target));
}

fn pile_driver_build(seq: &mut Builder, target: Slot) {
    let end = Label::END_FOULING;
    seq.var(StepId::PileDriver, &[(K::GotoLabelOnEnd, Label::SKIP_PILE_DRIVER as i32), (K::PlayerId, target as i32)]);
    seq.add(StepId::FoulChainsaw, &[(K::GotoLabelOnFailure, Label::APOTHECARY_ATTACKER as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Foul, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Referee, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(StepId::Bribes, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(StepId::EjectPlayer, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.jump(end);
    seq.add_labelled(StepId::Apothecary, Label::APOTHECARY_ATTACKER, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add_labelled(StepId::DropActingPlayer, end, &[]);
    seq.add_labelled(StepId::Apothecary, Label::APOTHECARY_ATTACKER, &[(K::ApothecaryMode, ApothecaryMode::DroppedByOwnPlayer as i32)]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SKIP_PILE_DRIVER, &[]);
    seq.add(StepId::EndFouling, &[]);
}

/// `generator/bb2025/punt.rs` `Punt::build_sequence`: INIT_PUNT, the activation (failure END),
/// PUNT_DIRECTION (end SCATTER_BALL), PUNT_DISTANCE, CATCH_SCATTER_THROW_IN (SCATTER_BALL),
/// END_PUNT (END).
pub fn punt(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], punt_build);
}

fn punt_build(seq: &mut Builder) {
    let end = Label::END;
    seq.add(StepId::InitPunt, &[(K::GotoLabelOnEnd, end as i32)]);
    Activation::new(end).add_to(seq);
    seq.add(StepId::PuntDirection, &[(K::GotoLabelOnEnd, Label::SCATTER_BALL as i32)]);
    seq.add(StepId::PuntDistance, &[]);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL, &[]);
    seq.add_labelled(StepId::EndPunt, end, &[]);
}

/// `generator/bb2025/raiding_party.rs` `RaidingParty::build_sequence` as StepEndSelecting
/// pushes it: the activation (failure END), RAIDING_PARTY (END) with the failure label
/// END_SELECTING and no success label.
pub fn raiding_party(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], raiding_party_build);
}

fn raiding_party_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add_labelled(
        StepId::RaidingParty,
        end,
        &[(K::GotoLabelOnFailure, Label::END_SELECTING as i32), (K::GotoLabelOnSuccess, Label::None as i32)],
    );
}

/// `generator/bb2025/throw_keg.rs` `ThrowKeg::build_sequence`: the activation (failure END),
/// THROW_KEG with TARGET_PLAYER_ID when there is a target, STEADY_FOOTING (success END),
/// HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY (DEFENDER), CATCH_SCATTER_THROW_IN, END_THROW_KEG (END).
pub fn throw_keg(fx: &mut Fx, target: crate::board::Slot) {
    emit(fx, &templates!(2)[(target != crate::board::NO_SLOT) as usize], |seq| throw_keg_build(seq, target));
}

fn throw_keg_build(seq: &mut Builder, target: crate::board::Slot) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    let p = [(K::TargetPlayerId, target as i32)];
    seq.var(StepId::ThrowKeg, &p[..(target != crate::board::NO_SLOT) as usize]);
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, end as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndThrowKeg, end, &[]);
}

/// `generator/bb2025/auto_gaze_zoat.rs` `AutoGazeZoat::build_sequence` as StepEndSelecting
/// pushes it: the activation (failure END), AUTO_GAZE_ZOAT (END) with the failure label
/// END_SELECTING and OLD_PLAYER_STATE (the `PlayerState` id) when there is one.
pub fn auto_gaze_zoat(fx: &mut Fx, old_player_state: Option<i32>) {
    emit(fx, &templates!(2)[old_player_state.is_some() as usize], |seq| auto_gaze_zoat_build(seq, old_player_state));
}

fn auto_gaze_zoat_build(seq: &mut Builder, old_player_state: Option<i32>) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    let failure = (K::GotoLabelOnFailure, Label::END_SELECTING as i32);
    match old_player_state {
        Some(s) => seq.var_labelled(StepId::AutoGazeZoat, end, &[failure, (K::OldPlayerState, s)]),
        None => seq.add_labelled(StepId::AutoGazeZoat, end, &[failure]),
    }
}

/// `generator/bb2025/black_ink.rs` `BlackInk::build_sequence` as StepEndSelecting pushes it: the
/// activation (failure END), BLACK_INK (END) with the failure label END_SELECTING and
/// OLD_PLAYER_STATE (the `PlayerState` id) when there is one.
pub fn black_ink(fx: &mut Fx, old_player_state: Option<i32>) {
    emit(fx, &templates!(2)[old_player_state.is_some() as usize], |seq| black_ink_build(seq, old_player_state));
}

fn black_ink_build(seq: &mut Builder, old_player_state: Option<i32>) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    let failure = (K::GotoLabelOnFailure, Label::END_SELECTING as i32);
    match old_player_state {
        Some(s) => seq.var_labelled(StepId::BlackInk, end, &[failure, (K::OldPlayerState, s)]),
        None => seq.add_labelled(StepId::BlackInk, end, &[failure]),
    }
}

/// `generator/bb2025/baleful_hex.rs` `BalefulHex::build_sequence` as StepEndSelecting pushes it:
/// the activation (failure END), BALEFUL_HEX (END) with the failure label END_SELECTING.
pub fn baleful_hex(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], baleful_hex_build);
}

fn baleful_hex_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add_labelled(StepId::BalefulHex, end, &[(K::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
}

/// `generator/bb2025/catch_of_the_day.rs` `CatchOfTheDay::build_sequence` as StepEndSelecting
/// pushes it: the activation (failure END), CATCH_OF_THE_DAY (END) with the failure label
/// END_SELECTING.
pub fn catch_of_the_day(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], catch_of_the_day_build);
}

fn catch_of_the_day_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add_labelled(StepId::CatchOfTheDay, end, &[(K::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
}

/// `generator/bb2025/look_into_my_eyes.rs` `LookIntoMyEyes::build_sequence` as StepEndSelecting
/// pushes it (PUSH_SELECT, no end label): the activation (failure END), INIT_LOOK_INTO_MY_EYES,
/// FOUL_APPEARANCE (failure END), TRICKSTER (STAR_PLAYER_RULE; TRICKSTER_GAZE is on),
/// LOOK_INTO_MY_EYES (END).
pub fn look_into_my_eyes(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], look_into_my_eyes_build);
}

fn look_into_my_eyes_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add(StepId::InitLookIntoMyEyes, &[]);
    seq.add(StepId::FoulAppearance, &[(K::GotoLabelOnFailure, end as i32)]);
    seq.add(StepId::Trickster, &[(K::TricksterTrigger, trickster_trigger::STAR_PLAYER_RULE)]);
    seq.add_labelled(StepId::LookIntoMyEyes, end, &[(K::PushSelect, 1)]);
}

/// `generator/bb2025/then_i_started_blastin.rs` `ThenIStartedBlastin::build_sequence`: the
/// activation (failure END), THEN_I_STARTED_BLASTIN (end END), STEADY_FOOTING (success END),
/// HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY (DEFENDER), CATCH_SCATTER_THROW_IN,
/// END_THEN_I_STARTED_BLASTIN (END).
pub fn then_i_started_blastin(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], then_i_started_blastin_build);
}

fn then_i_started_blastin_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add(StepId::ThenIStartedBlastin, &[(K::GotoLabelOnEnd, end as i32)]);
    seq.add(StepId::SteadyFooting, &[(K::GotoLabelOnSuccess, end as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndThenIStartedBlastin, end, &[]);
}

/// `generator/bb2025/treacherous.rs` `Treacherous::build_sequence` as StepEndSelecting pushes it:
/// the activation (failure END), JUMP_UP and STAND_UP (failure END), TREACHEROUS (END) with the
/// failure label END_SELECTING, HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY (DEFENDER).
pub fn treacherous(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], treacherous_build);
}

fn treacherous_build(seq: &mut Builder) {
    let end = Label::END;
    Activation::new(end).add_to(seq);
    seq.add(StepId::JumpUp, &[(K::GotoLabelOnFailure, end as i32)]);
    seq.add(StepId::StandUp, &[(K::GotoLabelOnFailure, end as i32)]);
    seq.add_labelled(StepId::Treacherous, end, &[(K::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
}

/// `generator/bb2025/furious_outburst.rs` `FuriousOutburst::build_sequence` (12-26):
/// INIT_FURIOUS_OUTBURST (end END), the activation (failure END), FOUL_APPEARANCE (failure END),
/// FIRST_MOVE_FURIOUS_OUTBURST (end END), CATCH_SCATTER_THROW_IN, DUMP_OFF, BLOCK_STATISTICS
/// (NEXT), STAB (success NEXT), DROP_FALLING_PLAYERS, HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL
/// (NEXT), APOTHECARY (DEFENDER), CATCH_SCATTER_THROW_IN, SECOND_MOVE_FURIOUS_OUTBURST (end END),
/// CATCH_SCATTER_THROW_IN, END_FURIOUS_OUTBURST (END).
pub fn furious_outburst(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], furious_outburst_build);
}

fn furious_outburst_build(seq: &mut Builder) {
    let end = Label::END as i32;
    let next = Label::NEXT as i32;
    seq.add(StepId::InitFuriousOutburst, &[(K::GotoLabelOnEnd, end)]);
    Activation::new(Label::END).add_to(seq);
    seq.add(StepId::FoulAppearance, &[(K::GotoLabelOnFailure, end)]);
    seq.add(StepId::FirstMoveFuriousOutburst, &[(K::GotoLabelOnEnd, end)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::DumpOff, &[]);
    seq.add_labelled(StepId::BlockStatistics, Label::NEXT, &[]);
    seq.add(StepId::Stab, &[(K::GotoLabelOnSuccess, next)]);
    seq.add(StepId::DropFallingPlayers, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add_labelled(StepId::PlaceBall, Label::NEXT, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::SecondMoveFuriousOutburst, &[(K::GotoLabelOnEnd, end)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndFuriousOutburst, Label::END, &[]);
}

/// `generator/mixed/quick_bite.rs` `QuickBite::build_sequence` as StepCatchScatterThrowIn
/// pushes it: QUICK_BITE, HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY (QUICK_BITE).
pub fn quick_bite(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], quick_bite_build);
}

fn quick_bite_build(seq: &mut Builder) {
    seq.add(StepId::QuickBite, &[]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::QuickBite as i32)]);
}

/// `generator/bb2025/scatter_player.rs` `ScatterPlayerParams`. The state is the `PlayerState`
/// id.
pub struct ScatterPlayerParams {
    pub thrown_player: Slot,
    pub thrown_player_state: Option<i32>,
    pub thrown_player_has_ball: bool,
    pub thrown_player_coordinate: Coord,
    pub throw_scatter: bool,
    /// The leading SWOOP step.
    pub has_swoop: bool,
}

/// `ScatterPlayer::build_sequence`.
pub fn scatter_player(fx: &mut Fx, params: &ScatterPlayerParams) {
    emit(fx, &templates!(2)[params.has_swoop as usize], |seq| scatter_player_build(seq, params));
}

fn scatter_player_build(seq: &mut Builder, params: &ScatterPlayerParams) {
    if params.has_swoop {
        let mut swoop = [(K::ThrownPlayerHasBall, params.thrown_player_has_ball as i32); 6];
        swoop[1] = (K::ThrowScatter, params.throw_scatter as i32);
        swoop[2] = (K::GotoLabelOnFallDown, Label::APOTHECARY_HIT_PLAYER as i32);
        let mut n = 3;
        if params.thrown_player != crate::board::NO_SLOT {
            swoop[n] = (K::ThrownPlayerId, params.thrown_player as i32);
            n += 1;
        }
        if let Some(state) = params.thrown_player_state {
            swoop[n] = (K::ThrownPlayerState, state);
            n += 1;
        }
        if params.thrown_player_coordinate.is_some() {
            swoop[n] = (K::ThrownPlayerCoordinate, params.thrown_player_coordinate.pack() as i32);
            n += 1;
        }
        seq.var(StepId::Swoop, &swoop[..n]);
    }
    let mut init = [(K::ThrownPlayerHasBall, params.thrown_player_has_ball as i32); 5];
    init[1] = (K::ThrowScatter, params.throw_scatter as i32);
    let mut n = 2;
    if params.thrown_player != crate::board::NO_SLOT {
        init[n] = (K::ThrownPlayerId, params.thrown_player as i32);
        n += 1;
    }
    if let Some(state) = params.thrown_player_state {
        init[n] = (K::ThrownPlayerState, state);
        n += 1;
    }
    if params.thrown_player_coordinate.is_some() {
        init[n] = (K::ThrownPlayerCoordinate, params.thrown_player_coordinate.pack() as i32);
        n += 1;
    }
    seq.var(StepId::InitScatterPlayer, &init[..n]);
    seq.add_labelled(StepId::TrapDoor, Label::SCATTER_BALL, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::TrapDoor as i32)]);
    seq.add(
        StepId::SteadyFooting,
        &[(K::ApothecaryMode, ApothecaryMode::HitPlayer as i32), (K::GotoLabelOnSuccess, Label::END as i32)],
    );
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add_labelled(
        StepId::Apothecary,
        Label::APOTHECARY_HIT_PLAYER,
        &[(K::ApothecaryMode, ApothecaryMode::HitPlayer as i32)],
    );
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndScatterPlayer, Label::END, &[]);
}

/// `generator/bb2025/end_player_action.rs` `EndPlayerActionParams`.
pub struct EndPlayerActionParams {
    pub feeding_allowed: bool,
    pub end_player_action: bool,
    pub end_turn: bool,
    pub check_forgo: bool,
}

/// `EndPlayerAction::build_sequence`.
pub fn end_player_action(fx: &mut Fx, params: &EndPlayerActionParams) {
    emit(fx, &templates!(16)[end_player_action_shape(params)], |seq| end_player_action_build(seq, params));
}

/// Four booleans, each a parameter of a fixed step.
fn end_player_action_shape(params: &EndPlayerActionParams) -> usize {
    params.feeding_allowed as usize
        | (params.end_player_action as usize) << 1
        | (params.end_turn as usize) << 2
        | (params.check_forgo as usize) << 3
}

fn end_player_action_build(seq: &mut Builder, params: &EndPlayerActionParams) {
    let fl = Label::END_FEEDING;
    seq.add(StepId::PlaceCarriedPlayer, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::CrowdPush as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::RemoveTargetSelectionState, &[]);
    seq.add(StepId::ResetFumblerooskie, &[(K::ResetForFailedBlock, 0), (K::EndPlayerAction, 1)]);
    seq.add(
        StepId::InitFeeding,
        &[
            (K::GotoLabelOnEnd, fl as i32),
            (K::FeedingAllowed, params.feeding_allowed as i32),
            (K::EndPlayerAction, params.end_player_action as i32),
            (K::EndTurn, params.end_turn as i32),
        ],
    );
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Feeding as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::StallingPlayer, fl, &[]);
    // No STEADY_FOOTING(HIT_PLAYER) here (engine 0764211c5, head EndPlayerAction.java:36-37): the
    // stalling rock publishes DROP_PLAYER_CONTEXT itself (head StallingExtension.java:140-141).
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::HitPlayer as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::EndFeeding, &[(K::CheckForgo, params.check_forgo as i32)]);
}

/// `generator/bb2025/end_turn.rs` `EndTurn::build_sequence`.
pub fn end_turn(fx: &mut Fx, check_forgo: bool) {
    emit(fx, &templates!(2)[check_forgo as usize], |seq| end_turn_build(seq, check_forgo));
}

fn end_turn_build(seq: &mut Builder, check_forgo: bool) {
    seq.add(StepId::ForgoneStalling, &[(K::CheckForgo, check_forgo as i32)]);
    // No STEADY_FOOTING(HIT_PLAYER) here (engine 0764211c5, head EndTurn.java:24-25).
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::HitPlayer as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::EndTurn, &[]);
}

/// `generator/bb2025/end_game.rs` `EndGame::build_sequence` without admin mode, newest
/// revision (with the AssignTouchdowns step).
pub fn end_game(fx: &mut Fx) {
    emit(fx, &templates!(1)[0], end_game_build);
}

fn end_game_build(seq: &mut Builder) {
    seq.add(StepId::InitEndGame, &[(K::GotoLabelOnEnd, Label::END_GAME as i32), (K::AdminMode, 0)]);
    seq.add(StepId::AssignTouchdowns, &[]);
    seq.add(StepId::PenaltyShootout, &[]);
    seq.add(StepId::Mvp, &[]);
    seq.add(StepId::Winnings, &[]);
    seq.add(StepId::DedicatedFans, &[]);
    seq.add(StepId::PlayerLoss, &[]);
    seq.add_labelled(StepId::EndGame, Label::END_GAME, &[]);
}

/// The spiked-ball tail of `StepCatchScatterThrowIn` (bb2025): the step again with
/// CATCH_SCATTER_THROW_IN_MODE `next_mode` (the mode's discriminant, the parameter value), then
/// `generator/bb2025/spiked_ball_apo.rs` `SpikedBallApo::build_sequence` (APOTHECARY in the mode
/// CATCHER) pushed above it, so the apothecary runs first.
pub fn spiked_ball(fx: &mut Fx, next_mode: i32) {
    emit(fx, &templates!(1)[0], |seq| spiked_ball_scatter_build(seq, next_mode));
    emit(fx, &templates!(1)[0], spiked_ball_apo_build);
}

fn spiked_ball_scatter_build(seq: &mut Builder, next_mode: i32) {
    seq.var(StepId::CatchScatterThrowIn, &[(K::CatchScatterThrowInMode, next_mode)]);
}

fn spiked_ball_apo_build(seq: &mut Builder) {
    seq.add(StepId::Apothecary, &[(K::ApothecaryMode, ApothecaryMode::Catcher as i32)]);
}

/// The bb2025 kick-off as the engine pushes it from `StepEndTurn::push_next_sequence`
/// (`step/sequences.rs`: `h2_kickoff_sequence_for`, `apply_ask_for_kick_after_roll`,
/// `apply_dwarfen_wisdom`, and COIN_CHOICE / RECEIVE_CHOICE in front `with_coin_choice`).
/// `ask_for_kick_after_roll` is the game option of that name.
pub fn kickoff(fx: &mut Fx, with_coin_choice: bool, ask_for_kick_after_roll: bool) {
    let shape = with_coin_choice as usize | (ask_for_kick_after_roll as usize) << 1;
    emit(fx, &templates!(4)[shape], |seq| kickoff_build(seq, with_coin_choice, ask_for_kick_after_roll));
}

fn kickoff_build(seq: &mut Builder, with_coin_choice: bool, ask_for_kick_after_roll: bool) {
    if with_coin_choice {
        seq.add(StepId::CoinChoice, &[]);
        seq.add(StepId::ReceiveChoice, &[]);
    }
    seq.add(StepId::InitKickoff, &[]);
    seq.add(StepId::Setup, &[]);
    seq.add(StepId::Setup, &[]);
    seq.add(StepId::DwarfenWisdom, &[(K::HandleReceivingTeam, 0)]);
    seq.add(StepId::DwarfenWisdom, &[(K::HandleReceivingTeam, 1)]);
    seq.add(StepId::Swarming, &[(K::HandleReceivingTeam, 0)]);
    seq.add(StepId::Swarming, &[(K::HandleReceivingTeam, 1)]);
    seq.add(StepId::MasterChef, &[]);
    seq.add(StepId::Kickoff, &[]);
    seq.add(if ask_for_kick_after_roll { StepId::KickoffScatterRollAskAfter } else { StepId::KickoffScatterRoll }, &[]);
    seq.add(StepId::KickoffReturn, &[]);
    seq.add(StepId::KickoffResultRoll, &[]);
    seq.add(
        StepId::ApplyKickoffResult,
        &[(K::GotoLabelOnEnd, Label::END_KICKOFF as i32), (K::GotoLabelOnBlitz, Label::BLITZ_TURN as i32)],
    );
    seq.jump(Label::KICKOFF_ANIMATION);
    seq.add_labelled(StepId::BlitzTurn, Label::BLITZ_TURN, &[]);
    seq.add_labelled(StepId::KickoffAnimation, Label::KICKOFF_ANIMATION, &[]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::Touchback, &[]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add_labelled(StepId::EndKickoff, Label::END_KICKOFF, &[]);
}

/// `MultiBlock::build_sequence` (bb2025): the activation, then FOUL_APPEARANCE_MULTIPLE,
/// DISPATCH_DUMP_OFF, BLOCK_STATISTICS, MULTI_BLOCK_FORK, PLACE_BALL, the two
/// APOTHECARY_MULTIPLE, CATCH_SCATTER_THROW_IN and END_BLOCKING. `targets`: the block targets
/// (`steps::multi_block` pair); `states`: their original states (`PState::to_word`, 0 for none),
/// which the fork takes as OLD_DEFENDER_STATE init parameters (`multi_block::state_param`).
pub fn multi_block(fx: &mut Fx, targets: i16, states: [i16; 2]) {
    emit(fx, &templates!(1)[0], |seq| multi_block_build(seq, targets, states));
}

fn multi_block_build(seq: &mut Builder, targets: i16, states: [i16; 2]) {
    use crate::steps::multi_block::{pair_len, state_param};
    let fl = Label::END_BLOCKING;
    let t = targets as i32;
    Activation::new(fl).add_to(seq);
    seq.var(StepId::FoulAppearanceMultiple, &[(K::GotoLabelOnFailure, fl as i32), (K::BlockTargets, t)]);
    seq.var(StepId::DispatchDumpOff, &[(K::BlockTargets, t)]);
    seq.var(StepId::BlockStatistics, &[(K::Increment, pair_len(targets) as i32)]);
    seq.var(
        StepId::MultipleBlockFork,
        &[(K::BlockTargets, t), (K::OldDefenderState, state_param(states[0], 0)), (K::OldDefenderState, state_param(states[1], 1))],
    );
    seq.add(StepId::PlaceBall, &[]);
    seq.add(StepId::ApothecaryMultiple, &[(K::ActingTeam, 0)]);
    seq.add(StepId::ApothecaryMultiple, &[(K::ActingTeam, 1)]);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL, &[]);
    seq.add_labelled(StepId::EndBlocking, fl, &[]);
}

/// `StepMultipleBlockFork::execute_step`'s sequence: DAUNTLESS_MULTIPLE, DOUBLE_STRENGTH, for
/// each target SET_DEFENDER, TRICKSTER, PICK_UP and CATCH_SCATTER_THROW_IN, then
/// BLOCK_ROLL_MULTIPLE with the targets, their original states and the block keys to consume.
pub fn multiple_block_fork(fx: &mut Fx, targets: i16, states: [i16; 2]) {
    emit(fx, &templates!(3)[crate::steps::multi_block::pair_len(targets)], |seq| multiple_block_fork_build(seq, targets, states));
}

fn multiple_block_fork_build(seq: &mut Builder, targets: i16, states: [i16; 2]) {
    use crate::steps::multi_block::{pair_len, pair_slot, state_param, BLOCK_KEY_SET};
    let t = targets as i32;
    seq.var(StepId::DauntlessMultiple, &[(K::BlockTargets, t)]);
    seq.add(StepId::DoubleStrength, &[]);
    for i in 0..pair_len(targets) {
        seq.var(StepId::SetDefender, &[(K::BlockDefenderId, pair_slot(targets, i) as i32)]);
        seq.add(StepId::Trickster, &[]);
        seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::DROP_FALLING_PLAYERS as i32)]);
        seq.add(StepId::CatchScatterThrowIn, &[]);
    }
    seq.var(
        StepId::BlockRollMultiple,
        &[
            (K::BlockTargets, t),
            (K::OldDefenderState, state_param(states[0], 0)),
            (K::OldDefenderState, state_param(states[1], 1)),
            (K::ParametersToConsume, BLOCK_KEY_SET),
        ],
    );
}

/// `generate_block_evaluation_sequence` of `StepBlockRollMultiple` (bb2025) for the roll against
/// `target` with the id `roll_id`; with `consume` the CONSUME_PARAMETER of the block keys at its
/// end. Pushed in order with the roll's parameters (`Fx::then_push`).
pub fn block_evaluation(fx: &mut Fx, target: Slot, roll_id: i32, consume: bool) {
    crate::seq::emit_ordered(fx, &templates!(2)[consume as usize], |seq| block_evaluation_build(seq, target, roll_id, consume));
}

fn block_evaluation_build(seq: &mut Builder, target: Slot, roll_id: i32, consume: bool) {
    let dfp = Label::DROP_FALLING_PLAYERS;
    seq.var(StepId::SetDefender, &[(K::BlockDefenderId, target as i32)]);
    seq.var(
        StepId::BlockChoice,
        &[
            (K::GotoLabelOnDodge, Label::DODGE_BLOCK as i32),
            (K::GotoLabelOnJuggernaut, Label::BOTH_DOWN as i32),
            (K::GotoLabelOnPushback, Label::PUSHBACK as i32),
            (K::SuppressExtraEffectHandling, 1),
            (K::BlockRollId, roll_id),
            (K::ShowNameInReport, 1),
        ],
    );
    seq.jump(dfp);
    seq.add_labelled(StepId::BothDown, Label::BOTH_DOWN, &[]);
    seq.add(StepId::Wrestle, &[]);
    seq.jump(dfp);
    seq.add_labelled(StepId::BlockDodge, Label::DODGE_BLOCK, &[]);
    seq.add_labelled(StepId::Pushback, Label::PUSHBACK, &[]);
    seq.add_labelled(StepId::DropFallingPlayers, dfp, &[]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::SteadyFooting, &[(K::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    if consume {
        seq.add(StepId::ConsumeParameter, &[(K::ParametersToConsume, crate::steps::multi_block::BLOCK_KEY_SET)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Entry;

    /// step/sequences.rs tests of the bb2025 kick-off (`h2_kickoff_sequence_for(Bb2025)` with
    /// `apply_dwarfen_wisdom`): the Dwarfen Wisdom pair after the second SETUP, the SWARMING pair
    /// and MASTER_CHEF before KICKOFF, the labels and the jump over BLITZ_TURN, END_KICKOFF last;
    /// COIN_CHOICE and RECEIVE_CHOICE in front for overtime; the ask-after scatter step.
    #[test]
    fn the_kickoff_sequence_has_the_engines_shape() {
        use crate::steps::kickoff::{apply_kickoff_result, swarming};
        use StepId::*;
        let s = pushed(|fx| kickoff(fx, false, false));
        assert_eq!(
            ids(&s),
            [
                InitKickoff, Setup, Setup, DwarfenWisdom, DwarfenWisdom, Swarming, Swarming, MasterChef, Kickoff,
                KickoffScatterRoll, KickoffReturn, KickoffResultRoll, ApplyKickoffResult, GotoLabel, BlitzTurn,
                KickoffAnimation, CatchScatterThrowIn, Touchback, CatchScatterThrowIn, EndKickoff
            ]
        );
        assert_eq!((s[5].p[swarming::HANDLE_RECEIVING_TEAM], s[6].p[swarming::HANDLE_RECEIVING_TEAM]), (0, 1));
        assert_eq!((s[3].p[0], s[4].p[0]), (0, 1));
        assert_eq!(apply_kickoff_result::goto_on_end(&s[12]), Label::END_KICKOFF);
        assert_eq!(apply_kickoff_result::goto_on_blitz(&s[12]), Label::BLITZ_TURN);
        assert_eq!((s[14].label, s[15].label, s[19].label), (Label::BLITZ_TURN, Label::KICKOFF_ANIMATION, Label::END_KICKOFF));
        let s = pushed(|fx| kickoff(fx, true, true));
        assert_eq!(ids(&s)[..3], [CoinChoice, ReceiveChoice, InitKickoff]);
        assert_eq!(s[11].step, KickoffScatterRollAskAfter);
        assert_eq!(s.len(), 22);
    }

    /// generator/bb2025/pass.rs tests: INIT_PASSING first, END_PASSING last, the labels of
    /// INTERCEPT and of the catch step.
    #[test]
    fn the_pass_sequence_has_the_engines_shape() {
        use StepId::*;
        let s = pushed(|fx| pass(fx, &PassParams { target_coordinate: Coord::new(4, 5) }));
        let activation = whole(|seq| {
            Activation { target_coordinate: Coord::new(4, 5), ..Activation::new(Label::END_PASSING) }.add_to(seq)
        });
        let n = activation.len();
        assert_eq!(s[0].step, InitPassing);
        assert_eq!(s[1..=n], activation[..]);
        assert_eq!(
            ids(&s[n + 1..]),
            [
                Bombardier, Animosity, PassBlock, DispatchPassing, Pass, GotoLabel, HailMaryPass, MissedPass, Intercept,
                ResolvePass, GotoLabel, HandOver, CatchScatterThrowIn, ResetToMove, EndPassing
            ]
        );
        let t = &s[n + 1..];
        assert_eq!(
            (t[4].label, t[6].label, t[7].label, t[8].label, t[9].label, t[11].label, t[12].label, t[13].label),
            (
                Label::PASS,
                Label::HAIL_MARY_PASS,
                Label::MISSED_PASS,
                Label::INTERCEPT,
                Label::RESOLVE_PASS,
                Label::HAND_OVER,
                Label::SCATTER_BALL,
                Label::END_PASSING
            )
        );
    }

    fn pushed(build: impl Fn(&mut Fx)) -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        build(&mut fx);
        fx.pushed().to_vec()
    }

    fn ids(seq: &[Entry]) -> Vec<StepId> {
        seq.iter().map(|e| e.step).collect()
    }

    /// generator/bb2025/block.rs tests: `block_sequence_starts_with_init_blocking`,
    /// `block_sequence_ends_with_end_blocking`, `block_sequence_has_block_roll`,
    /// `block_sequence_has_pushback_label`, `block_sequence_has_drop_falling_players_label`,
    /// `block_sequence_defender_id_in_init_params`, the HANDLE_DROP_PLAYER_CONTEXT after the
    /// attacker's STEADY_FOOTING, JUMP_UP / FOUL_APPEARANCE / DUMP_OFF without a STAND_UP, one
    /// PICK_UP between TRICKSTER and CATCH_SCATTER_THROW_IN, nothing between FOLLOWUP and
    /// DROP_FALLING_PLAYERS.
    #[test]
    fn the_block_sequence_has_the_engines_shape() {
        use crate::steps::{block_choice, init_blocking};
        let s = pushed(|fx| block(fx, &BlockParams { block_defender: 40 }));
        let id = ids(&s);
        let at = |step: StepId| id.iter().position(|i| *i == step).unwrap();
        let labelled = |label: Label| s.iter().position(|e| e.label == label).unwrap();
        assert_eq!(s.len(), 59);
        assert_eq!(id[0], StepId::InitBlocking);
        assert_eq!((s[58].step, s[58].label), (StepId::EndBlocking, Label::END_BLOCKING));
        assert_eq!(id.iter().filter(|i| **i == StepId::BlockRoll).count(), 1);
        assert_eq!(s[labelled(Label::PUSHBACK)].step, StepId::Pushback);
        assert_eq!(s[labelled(Label::DROP_FALLING_PLAYERS)].step, StepId::DropFallingPlayers);
        assert_eq!(s[0].p[init_blocking::DEFENDER], 41);
        assert_eq!(s[0].p[init_blocking::GOTO_ON_END], Label::END_BLOCKING as i16);
        assert_eq!(s[0].p[init_blocking::FLAGS], 0);
        // The activation block carries the defender and fails to END_BLOCKING.
        assert_eq!(id[1], StepId::InitActivation);
        let jump_up = at(StepId::JumpUp);
        assert_eq!(&id[jump_up..jump_up + 4], &[StepId::JumpUp, StepId::FoulAppearance, StepId::DumpOff, StepId::BlockStatistics]);
        assert!(!id.contains(&StepId::StandUp));
        let (trickster, pick_up) = (at(StepId::Trickster), at(StepId::PickUp));
        assert_eq!(pick_up, trickster + 1);
        assert_eq!(id[pick_up + 1], StepId::CatchScatterThrowIn);
        assert_eq!(id.iter().filter(|i| **i == StepId::PickUp).count(), 1);
        let attacker = labelled(Label::ATTACKER_DROPPED);
        assert_eq!((id[attacker], id[attacker + 1]), (StepId::SteadyFooting, StepId::HandleDropPlayerContext));
        assert_eq!(labelled(Label::DROP_FALLING_PLAYERS), at(StepId::Followup) + 1);
        assert_eq!(id[at(StepId::Pushback) + 1], StepId::Apothecary);
        // BLOCK_ROLL is followed by BLOCK_CHOICE with its three labels and the jump past the
        // Both Down steps.
        let roll = at(StepId::BlockRoll);
        assert_eq!((id[roll - 1], s[roll - 1].label), (StepId::BlockBallAndChain, Label::NEXT));
        assert_eq!(
            s[roll + 1].p[..3],
            [Label::DODGE_BLOCK as i16, Label::JUGGERNAUT as i16, Label::PUSHBACK as i16],
            "{:?}",
            block_choice::FIELDS[0]
        );
        assert_eq!(id[roll + 2], StepId::GotoLabel);
        assert_eq!((id[roll + 3], s[roll + 3].label), (StepId::Juggernaut, Label::JUGGERNAUT));
        assert_eq!((id[roll + 7], s[roll + 7].label), (StepId::BlockDodge, Label::DODGE_BLOCK));
        assert_eq!(s[labelled(Label::DEFENDER_DROPPED)].step, StepId::PlaceBall);
        assert_eq!(s[labelled(Label::SCATTER_BALL)].step, StepId::TrapDoor);
        // Without a defender INIT_BLOCKING gets none.
        let s = pushed(|fx| block(fx, &BlockParams { block_defender: crate::board::NO_SLOT }));
        assert_eq!(s.len(), 58, "the activation block has no step for the defender");
        assert_eq!(s[0].p[init_blocking::DEFENDER], 0);
    }

    /// generator/bb2025/select.rs tests: INIT_SELECTING first, END_SELECTING last,
    /// RESET_FUMBLEROOSKIE carries the END_SELECTING label, no FOUL_APPEARANCE.
    #[test]
    fn the_select_sequence_has_the_engines_shape() {
        let s = pushed(|fx| select(fx, &SelectParams { update_persistence: false, is_blitz_move: false }));
        assert_eq!(s[0].step, StepId::InitSelecting);
        assert_eq!(s.last().unwrap().step, StepId::EndSelecting);
        let reset = s.iter().find(|e| e.step == StepId::ResetFumblerooskie).unwrap();
        assert_eq!(reset.label, Label::END_SELECTING);
        assert!(!ids(&s).contains(&StepId::FoulAppearance));
        // 1 + 13 activation steps + GOTO_LABEL, JUMP_UP, STAND_UP, RESET_FUMBLEROOSKIE, END_SELECTING.
        assert_eq!(s.len(), 19);
        assert_eq!(s[0].p[crate::init_selecting::GOTO_ON_END], Label::END_SELECTING as i16);
    }

    /// activation_sequence_builder.rs tests: thirteen steps without a defender, INIT_ACTIVATION
    /// first, BONE_HEAD labelled NEXT at index 8; SET_DEFENDER only with an eventual defender.
    #[test]
    fn the_activation_block_has_the_engines_shape() {
        let s = whole(|seq| Activation::new(Label::END).add_to(seq));
        assert_eq!(s.len(), 13);
        assert_eq!(s[0].step, StepId::InitActivation);
        assert_eq!((s[8].step, s[8].label), (StepId::BoneHead, Label::NEXT));
        assert_eq!(s[7].p[crate::rules::goto_label::ALTERNATE], Label::END as i16);
        let mut a = Activation::new(Label::END);
        a.eventual_defender = 3;
        let s = whole(|seq| a.add_to(seq));
        assert_eq!(s.len(), 14);
        assert_eq!(s[7].step, StepId::SetDefender);
    }

    /// The fast path of every generator (a copy of the shape's template, patched) gives the
    /// sequence the generator builds whole: for every pair of parameter sets of one shape, the
    /// template made from the first and patched for the second equals the second built whole.
    /// The parameter sets cover every value class a generator distinguishes (none / some
    /// player, none / some square, each boolean, no / some path, no / each action).
    #[test]
    fn every_generator_patches_to_what_it_builds_whole() {
        fn check<P>(name: &str, sets: &[P], shape: impl Fn(&P) -> usize, build: impl Fn(&mut Builder, &P)) {
            let mut pairs = 0;
            for a in sets {
                for b in sets {
                    if shape(a) != shape(b) {
                        // Another shape is another template; the steps need not line up.
                        continue;
                    }
                    let template: &'static Template = Box::leak(Box::new(Template::new()));
                    let mut fx = Box::new(Fx::new());
                    emit(&mut fx, template, |seq| build(seq, a));
                    assert_eq!(fx.pushed(), &whole(|seq| build(seq, a))[..], "{name}: the first use of a template");
                    let mut fx = Box::new(Fx::new());
                    emit(&mut fx, template, |seq| build(seq, b));
                    let want = whole(|seq| build(seq, b));
                    assert_eq!(fx.pushed(), &want[..], "{name}: a patched template");
                    // The patch was the path taken: the generator's steps fit the copy.
                    let mut copy = template.get().unwrap().as_slice().to_vec();
                    let mut patch = Builder::patch(&mut copy);
                    build(&mut patch, b);
                    assert!(patch.fits(), "{name}: two parameter sets of one shape differ in their steps");
                    assert_eq!(copy, want, "{name}");
                    pairs += 1;
                }
            }
            assert!(pairs >= sets.len(), "{name}");
        }
        let none = crate::board::NO_SLOT;
        let slots = [none, 0, 5, 31, 32, 63];
        let squares = [Coord::NONE, Coord::new(0, 0), Coord::new(5, 7), Coord::new(25, 14), Coord::new(13, 1)];
        let bools = [false, true];
        let actions: Vec<Option<PlayerAction>> = core::iter::once(None).chain(PlayerAction::ALL.into_iter().map(Some)).collect();

        let mut sets = Vec::new();
        for update_persistence in bools {
            for is_blitz_move in bools {
                sets.push(SelectParams { update_persistence, is_blitz_move });
            }
        }
        check("select", &sets, select_shape, select_build);

        let mut sets = Vec::new();
        for move_stack_len in [0, 1, 2, 9] {
            for gaze_victim in slots {
                for move_start in squares {
                    for &bloodlust_action in &actions[..4] {
                        sets.push(MoveParams { move_stack_len, gaze_victim, move_start, bloodlust_action });
                    }
                }
            }
        }
        for &bloodlust_action in &actions {
            sets.push(MoveParams { move_stack_len: 1, gaze_victim: none, move_start: Coord::NONE, bloodlust_action });
        }
        check("move", &sets, move_shape, move_build);

        let mut sets = Vec::new();
        for &block_defender in &slots {
            for k in [0, kinds::STAB, kinds::CHAINSAW | kinds::CHOMP, 31] {
                sets.push((BlockParams { block_defender }, k));
            }
        }
        check("block", &sets, |p| block_shape(&p.0), |seq, p| block_build(seq, &p.0, p.1, false, false));
        check("block_asking_kind", &[(BlockParams { block_defender: 3 }, 0), (BlockParams { block_defender: 40 }, 0)], |p| block_shape(&p.0), |seq, p| block_build(seq, &p.0, p.1, false, true));

        check("spiked_ball_scatter", &[0, 1, 2, 6, 9], |_| 0, |seq, m| spiked_ball_scatter_build(seq, *m));
        check("spiked_ball_apo", &[(), ()], |_| 0, |seq, _| spiked_ball_apo_build(seq));
        check("select_blitz_target", &[(), ()], |_| 0, |seq, _| select_blitz_target_build(seq));
        check("end_moving_ending_the_action", &[(), ()], |_| 0, |seq, _| end_moving_ending_the_action_build(seq));
        check("end_game", &[(), ()], |_| 0, |seq, _| end_game_build(seq));
        check("punt", &[(), ()], |_| 0, |seq, _| punt_build(seq));
        check("raiding_party", &[(), ()], |_| 0, |seq, _| raiding_party_build(seq));
        check("throw_keg", &slots, |t| (*t != none) as usize, |seq, t| throw_keg_build(seq, *t));
        check("baleful_hex", &[(), ()], |_| 0, |seq, _| baleful_hex_build(seq));
        check("look_into_my_eyes", &[(), ()], |_| 0, |seq, _| look_into_my_eyes_build(seq));
        check("then_i_started_blastin", &[(), ()], |_| 0, |seq, _| then_i_started_blastin_build(seq));
        let pick_ups: Vec<(Slot, Label)> = slots.iter().filter(|s| **s != none).flat_map(|s| [(*s, Label::END_SELECTING), (*s, Label::END)]).collect();
        check("raiding_party::pick_up", &pick_ups, |_| 0, |seq, p| crate::steps::raiding_party::pick_up_build(seq, p.0, p.1));

        let mut sets = Vec::new();
        for move_stack_len in [0, 1, 2, 9] {
            for gaze_victim in slots {
                for move_start in squares {
                    sets.push(BlitzMoveParams { move_stack_len, gaze_victim, move_start });
                }
            }
        }
        check("blitz_move", &sets, |_| 0, blitz_move_build);

        let mut sets = Vec::new();
        for block_defender in slots {
            for publish_defender in bools {
                for k in [0, kinds::STAB, kinds::VOMIT | kinds::BREATHE_FIRE] {
                    sets.push((BlitzBlockParams { block_defender, publish_defender }, k));
                }
            }
        }
        check("blitz_block", &sets, |_| 0, |seq, p| blitz_block_build(seq, &p.0, p.1));

        let sets: Vec<PassParams> = squares.iter().map(|&target_coordinate| PassParams { target_coordinate }).collect();
        check("pass", &sets, |_| 0, pass_build);

        let mut sets = Vec::new();
        for catcher in slots {
            for pass_fumble in bools {
                for dont_drop_fumble in bools {
                    sets.push(BombParams { catcher, pass_fumble, dont_drop_fumble });
                }
            }
        }
        check("bomb", &sets, bomb_shape, bomb_build);

        let mut sets = Vec::new();
        for player in [0, 5, 31, 32, 63] {
            for roll_for_effect in bools {
                sets.push(SpecialEffectParams { player, roll_for_effect });
            }
        }
        for key in [special_effect_key::BOMB, special_effect_key::FIREBALL, special_effect_key::ZAP] {
            check("special_effect", &sets, |_| 0, |seq, p| special_effect_build(seq, key, p));
        }

        let mut sets = Vec::new();
        for thrown_player in slots {
            for is_kicked in bools {
                sets.push(ThrowTeamMateParams { thrown_player, is_kicked });
            }
        }
        check("throw_team_mate", &sets, throw_team_mate_shape, throw_team_mate_build);

        let mut sets = Vec::new();
        for defender in slots {
            for using_chainsaw in bools {
                sets.push(FoulParams { defender, using_chainsaw });
            }
        }
        check("foul", &sets, foul_shape, foul_build);

        let mut sets = Vec::new();
        for thrown_player in [none, 0, 40] {
            for thrown_player_state in [None, Some(0), Some(1), Some(0x1234)] {
                for thrown_player_has_ball in bools {
                    for thrown_player_coordinate in [Coord::NONE, Coord::new(0, 0), Coord::new(25, 14)] {
                        for throw_scatter in bools {
                            for has_swoop in bools {
                                sets.push(ScatterPlayerParams {
                                    thrown_player,
                                    thrown_player_state,
                                    thrown_player_has_ball,
                                    thrown_player_coordinate,
                                    throw_scatter,
                                    has_swoop,
                                });
                            }
                        }
                    }
                }
            }
        }
        check("scatter_player", &sets, |p| p.has_swoop as usize, scatter_player_build);

        let mut sets = Vec::new();
        for i in 0..16 {
            sets.push(EndPlayerActionParams {
                feeding_allowed: i & 1 != 0,
                end_player_action: i & 2 != 0,
                end_turn: i & 4 != 0,
                check_forgo: i & 8 != 0,
            });
        }
        // Every set its own shape: also twice the same set.
        sets.extend((0..16).map(|i| EndPlayerActionParams {
            feeding_allowed: i & 1 != 0,
            end_player_action: i & 2 != 0,
            end_turn: i & 4 != 0,
            check_forgo: i & 8 != 0,
        }));
        check("end_player_action", &sets, end_player_action_shape, end_player_action_build);
        let distinct: std::collections::HashSet<usize> = sets.iter().map(end_player_action_shape).collect();
        assert_eq!(distinct.len(), 16);

        let mut sets = Vec::new();
        for phase in -1..8 {
            for home_team in bools {
                for check_forgo in bools {
                    sets.push((phase, home_team, check_forgo));
                }
            }
        }
        check("inducement", &sets, |_| 0, |seq, p| crate::steps::init_inducement::inducement_build(seq, p.0, p.1, p.2));

        check("end_turn", &[false, true, false, true], |c| *c as usize, |seq, c| end_turn_build(seq, *c));
        let kicks = [(false, false), (false, true), (true, false), (true, true)];
        check("kickoff", &kicks, |k| k.0 as usize | (k.1 as usize) << 1, |seq, k| kickoff_build(seq, k.0, k.1));

        use crate::steps::multi_block::{pair_len, pair_of, STAB};
        let pairs = [0, pair_of(3, none), pair_of(40, none) | STAB, pair_of(40, 41), pair_of(63, 0) | STAB];
        let mut sets = Vec::new();
        for p in pairs {
            for states in [[0, 0], [1, 0], [0x1234, -1]] {
                sets.push((p, states));
            }
        }
        check("multi_block", &sets, |_| 0, |seq, p| multi_block_build(seq, p.0, p.1));
        check("multiple_block_fork", &sets, |p| pair_len(p.0), |seq, p| multiple_block_fork_build(seq, p.0, p.1));
        let mut sets = Vec::new();
        for target in [0, 5, 40, 63] {
            for roll_id in [0, 1] {
                for consume in bools {
                    sets.push((target, roll_id, consume));
                }
            }
        }
        check("block_evaluation", &sets, |p| p.2 as usize, |seq, p| block_evaluation_build(seq, p.0, p.1, p.2));
    }

    /// The public generators push what their `_build` builds whole (the statics behind them
    /// are shared by every test of this process, whatever was pushed first).
    #[test]
    fn the_public_generators_push_the_whole_build() {
        for gaze_victim in [crate::board::NO_SLOT, 7] {
            for move_start in [Coord::NONE, Coord::new(3, 4)] {
                for move_stack_len in [0, 3] {
                    let p = MoveParams { move_stack_len, gaze_victim, move_start, bloodlust_action: Some(PlayerAction::Move) };
                    assert_eq!(pushed(|fx| move_(fx, &p)), whole(|seq| move_build(seq, &p)));
                }
            }
        }
        for i in 0..16 {
            let p = EndPlayerActionParams {
                feeding_allowed: i & 1 != 0,
                end_player_action: i & 2 != 0,
                end_turn: i & 4 != 0,
                check_forgo: i & 8 != 0,
            };
            assert_eq!(pushed(|fx| end_player_action(fx, &p)), whole(|seq| end_player_action_build(seq, &p)));
        }
        for i in 0..4 {
            let p = SelectParams { update_persistence: i & 1 != 0, is_blitz_move: i & 2 != 0 };
            assert_eq!(pushed(|fx| select(fx, &p)), whole(|seq| select_build(seq, &p)));
            assert_eq!(pushed(|fx| end_turn(fx, i & 1 != 0)), whole(|seq| end_turn_build(seq, i & 1 != 0)));
            assert_eq!(pushed(|fx| kickoff(fx, i & 1 != 0, i & 2 != 0)), whole(|seq| kickoff_build(seq, i & 1 != 0, i & 2 != 0)));
            let p = ThrowTeamMateParams { thrown_player: if i & 1 != 0 { 9 } else { crate::board::NO_SLOT }, is_kicked: i & 2 != 0 };
            assert_eq!(pushed(|fx| throw_team_mate(fx, &p)), whole(|seq| throw_team_mate_build(seq, &p)));
            let p = FoulParams { defender: if i & 1 != 0 { 40 } else { crate::board::NO_SLOT }, using_chainsaw: i & 2 != 0 };
            assert_eq!(pushed(|fx| foul(fx, &p)), whole(|seq| foul_build(seq, &p)));
            let p = BlockParams { block_defender: if i & 1 != 0 { 40 } else { crate::board::NO_SLOT } };
            assert_eq!(pushed(|fx| block(fx, &p)), whole(|seq| block_build(seq, &p, 0, false, false)));
            assert_eq!(pushed(|fx| block_asking_kind(fx, &p)), whole(|seq| block_build(seq, &p, 0, false, true)));
            let k = if i & 2 != 0 { kinds::STAB } else { 0 };
            assert_eq!(pushed(|fx| block_with_kinds(fx, &p, k)), whole(|seq| block_build(seq, &p, k, false, false)));
            let none = BlockParams { block_defender: crate::board::NO_SLOT };
            assert_eq!(pushed(|fx| block_publishing_defender(fx, k)), whole(|seq| block_build(seq, &none, k, true, false)));
        }
    }

    /// A generator that breaks the contract (another step for another parameter set of the
    /// same shape) is still pushed right: the patch does not fit and the sequence is built
    /// whole.
    #[test]
    fn a_generator_that_does_not_fit_its_template_is_built_whole() {
        let build = |seq: &mut Builder, n: usize| {
            seq.add(StepId::InitMoving, &[]);
            for _ in 0..n {
                seq.add(StepId::Move, &[]);
            }
            if n == 9 {
                seq.add_labelled(StepId::EndMoving, Label::END_MOVING, &[]);
            } else {
                seq.add(StepId::EndMoving, &[]);
            }
        };
        let template: &'static Template = Box::leak(Box::new(Template::new()));
        for n in [2, 3, 1, 2, 9, 2] {
            let mut fx = Box::new(Fx::new());
            fx.publish(K::EndTurn, 1);
            emit(&mut fx, template, |seq| build(seq, n));
            assert_eq!(fx.pushed(), &whole(|seq| build(seq, n))[..], "{n}");
            assert_eq!(fx.published(0).map(|p| p.key), Some(K::EndTurn));
        }
    }

    fn whole(build: impl Fn(&mut Builder)) -> Vec<Entry> {
        let mut seq = crate::seq::Seq::new();
        build(&mut Builder::whole(&mut seq));
        assert!(!seq.overflow);
        seq.as_slice().to_vec()
    }

    /// generator/bb2025/move_.rs tests: INIT_MOVING first, END_MOVING last with its label, three
    /// STEADY_FOOTING labels, two GO_FOR_IT, the RETRY_DODGE and FALL_DOWN labels, TRICKSTER
    /// before HYPNOTIC_GAZE, HANDLE_DROP_PLAYER_CONTEXT after FALL_DOWN, two PLACE_BALL.
    #[test]
    fn the_move_sequence_has_the_engines_shape() {
        let s = pushed(|fx| {
            move_(fx, &MoveParams { move_stack_len: 0, gaze_victim: crate::board::NO_SLOT, move_start: Coord::NONE, bloodlust_action: None })
        });
        let id = ids(&s);
        assert_eq!(id[0], StepId::InitMoving);
        assert_eq!((s.last().unwrap().step, s.last().unwrap().label), (StepId::EndMoving, Label::END_MOVING));
        assert_eq!(s.iter().filter(|e| e.step == StepId::SteadyFooting && e.label == Label::STEADY_FOOTING).count(), 3);
        assert_eq!(id.iter().filter(|i| **i == StepId::GoForIt).count(), 2);
        assert_eq!(id.iter().filter(|i| **i == StepId::PlaceBall).count(), 2);
        assert!(s.iter().any(|e| e.step == StepId::MoveDodge && e.label == Label::RETRY_DODGE));
        assert!(s.iter().any(|e| e.step == StepId::DropDivingTackler && e.label == Label::FALL_DOWN));
        let gaze = id.iter().position(|i| *i == StepId::HypnoticGaze).unwrap();
        assert_eq!(id[gaze - 1], StepId::Trickster);
        assert_eq!(s[gaze].label, Label::HYPNOTIC_GAZE);
        let fall = id.iter().position(|i| *i == StepId::FallDown).unwrap();
        assert_eq!(id[fall + 1], StepId::HandleDropPlayerContext);
        assert_eq!(s.len(), 46);
    }

    /// generator/bb2025/select_blitz_target.rs tests: 17 steps with the activation block, the
    /// SELECT and END_BLITZING labels, JUMP_UP and STAND_UP.
    #[test]
    fn the_select_blitz_target_sequence_has_the_engines_shape() {
        let s = pushed(select_blitz_target);
        let id = ids(&s);
        assert_eq!(s.len(), 17);
        assert_eq!((id[0], s[0].label), (StepId::SelectBlitzTarget, Label::SELECT));
        assert_eq!(id[1], StepId::InitActivation);
        assert_eq!((id[14], id[15]), (StepId::JumpUp, StepId::StandUp));
        assert_eq!((id[16], s[16].label), (StepId::SelectBlitzTargetEnd, Label::END_BLITZING));
        assert_eq!(s[0].p[crate::steps::select_blitz_target::GOTO_ON_END], Label::END_BLITZING as i16);
    }

    /// engine: raiding_party.rs::raiding_party_last_step_labelled_end
    /// engine: raiding_party.rs::activation_sub_sequence_precedes_raiding_party
    /// engine: raiding_party.rs::failure_label_wired
    /// 14 steps, the activation block first, RAIDING_PARTY last labelled END with the failure
    /// label (StepEndSelecting's END_SELECTING); StepEndSelecting gives no success label.
    #[test]
    fn the_raiding_party_sequence_has_the_engines_shape() {
        use crate::steps::raiding_party::{FAILURE, SUCCESS};
        let s = pushed(raiding_party);
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        assert_eq!(s.len(), 14);
        assert_eq!(s[0].step, StepId::InitActivation);
        assert_eq!(s[..13], activation[..]);
        assert_eq!((s[13].step, s[13].label), (StepId::RaidingParty, Label::END));
        assert_eq!((s[13].p[FAILURE], s[13].p[SUCCESS]), (Label::END_SELECTING as i16, Label::None as i16));
    }

    /// engine: throw_keg.rs::throw_keg_has_19_steps_with_activation
    /// engine: throw_keg.rs::throw_keg_ends_with_end_throw_keg_labelled_end
    /// engine: throw_keg.rs::throw_keg_step_follows_activation_sub_sequence
    /// engine: throw_keg.rs::player_id_param_wired_when_provided
    /// engine: throw_keg.rs::no_player_id_produces_empty_throw_keg_params
    /// engine: throw_keg.rs::contains_apothecary_step
    #[test]
    fn the_throw_keg_sequence_has_the_engines_shape() {
        use crate::steps::throw_keg_steps::throw_keg::{target, TARGET};
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        for t in [crate::board::NO_SLOT, 40] {
            let mut fx = Box::new(Fx::new());
            throw_keg(&mut fx, t);
            let s = fx.pushed().to_vec();
            assert_eq!(s.len(), 19);
            assert_eq!(s[..13], activation[..]);
            assert_eq!(s[13].step, StepId::ThrowKeg);
            assert_eq!(target(&s[13]), t);
            assert_eq!(s[13].p[TARGET] != 0, t != crate::board::NO_SLOT);
            assert_eq!(s[14].step, StepId::SteadyFooting);
            assert_eq!(s[16].step, StepId::Apothecary);
            assert_eq!((s[18].step, s[18].label), (StepId::EndThrowKeg, Label::END));
        }
    }

    /// engine: bb2025/then_i_started_blastin.rs::then_i_started_blastin_has_19_steps_with_activation
    /// engine: bb2025/then_i_started_blastin.rs::then_i_started_blastin_ends_with_end_labelled
    /// engine: bb2025/then_i_started_blastin.rs::then_i_started_blastin_step_follows_activation_sub_sequence
    /// engine: bb2025/then_i_started_blastin.rs::then_i_started_blastin_step_has_goto_label_on_end
    /// engine: bb2025/then_i_started_blastin.rs::contains_apothecary_step
    #[test]
    fn the_then_i_started_blastin_sequence_has_the_engines_shape() {
        use crate::steps::then_i_started_blastin::blastin::GOTO_ON_END;
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let mut fx = Box::new(Fx::new());
        then_i_started_blastin(&mut fx);
        let s = fx.pushed().to_vec();
        assert_eq!(s.len(), 19);
        assert_eq!(s[..13], activation[..]);
        assert_eq!(s[13].step, StepId::ThenIStartedBlastin);
        assert_eq!(s[13].p[GOTO_ON_END], Label::END as i16);
        assert_eq!(s[14].step, StepId::SteadyFooting);
        assert_eq!(s[15].step, StepId::HandleDropPlayerContext);
        assert_eq!(s[16].step, StepId::Apothecary);
        assert_eq!(s[17].step, StepId::CatchScatterThrowIn);
        assert_eq!((s[18].step, s[18].label), (StepId::EndThenIStartedBlastin, Label::END));
    }

    /// engine: bb2025/treacherous.rs::treacherous_has_18_steps_with_activation
    /// engine: bb2025/treacherous.rs::treacherous_is_labelled_end
    /// engine: bb2025/treacherous.rs::failure_label_wired_to_treacherous_step
    /// engine: bb2025/treacherous.rs::jump_up_follows_activation_sub_sequence
    /// engine: bb2025/treacherous.rs::contains_apothecary_step_with_defender_mode
    #[test]
    fn the_treacherous_sequence_has_the_engines_shape() {
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let mut fx = Box::new(Fx::new());
        treacherous(&mut fx);
        let s = fx.pushed().to_vec();
        assert_eq!(s.len(), 18);
        assert_eq!(s[..13], activation[..]);
        assert_eq!((s[13].step, s[14].step), (StepId::JumpUp, StepId::StandUp));
        assert_eq!((s[15].step, s[15].label), (StepId::Treacherous, Label::END));
        assert_eq!(s[15].p[crate::steps::treacherous::FAILURE], Label::END_SELECTING as i16);
        assert_eq!(s[16].step, StepId::HandleDropPlayerContext);
        // The APOTHECARY (DEFENDER) of the Blastin sequence.
        let mut blastin = Box::new(Fx::new());
        then_i_started_blastin(&mut blastin);
        assert_eq!(blastin.pushed()[16].step, StepId::Apothecary);
        assert_eq!(s[17], blastin.pushed()[16]);
    }

    /// engine: bb2025/furious_outburst.rs::furious_outburst_starts_with_init_furious_outburst
    /// engine: bb2025/furious_outburst.rs::furious_outburst_has_stab
    /// engine: bb2025/furious_outburst.rs::furious_outburst_place_ball_is_labelled_next
    /// engine: bb2025/furious_outburst.rs::furious_outburst_ends_with_end_furious_outburst_labelled_end
    #[test]
    fn the_furious_outburst_sequence_has_the_engines_shape() {
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let mut fx = Box::new(Fx::new());
        furious_outburst(&mut fx);
        let s = fx.pushed().to_vec();
        assert_eq!(s.len(), 28);
        assert_eq!(s[0].step, StepId::InitFuriousOutburst);
        assert_eq!(s[1..14], activation[..]);
        let steps: Vec<StepId> = s[14..].iter().map(|e| e.step).collect();
        assert_eq!(
            steps,
            [
                StepId::FoulAppearance,
                StepId::FirstMoveFuriousOutburst,
                StepId::CatchScatterThrowIn,
                StepId::DumpOff,
                StepId::BlockStatistics,
                StepId::Stab,
                StepId::DropFallingPlayers,
                StepId::HandleDropPlayerContext,
                StepId::PlaceBall,
                StepId::Apothecary,
                StepId::CatchScatterThrowIn,
                StepId::SecondMoveFuriousOutburst,
                StepId::CatchScatterThrowIn,
                StepId::EndFuriousOutburst,
            ]
        );
        assert_eq!((s[18].label, s[22].label, s[27].label), (Label::NEXT, Label::NEXT, Label::END));
    }

    /// engine: baleful_hex.rs::baleful_hex_last_step_labelled_end
    /// engine: baleful_hex.rs::failure_label_in_params
    /// engine: baleful_hex.rs::baleful_hex_step_count_is_fourteen_with_activation
    #[test]
    fn the_baleful_hex_sequence_has_the_engines_shape() {
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let mut fx = Box::new(Fx::new());
        baleful_hex(&mut fx);
        let s = fx.pushed().to_vec();
        assert_eq!(s.len(), 14);
        assert_eq!(s[..13], activation[..]);
        assert_eq!((s[13].step, s[13].label), (StepId::BalefulHex, Label::END));
        assert_eq!(s[13].p[crate::steps::baleful_hex::FAILURE], Label::END_SELECTING as i16);
    }

    /// engine: look_into_my_eyes.rs (generator bb2025): the activation, INIT_LOOK_INTO_MY_EYES,
    /// FOUL_APPEARANCE (failure END), TRICKSTER (STAR_PLAYER_RULE), LOOK_INTO_MY_EYES [END].
    #[test]
    fn the_look_into_my_eyes_sequence_has_the_engines_shape() {
        use crate::steps::look_into_my_eyes::look_into_my_eyes::{FLAGS, F_PUSH_SELECT, GOTO_ON_END};
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let mut fx = Box::new(Fx::new());
        look_into_my_eyes(&mut fx);
        let s = fx.pushed().to_vec();
        assert_eq!(s.len(), 17);
        assert_eq!(s[..13], activation[..]);
        let id: Vec<StepId> = s[13..].iter().map(|e| e.step).collect();
        assert_eq!(id, [StepId::InitLookIntoMyEyes, StepId::FoulAppearance, StepId::Trickster, StepId::LookIntoMyEyes]);
        assert_eq!((s[16].label, s[16].p[FLAGS] & F_PUSH_SELECT, s[16].p[GOTO_ON_END]), (Label::END, F_PUSH_SELECT, 0));
    }

    /// engine: auto_gaze_zoat.rs::auto_gaze_zoat_last_step_labelled_end
    /// engine: auto_gaze_zoat.rs::activation_sub_sequence_precedes_auto_gaze_zoat
    /// engine: auto_gaze_zoat.rs::failure_label_passed_as_goto_label_on_failure
    /// engine: auto_gaze_zoat.rs::old_player_state_added_when_some
    /// engine: auto_gaze_zoat.rs::old_player_state_absent_when_none
    /// engine: auto_gaze_zoat.rs::build_sequence_is_nonempty
    /// 14 steps, the activation block first, AUTO_GAZE_ZOAT last labelled END with the failure
    /// label END_SELECTING and the old player state only when there is one.
    #[test]
    fn the_auto_gaze_zoat_sequence_has_the_engines_shape() {
        use crate::steps::auto_gaze_zoat::{FAILURE, OLD, PH_OLD};
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let prone = crate::pstate::PRONE as i32;
        for old in [None, Some(prone)] {
            let mut fx = Box::new(Fx::new());
            auto_gaze_zoat(&mut fx, old);
            let s = fx.pushed().to_vec();
            assert_eq!(s.len(), 14);
            assert_eq!(s[..13], activation[..]);
            assert_eq!((s[13].step, s[13].label), (StepId::AutoGazeZoat, Label::END));
            assert_eq!(s[13].p[FAILURE], Label::END_SELECTING as i16);
            assert_eq!(s[13].phase & PH_OLD != 0, old.is_some());
            assert_eq!(s[13].p[OLD], old.map_or(0, |v| crate::pstate::PState::to_word(v).unwrap()));
        }
    }

    /// engine: black_ink.rs::black_ink_last_step_labelled_end
    /// engine: black_ink.rs::activation_sub_sequence_precedes_black_ink
    /// engine: black_ink.rs::failure_label_in_params
    /// engine: black_ink.rs::old_player_state_added_when_some
    /// The Zoat's shape with BLACK_INK last (12-25).
    #[test]
    fn the_black_ink_sequence_has_the_engines_shape() {
        use crate::steps::auto_gaze_zoat::{FAILURE, OLD, PH_OLD};
        let activation = whole(|seq| Activation::new(Label::END).add_to(seq));
        let prone = crate::pstate::PRONE as i32;
        for old in [None, Some(prone)] {
            let mut fx = Box::new(Fx::new());
            black_ink(&mut fx, old);
            let s = fx.pushed().to_vec();
            assert_eq!(s.len(), 14);
            assert_eq!(s[..13], activation[..]);
            assert_eq!((s[13].step, s[13].label), (StepId::BlackInk, Label::END));
            assert_eq!(s[13].p[FAILURE], Label::END_SELECTING as i16);
            assert_eq!(s[13].phase & PH_OLD != 0, old.is_some());
            assert_eq!(s[13].p[OLD], old.map_or(0, |v| crate::pstate::PState::to_word(v).unwrap()));
        }
    }

    /// generator/bb2025/blitz_move.rs tests: INIT_MOVING first, END_MOVING last with its label,
    /// no activation block, no FOUL_APPEARANCE or DUMP_OFF, HANDLE_DROP_PLAYER_CONTEXT after
    /// FALL_DOWN.
    #[test]
    fn the_blitz_move_sequence_has_the_engines_shape() {
        let s = pushed(|fx| {
            blitz_move(fx, &BlitzMoveParams { move_stack_len: 0, gaze_victim: crate::board::NO_SLOT, move_start: Coord::NONE })
        });
        let id = ids(&s);
        assert_eq!(s.len(), 29);
        assert_eq!(id[0], StepId::InitMoving);
        assert_eq!((s[28].step, s[28].label), (StepId::EndMoving, Label::END_MOVING));
        for absent in [StepId::InitActivation, StepId::BoneHead, StepId::FoulAppearance, StepId::DumpOff] {
            assert!(!id.contains(&absent), "{absent:?}");
        }
        let fall = id.iter().position(|i| *i == StepId::FallDown).unwrap();
        assert_eq!((id[fall + 1], id[fall + 2]), (StepId::HandleDropPlayerContext, StepId::PlaceBall));
        assert_eq!(s[0].p[crate::steps::init_moving::MOVE_STACK], 0);
        let s = pushed(|fx| {
            blitz_move(fx, &BlitzMoveParams { move_stack_len: 2, gaze_victim: crate::board::NO_SLOT, move_start: Coord::new(3, 3) })
        });
        assert_eq!(s[0].p[crate::steps::init_moving::MOVE_STACK], 1);
    }

    /// generator/bb2025/blitz_block.rs tests: INIT_BLOCKING first, no activation block, the rush
    /// and HORNS, three REMOVE_TARGET_SELECTION_STATE with the last labelled END_BLOCKING before
    /// END_BLOCKING, two PICK_UP.
    #[test]
    fn the_blitz_block_sequence_has_the_engines_shape() {
        use crate::steps::init_blocking;
        let s = pushed(|fx| blitz_block(fx, &BlitzBlockParams { block_defender: 40, publish_defender: false }));
        let id = ids(&s);
        assert_eq!(s.len(), 53);
        assert_eq!(id[0], StepId::InitBlocking);
        assert_eq!(s[0].p[init_blocking::DEFENDER], 41);
        assert_eq!((id[1], id[2], s[2].label), (StepId::GoForIt, StepId::SteadyFooting, Label::STEADY_FOOTING));
        assert!(!id.contains(&StepId::InitActivation) && !id.contains(&StepId::BlockBallAndChain));
        let horns = id.iter().position(|i| *i == StepId::Horns).unwrap();
        assert_eq!((id[horns - 1], id[horns + 1]), (StepId::Dauntless, StepId::Trickster));
        assert_eq!(id.iter().filter(|i| **i == StepId::RemoveTargetSelectionState).count(), 3);
        assert_eq!(id.iter().filter(|i| **i == StepId::PickUp).count(), 2);
        assert_eq!((s[51].step, s[51].label), (StepId::RemoveTargetSelectionState, Label::END_BLOCKING));
        assert_eq!(s[51].p[crate::steps::remove_target_selection_state::RETAIN], 1);
        assert_eq!(s[52].step, StepId::EndBlocking);
        let push = id.iter().position(|i| *i == StepId::Pushback).unwrap();
        assert_eq!(id[push + 1], StepId::RemoveTargetSelectionState);
        assert_eq!(s.iter().filter(|e| e.label == Label::ATTACKER_DROPPED).count(), 2);
        let s = pushed(|fx| blitz_block(fx, &BlitzBlockParams { block_defender: crate::board::NO_SLOT, publish_defender: false }));
        assert_eq!((s.len(), s[0].p[init_blocking::DEFENDER]), (53, 0));
    }

    /// generator/bb2025/throw_team_mate.rs tests at the newest revision: INIT_THROW_TEAM_MATE,
    /// the activation block (SET_DEFENDER only with a thrown player), the labels of
    /// DISPATCH_SCATTER_PLAYER, EAT_TEAM_MATE, the thrown-player APOTHECARY and
    /// CATCH_SCATTER_THROW_IN, HANDLE_DROP_PLAYER_CONTEXT after the RIGHT_STUFF STEADY_FOOTING,
    /// no PICK_UP, END_THROW_TEAM_MATE last. The engine's 25 steps (base revision) are 26 here:
    /// DWARFEN_GRIT adds HANDLE_DROP_PLAYER_CONTEXT.
    /// engine: throw_team_mate.rs::the_landing_context_is_handled_from_the_switch_on
    /// engine: throw_team_mate.rs::throw_team_mate_has_25_steps_with_activation
    /// engine: throw_team_mate.rs::throw_team_mate_sets_eventual_defender_when_thrown_player_id_present
    /// engine: throw_team_mate.rs::throw_team_mate_ends_with_end_throw_team_mate
    /// engine: throw_team_mate.rs::throw_team_mate_eat_team_mate_is_labelled
    /// engine: throw_team_mate.rs::throw_team_mate_apothecary_thrown_player_is_labelled
    /// engine: throw_team_mate.rs::throw_team_mate_resolve_pass_is_labelled
    #[test]
    fn the_throw_team_mate_sequence_has_the_engines_shape() {
        use StepId::*;
        let s = pushed(|fx| throw_team_mate(fx, &ThrowTeamMateParams { thrown_player: crate::board::NO_SLOT, is_kicked: false }));
        let activation = whole(|seq| Activation::new(Label::END_THROW_TEAM_MATE).add_to(seq));
        assert_eq!(s.len(), 26);
        assert_eq!(s[0].step, InitThrowTeamMate);
        assert_eq!(s[1..=13], activation[..]);
        assert_eq!(s[1].step, InitActivation);
        assert_eq!(
            ids(&s[14..]),
            [
                AlwaysHungry, ThrowTeamMate, DispatchScatterPlayer, RightStuff, SteadyFooting, HandleDropPlayerContext,
                GotoLabel, EatTeamMate, Apothecary, CatchScatterThrowIn, ResetToMove, EndThrowTeamMate
            ]
        );
        let t = &s[14..];
        assert_eq!(
            (t[2].label, t[3].label, t[7].label, t[8].label, t[9].label, t[10].label),
            (
                Label::RESOLVE_PASS,
                Label::RIGHT_STUFF,
                Label::EAT_TEAM_MATE,
                Label::APOTHECARY_THROWN_PLAYER,
                Label::END_SCATTER_PLAYER,
                Label::END_THROW_TEAM_MATE
            )
        );
        assert!(!ids(&s).contains(&PickUp));
        assert!(!ids(&s).contains(&SetDefender));
        // With a thrown player the activation block has its SET_DEFENDER: one step more.
        let s = pushed(|fx| throw_team_mate(fx, &ThrowTeamMateParams { thrown_player: 9, is_kicked: false }));
        assert_eq!(s.len(), 27);
        let sd = s.iter().find(|e| e.step == SetDefender).unwrap();
        assert_ne!(sd.p[crate::steps::set_defender::DEFENDER], 0);
        assert_ne!(s[0].p[crate::steps::init_throw_team_mate::THROWN], 0);
        assert_eq!(s.last().unwrap().step, EndThrowTeamMate);
    }

    /// generator/bb2025/foul.rs tests: INIT_FOULING first, END_FOULING last, the APOTHECARY
    /// labelled APOTHECARY_ATTACKER, CATCH_SCATTER_THROW_IN labelled END_FOULING; the steps
    /// between, as the engine builds them.
    /// engine: foul.rs::foul_sequence_starts_with_init_fouling
    /// engine: foul.rs::foul_sequence_ends_with_end_fouling
    /// engine: foul.rs::foul_catch_scatter_is_labelled_end_fouling
    /// engine: foul.rs::foul_apothecary_attacker_is_labelled
    #[test]
    fn the_foul_sequence_has_the_engines_shape() {
        use StepId::*;
        let s = pushed(|fx| foul(fx, &FoulParams { defender: crate::board::NO_SLOT, using_chainsaw: false }));
        let activation = whole(|seq| Activation::new(Label::END_FOULING).add_to(seq));
        assert_eq!(s[0].step, InitFouling);
        assert_eq!(s[1..=13], activation[..]);
        assert_eq!(
            ids(&s[14..]),
            [
                FoulChainsaw, HandleDropPlayerContext, Foul, HandleDropPlayerContext, Apothecary, Referee, Bribes, EjectPlayer,
                GotoLabel, Apothecary, CatchScatterThrowIn, EndFouling
            ]
        );
        let t = &s[14..];
        assert_eq!((t[9].label, t[10].label), (Label::APOTHECARY_ATTACKER, Label::END_FOULING));
        assert_eq!(s.iter().filter(|e| e.label == Label::APOTHECARY_ATTACKER).count(), 1);
        // With a defender: the activation block's SET_DEFENDER.
        let s = pushed(|fx| foul(fx, &FoulParams { defender: 40, using_chainsaw: true }));
        assert_eq!(s.len(), 27);
        assert!(ids(&s).contains(&SetDefender));
        assert_eq!(s.last().unwrap().step, EndFouling);
    }

    /// generator/bb2025/scatter_player.rs tests without Swoop at the newest revision: the
    /// engine's 8 steps (base revision) are 9, DWARFEN_GRIT adds HANDLE_DROP_PLAYER_CONTEXT after
    /// STEADY_FOOTING; END_SCATTER_PLAYER labelled END last, the APOTHECARY labelled
    /// APOTHECARY_HIT_PLAYER.
    /// engine: scatter_player.rs::the_hit_player_context_is_handled_from_the_switch_on
    /// engine: scatter_player.rs::scatter_player_without_swoop_has_8_steps
    /// engine: scatter_player.rs::scatter_player_ends_with_end_scatter_player_labelled_end
    /// engine: scatter_player.rs::scatter_player_apothecary_hit_player_is_labelled
    #[test]
    fn the_scatter_player_sequence_has_the_engines_shape() {
        use StepId::*;
        let s = pushed(|fx| {
            scatter_player(
                fx,
                &ScatterPlayerParams {
                    thrown_player: 9,
                    thrown_player_state: None,
                    thrown_player_has_ball: false,
                    thrown_player_coordinate: Coord::NONE,
                    throw_scatter: false,
                    has_swoop: false,
                },
            )
        });
        assert_eq!(
            ids(&s),
            [InitScatterPlayer, TrapDoor, Apothecary, SteadyFooting, HandleDropPlayerContext, PlaceBall, Apothecary, CatchScatterThrowIn, EndScatterPlayer]
        );
        assert_eq!(s[1].label, Label::SCATTER_BALL);
        assert_eq!(s[6].label, Label::APOTHECARY_HIT_PLAYER);
        assert_eq!((s[8].step, s[8].label), (EndScatterPlayer, Label::END));
        assert_eq!(s.iter().filter(|e| e.label == Label::APOTHECARY_HIT_PLAYER).count(), 1);
    }

    /// engine: scatter_player.rs::scatter_player_with_swoop_has_9_steps (10 at the newest
    /// revision, as above): the SWOOP step leads, with the thrown player and his square.
    #[test]
    fn the_scatter_player_sequence_with_swoop_starts_with_swoop() {
        let s = pushed(|fx| {
            scatter_player(
                fx,
                &ScatterPlayerParams {
                    thrown_player: 9,
                    thrown_player_state: None,
                    thrown_player_has_ball: false,
                    thrown_player_coordinate: Coord::new(3, 4),
                    throw_scatter: true,
                    has_swoop: true,
                },
            )
        });
        assert_eq!((s.len(), s[0].step, s[1].step), (10, StepId::Swoop, StepId::InitScatterPlayer));
        assert_eq!(s[0].p[crate::steps::swoop::THROWN], 10);
        assert_eq!(Coord::unpack(s[0].p[crate::steps::swoop::COORDINATE]), Coord::new(3, 4));
    }

    /// generator/bb2025/end_player_action.rs and end_turn.rs tests.
    #[test]
    fn the_end_sequences_have_the_engines_shape() {
        let s = pushed(|fx| {
            end_player_action(fx, &EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: false, check_forgo: false })
        });
        let id = ids(&s);
        assert_eq!(id[0], StepId::PlaceCarriedPlayer);
        assert_eq!(id[3], StepId::RemoveTargetSelectionState);
        assert_eq!(*id.last().unwrap(), StepId::EndFeeding);
        let stalling = s.iter().position(|e| e.step == StepId::StallingPlayer && e.label == Label::END_FEEDING).unwrap();
        // the_stalling_rock_context_is_handled_from_the_switch_on (head EndPlayerAction.java:36-37,
        // engine 0764211c5): no STEADY_FOOTING after STALLING_PLAYER.
        assert_eq!(id[stalling + 1], StepId::HandleDropPlayerContext);
        assert!(!id.contains(&StepId::SteadyFooting));
        assert_eq!(s.len(), 14);
        // the_end_turn_sequence_has_no_steady_footing_from_own_activation_on (head EndTurn.java:24-29).
        let s = pushed(|fx| end_turn(fx, true));
        let id = ids(&s);
        assert_eq!(id, vec![StepId::ForgoneStalling, StepId::HandleDropPlayerContext, StepId::PlaceBall, StepId::Apothecary,
            StepId::CatchScatterThrowIn, StepId::EndTurn]);
    }
}
