//! Driver — replaces engine.rs once all step bodies are implemented.
//! Contains `make_step`, a LIFO `StepStack`, and the `DriverGameState` game loop.
//! Uses `Box<dyn Step>` (no `StepKind` enum) and `SequenceStep` for pushes.

use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::model::team::Team;
use ffb_model::enums::Rules;
use ffb_model::events::GameEvent;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::state_hash::state_hash;

use crate::action::Action;
use crate::legal_actions::TeamSide;
use super::framework::{Step, StepOutcome, StepAction, StepId, StepParameter, SequenceStep};

// ── NoOpStep ─────────────────────────────────────────────────────────────────

/// Fallback for a StepId with no concrete struct (no variant reaches it today).
/// Returns `next()` immediately without doing anything.
struct NoOpStep(StepId);

impl Step for NoOpStep {
    fn id(&self) -> StepId { self.0 }
    fn start(&mut self, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }
    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }
}

#[cfg(test)]
/// Test-only step that rolls one d6 in `start()` — a detectable side effect used to prove the
/// driver does NOT run leftover stack steps after the game is Finished.
struct RngStep;

#[cfg(test)]
impl Step for RngStep {
    fn id(&self) -> StepId { StepId::NoOp }
    fn start(&mut self, _game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        rng.d6();
        StepOutcome::next()
    }
    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }
}

// ── make_step ────────────────────────────────────────────────────────────────

/// Dispatch a `StepId` to the concrete BB2025 step struct that implements it.
/// Unimplemented StepIds fall back to `NoOpStep`.
pub fn make_step(id: StepId) -> Box<dyn Step> {
    use crate::step::bb2025::block::*;
    use crate::step::bb2025::end::*;
    use crate::step::bb2025::foul::*;
    use crate::step::bb2025::inducements::*;
    use crate::step::bb2025::kickoff::*;
    use crate::step::bb2025::move_::*;
    use crate::step::bb2025::mutliblock::*;
    use crate::step::bb2025::pass::*;
    use crate::step::bb2025::punt::*;
    use crate::step::bb2025::shared::*;
    use crate::step::bb2025::special::*;
    use crate::step::bb2025::start::*;
    use crate::step::bb2025::ttm::*;
    use crate::step::bb2025::step_auto_gaze_zoat::StepAutoGazeZoat;
    use crate::step::bb2025::step_baleful_hex::StepBalefulHex;
    use crate::step::bb2025::step_black_ink::StepBlackInk;
    use crate::step::bb2025::step_catch_of_the_day::StepCatchOfTheDay;
    use crate::step::bb2025::step_end_furious_outburst::StepEndFuriousOutburst;
    use crate::step::bb2025::step_end_turn::StepEndTurn;
    use crate::step::bb2025::step_look_into_my_eyes::StepLookIntoMyEyes;
    use crate::step::bb2025::step_prayer::StepPrayer;
    use crate::step::bb2025::step_raiding_party::StepRaidingParty;
    use crate::step::bb2025::step_select_blitz_target::StepSelectBlitzTarget;
    use crate::step::bb2025::step_then_i_started_blastin::StepThenIStartedBlastin;
    use crate::step::bb2025::step_treacherous::StepTreacherous;
    use crate::step::bb2025::step_wisdom_of_the_white_dwarf::StepWisdomOfTheWhiteDwarf;
    use crate::step::game::start::step_init_start_game::StepInitStartGame;
    use crate::step::game::start::step_weather::StepWeather;
    use crate::step::mixed::block::step_both_down::StepBothDown;
    use crate::step::mixed::end::step_dedicated_fans::StepDedicatedFans;
    use crate::step::mixed::start::step_petty_cash::StepPettyCash;
    use crate::step::mixed::step_init_look_into_my_eyes::StepInitLookIntoMyEyes;
    use crate::step::mixed::foul::step_eject_player::StepEjectPlayer;
    use crate::step::mixed::foul::step_pile_driver::StepPileDriver;
    use crate::step::mixed::multiblock::step_dispatch_dump_off::StepDispatchDumpOff;
    use crate::step::mixed::multiblock::step_double_strength::StepDoubleStrength;
    use crate::step::mixed::shared::step_consume_parameter::StepConsumeParameter;

    use crate::step::mixed::shared::step_set_defender::StepSetDefender;
    use crate::step::mixed::start::step_spectators::StepSpectators;
    use crate::step::phase::kickoff::step_coin_choice::StepCoinChoice;
    use crate::step::phase::kickoff::step_receive_choice::StepReceiveChoice;
    use crate::step::phase::kickoff::step_end_kickoff::StepEndKickoff;
    use crate::step::phase::kickoff::step_touchback::StepTouchback;
    use crate::step::step_goto_label::StepGotoLabel;

    match id {
        // ── Start of game ────────────────────────────────────────────────────
        StepId::InitStartGame          => Box::new(StepInitStartGame::new()),
        StepId::Spectators             => Box::new(StepSpectators::new()),
        StepId::Weather                => Box::new(StepWeather::new()),
        StepId::CoinChoice             => Box::new(StepCoinChoice::new()),
        StepId::ReceiveChoice          => Box::new(StepReceiveChoice::new()),
        // ── Kickoff ──────────────────────────────────────────────────────────
        StepId::InitKickoff            => Box::new(StepInitKickoff::new()),
        StepId::Kickoff                => Box::new(step_kickoff::StepKickoff::new()),
        StepId::Setup                  => Box::new(step_setup::StepSetup::new()),
        StepId::KickoffScatterRoll     => Box::new(step_kickoff_scatter_roll::StepKickoffScatterRoll::new()),
        StepId::KickoffScatterRollAskAfter => Box::new(step_kickoff_scatter_roll_ask_after::StepKickoffScatterRollAskAfter::new()),
        StepId::KickoffResultRoll      => Box::new(step_kickoff_result_roll::StepKickoffResultRoll::new()),
        StepId::ApplyKickoffResult     => Box::new(step_apply_kickoff_result::StepApplyKickoffResult::new(String::new(), String::new())),
        StepId::EndKickoff             => Box::new(StepEndKickoff::new()),
        StepId::BlitzTurn              => Box::new(StepBlitzTurn::new()),
        StepId::Swarming               => Box::new(step_swarming::StepSwarming::new()),
        StepId::Touchback              => Box::new(StepTouchback::new()),
        // ── Select / activation ──────────────────────────────────────────────
        StepId::InitSelecting          => Box::new(step_init_selecting::StepInitSelecting::new(String::new())),
        StepId::EndSelecting           => Box::new(step_end_selecting::StepEndSelecting::new()),
        StepId::InitActivation         => Box::new(StepInitActivation::new()),
        StepId::StandUp                => Box::new(step_stand_up::StepStandUp::new(String::new())),
        // ── Movement ─────────────────────────────────────────────────────────
        StepId::InitMoving             => Box::new(step_init_moving::StepInitMoving::new(String::new())),
        StepId::Move                   => Box::new(step_move::StepMove::new()),
        StepId::GoForIt                => Box::new(step_go_for_it::StepGoForIt::new(String::new())),
        StepId::MoveDodge              => Box::new(step_move_dodge::StepMoveDodge::new(String::new())),
        StepId::FallDown               => Box::new(step_fall_down::StepFallDown::new()),
        StepId::EndMoving              => Box::new(step_end_moving::StepEndMoving::new()),
        StepId::HypnoticGaze           => Box::new(step_hypnotic_gaze::StepHypnoticGaze::new(String::new())),
        StepId::Jump                   => Box::new(step_jump::StepJump::new(String::new())),
        StepId::Shadowing              => Box::new(step_shadowing::StepShadowing::new()),
        StepId::PickUp                 => Box::new(step_pick_up::StepPickUp::new(String::new())),
        // ── Block ────────────────────────────────────────────────────────────
        StepId::InitBlocking           => Box::new(step_init_blocking::StepInitBlocking::new(String::new())),
        StepId::BlockRoll              => Box::new(step_block_roll::StepBlockRoll::new()),
        StepId::BlockChoice            => Box::new(step_block_choice::StepBlockChoice::new(String::new(), String::new(), String::new())),
        StepId::Pushback               => Box::new(step_pushback::StepPushback::new()),
        StepId::Followup               => Box::new(step_followup::StepFollowup::new()),
        StepId::EndBlocking            => Box::new(step_end_blocking::StepEndBlocking::new()),
        StepId::DropFallingPlayers     => Box::new(step_drop_falling_players::StepDropFallingPlayers::new()),
        StepId::PlaceBall              => Box::new(step_place_ball::StepPlaceBall::new()),
        StepId::BlockChainsaw          => Box::new(step_block_chainsaw::StepBlockChainsaw::new(String::new(), String::new())),
        StepId::BreatheFire            => Box::new(step_breathe_fire::StepBreatheFire::new(String::new(), String::new())),
        StepId::Chomp                  => Box::new(step_chomp::StepChomp::new(String::new())),
        StepId::HitAndRun              => Box::new(step_hit_and_run::StepHitAndRun::new()),
        StepId::Trickster              => Box::new(step_trickster::StepTrickster::new()),
        // ── Foul ─────────────────────────────────────────────────────────────
        StepId::InitFouling            => Box::new(step_init_fouling::StepInitFouling::new(String::new())),
        StepId::Bribes                 => Box::new(step_bribes::StepBribes::new(String::new())),
        StepId::EndFouling             => Box::new(step_end_fouling::StepEndFouling::new()),
        // ── Punt ─────────────────────────────────────────────────────────────
        StepId::InitPunt               => Box::new(step_init_punt::StepInitPunt::new(String::new())),
        StepId::PuntDirection          => Box::new(step_punt_direction::StepPuntDirection::new(String::new())),
        StepId::PuntDistance           => Box::new(step_punt_distance::StepPuntDistance::new()),
        StepId::EndPunt                => Box::new(step_end_punt::StepEndPunt::new()),
        // ── Pass / ball ──────────────────────────────────────────────────────
        StepId::Pass                   => Box::new(step_pass::StepPass::new(String::new(), String::new(), String::new())),
        StepId::Intercept              => Box::new(step_intercept::StepIntercept::new(String::new())),
        StepId::ResolvePass            => Box::new(step_resolve_pass::StepResolvePass::new()),
        StepId::HandOver               => Box::new(step_hand_over::StepHandOver::new()),
        StepId::MissedPass             => Box::new(step_missed_pass::StepMissedPass::new()),
        StepId::EndPassing             => Box::new(step_end_passing::StepEndPassing::new()),
        StepId::HailMaryPass           => Box::new(step_hail_mary_pass::StepHailMaryPass::new(String::new())),
        StepId::CatchScatterThrowIn    => Box::new(step_catch_scatter_throw_in::StepCatchScatterThrowIn::new()),
        // ── Inducements ──────────────────────────────────────────────────────
        StepId::InitInducement         => Box::new(step_init_inducement::StepInitInducement::default()),
        StepId::EndInducement          => Box::new(step_end_inducement::StepEndInducement::new(false)),
        StepId::ThrowARock             => Box::new(step_throw_a_rock::StepThrowARock::new(false)),
        StepId::WeatherMage            => Box::new(crate::step::mixed::inducements::step_weather_mage::StepWeatherMage::new()),
        // ── Multi-block ──────────────────────────────────────────────────────
        StepId::MultipleBlockFork      => Box::new(step_multiple_block_fork::StepMultipleBlockFork::new(vec![])),
        StepId::BlockRollMultiple      => Box::new(step_block_roll_multiple::StepBlockRollMultiple::new()),
        // Java resolves teamId from the ACTING_TEAM init parameter (handleActingTeam); the step's
        // own execute maps acting_team → team id on first run, but ONLY while team_id is None —
        // constructing with new(String::new()) pre-set it to Some("") and the resolution never
        // ran, so the retain filter compared "" against real team ids and silently dropped every
        // acting-team injury (dark_elf bb2020 seed 53: the multiple-block attacker's KO was never
        // applied and he stood up next turn where Java had him in the KO box).
        StepId::ApothecaryMultiple     => Box::new(step_apothecary_multiple::StepApothecaryMultiple::default()),
        // ── Negatraits ───────────────────────────────────────────────────────
        StepId::BoneHead               => { use crate::step::action::common::step_bone_head::StepBoneHead; Box::new(StepBoneHead::new()) }
        StepId::ReallyStupid           => { use crate::step::action::common::step_really_stupid::StepReallyStupid; Box::new(StepReallyStupid::new()) }
        StepId::WildAnimal             => { use crate::step::bb2016::step_wild_animal::StepWildAnimal; Box::new(StepWildAnimal::new(String::new())) }
        // ── Block skills ─────────────────────────────────────────────────────
        StepId::Juggernaut             => { use crate::step::action::block::step_juggernaut::StepJuggernaut; Box::new(StepJuggernaut::new()) }
        StepId::Dauntless              => { use crate::step::action::block::step_dauntless::StepDauntless; Box::new(StepDauntless::new()) }
        StepId::DumpOff                => { use crate::step::action::block::step_dump_off::StepDumpOff; Box::new(StepDumpOff::new()) }
        StepId::Stab                   => { use crate::step::action::block::step_stab::StepStab; Box::new(StepStab::new()) }
        StepId::Wrestle                => { use crate::step::action::block::step_wrestle::StepWrestle; Box::new(StepWrestle::new()) }
        // ── Move skills ──────────────────────────────────────────────────────
        StepId::DivingTackle           => { use crate::step::action::move_::step_diving_tackle::StepDivingTackle; Box::new(StepDivingTackle::new()) }
        StepId::Tentacles              => { use crate::step::mixed::move_::step_tentacles::StepTentacles; Box::new(StepTentacles::new()) }
        // ── Select skills ────────────────────────────────────────────────────
        StepId::JumpUp                 => { use crate::step::action::select::step_jump_up::StepJumpUp; Box::new(StepJumpUp::new()) }
        // ── Pass/foul skills ─────────────────────────────────────────────────
        StepId::Animosity              => { use crate::step::action::pass::step_animosity::StepAnimosity; Box::new(StepAnimosity::new(String::new())) }
        StepId::FoulAppearance         => { use crate::step::mixed::step_foul_appearance::StepFoulAppearance; Box::new(StepFoulAppearance::new(String::new())) }
        StepId::Bombardier             => { use crate::step::action::pass::step_bombardier::StepBombardier; Box::new(StepBombardier::new()) }
        StepId::PassBlock              => { use crate::step::mixed::pass::step_pass_block::StepPassBlock; Box::new(StepPassBlock::new()) }
        StepId::SafeThrow              => { use crate::step::bb2016::pass::step_safe_throw::StepSafeThrow; Box::new(StepSafeThrow::new()) }
        StepId::CloudBurster           => { use crate::step::bb2020::pass::step_cloud_burster::StepCloudBurster; Box::new(StepCloudBurster::new(String::new())) }
        // ── Mixed special skills ─────────────────────────────────────────────
        StepId::AnimalSavagery         => { use crate::step::mixed::shared::step_animal_savagery::StepAnimalSavagery; Box::new(StepAnimalSavagery::new(String::new())) }
        StepId::UnchannelledFury       => { use crate::step::mixed::step_unchannelled_fury::StepUnchannelledFury; Box::new(StepUnchannelledFury::new(String::new())) }
        // ── Shared ───────────────────────────────────────────────────────────
        StepId::BloodLust              => Box::new(step_blood_lust::StepBloodLust::new(String::new())),
        StepId::EndFeeding             => Box::new(step_end_feeding::StepEndFeeding::new()),
        StepId::ForgoneStalling        => Box::new(step_forgone_stalling::StepForgoneStalling::new()),
        StepId::GettingEven            => Box::new(step_getting_even::StepGettingEven::new()),
        StepId::HandleDropPlayerContext => Box::new(step_handle_drop_player_context::StepHandleDropPlayerContext::new()),
        StepId::InitFeeding            => Box::new(step_init_feeding::StepInitFeeding::new()),
        StepId::StallingPlayer         => Box::new(StepStallingPlayer::new()),
        StepId::SteadyFooting          => Box::new(step_steady_footing::StepSteadyFooting::new(String::new(), String::new())),
        StepId::TakeRoot               => Box::new(step_take_root::StepTakeRoot::new()),
        StepId::Apothecary             => Box::new(step_apothecary::StepApothecary::new()),
        // ── End of turn / game ────────────────────────────────────────────────
        StepId::EndTurn                => Box::new(StepEndTurn::new()),
        StepId::Mvp                    => Box::new(step_mvp::StepMvp::new()),
        StepId::InitEndGame            => Box::new(step_init_end_game::StepInitEndGame::new(String::new())),
        StepId::Winnings               => Box::new(step_winnings::StepWinnings),
        StepId::PlayerLoss             => Box::new(step_player_loss::StepPlayerLoss),
        // ── Special (bomb) ────────────────────────────────────────────────────
        StepId::InitBomb               => Box::new(step_init_bomb::StepInitBomb::new(String::new())),
        // §U1.5 BOMB_RECHECK_EXPLODE_SKILL (upstream bb2025 only; only the bb2025 Bomb pushes it)
        StepId::RecheckExplodeSkill    => Box::new(crate::step::bb2025::special::step_recheck_explode_skill::StepRecheckExplodeSkill::new()),
        // §U1.5 DWARFEN_WISDOM (upstream after 3.2.0): only ever pushed with the switch on.
        StepId::DwarfenWisdom          => Box::new(crate::step::bb2025::kickoff::step_dwarfen_wisdom::StepDwarfenWisdom::new()),
        StepId::SquigRage              => Box::new(crate::step::bb2025::step_squig_rage::StepSquigRage::new()),
        StepId::EndSquigRage           => Box::new(crate::step::bb2025::step_end_squig_rage::StepEndSquigRage::new()),

        StepId::ResolveBomb            => Box::new(step_resolve_bomb::StepResolveBomb::new()),
        StepId::SpecialEffect          => Box::new(step_special_effect::StepSpecialEffect::new(String::new())),
        // ── Start of game inducements ─────────────────────────────────────────
        StepId::BuyInducements         => Box::new(step_buy_inducements::StepBuyInducements::new()),
        StepId::MasterChef             => Box::new(StepMasterChef::new()),
        StepId::Prayers                => Box::new(step_prayers::StepPrayers::new()),
        // §R4.2: each edition builds its own StepPrayer, as Java's StepFactory does (bb2020 is
        // routed in `make_step_for`; bb2016 has no prayers).
        StepId::Prayer                 => Box::new(StepPrayer::default()),
        // ── TTM ──────────────────────────────────────────────────────────────
        StepId::AlwaysHungry           => Box::new(step_always_hungry::StepAlwaysHungry::new(String::new(), String::new())),
        StepId::DispatchScatterPlayer  => Box::new(step_dispatch_scatter_player::StepDispatchScatterPlayer::new()),
        StepId::EndScatterPlayer       => Box::new(step_end_scatter_player::StepEndScatterPlayer::new()),
        StepId::EndThrowTeamMate       => Box::new(step_end_throw_team_mate::StepEndThrowTeamMate::new()),
        StepId::InitScatterPlayer      => Box::new(step_init_scatter_player::StepInitScatterPlayer::new()),
        StepId::InitThrowTeamMate      => Box::new(step_init_throw_team_mate::StepInitThrowTeamMate::new(String::new())),
        StepId::RightStuff             => Box::new(step_right_stuff::StepRightStuff::new(String::new())),
        StepId::Swoop                  => Box::new(step_swoop::StepSwoop::new(String::new())),
        StepId::ThrowTeamMate          => Box::new(step_throw_team_mate::StepThrowTeamMate::new()),
        // ── BB2025 misc ──────────────────────────────────────────────────────
        StepId::AutoGazeZoat           => Box::new(StepAutoGazeZoat::new()),
        StepId::BalefulHex             => Box::new(StepBalefulHex::new()),
        StepId::BlackInk               => Box::new(StepBlackInk::new()),
        StepId::CatchOfTheDay          => Box::new(StepCatchOfTheDay::new()),
        StepId::EndFuriousOutburst     => Box::new(StepEndFuriousOutburst::new()),
        StepId::LookIntoMyEyes         => Box::new(StepLookIntoMyEyes::new()),
        StepId::RaidingParty           => Box::new(StepRaidingParty::new()),
        // §U1.5 ILL_CARRY_YOU (upstream after 3.2.0): only ever pushed with the switch on.
        StepId::IllCarryYou            => Box::new(crate::step::bb2025::step_ill_carry_you::StepIllCarryYou::new()),
        StepId::PlaceCarriedPlayer     => Box::new(crate::step::bb2025::step_place_carried_player::StepPlaceCarriedPlayer::new()),
        StepId::SelectBlitzTarget     => Box::new(StepSelectBlitzTarget::new()),
        StepId::ThenIStartedBlastin    => Box::new(StepThenIStartedBlastin::new()),
        StepId::Treacherous            => Box::new(StepTreacherous::new()),
        StepId::WisdomOfTheWhiteDwarf  => Box::new(StepWisdomOfTheWhiteDwarf::new()),
        // ── Mixed start ─────────────────────────────────────────────────────
        StepId::PettyCash              => Box::new(StepPettyCash::new()),
        // ── Mixed root ──────────────────────────────────────────────────────
        StepId::InitLookIntoMyEyes     => Box::new(StepInitLookIntoMyEyes::new()),
        // ── Mixed end ───────────────────────────────────────────────────────
        StepId::DedicatedFans          => Box::new(StepDedicatedFans::new()),
        // ── Mixed foul ──────────────────────────────────────────────────────
        StepId::EjectPlayer            => Box::new(StepEjectPlayer::new()),
        StepId::PileDriver             => Box::new(StepPileDriver::new()),
        // ── Mixed multiblock ────────────────────────────────────────────────
        StepId::DispatchDumpOff        => Box::new(StepDispatchDumpOff::new()),
        StepId::DoubleStrength         => Box::new(StepDoubleStrength::new()),
        // ── Mixed shared ────────────────────────────────────────────────────
        StepId::BothDown               => Box::new(StepBothDown::new()),
        StepId::ConsumeParameter       => Box::new(StepConsumeParameter::new()),

        StepId::SetDefender            => Box::new(StepSetDefender::new()),
        // ── Control / framework ──────────────────────────────────────────────
        StepId::GotoLabel              => Box::new(StepGotoLabel::new()),
        StepId::NextStep               => { use crate::step::step_next_step::StepNextStep; Box::new(StepNextStep::new()) }
        StepId::NextStepAndRepeat      => { use crate::step::step_next_step_and_repeat::StepNextStepAndRepeat; Box::new(StepNextStepAndRepeat::new()) }
        StepId::NoOp                   => Box::new(NoOpStep(StepId::NoOp)),
        StepId::ResetToMove            => { use crate::step::step_reset_to_move::StepResetToMove; Box::new(StepResetToMove::new()) }
        // ── Block mechanics ──────────────────────────────────────────────────
        StepId::BlockBallAndChain      => { use crate::step::mixed::block::step_block_ball_and_chain::StepBlockBallAndChain; Box::new(StepBlockBallAndChain::new()) }
        StepId::BlockDodge             => { use crate::step::mixed::step_block_dodge::StepBlockDodge; Box::new(StepBlockDodge::new()) }
        StepId::BlockStatistics        => { use crate::step::action::block::step_block_statistics::StepBlockStatistics; Box::new(StepBlockStatistics::new()) }
        StepId::Horns                  => { use crate::step::action::block::step_horns::StepHorns; Box::new(StepHorns::new()) }
        StepId::ProjectileVomit        => { use crate::step::mixed::block::step_projectile_vomit::StepProjectileVomit; Box::new(StepProjectileVomit::new()) }
        // ── Multi-block skills ───────────────────────────────────────────────
        StepId::DauntlessMultiple      => { use crate::step::mixed::multiblock::step_dauntless_multiple::StepDauntlessMultiple; Box::new(StepDauntlessMultiple::new()) }
        StepId::FoulAppearanceMultiple => { use crate::step::mixed::multiblock::step_foul_appearance_multiple::StepFoulAppearanceMultiple; Box::new(StepFoulAppearanceMultiple::new(String::new())) }
        StepId::ReportStabInjury       => { use crate::step::bb2020::multiblock::step_report_stab_injury::StepReportStabInjury; Box::new(StepReportStabInjury::new()) }
        StepId::StateMultipleRolls     => { use crate::step::bb2020::step_state_multiple_rolls::StepStateMultipleRolls; Box::new(StepStateMultipleRolls::new()) }
        // ── Foul mechanics ───────────────────────────────────────────────────
        StepId::Foul                   => { use crate::step::mixed::foul::step_foul::StepFoul; Box::new(StepFoul::new()) }
        StepId::FoulChainsaw           => { use crate::step::mixed::foul::step_foul_chainsaw::StepFoulChainsaw; Box::new(StepFoulChainsaw::new(String::new())) }
        StepId::Referee                => { use crate::step::action::foul::step_referee::StepReferee; Box::new(StepReferee::new()) }
        // ── Move mechanics ───────────────────────────────────────────────────
        StepId::DropActingPlayer       => { use crate::step::mixed::step_drop_acting_player::StepDropActingPlayer; Box::new(StepDropActingPlayer::new()) }
        StepId::DropDivingTackler      => { use crate::step::mixed::move_::step_drop_diving_tackler::StepDropDivingTackler; Box::new(StepDropDivingTackler::new()) }
        StepId::MoveBallAndChain       => { use crate::step::mixed::move_::step_move_ball_and_chain::StepMoveBallAndChain; Box::new(StepMoveBallAndChain::new()) }
        StepId::ResetFumblerooskie     => { use crate::step::mixed::move_::step_reset_fumblerooskie::StepResetFumblerooskie; Box::new(StepResetFumblerooskie::new()) }
        StepId::TrapDoor               => { use crate::step::mixed::move_::step_trap_door::StepTrapDoor; Box::new(StepTrapDoor::new()) }
        // ── Pass mechanics ───────────────────────────────────────────────────
        StepId::AllYouCanEat           => { use crate::step::mixed::pass::step_all_you_can_eat::StepAllYouCanEat; Box::new(StepAllYouCanEat::new()) }
        StepId::DispatchPassing        => { use crate::step::action::pass::step_dispatch_passing::StepDispatchPassing; Box::new(StepDispatchPassing::new(String::new(), String::new(), String::new())) }
        StepId::InitPassing            => { use crate::step::mixed::pass::step_init_passing::StepInitPassing; Box::new(StepInitPassing::new()) }
        // ── KickTeamMate ─────────────────────────────────────────────────────
        StepId::InitKickTeamMate       => { use crate::step::action::ktm::step_init_kick_team_mate::StepInitKickTeamMate; Box::new(StepInitKickTeamMate::new(String::new())) }
        StepId::KickTeamMate           => { use crate::step::action::ktm::step_kick_team_mate::StepKickTeamMate; Box::new(StepKickTeamMate::new(String::new())) }
        StepId::KickTeamMateDoubleRolled => { use crate::step::action::ktm::step_kick_team_mate_double_rolled::StepKickTeamMateDoubleRolled; Box::new(StepKickTeamMateDoubleRolled::new()) }
        StepId::EndKickTeamMate        => { use crate::step::action::ktm::step_end_kick_team_mate::StepEndKickTeamMate; Box::new(StepEndKickTeamMate::new()) }
        // ── TTM ──────────────────────────────────────────────────────────────
        StepId::EatTeamMate            => { use crate::step::action::ttm::step_eat_team_mate::StepEatTeamMate; Box::new(StepEatTeamMate::new()) }
        StepId::FumbleTtmPass          => { use crate::step::bb2016::ttm::step_fumble_ttm_pass::StepFumbleTtmPass; Box::new(StepFumbleTtmPass::new()) }
        // ── Kickoff events ───────────────────────────────────────────────────
        StepId::KickoffAnimation       => { use crate::step::phase::kickoff::step_kickoff_animation::StepKickoffAnimation; Box::new(StepKickoffAnimation::new()) }
        StepId::KickoffReturn          => { use crate::step::phase::kickoff::step_kickoff_return::StepKickoffReturn; Box::new(StepKickoffReturn::new()) }
        StepId::RiotousRookies         => { use crate::step::phase::inducement::step_riotous_rookies::StepRiotousRookies; Box::new(StepRiotousRookies::new()) }
        // ── Mixed special ────────────────────────────────────────────────────
        StepId::EndBomb                => { use crate::step::mixed::special::step_end_bomb::StepEndBomb; Box::new(StepEndBomb::new()) }
        StepId::EndThenIStartedBlastin => { use crate::step::mixed::step_end_then_i_started_blastin::StepEndThenIStartedBlastin; Box::new(StepEndThenIStartedBlastin::new()) }
        StepId::EndThrowKeg            => { use crate::step::mixed::step_end_throw_keg::StepEndThrowKeg; Box::new(StepEndThrowKeg::new()) }
        StepId::FirstMoveFuriousOutburst => { use crate::step::mixed::step_first_move_furious_outburst::StepFirstMoveFuriousOutburst; Box::new(StepFirstMoveFuriousOutburst::new(String::new())) }
        StepId::InitFuriousOutburst    => { use crate::step::mixed::step_init_furious_outburst::StepInitFuriousOutburst; Box::new(StepInitFuriousOutburst::new(String::new())) }
        StepId::SecondMoveFuriousOutburst => { use crate::step::mixed::step_second_move_furious_outburst::StepSecondMoveFuriousOutburst; Box::new(StepSecondMoveFuriousOutburst::new(String::new())) }
        StepId::ThrowKeg               => { use crate::step::mixed::step_throw_keg::StepThrowKeg; Box::new(StepThrowKeg::new()) }
        StepId::Wizard                 => { use crate::step::mixed::step_wizard::StepWizard; Box::new(StepWizard::new()) }
        // ── Mixed blitz ──────────────────────────────────────────────────────
        StepId::RemoveTargetSelectionState => { use crate::step::mixed::blitz::step_remove_target_selection_state::StepRemoveTargetSelectionState; Box::new(StepRemoveTargetSelectionState::new()) }
        StepId::SelectBlitzTargetEnd   => { use crate::step::mixed::blitz::step_select_blitz_target_end::StepSelectBlitzTargetEnd; Box::new(StepSelectBlitzTargetEnd::new()) }
        // ── Mixed shared/end ─────────────────────────────────────────────────
        StepId::PickMeUp               => { use crate::step::mixed::shared::step_pick_me_up::StepPickMeUp; Box::new(StepPickMeUp::new()) }
        StepId::PenaltyShootout        => { use crate::step::mixed::end::step_penalty_shootout::StepPenaltyShootout; Box::new(StepPenaltyShootout::new()) }
        // ── Mixed inducements ────────────────────────────────────────────────
        StepId::PlayCard               => { use crate::step::mixed::inducements::step_play_card::StepPlayCard; Box::new(StepPlayCard::new()) }
        // ── Skills (mixed) ───────────────────────────────────────────────────
        StepId::Pro                    => { use crate::step::mixed::step_pro::StepPro; Box::new(StepPro::new()) }
        StepId::QuickBite              => { use crate::step::mixed::step_quick_bite::StepQuickBite; Box::new(StepQuickBite::new()) }
        // ── End of game ──────────────────────────────────────────────────────
        StepId::EndGame                => { use crate::step::game::end::step_end_game::StepEndGame; Box::new(StepEndGame::new()) }
        // ── BB2020-specific ──────────────────────────────────────────────────
        StepId::AssignTouchdowns       => { use crate::step::bb2020::end::step_assign_touchdowns::StepAssignTouchdowns; Box::new(StepAssignTouchdowns::new()) }
        StepId::BuyCardsAndInducements => { use crate::step::bb2020::start::step_buy_cards_and_inducements::StepBuyCardsAndInducements; Box::new(StepBuyCardsAndInducements::new()) }
        StepId::CheckStalling          => { use crate::step::bb2020::shared::step_check_stalling::StepCheckStalling; Box::new(StepCheckStalling::new()) }
        StepId::SelectGazeTarget       => { use crate::step::bb2020::gaze::step_select_gaze_target::StepSelectGazeTarget; Box::new(StepSelectGazeTarget::new()) }
        StepId::SelectGazeTargetEnd    => { use crate::step::bb2020::gaze::step_select_gaze_target_end::StepSelectGazeTargetEnd; Box::new(StepSelectGazeTargetEnd::new()) }
        StepId::SetActingPlayerAndTeam => { use crate::step::bb2020::step_set_acting_player_and_team::StepSetActingPlayerAndTeam; Box::new(StepSetActingPlayerAndTeam::new()) }
        StepId::SetActingTeam          => { use crate::step::bb2020::step_set_acting_team::StepSetActingTeam; Box::new(StepSetActingTeam::new()) }
        // ── BB2016-specific ──────────────────────────────────────────────────
        StepId::BuyCards               => { use crate::step::bb2016::start::step_buy_cards::StepBuyCards; Box::new(StepBuyCards::new()) }
        StepId::FanFactor              => { use crate::step::bb2016::end::step_fan_factor::StepFanFactor; Box::new(StepFanFactor::new()) }
        // ── Everything else → NoOp ───────────────────────────────────────────
        other                          => Box::new(NoOpStep(other)),
    }
}

// ── StepEntry ────────────────────────────────────────────────────────────────

/// A stacked step: concrete step + optional goto label.
pub struct DriverStepEntry {
    pub step: Box<dyn Step>,
    pub label: Option<String>,
    /// Set when the step re-inserted itself under a sequence it pushed (`push_self`, Java
    /// `pushCurrentStepOnStack()` + NEXT_STEP): its Java step result then reads NEXT_STEP.
    pub re_pushed: bool,
    /// Set on the CURRENT step while it waits for a command after Java `pushCurrentStepOnStack()`
    /// WITHOUT a NEXT_STEP (`push_self` with `Continue`): the same Java instance is then both the
    /// current step and the top of the stack. Only the Swarming step does this (bb2025
    /// StepSwarming.java:164, bb2020 SwarmingBehaviour.java:111, bb2016 SwarmingBehaviour.java:122);
    /// its `leave()` pops that copy before NEXT_STEP (StepSwarming.java:196, :147, :82), so the
    /// copy lives exactly as long as the step stays current. The digest and the game-state JSON
    /// list the copy on top of the stack.
    pub self_on_stack: bool,
}

impl DriverStepEntry {
    pub fn new(step: Box<dyn Step>) -> Self { DriverStepEntry { step, label: None, re_pushed: false, self_on_stack: false } }
    pub fn labelled(step: Box<dyn Step>, label: impl Into<String>) -> Self {
        DriverStepEntry { step, label: Some(label.into()), re_pushed: false, self_on_stack: false }
    }
    pub fn id(&self) -> StepId { self.step.id() }

    /// Java `AbstractStep.toJsonValue` (:222-228) followed by the subclass's keys
    /// (`Step::json_fields`): `stepId` (StepId name), `label` (IStepLabel value), `stepResult`.
    /// The step result of a step waiting on the stack is the constructor's: CONTINUE, no
    /// parameter, no reports, no sound, synchronize (StepResult.java); a step that re-pushed
    /// itself keeps NEXT_STEP (`re_pushed`). `waiting` is the current step, whose result is
    /// CONTINUE.
    pub fn to_json_value(&self, rules: Rules, waiting: bool) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert("stepId".into(), crate::factory::step_id_factory::StepIdFactory::name_for(self.step.id()).into());
        obj.insert("label".into(), self.label.as_deref().map(crate::step::generator::sequence::labels::to_java).into());
        let next_action = if waiting { "continue" }
            else if self.re_pushed { "nextStep" }
            else { self.step.default_next_action() };
        obj.insert("stepResult".into(), serde_json::json!({
            "nextAction": next_action, "nextActionParameter": null, "reportList": { "reports": [] },
            "sound": null, "synchronize": true,
        }));
        self.step.json_fields(rules, &mut obj);
        serde_json::Value::Object(obj)
    }
}

impl DriverStepEntry {
    /// Java `StepFactory.forJsonValue` + `AbstractStep.initFrom` (:230-240) + the subclass's
    /// `initFrom` (FINISH_BACKLOG R5.4c): the step the edition dispatches for `stepId`, its label,
    /// whether its step result was a re-push's NEXT_STEP, then `Step::init_json_fields`.
    pub fn from_json(rules: Rules, value: &serde_json::Value) -> Result<DriverStepEntry, String> {
        let obj = value.as_object().ok_or("step JSON is not an object")?;
        let name = obj.get("stepId").and_then(|v| v.as_str()).ok_or("step JSON has no stepId")?;
        let id = crate::factory::step_id_factory::StepIdFactory::for_name(name)
            .ok_or_else(|| format!("unknown step id {name}"))?;
        let mut step = make_step_for(id, rules);
        let label = obj.get("label").and_then(|v| v.as_str())
            .map(crate::step::generator::sequence::labels::from_java);
        let next_action = obj.get("stepResult").and_then(|r| r.get("nextAction")).and_then(|v| v.as_str());
        let re_pushed = next_action == Some("nextStep") && step.default_next_action() != "nextStep";
        step.init_json_fields(rules, obj);
        Ok(DriverStepEntry { step, label, re_pushed, self_on_stack: false })
    }
}

fn seq_step_to_driver_entry(s: SequenceStep, rules: Rules) -> DriverStepEntry {
    let mut step = make_step_for(s.step_id, rules);
    for param in &s.params { step.init_parameter(param); }
    DriverStepEntry { step, label: s.label, re_pushed: false, self_on_stack: false }
}

/// Edition-aware `make_step`. BB2016 has its own step classes for a handful of steps whose
/// dice/logic differ from the shared BB2020+ (`mixed`) implementations (Java routes these via the
/// per-ruleset SequenceGenerator factory). Route those to the BB2016 impls when the game is BB2016;
/// every other step — and every non-BB2016 edition — falls through to the shared `make_step`, so
/// BB2020/BB2025 behaviour is byte-for-byte unchanged.
pub fn make_step_for(id: StepId, rules: Rules) -> Box<dyn Step> {
    if rules == Rules::Bb2020 {
        match id {
            // BB2020 and BB2025 have genuinely DIFFERENT kickoff event tables, and the shared
            // (bb2025) step implements the BB2025 rules: Cheering Fans grants BB2020 a PRAYER TO
            // NUFFLE (`handleCheeringFans` pushes `StepId.PRAYER`) but grants BB2025 extra
            // offensive block assists; the tables differ in membership too (BB2020 Officious Ref
            // vs BB2025 Charge / Dodgy Snack). `make_step_for` had NO `Rules::Bb2020` arm at all,
            // so every bb2020 step fell through to the bb2025 default and bb2020 games ran BB2025
            // kickoff rules.
            // ApplyKickoffResult: the bb2020 file was once a stale port (routing it measured
            // 12/100); since R4.2 it is the parity-verified shared step with every edition gate
            // resolved for BB2020, and the bb2025 file holds the BB2025 branches only.
            StepId::ApplyKickoffResult =>
                return Box::new(crate::step::bb2020::step_apply_kickoff_result::StepApplyKickoffResult::new(String::new(), String::new())),
            StepId::EndTurn =>
                return Box::new(crate::step::bb2020::step_end_turn::StepEndTurn::new()),
            StepId::Prayer =>
                return Box::new(crate::step::bb2020::StepPrayer::default()),
            // `STALLING_PLAYER` names two ENTIRELY DIFFERENT Java classes, not two versions of one:
            // `bb2020.StepStallingPlayer` (@RulesCollection BB2020) is the Throw a Rock resolution
            // -- roll a d6, hit on 5+, then dropPlayer + InjuryTypeThrowARockStalling -- while
            // `bb2025.shared.StepStallingPlayer` (@RulesCollection BB2025) is the unrelated
            // end-of-action stalling PENALTY and rolls nothing. The Rust bb2020 twin was a complete,
            // tested 1:1 port that simply sat dead: with no BB2020 arm here, a bb2020 rock ran the
            // BB2025 penalty step and consumed NO die, so the shared stream fell one behind for the
            // rest of the game (slann bb2020 @1e6 seed 32: Java's d6 at stream position 152 from
            // `StepStallingPlayer.start:55`, Rust's rock step at rng=151 and still 151 after it).
            // Routing is right here rather than an in-step edition gate precisely because the two
            // classes share nothing but the StepId.
            StepId::StallingPlayer =>
                return Box::new(crate::step::bb2020::step_stalling_player::StepStallingPlayer::new()),
            // ── §R4.2: bb2020 classes dispatched as Java's StepFactory does. Each twin below was
            // rebuilt from the live port plus the Java-to-Java diff (docs/DISPATCH_WORKLIST.md);
            // the older comments in this function about twins being staler than the shared step
            // describe the files before that. ──────────────────────────────────────────────────
            StepId::HandleDropPlayerContext =>
                return Box::new(crate::step::bb2020::step_handle_drop_player_context::StepHandleDropPlayerContext::new()),
            StepId::InitFouling =>
                return Box::new(crate::step::bb2020::foul::step_init_fouling::StepInitFouling::new(String::new())),
            StepId::InitThrowTeamMate =>
                return Box::new(crate::step::bb2020::ttm::step_init_throw_team_mate::StepInitThrowTeamMate::new(String::new())),
            StepId::AlwaysHungry =>
                return Box::new(crate::step::bb2020::ttm::step_always_hungry::StepAlwaysHungry::new(String::new(), String::new())),
            StepId::BlockChoice =>
                return Box::new(crate::step::bb2020::block::step_block_choice::StepBlockChoice::new(String::new(), String::new(), String::new())),
            StepId::FallDown =>
                return Box::new(crate::step::bb2020::move_::step_fall_down::StepFallDown::new()),
            StepId::HitAndRun =>
                return Box::new(crate::step::bb2020::block::step_hit_and_run::StepHitAndRun::new()),
            StepId::InitActivation =>
                return Box::new(crate::step::bb2020::shared::step_init_activation::StepInitActivation::new()),
            StepId::LookIntoMyEyes =>
                return Box::new(crate::step::bb2020::step_look_into_my_eyes::StepLookIntoMyEyes::new()),
            StepId::Move =>
                return Box::new(crate::step::bb2020::move_::step_move::StepMove::new()),
            StepId::RaidingParty =>
                return Box::new(crate::step::bb2020::step_raiding_party::StepRaidingParty::new()),
            StepId::Treacherous =>
                return Box::new(crate::step::bb2020::step_treacherous::StepTreacherous::new()),
            StepId::CatchOfTheDay =>
                return Box::new(crate::step::bb2020::step_catch_of_the_day::StepCatchOfTheDay::new()),
            StepId::Bribes =>
                return Box::new(crate::step::bb2020::foul::step_bribes::StepBribes::new(String::new())),
            StepId::StandUp =>
                return Box::new(crate::step::bb2020::move_::step_stand_up::StepStandUp::new(String::new())),
            StepId::PlaceBall =>
                return Box::new(crate::step::bb2020::shared::step_place_ball::StepPlaceBall::new()),
            StepId::HypnoticGaze =>
                return Box::new(crate::step::bb2020::move_::step_hypnotic_gaze::StepHypnoticGaze::new(String::new())),
            StepId::EndFouling =>
                return Box::new(crate::step::bb2020::foul::step_end_fouling::StepEndFouling::new()),
            StepId::Shadowing =>
                return Box::new(crate::step::bb2020::move_::step_shadowing::StepShadowing::new()),
            StepId::KickoffResultRoll =>
                return Box::new(crate::step::bb2020::kickoff::step_kickoff_result_roll::StepKickoffResultRoll::new()),
            StepId::InitBlocking =>
                return Box::new(crate::step::bb2020::block::step_init_blocking::StepInitBlocking::new(String::new())),
            StepId::BlockChainsaw =>
                return Box::new(crate::step::bb2020::block::step_block_chainsaw::StepBlockChainsaw::new(String::new(), String::new())),
            StepId::ResolvePass =>
                return Box::new(crate::step::bb2020::pass::step_resolve_pass::StepResolvePass::new()),
            StepId::TakeRoot =>
                return Box::new(crate::step::bb2020::shared::step_take_root::StepTakeRoot::new()),
            // The bb2020 Blitz! turn (d3 + 3 activation limit, BlitzTurnState) was already this
            // twin: the bb2025 step delegated to it. Now the driver builds it.
            StepId::BlitzTurn =>
                return Box::new(crate::step::bb2020::step_blitz_turn::StepBlitzTurn::new()),
            // The feed pair of the bb2020 Blitz! turn: INIT_FEEDING counts the activation against
            // the BlitzTurnState limit (Java bb2020.shared.StepInitFeeding:160), which the bb2025
            // class does not do; END_FEEDING has no checkForgo.
            StepId::InitFeeding =>
                return Box::new(crate::step::bb2020::shared::step_init_feeding::StepInitFeeding::new()),
            StepId::EndFeeding =>
                return Box::new(crate::step::bb2020::shared::step_end_feeding::StepEndFeeding::new()),
            StepId::Trickster =>
                return Box::new(crate::step::bb2020::block::step_trickster::StepTrickster::new()),
            StepId::KickoffScatterRoll =>
                return Box::new(crate::step::bb2020::step_kickoff_scatter_roll::StepKickoffScatterRoll::new()),
            StepId::ThenIStartedBlastin =>
                return Box::new(crate::step::bb2020::step_then_i_started_blastin::StepThenIStartedBlastin::new()),
            StepId::BloodLust =>
                return Box::new(crate::step::bb2020::shared::step_blood_lust::StepBloodLust::new(String::new())),
            StepId::MultipleBlockFork =>
                return Box::new(crate::step::bb2020::multiblock::step_multiple_block_fork::StepMultipleBlockFork::new(vec![])),
            StepId::BlockRollMultiple =>
                return Box::new(crate::step::bb2020::multiblock::step_block_roll_multiple::StepBlockRollMultiple::new()),
            StepId::ApothecaryMultiple =>
                return Box::new(crate::step::bb2020::multiblock::step_apothecary_multiple::StepApothecaryMultiple::default()),
            StepId::Followup =>
                return Box::new(crate::step::bb2020::block::step_followup::StepFollowup::new()),
            StepId::HailMaryPass =>
                return Box::new(crate::step::bb2020::pass::step_hail_mary_pass::StepHailMaryPass::new(String::new())),
            // One unit with the mixed StepKickoff below: bb2020.kickoff.StepSetup sets
            // TurnMode.KICKOFF when the second setup ends, and mixed.StepKickoff (unlike the
            // bb2025 class) does not set it itself.
            StepId::Setup =>
                return Box::new(crate::step::bb2020::kickoff::step_setup::StepSetup::new()),
            StepId::EndInducement =>
                return Box::new(crate::step::bb2020::inducements::step_end_inducement::StepEndInducement::new()),
            StepId::BreatheFire =>
                return Box::new(crate::step::bb2020::step_breathe_fire::StepBreatheFire::new(String::new(), String::new())),
            StepId::SelectBlitzTarget =>
                return Box::new(crate::step::bb2020::step_select_blitz_target::StepSelectBlitzTarget::new()),
            // The Move-sequence unit: these three classes publish INJURY_TYPE and go to the
            // FALL_DOWN label, which generator/bb2025/move_.rs builds for BB2020 (Java
            // generator/bb2020/Move.java has no STEADY_FOOTING step). One without the others
            // walks a fallen player on, so they are routed together.
            StepId::GoForIt =>
                return Box::new(crate::step::bb2020::move_::step_go_for_it::StepGoForIt::new(String::new())),
            StepId::Jump =>
                return Box::new(crate::step::bb2020::move_::step_jump::StepJump::new(String::new())),
            StepId::MoveDodge =>
                return Box::new(crate::step::bb2020::move_::step_move_dodge::StepMoveDodge::new(String::new())),
            StepId::Intercept =>
                return Box::new(crate::step::bb2020::pass::step_intercept::StepIntercept::new(String::new())),
            StepId::MissedPass =>
                return Box::new(crate::step::bb2020::pass::step_missed_pass::StepMissedPass::new()),
            StepId::PickUp =>
                return Box::new(crate::step::bb2020::move_::step_pick_up::StepPickUp::new(String::new())),
            StepId::CatchScatterThrowIn =>
                return Box::new(crate::step::bb2020::shared::step_catch_scatter_throw_in::StepCatchScatterThrowIn::new()),
            StepId::EndPassing =>
                return Box::new(crate::step::bb2020::pass::step_end_passing::StepEndPassing::new()),
            StepId::WisdomOfTheWhiteDwarf =>
                return Box::new(crate::step::bb2020::step_wisdom_of_the_white_dwarf::StepWisdomOfTheWhiteDwarf::new()),
            StepId::InitBomb =>
                return Box::new(crate::step::bb2020::special::step_init_bomb::StepInitBomb::new(String::new())),
            StepId::Prayers =>
                return Box::new(crate::step::bb2020::step_prayers::StepPrayers::new()),
            StepId::InitInducement =>
                return Box::new(crate::step::bb2020::inducements::step_init_inducement::StepInitInducement::default()),
            StepId::Pass =>
                return Box::new(crate::step::bb2020::pass::step_pass::StepPass::new(String::new(), String::new(), String::new())),
            StepId::InitMoving =>
                return Box::new(crate::step::bb2020::move_::step_init_moving::StepInitMoving::new(String::new())),
            StepId::EndMoving =>
                return Box::new(crate::step::bb2020::move_::step_end_moving::StepEndMoving::new()),
            StepId::EndSelecting =>
                return Box::new(crate::step::bb2020::move_::step_end_selecting::StepEndSelecting::new()),
            StepId::Apothecary =>
                return Box::new(crate::step::bb2020::step_apothecary::StepApothecary::new()),
            StepId::EndBlocking =>
                return Box::new(crate::step::bb2020::block::step_end_blocking::StepEndBlocking::new()),
            StepId::BlockRoll =>
                return Box::new(crate::step::bb2020::block::step_block_roll::StepBlockRoll::new()),
            StepId::SpecialEffect =>
                return Box::new(crate::step::bb2020::step_special_effect::StepSpecialEffect::new(String::new())),
            StepId::EndThrowTeamMate =>
                return Box::new(crate::step::bb2020::ttm::step_end_throw_team_mate::StepEndThrowTeamMate::new()),
            // The bb2020 scatter-player unit, routed together (each is the shared step with its
            // edition gates resolved for BB2020; routing one of the old stale ports alone was
            // measured red).
            StepId::DispatchScatterPlayer =>
                return Box::new(crate::step::bb2020::ttm::step_dispatch_scatter_player::StepDispatchScatterPlayer::new()),
            StepId::InitScatterPlayer =>
                return Box::new(crate::step::bb2020::ttm::step_init_scatter_player::StepInitScatterPlayer::new()),
            StepId::EndScatterPlayer =>
                return Box::new(crate::step::bb2020::ttm::step_end_scatter_player::StepEndScatterPlayer::new()),
            StepId::RightStuff =>
                return Box::new(crate::step::bb2020::ttm::step_right_stuff::StepRightStuff::new(String::new())),
            StepId::InitSelecting =>
                return Box::new(crate::step::bb2020::shared::step_init_selecting::StepInitSelecting::new(String::new())),
            // Java `mixed.ttm.StepSwoop` (@RulesCollection BB2016 + BB2020).
            StepId::Swoop =>
                return Box::new(crate::step::mixed::ttm::step_swoop::StepSwoop::new(String::new())),
            // Java `mixed.kickoff.StepSwarming` (@RulesCollection BB2016 + BB2020).
            StepId::Swarming =>
                return Box::new(crate::step::mixed::kickoff::step_swarming::StepSwarming::new()),
            // Java `action.block.StepDropFallingPlayers` (@RulesCollection BB2016 + BB2020).
            StepId::DropFallingPlayers =>
                return Box::new(crate::step::action::block::step_drop_falling_players::StepDropFallingPlayers::new()),
            // Java `mixed.kickoff` classes (@RulesCollection BB2016 + BB2020).
            StepId::InitKickoff =>
                return Box::new(crate::step::mixed::kickoff::step_init_kickoff::StepInitKickoff::new()),
            StepId::Kickoff =>
                return Box::new(crate::step::mixed::kickoff::step_kickoff::StepKickoff::new()),
            // The twin keeps the shared chain's parameter interface (PASS_RESULT, USING_BULLSEYE),
            // which the still-shared scatter steps downstream read.
            StepId::ThrowTeamMate =>
                return Box::new(crate::step::bb2020::ttm::step_throw_team_mate::StepThrowTeamMate::new()),
            StepId::EndFuriousOutburst =>
                return Box::new(crate::step::bb2020::step_end_furious_outburst::StepEndFuriousOutburst::new()),
            StepId::BalefulHex =>
                return Box::new(crate::step::bb2020::step_baleful_hex::StepBalefulHex::new()),
            StepId::BlackInk =>
                return Box::new(crate::step::bb2020::step_black_ink::StepBlackInk::new()),
            StepId::Pushback =>
                return Box::new(crate::step::bb2020::block::step_pushback::StepPushback::new()),
            StepId::Winnings =>
                return Box::new(crate::step::bb2020::end::step_winnings::StepWinnings),
            StepId::PlayerLoss =>
                return Box::new(crate::step::bb2020::end::step_player_loss::StepPlayerLoss),
            StepId::Mvp =>
                return Box::new(crate::step::bb2020::end::step_mvp::StepMvp::new()),
            // The bb2020 and bb2016 InitEndGame twins were faithful ports that had never been
            // dispatched (a conceded game: bb2020 `winner + loser + 1` and TOUCHDOWNS / TEAM_ID
            // for StepAssignTouchdowns; bb2016 "one more than the loser" and the poisoned players).
            StepId::InitEndGame =>
                return Box::new(crate::step::bb2020::end::step_init_end_game::StepInitEndGame::new(String::new())),
            // Java's COMMON `action.pass.StepHandOver` serves BB2016 and BB2020.
            StepId::HandOver =>
                return Box::new(crate::step::action::pass::step_hand_over::StepHandOver::new()),
            // BB2020 Throw-Team-Mate step-set. These twins were translated with the rest of the
            // port and then sat dead: the driver had no BB2020 TTM arm, so a BB2020 throw ran the
            // BB2025 chain. Nothing noticed for as long as it didn't because BB2020 never reached a
            // throw at all — both harnesses filtered throwable team-mates on the raw `canBeThrown`
            // property, which bb2020's Right Stuff does not register (it registers
            // `canBeThrownIfStrengthIs3orLess`), so the candidate list was always empty.
            //
            // The two chains genuinely differ: BB2020 scatters the thrown player 3x d8 and carries
            // PASS_DEVIATES / WILDLY_INACCURATE / crash-landing; BB2025 replaces those with
            // bullseye and swoop. Running BB2025's chain under BB2020 landed an accurate throw
            // on-target and standing where Java scattered it and then failed the landing roll
            // (ogre bb2020 seed 6: java h09 Prone at 7,6 with pass_used set, rust h09 Standing).
            // Routing the WHOLE set was measured and is worse: the outer twins
            // (ThrowTeamMate / InitThrowTeamMate / EndThrowTeamMate / RightStuff / AlwaysHungry) are
            // staler than the shared chain and no longer match the generator that pushes them — the
            // throw never rolled at all, two players took armour rolls and the turn ended on a
            // turnover (ogre bb2020 seed 6). Same lesson as ApplyKickoffResult above: route only the
            // steps whose BB2020 behaviour genuinely differs, and leave the rest shared.
            // Routing DispatchScatterPlayer / InitScatterPlayer alone was measured too, and is also
            // wrong: the SHARED StepThrowTeamMate hands the scatter over by PUBLISHING
            // PASS_RESULT + USING_BULLSEYE, and the bb2020 twin reads a different parameter set, so
            // the hand-over silently drops. Whatever BB2020 needs has to be edition-gated INSIDE the
            // shared chain, the way handle_cheering_fans does above.
            _ => {}
        }
    }
    if rules == Rules::Bb2016 {
        match id {
            // BB2016 StepSpectators rolls 2D6 per team (spectators + fame via ReportSpectators),
            // vs the mixed BB2020+ single-D3 fan-factor (bb2016 amazon seed 1 pregame divergence).
            StepId::Spectators => return Box::new(crate::step::bb2016::start::StepSpectators::new()),
            // BB2016 pregame (BACKLOG §I.9). Java bb2016/StartGame runs PETTY_CASH → BUY_CARDS →
            // BUY_INDUCEMENTS from `server.step.bb2016.start.*`. The shared table routes PettyCash
            // to the mixed (bb2020+) step, which never reports `pettyCash`, and BuyInducements to
            // the bb2025 step, which pushes its OWN Kickoff + Prayers on top of the one bb2016
            // StepSpectators pushes (two kickoffs). Both bb2016 twins were translated 1:1 and dead.
            StepId::PettyCash =>
                return Box::new(crate::step::bb2016::start::step_petty_cash::StepPettyCash::new()),
            StepId::BuyInducements =>
                return Box::new(crate::step::bb2016::start::step_buy_inducements::StepBuyInducements::new()),
            // BB2016 has its own kickoff path: the "Changing Weather → Nice" gust scatters the ball
            // exactly ONE square (bb2020+/bb2025 scatter up to three, with a different bounds check),
            // and the kickoff bounds + catch/scatter/throw-in flow differ. Route the whole bb2016
            // kickoff chain so it matches stock Java (bb2016 amazon seed 1 pos15: Java 1-square gust
            // then scatterBall d8, vs the bb2025 step's 3-square gust that spuriously touchbacked).
            StepId::KickoffScatterRoll =>
                return Box::new(crate::step::bb2016::StepKickoffScatterRoll::new()),
            // bb2016.StepSetup: TurnMode.KICKOFF at the end of the second setup (the mixed
            // StepKickoff relies on it) and the no-players-to-field check.
            StepId::Setup =>
                return Box::new(crate::step::bb2016::step_setup::StepSetup::new()),
            // Java `mixed.kickoff` classes (@RulesCollection BB2016 + BB2020).
            StepId::InitKickoff =>
                return Box::new(crate::step::mixed::kickoff::step_init_kickoff::StepInitKickoff::new()),
            StepId::Kickoff =>
                return Box::new(crate::step::mixed::kickoff::step_kickoff::StepKickoff::new()),
            StepId::KickoffResultRoll =>
                return Box::new(crate::step::bb2016::StepKickoffResultRoll::new()),
            StepId::ApplyKickoffResult =>
                return Box::new(crate::step::bb2016::StepApplyKickoffResult::new(String::new(), String::new())),
            // The bb2016 turn-end unit, routed together: BLITZ_TURN leaves BLITZ mode only on the
            // END_TURN parameter, which reaches it through bb2016 END_FEEDING ->
            // Inducement(END_OF_OWN_TURN) -> bb2016 END_INDUCEMENT -> the EndTurn sequence.
            StepId::EndTurn =>
                return Box::new(crate::step::bb2016::step_end_turn::StepEndTurn::new()),
            StepId::EndBomb =>
                return Box::new(crate::step::bb2016::special::step_end_bomb::StepEndBomb::new()),
            StepId::InitBomb =>
                return Box::new(crate::step::bb2016::special::step_init_bomb::StepInitBomb::new()),
            StepId::Pass =>
                return Box::new(crate::step::bb2016::pass::step_pass::StepPass::new(String::new(), String::new(), String::new())),
            StepId::EndPassing =>
                return Box::new(crate::step::bb2016::pass::step_end_passing::StepEndPassing::new()),
            StepId::BlitzTurn =>
                return Box::new(crate::step::bb2016::step_blitz_turn::StepBlitzTurn::new()),
            StepId::InitFeeding =>
                return Box::new(crate::step::bb2016::step_init_feeding::StepInitFeeding::new()),
            StepId::EndFeeding =>
                return Box::new(crate::step::bb2016::step_end_feeding::StepEndFeeding::new()),
            StepId::InitInducement =>
                return Box::new(crate::step::bb2016::step_init_inducement::StepInitInducement::default()),
            StepId::EndInducement =>
                return Box::new(crate::step::bb2016::step_end_inducement::StepEndInducement::new(false)),
            StepId::CatchScatterThrowIn =>
                return Box::new(crate::step::bb2016::StepCatchScatterThrowIn::new()),
            // BB2016 missed pass: 3× single-square scatter (d8 each) from the pass target, then
            // publish CATCH_SCATTER_THROW_IN_MODE=CATCH_MISSED_PASS so the (bb2016) CatchScatterThrowIn
            // resolves the catch/bounce. The shared bb2025 StepMissedPass publishes NOTHING when the
            // ball lands in-bounds (bb2025 resolves the landing via a different downstream path), so
            // an uncaught missed pass never bounced (amazon seed1 i=201: Java bounces the ball off the
            // empty landing square, Rust left it put → 1 fewer d8 + wrong ball square).
            StepId::MissedPass =>
                return Box::new(crate::step::bb2016::pass::step_missed_pass::StepMissedPass::new()),
            // ── BB2016 pass step-set ─────────────────────────────────────────────────────────────
            // Java's per-ruleset SequenceGenerator factory builds the BB2016 Pass sequence out of
            // `server.step.bb2016.pass.*`; `bb2016::move_::step_end_selecting` already pushes the
            // bb2016 Pass SEQUENCE, but the driver was still instantiating the bb2025 step classes
            // for every StepId in it. The editions differ materially: bb2016 uses the BB2016
            // `PassMechanic` throwing-range table (via `find_passing_distance`) where the bb2025
            // steps use the shared bb2020+ table, so an out-of-range bb2016 throw was executed
            // instead of refused (underworld seed 72 i=74: Java's InitPassing refuses the
            // 13-square throw and the turn ends with zero dice; Rust rolled the accuracy d6 and
            // offered an interception, desyncing the shared stream).
            StepId::InitPassing =>
                return Box::new(crate::step::bb2016::pass::step_init_passing::StepInitPassing::new()),
            // ── BB2016 activation / move / block / foul step-set (approach A: 1:1 bb2016 steps,
            // completed with the AgentPrompt bridge) ─────────────────────────────────────────────
            StepId::InitSelecting =>
                return Box::new(crate::step::bb2016::move_::step_init_selecting::StepInitSelecting::new(String::new())),
            StepId::InitMoving =>
                return Box::new(crate::step::bb2016::move_::step_init_moving::StepInitMoving::new(String::new())),
            StepId::Move =>
                return Box::new(crate::step::bb2016::move_::step_move::StepMove::new()),
            StepId::MoveDodge =>
                return Box::new(crate::step::bb2016::move_::step_move_dodge::StepMoveDodge::new(String::new())),
            StepId::GoForIt =>
                return Box::new(crate::step::bb2016::move_::step_go_for_it::StepGoForIt::new(String::new())),
            StepId::Jump =>
                return Box::new(crate::step::bb2016::move_::step_jump::StepJump::new(String::new())),
            StepId::HypnoticGaze =>
                return Box::new(crate::step::bb2016::move_::step_hypnotic_gaze::StepHypnoticGaze::new(String::new())),
            StepId::EndMoving =>
                return Box::new(crate::step::bb2016::move_::step_end_moving::StepEndMoving::new()),
            StepId::EndSelecting =>
                return Box::new(crate::step::bb2016::move_::step_end_selecting::StepEndSelecting::new()),
            StepId::InitBlocking =>
                return Box::new(crate::step::bb2016::StepInitBlocking::new()),
            StepId::BlockRoll =>
                return Box::new(crate::step::bb2016::block::step_block_roll::StepBlockRoll::new()),
            StepId::BlockChoice =>
                return Box::new(crate::step::bb2016::block::step_block_choice::StepBlockChoice::new()),
            StepId::BlockDodge =>
                return Box::new(crate::step::bb2016::block::step_block_dodge::StepBlockDodge::new()),
            StepId::BothDown =>
                return Box::new(crate::step::bb2016::block::step_both_down::StepBothDown::new()),
            StepId::Followup =>
                return Box::new(crate::step::bb2016::block::step_followup::StepFollowup::new()),
            StepId::Apothecary =>
                return Box::new(crate::step::bb2016::step_apothecary::StepApothecary::new()),
            StepId::EndBlocking =>
                return Box::new(crate::step::bb2016::block::step_end_blocking::StepEndBlocking::new()),
            StepId::Pushback =>
                return Box::new(crate::step::bb2016::StepPushback::new()),
            StepId::Foul =>
                return Box::new(crate::step::bb2016::foul::step_foul::StepFoul::new()),
            StepId::InitFouling =>
                return Box::new(crate::step::bb2016::foul::step_init_fouling::StepInitFouling::new()),
            StepId::EndFouling =>
                return Box::new(crate::step::bb2016::foul::step_end_fouling::StepEndFouling::new()),
            StepId::EjectPlayer =>
                return Box::new(crate::step::bb2016::foul::step_eject_player::StepEjectPlayer::new()),
            StepId::FallDown =>
                return Box::new(crate::step::bb2016::StepFallDown::new()),
            StepId::BlockBallAndChain =>
                return Box::new(crate::step::bb2016::block::step_block_ball_and_chain::StepBlockBallAndChain::new()),
            StepId::Wizard =>
                return Box::new(crate::step::bb2016::step_wizard::StepWizard::new()),
            // BLITZ_TURN is NOT routed to `bb2016::step_blitz_turn` yet: Java's class leaves the
            // BLITZ mode only on END_TURN and relies on bb2016 StepEndFeeding to push the next
            // Select sequence of the blitz turn. END_FEEDING / INIT_FEEDING / END_INDUCEMENT are
            // still served by the bb2025 classes for BB2016, and with them the routed class
            // stalled at every Blitz! kick-off (gate twelve, seeds 4 and 19 of every bb2016
            // cell). One unit with those three rows.
            StepId::BloodLust =>
                return Box::new(crate::step::bb2016::step_blood_lust::StepBloodLust::new(String::new())),
            StepId::StandUp =>
                return Box::new(crate::step::bb2016::step_stand_up::StepStandUp::new(String::new())),
            StepId::PassBlock =>
                return Box::new(crate::step::bb2016::pass::step_pass_block::StepPassBlock::new()),
            StepId::MoveBallAndChain =>
                return Box::new(crate::step::bb2016::move_::step_move_ball_and_chain::StepMoveBallAndChain::new()),
            StepId::Bribes =>
                return Box::new(crate::step::bb2016::foul::step_bribes::StepBribes::new(String::new())),
            StepId::Intercept =>
                return Box::new(crate::step::bb2016::pass::step_intercept::StepIntercept::new(String::new())),
            StepId::SpecialEffect =>
                return Box::new(crate::step::bb2016::step_special_effect::StepSpecialEffect::new(String::new())),
            // Java `mixed.ttm.StepSwoop` (@RulesCollection BB2016 + BB2020).
            StepId::Swoop =>
                return Box::new(crate::step::mixed::ttm::step_swoop::StepSwoop::new(String::new())),
            // Java `mixed.kickoff.StepSwarming` (@RulesCollection BB2016 + BB2020).
            StepId::Swarming =>
                return Box::new(crate::step::mixed::kickoff::step_swarming::StepSwarming::new()),
            // Java `action.block.StepDropFallingPlayers` (@RulesCollection BB2016 + BB2020).
            StepId::DropFallingPlayers =>
                return Box::new(crate::step::action::block::step_drop_falling_players::StepDropFallingPlayers::new()),
            StepId::PickUp =>
                return Box::new(crate::step::bb2016::step_pick_up::StepPickUp::new(String::new())),
            // BB2016 Throw-Team-Mate landing: the bb2016 ThrowTeamMate generator adds RIGHT_STUFF with
            // NO params (matching Java bb2016 ThrowTeamMate.java), and the bb2016 StepRightStuff
            // NEXT_STEPs to the generator's jump→APOTHECARY_THROWN_PLAYER. The shared bb2025
            // StepRightStuff instead GOTOs its (unset) goto-label param → 'goto unknown label ""' →
            // stack drained → game ends abnormally (orc bb2016 seed35 i=249: the Troll throws a Goblin
            // → Rust bailed on the landing, Java continued). Route bb2016 to its own StepRightStuff.
            // BB2016 Hail Mary Pass: the shared table's bb2025 twin resolves an inaccurate HMP
            // with ONE scatter; Java bb2016 (PassBehaviour hook on bb2016 StepHailMaryPass) rolls
            // the d6 and hands the INACCURATE ball to StepMissedPass's 3-scatter (+ bounce) chain
            // (dwarf bb2016 seed 20 i=8: Java d6=4 + four d8s, Rust one d8). Route to the bb2016
            // twin, which was translated 1:1 but never dispatched (dead-twin fault pattern).
            StepId::HailMaryPass =>
                return Box::new(crate::step::bb2016::pass::step_hail_mary_pass::StepHailMaryPass::new()),
            StepId::RightStuff =>
                return Box::new(crate::step::bb2016::ttm::step_right_stuff::StepRightStuff::new()),
            // BB2016 chainsaw block: the shared table's bb2020 twin gates on the UsingChainsaw
            // step parameter, which only bb2020/bb2025 InitBlocking publishes — in a bb2016 game
            // it stays false and the step silently NEXT_STEPs, so the Looney made NORMAL block
            // rolls where Java bb2016 (no usingChainsaw concept: the chainsaw is mandatory when
            // the attacker has blocksLikeChainsaw) rolled the chainsaw attack (goblin bb2016
            // seed 51 i=136: Java rollChainsaw+armour+injury, Rust two block dice). The bb2016
            // twin was translated 1:1 but never dispatched — the dead-twin fault pattern again.
            StepId::BlockChainsaw =>
                return Box::new(crate::step::bb2016::block::step_block_chainsaw::StepBlockChainsaw::new()),
            // BB2016 chainsaw foul: same dead-twin fault as BlockChainsaw above — the mixed
            // twin gates on UsingChainsaw (bb2020/bb2025 concept); Java bb2016 StepFoulChainsaw
            // gates on the blocksLikeChainsaw property alone (the chainsaw foul is mandatory).
            StepId::FoulChainsaw =>
                return Box::new(crate::step::bb2016::foul::step_foul_chainsaw::StepFoulChainsaw::new()),
            // BB2016 Throw-Team-Mate step-set. The bb2016 TTM generator pushes these StepIds; without
            // routing they fall through to the bb2025 TTM impls, whose scatter differs (bb2016 scatters
            // the thrown player 3× d8 via StepInitScatterPlayer/UtilThrowTeamMateSequence; bb2025 uses
            // DispatchScatterPlayer). Route the whole set to bb2016 (edition-gated; bb2025 untouched).
            // Gates renegades/ogre/goblin/underworld bb2016 (all Troll-TTM rosters).
            StepId::ThrowTeamMate =>
                return Box::new(crate::step::bb2016::ttm::step_throw_team_mate::StepThrowTeamMate::new()),
            StepId::InitThrowTeamMate =>
                return Box::new(crate::step::bb2016::ttm::step_init_throw_team_mate::StepInitThrowTeamMate::new()),
            StepId::InitScatterPlayer =>
                return Box::new(crate::step::bb2016::ttm::step_init_scatter_player::StepInitScatterPlayer::new()),
            StepId::EndScatterPlayer =>
                return Box::new(crate::step::bb2016::ttm::step_end_scatter_player::StepEndScatterPlayer::new()),
            StepId::AlwaysHungry =>
                return Box::new(crate::step::bb2016::ttm::step_always_hungry::StepAlwaysHungry::new()),
            StepId::EndThrowTeamMate =>
                return Box::new(crate::step::bb2016::ttm::step_end_throw_team_mate::StepEndThrowTeamMate::new()),
            // BB2016 winnings are ROLLED (2× d6, plus FAME and a +1 for winning/drawing) and
            // reported as `ReportWinningsRoll`; BB2020+/BB2025 winnings are COMPUTED from score and
            // attendance and reported as `ReportWinnings`. Java has three @RulesCollection-annotated
            // StepWinnings classes; the fall-through `use crate::step::bb2025::end::*` at the top of
            // this function handed every edition the BB2025 one, so bb2016 games used BB2025 money
            // maths and `winningsRoll` was absent from the report stream across all 8,700 bb2016
            // games (`winnings` showed 32,997 of 33,000 instead).
            StepId::Winnings =>
                return Box::new(crate::step::bb2016::end::step_winnings::StepWinnings::new()),
            StepId::PlayerLoss =>
                return Box::new(crate::step::bb2016::end::step_player_loss::StepPlayerLoss::new()),
            StepId::Mvp =>
                return Box::new(crate::step::bb2016::end::step_mvp::StepMvp::new()),
            StepId::DropDivingTackler =>
                return Box::new(crate::step::bb2016::step_drop_diving_tackler::StepDropDivingTackler::new()),
            StepId::FoulAppearance =>
                return Box::new(crate::step::bb2016::step_foul_appearance::StepFoulAppearance::new(String::new())),
            StepId::TakeRoot =>
                return Box::new(crate::step::bb2016::step_take_root::StepTakeRoot::new()),
            StepId::InitEndGame =>
                return Box::new(crate::step::bb2016::end::step_init_end_game::StepInitEndGame::new()),
            // §R4.2: Java's COMMON `action.pass.StepHandOver` serves BB2016 and BB2020.
            StepId::HandOver =>
                return Box::new(crate::step::action::pass::step_hand_over::StepHandOver::new()),
            // §Q3.1: Java has a @RulesCollection(BB2016) StepPenaltyShootout (one d6 + re-rolls
            // left per team, repeated until unequal, one ReportPenaltyShootout) next to the mixed
            // one (five rolls each, both coaches confirm). The shared table handed bb2016 the mixed
            // step; it only ran once overtime could end drawn (bb2016 overtime seed 14).
            StepId::PenaltyShootout =>
                return Box::new(crate::step::bb2016::end::step_penalty_shootout::StepPenaltyShootout::new()),
            // BB2016 Shadowing and Tentacles are ESCAPE rolls by the DODGER — 2d6 against
            // `8 + shadowerMA - dodgerMA` / `strength`-based thresholds, re-rolled by the acting
            // player under SHADOWING_ESCAPE / TENTACLES_ESCAPE (`skillbehaviour/bb2016/*`). The
            // shared steps implement the BB2020+ single-die roll made by the shadower/tentacler.
            // Both bb2016 twins were translated and sat dead behind the shared table; it never
            // mattered while both agents declined the PlayerChoice prompt (BACKLOG §K item 5).
            StepId::Shadowing =>
                return Box::new(crate::step::bb2016::step_shadowing::StepShadowing::new()),
            StepId::Tentacles =>
                return Box::new(crate::step::bb2016::move_::step_tentacles::StepTentacles::new(String::new())),
            _ => {}
        }
    }
    make_step(id)
}

// ── DriverStepStack ──────────────────────────────────────────────────────────

/// LIFO stack of `DriverStepEntry`. Top = last element.
pub struct DriverStepStack {
    steps: Vec<DriverStepEntry>,
    /// Edition of the game owning this stack — threaded into `make_step_for` so sequences pushed
    /// at runtime (pregame, kickoff, block, …) build the correct per-ruleset step impls. Defaults
    /// to BB2025; set from `game.rules` at construction.
    rules: Rules,
}

impl DriverStepStack {
    pub fn new() -> Self { DriverStepStack { steps: Vec::new(), rules: Rules::Bb2025 } }
    pub fn new_with_rules(rules: Rules) -> Self { DriverStepStack { steps: Vec::new(), rules } }
    pub fn push(&mut self, entry: DriverStepEntry) { self.steps.push(entry); }
    pub fn push_sequence(&mut self, seq: Vec<SequenceStep>) {
        for s in seq.into_iter().rev() { self.steps.push(seq_step_to_driver_entry(s, self.rules)); }
    }
    pub fn pop(&mut self) -> Option<DriverStepEntry> { self.steps.pop() }
    /// Insert an entry at an absolute stack position (0 = bottom). Used by the driver's
    /// `push_self` handling to slot the current instance BELOW freshly pushed sequences.
    pub fn insert(&mut self, index: usize, entry: DriverStepEntry) { self.steps.insert(index, entry); }
    pub fn peek(&self) -> Option<&DriverStepEntry> { self.steps.last() }
    pub fn len(&self) -> usize { self.steps.len() }
    pub fn is_empty(&self) -> bool { self.steps.is_empty() }

    /// Java: `StepStack.clear()`.
    pub fn clear(&mut self) { self.steps.clear(); }

    /// Java `GameState.cleanupStepStack(pGotoLabel)`: pop until the top step carries the label;
    /// if no step does, push every popped step back (the stack is unchanged).
    pub fn cleanup_step_stack(&mut self, label: &str) {
        if label.is_empty() {
            return;
        }
        match self.steps.iter().rposition(|e| e.label.as_deref() == Some(label)) {
            Some(i) => self.steps.truncate(i + 1),
            None => {}
        }
    }

    pub fn goto_label(&mut self, label: &str) -> Result<(), String> {
        while let Some(top) = self.steps.last() {
            if top.label.as_deref() == Some(label) { return Ok(()); }
            self.steps.pop();
        }
        // Java throws a StepException here. A missing label drains the entire stack, which
        // downstream looks like a silent, premature game end — always say so on stderr.
        eprintln!("FFB DRIVER ERROR: goto unknown label '{label}' — step stack drained, game will end");
        Err(format!("goto unknown label '{label}'"))
    }

    /// Java `StepStack.publishStepParameter`: deliver top-of-stack downward; a step whose
    /// setParameter *consumes* the key (see `Step::consumes_parameter`) stops the delivery —
    /// but only AFTER receiving it. Everything below stays untouched. Note both prior Rust
    /// semantics were wrong: first-accepting-wins starved multi-consumer params like
    /// COORDINATE_TO (MoveBallAndChain AND Move AND GoForIt all read it — StepMove never got
    /// it, so players never moved), while deliver-to-all let one inducement window's
    /// END_INDUCEMENT_PHASE/HOME_TEAM/INDUCEMENT_PHASE publishes clobber the other pending
    /// window's steps (Java's StepEndInducement consumes those keys precisely to prevent that).
    /// `already_consumed` mirrors self-delivery having consumed the parameter (Java delivers
    /// to one more stack step before its post-delivery isConsumed() check breaks the loop).
    pub fn publish(&mut self, param: &StepParameter, already_consumed: bool, game: &mut Game) {
        let mut consumed = already_consumed;
        for entry in self.steps.iter_mut().rev() {
            entry.step.set_parameter(param);
            entry.step.set_parameter_in_game(param, game);
            consumed = consumed || entry.step.consumes_parameter(param);
            if consumed { return; }
        }
    }

    /// Java object identity for `InjuryResult`: a published INJURY_RESULT is ONE object that
    /// every receiving step holds by reference, so what one step does to it (passedRegeneration,
    /// the report flags, the apothecary status) is what the next holder sees. Rust delivers a
    /// clone to each step; this writes the running step's copy back into every stack step that
    /// holds the same result (same `uid`). Thrown rock inside an inducement window: the rock's
    /// own DEFENDER StepApothecary and the window's DEFENDER StepApothecary both receive it;
    /// without this the second one saw a fresh pre-regeneration copy and reported the injury
    /// twice more (§Q2.8).
    /// A step holding a LIST of results (bb2020/bb2025 StepApothecaryMultiple) is reached through
    /// `held_injury_results_mut`: a multi-block lash-out's result is held by StepApothecary
    /// (ANIMAL_SAVAGERY) and by the acting team's StepApothecaryMultiple; once the first reports
    /// it, Java's `alreadyReported` stops the second (renegades_37730 bb2020 seed 1321422 i=67).
    pub fn sync_injury_result(&mut self, ir: &crate::injury::InjuryResult) {
        for entry in self.steps.iter_mut() {
            for held in entry.step.held_injury_results_mut() {
                if held.uid == ir.uid { *held = ir.clone(); }
            }
        }
    }
}

impl Default for DriverStepStack {
    fn default() -> Self { Self::new() }
}

// ── DriverGameState ───────────────────────────────────────────────────────────

thread_local! {
    /// FINISH_BACKLOG R1.1b: how many times each StepId ran on this thread since the last
    /// `take_step_counts` (a census counter; read by the parity harness after each game).
    static STEP_COUNTS: std::cell::RefCell<std::collections::HashMap<String, u32>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The StepId run counts of this thread since the last call, and reset.
pub fn take_step_counts() -> std::collections::HashMap<String, u32> {
    STEP_COUNTS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// Replacement for `GameState` using `Box<dyn Step>` instead of `StepKind`.
/// Same external API as the engine.rs `GameState` so callers only need to swap the type.
pub struct DriverGameState {
    pub game: Game,
    pub rng: GameRng,
    stack: DriverStepStack,
    current: Option<DriverStepEntry>,
    forwarded: Option<Action>,
    pub(crate) pending_prompt: Option<AgentPrompt>,
    rng_step_seq: u32,
    /// How many entries of `game.report_list` have already been turned into coverage
    /// `GameEvent`s by `drain_report_events`. See that method for why this exists.
    reports_evented: usize,
    /// True exactly when the most recently dispatched outcome was
    /// `StepAction::Continue` — i.e. the step is waiting for an external
    /// command (whether or not that wait is surfaced as an `AgentPrompt`).
    /// `StepAction::Repeat` intentionally leaves this false: unlike
    /// `Continue`, `Repeat` means "call `start()` again immediately" (see
    /// CLAUDE.md's "Loop pattern"). Without this flag, a step that legitimately
    /// returns `Continue` with no prompt (e.g. `StepInitStartGame` waiting on
    /// two separate `CLIENT_START_GAME` network commands, which has no
    /// client-side dialog) would be busy-looped on `start()` forever by
    /// `drive()`, since the loop used to treat "no prompt" as "not actually
    /// waiting".
    waiting_for_command: bool,
    pub events: Vec<GameEvent>,
    initial_hash: String,
    /// Server only (BACKLOG §P): Java's `GameState.executeStep` calls
    /// `UtilServerGame.syncGameModel(fCurrentStep)` after EVERY step, so a client renders each
    /// report against the game as it was when that step finished (`BlockChoiceMessage` reads the
    /// acting player, which a later `EndPlayerAction` clears). While `Some`, the driver keeps a
    /// copy of the game, with the report count, after each step that added reports; the server
    /// sends one model sync per copy. `None` (the default) costs nothing.
    report_snapshots: Option<(usize, Vec<(Game, usize)>)>,
    /// `DebugLog.logCurrentStep` lines while collecting (`begin_step_log`); None = off.
    step_log: Option<Vec<(i32, String)>>,
}

impl DriverGameState {
    pub fn from_game(game: Game, seed: u64) -> Self {
        let rules = game.rules;
        let mut game = game;
        // Mirror `ParityRunner.seedCollectionsShuffleRng`: Java's one-arg
        // `Collections.shuffle(list)` draws from a shared `Random` inside `java.util.Collections`,
        // a SECOND stream alongside the DiceRoller. The harness seeds Java's field per game with
        // this exact expression, so seeding ours identically makes both engines draw the same
        // permutations (prayer selection, per-player picks). Keep the constant in sync with
        // ParityRunner.
        game.collections_rng = ffb_model::model::game::CollectionsRng::new(
            ffb_model::util::java_random::JavaRandom::new((seed as i64) ^ 0x5EED_C011_3C71_04));
        DriverGameState {
            game, rng: GameRng::new(seed), stack: DriverStepStack::new_with_rules(rules),
            current: None, forwarded: None, pending_prompt: None, rng_step_seq: 0,
            reports_evented: 0,
            waiting_for_command: false, events: Vec::new(),
            initial_hash: String::new(),
            report_snapshots: None,
            step_log: None,
        }
    }

    /// Start collecting Java's `DebugLog.logCurrentStep` lines ("Current Step is <STEP_ID>",
    /// GameState.startNextStep :256 / :265): one per step the driver pops and starts. The server
    /// drains them into its DebugLog (`take_step_log`); diagnostics only, off unless asked for.
    pub fn begin_step_log(&mut self) {
        if self.step_log.is_none() {
            self.step_log = Some(Vec::new());
        }
        // The lines steps write themselves (`Game::debug_log`) are collected too.
        if self.game.debug_lines.is_none() {
            self.game.debug_lines = Some(Vec::new());
        }
    }

    /// Stop collecting and hand over the lines, each with its DebugLog level.
    pub fn take_step_log(&mut self) -> Vec<(i32, String)> {
        self.collect_step_lines();
        self.game.debug_lines = None;
        self.step_log.take().unwrap_or_default()
    }

    /// Moves what the last step wrote with `Game::debug_log` into the step log, after its
    /// "Current Step is .." line, as Java writes both to the same log in that order.
    fn collect_step_lines(&mut self) {
        if let (Some(log), Some(lines)) = (&mut self.step_log, &mut self.game.debug_lines) {
            log.append(lines);
        }
    }

    /// Start recording a game copy after each step that adds reports (see `report_snapshots`).
    pub fn begin_report_snapshots(&mut self) {
        self.report_snapshots = Some((self.game.report_list.get_reports().len(), Vec::new()));
    }

    /// Stop recording and hand over the copies: `(game after the step, reports so far)`.
    pub fn take_report_snapshots(&mut self) -> Vec<(Game, usize)> {
        self.report_snapshots.take().map(|(_, v)| v).unwrap_or_default()
    }

    fn snapshot_reports(&mut self) {
        if let Some((last, v)) = &mut self.report_snapshots {
            let n = self.game.report_list.get_reports().len();
            // Java `syncGameModel(step)` also syncs a step whose only news is its sound or
            // animation.
            if n > *last || self.game.step_sound.is_some() || self.game.step_animation.is_some() {
                *last = n;
                v.push((self.game.clone(), n));
            }
        }
        // Java `pStep.getResult().reset()` after that sync: sound and animation belonged to that
        // one step.
        self.game.step_sound = None;
        self.game.step_animation = None;
    }

    pub fn new(home: Team, away: Team, rules: Rules, seed: u64) -> Self {
        Self::new_with_options(home, away, rules, seed, &[])
    }

    /// As `new_with_options`, but pushes the **edition-aware** generator start-game
    /// sequence (`generator::{bb2016,bb2020,bb2025}::start_game::StartGame::build_sequence()`
    /// — `InitStartGame` → `Spectators`/`Weather` → `PettyCash` → `BuyInducements`/
    /// `BuyCards`+`BuyInducements`/`BuyCardsAndInducements`, which then dynamically push
    /// their own Kickoff/CoinChoice sequence) instead of `sequences::start_game_sequence()`'s
    /// flattened, PettyCash/BuyInducements-skipping pregame (`InitStartGame` → `Spectators`
    /// → `Weather` → `CoinChoice` → `ReceiveChoice` → `InitKickoff` → ... directly).
    ///
    /// This is the PARITY constructor (BACKLOG §I.9, 2026-11-12): Java's headless game runs the
    /// real edition pregame, so the parity harness does too. Petty cash and the purchase phase
    /// consume no dice when nothing is bought (both harnesses decline every purchase), and the
    /// BB2020/BB2025 buy step pushes the same certified opening kickoff the flattened sequence
    /// ran (`sequences::opening_kickoff_sequence_for`), so the step stream is unchanged while the
    /// report stream gains Java's `pettyCash` / `cardsBought` / `*InducementsBought` /
    /// `freePettyCash` reports. `new`/`new_with_options` keep the flattened sequence for the
    /// remaining non-parity callers.
    /// Java `UtilServerStartGame.startGame` (fresh game) on a server `Game` whose teams were
    /// attached at join (`GameCache.addTeamToGame` already boxed the players): push the
    /// edition's `StartGame` sequence and `startNextStep()`. Unlike `new_full_pregame` no
    /// CLIENT_START_GAME is synthesized -- the connected clients send their own.
    pub fn start_joined_game(game: Game, seed: u64) -> Self {
        Self::start_joined_game_with_source(game, seed, None)
    }

    /// As `start_joined_game`, with the dice from `source` when given (Java: the server's
    /// `DiceRoller` reads `getServer().getFortuna()`), from the first pregame die on.
    pub fn start_joined_game_with_source(
        game: Game,
        seed: u64,
        source: Option<Box<dyn ffb_model::util::rng::DieSource>>,
    ) -> Self {
        Self::start_joined_game_with_test_rolls(game, seed, source, &[])
    }

    /// As `start_joined_game_with_source`, with the test rolls queued before the start (Java's
    /// GameState keeps one DiceRoller from creation on, so `/roll` before the start carries in).
    pub fn start_joined_game_with_test_rolls(
        game: Game,
        seed: u64,
        source: Option<Box<dyn ffb_model::util::rng::DieSource>>,
        test_rolls: &[(String, Vec<i32>)],
    ) -> Self {
        let rules = game.rules;
        let mut gs = DriverGameState::from_game(game, seed);
        if let Some(source) = source {
            gs.rng.set_source(source);
        }
        for (category, rolls) in test_rolls {
            rolls.iter().for_each(|roll| gs.rng.add_test_roll(category, *roll));
        }
        gs.initial_hash = state_hash(&gs.game);
        let seq = match rules {
            Rules::Bb2016 => crate::step::generator::bb2016::start_game::StartGame::build_sequence(),
            Rules::Bb2020 => crate::step::generator::bb2020::start_game::StartGame::build_sequence(),
            Rules::Bb2025 | Rules::Common => crate::step::generator::bb2025::start_game::StartGame::build_sequence(),
        };
        gs.stack.push_sequence(seq);
        gs.run_until_prompt();
        gs
    }

    pub fn new_full_pregame(home: Team, away: Team, rules: Rules, seed: u64, options: &[(&str, &str)]) -> Self {
        Self::new_full_pregame_prepared(home, away, rules, seed, options, |_| {})
    }

    /// As `new_full_pregame`, with `prepare` applied to the game after the teams join and before
    /// the start sequence is pushed -- where the parity harness's `HeadlessGameSetup.create` adds
    /// its test fixtures (R3.5d: the `FFB_CARDS` hand).
    pub fn new_full_pregame_prepared(home: Team, away: Team, rules: Rules, seed: u64, options: &[(&str, &str)],
                                     prepare: impl FnOnce(&mut Game)) -> Self {
        let mut game = Game::new(home, away, rules);
        for (key, value) in options { game.options.set(*key, *value); }
        // Java: GameCache.addTeamToGame boxes every player (RESERVE + a dugout coordinate) at
        // team-join, before the game starts. The headless parity harness does this via
        // HeadlessGameSetup.addTeamToGame; this synchronous constructor has no join handler, so
        // replicate it. Un-fielded reserves must occupy the reserve column so the Ball & Chain
        // walk-continuation's crowd-push box row matches Java (the state hash is blind to nr>11).
        ffb_model::util::util_box::UtilBox::box_all_players_at_game_start(&mut game);
        prepare(&mut game);
        let mut gs = DriverGameState::from_game(game, seed);
        gs.initial_hash = state_hash(&gs.game);
        let seq = match rules {
            Rules::Bb2016 => crate::step::generator::bb2016::start_game::StartGame::build_sequence(),
            Rules::Bb2020 => crate::step::generator::bb2020::start_game::StartGame::build_sequence(),
            Rules::Bb2025 | Rules::Common => crate::step::generator::bb2025::start_game::StartGame::build_sequence(),
        };
        gs.stack.push_sequence(seq);
        gs.run_until_prompt();
        // Same rationale as `new_with_options`: synthesize both CLIENT_START_GAME sends so
        // construction doesn't stall on the InitStartGame handshake.
        gs.apply_action(Action::StartGame { home: true });
        gs.apply_action(Action::StartGame { home: false });
        gs
    }

    /// As `new`, but applies `options` (game-option id → value string, e.g.
    /// `[("inducements", "true")]`) to the freshly-built `Game` before driving the
    /// pregame — `Game::new` starts every option unset/disabled (mirrors Java's
    /// per-ruleset option config, which this synchronous single-process constructor
    /// has no ruleset-loader hook to apply), so callers that need a specific option
    /// enabled from the very first step (e.g. `INDUCEMENTS`, so `StepBuyInducements`
    /// actually fires) must set it before the pregame sequence runs, not after.
    pub fn new_with_options(home: Team, away: Team, rules: Rules, seed: u64, options: &[(&str, &str)]) -> Self {
        use crate::step::sequences::start_game_sequence_for;
        let mut game = Game::new(home, away, rules);
        for (key, value) in options { game.options.set(*key, *value); }
        // Java: GameCache.addTeamToGame boxes every player (RESERVE + a dugout coordinate) at
        // team-join, before the game starts. The headless parity harness does this via
        // HeadlessGameSetup.addTeamToGame; this synchronous constructor has no join handler, so
        // replicate it. Un-fielded reserves must occupy the reserve column so the Ball & Chain
        // walk-continuation's crowd-push box row matches Java (the state hash is blind to nr>11).
        ffb_model::util::util_box::UtilBox::box_all_players_at_game_start(&mut game);
        let mut gs = DriverGameState::from_game(game, seed);
        gs.initial_hash = state_hash(&gs.game);
        // Java StepBuyInducements.leaveStep grants the special-rule / skill inducements
        // (Bribery and Corruption → REROLL_ARGUE, Bugman's XXXXXX → REROLL_ONES_ON_KOS) as a
        // dice-free consequence of the drafted rosters. The parity `start_game_sequence()`
        // omits the petty-cash/shopping steps, so apply that grant directly here — matching
        // Java's headless start flow, which DOES run BuyInducements (dwarf Bribery and
        // Corruption argue re-roll). Done before the start sequence runs so the inducement is
        // present for the whole game, exactly as in Java.
        crate::step::bb2025::start::step_buy_inducements::grant_special_rule_inducements(&mut gs.game);
        let mut start_seq = start_game_sequence_for(rules);
        crate::step::sequences::apply_ask_for_kick_after_roll(&mut start_seq, &gs.game);
        crate::step::sequences::apply_dwarfen_wisdom(&mut start_seq, &gs.game);
        gs.stack.push_sequence(start_seq);
        gs.run_until_prompt();
        // `start_game_sequence()` begins with `StepInitStartGame`, which (matching Java's
        // `StepInitStartGame`) only proceeds once BOTH coaches have sent `CLIENT_START_GAME`
        // (`fStartedHome && fStartedAway`), and waits (`Continue`, no dialog/prompt — this isn't
        // a UI choice, just two independent network commands) until then. This constructor is a
        // synchronous, single-process entry point that is only ever called once both `home` and
        // `away` teams are already fully formed (its own doc: "Initialize the engine once both
        // teams are present" — see `ffb-server::game_state::GameState::start_game`), so both
        // coaches being "ready" is already an established precondition here — there is no
        // earlier async join/team-load handshake modeled at this layer for a real per-client
        // signal to arrive later. Synthesize both `CLIENT_START_GAME` commands immediately so
        // construction doesn't stall waiting for network events this driver never delivers.
        gs.apply_action(Action::StartGame { home: true });
        gs.apply_action(Action::StartGame { home: false });
        gs
    }

    pub fn initial_state_hash(&self) -> &str { &self.initial_hash }
    pub fn current_prompt(&self) -> Option<&AgentPrompt> { self.pending_prompt.as_ref() }
    /// Java: `GameState.getCurrentStep().getId()` -- the step a client command is handed to.
    pub fn current_step_id(&self) -> Option<StepId> { self.current.as_ref().map(|e| e.step.id()) }
    pub fn take_events(&mut self) -> Vec<GameEvent> { std::mem::take(&mut self.events) }
    pub fn active_side(&self) -> TeamSide {
        if self.game.home_playing { TeamSide::Home } else { TeamSide::Away }
    }
    pub fn is_finished(&self) -> bool { self.game.is_finished() }
    pub fn rng_call_count(&self) -> u64 { self.rng.call_count }
    pub fn state_hash_str(&self) -> String { state_hash(&self.game) }

    /// FINISH_BACKLOG R2.3: the current step, then the step stack top first, as `id:label` entries,
    /// both lowercased without `_` (Java `INIT_SELECTING` / Rust `InitSelecting` read
    /// `initselecting`; Java label `endSelecting` / Rust `END_SELECTING` read `endselecting`), label
    /// `-` when none, `;`-joined. Byte-identical with `ParityRunner.stepStackDigest`.
    /// Java `GameState.toJsonValue(false, 0)` (:473-511), as far as R5.4 has ported it: the step
    /// stack (top first: `StepStack.push` inserts at index 0, :36, and `toJsonValue` walks
    /// `fStack` in order; the Rust vector keeps the top last), the current step and the game.
    /// Pass, blitz-turn and prayer state, active effects and the rest follow (R5.4d).
    pub fn to_json_value(&self) -> serde_json::Value {
        let rules = self.game.rules;
        let mut steps: Vec<serde_json::Value> = self.stack.steps.iter().rev().map(|e| e.to_json_value(rules, false)).collect();
        // A waiting step that Java also pushed on the stack (`self_on_stack`): the same instance
        // is the stack top, so it serialises exactly as the current step.
        if let Some(current) = self.current.as_ref().filter(|c| c.self_on_stack) {
            steps.insert(0, current.to_json_value(rules, true));
        }
        let mut obj = serde_json::Map::new();
        obj.insert("stepStack".into(), serde_json::json!({ "steps": steps }));
        if let Some(current) = &self.current {
            obj.insert("currentStep".into(), current.to_json_value(rules, true));
        }
        obj.insert("game".into(), self.game.to_json_value().unwrap_or_else(|e| serde_json::json!({ "error": e })));
        self.write_state_json(&mut obj);
        serde_json::Value::Object(obj)
    }

    /// FAST_CORE_SPEC §F (read-only accessor for `ffb-fast-bridge`): the step part of
    /// [`Self::to_json_value`] without the game: the current step, then the stack top first, each
    /// as `DriverStepEntry::to_json_value` writes it, and whether the current step is also the
    /// stack top (`self_on_stack`).
    pub fn step_stack_json(&self) -> (Option<serde_json::Value>, Vec<serde_json::Value>, bool) {
        let rules = self.game.rules;
        let current = self.current.as_ref().map(|c| c.to_json_value(rules, true));
        let steps = self.stack.steps.iter().rev().map(|e| e.to_json_value(rules, false)).collect();
        let self_on_stack = self.current.as_ref().is_some_and(|c| c.self_on_stack);
        (current, steps, self_on_stack)
    }

    /// FAST_CORE_SPEC §F (read-only accessor for `ffb-fast-bridge`, m34): what each step holds
    /// outside its JSON (`Step::unsaved_json`), in the order of [`Self::step_stack_json`]: the
    /// current step, then the stack top first. Read only; nothing of the game changes.
    pub fn step_stack_unsaved_json(&self) -> (Option<serde_json::Map<String, serde_json::Value>>, Vec<serde_json::Map<String, serde_json::Value>>) {
        let one = |e: &DriverStepEntry| {
            let mut obj = serde_json::Map::new();
            e.step.unsaved_json(&mut obj);
            obj
        };
        let current = self.current.as_ref().map(one);
        let steps = self.stack.steps.iter().rev().map(one).collect();
        (current, steps)
    }

    /// FINISH_BACKLOG R5.4e: save this game state as Java's JSON (`to_json_value`) and load it
    /// back in place (Java `GameState.initFrom` :515-575): the Game from its JSON
    /// (`Game::from_java_json`), the GameState keys, the step stack and the current step from
    /// their JSON. What Java does not save either stays: the dice roller (`rng`), the shuffle
    /// stream, the report list (already sent), the open prompt (Java re-sends the dialog from the
    /// game's dialog parameter). A state the JSON does not carry is lost, which is the point:
    /// the runner's `FFB_RESUME_CHECK` reloads at every decision and the game must still match
    /// Java.
    pub fn reload_from_json(&mut self) -> Result<(), String> {
        let json = self.to_json_value();
        let rules = self.game.rules;
        let mut game = Game::from_java_json(&json["game"])?;
        // Not game state in Java either (static shuffle Random, sent reports, transient fields).
        game.collections_rng = std::mem::take(&mut self.game.collections_rng);
        game.report_list = std::mem::take(&mut self.game.report_list);
        game.command_re_roll_source = self.game.command_re_roll_source.take();
        // ActingPlayer fields Java's `toJsonValue` (:521-549) does not write either (strength,
        // dodging, hasJumped, wasProne, forgone, jumping), and the Rust-only bridge fields for
        // facts Java takes from its step order (took_square, blood_lust_discards_move_stack):
        // carried across, as the dice roller is. `move_after_foul` is set and consumed inside one
        // apply, so it is never set here.
        let (old, new) = (&self.game.acting_player, &mut game.acting_player);
        new.strength = old.strength;
        new.dodging = old.dodging;
        new.has_jumped = old.has_jumped;
        new.was_prone = old.was_prone;
        new.forgone = old.forgone;
        new.jumping = old.jumping;
        new.took_square = old.took_square;
        new.blood_lust_discards_move_stack = old.blood_lust_discards_move_stack;
        new.move_stack_at_selection = old.move_stack_at_selection;
        // Java keeps one RosterPlayer.fSkills list; a JSON-loaded Rust player holds it all as
        // `extra_skills`, while an engine-built one splits off the position's `starting_skills`
        // (read e.g. by the marker generator, Java getPosition().getSkills()). Where the loaded
        // list is exactly what the live split writes, keep the live split.
        for (old_team, new_team) in [(&self.game.team_home, &mut game.team_home), (&self.game.team_away, &mut game.team_away)] {
            for p in new_team.players.iter_mut() {
                let Some(o) = old_team.player(&p.id) else { continue };
                let mut written: Vec<_> = o.extra_skills.iter().map(|s| s.skill_id).collect();
                written.extend(o.starting_skills.iter().map(|s| s.skill_id).filter(|id| !o.extra_skills.iter().any(|e| e.skill_id == *id)));
                let loaded: Vec<_> = p.extra_skills.iter().map(|s| s.skill_id).collect();
                if p.starting_skills.is_empty() && written == loaded {
                    p.starting_skills = o.starting_skills.clone();
                    p.extra_skills = o.extra_skills.clone();
                }
            }
        }
        Self::read_state_json(&mut game, &json);
        let (mut stack, mut current) = Self::read_steps_json(rules, &json)?;
        // What Java's step JSON does not carry either (Step::unsaved_json), step by step.
        // InjuryContext.fSufferedInjury is not in Java's JSON either (InjuryContext :339-384).
        let carry = |old: &mut DriverStepEntry, new: &mut DriverStepEntry| {
            let mut obj = serde_json::Map::new();
            old.step.unsaved_json(&mut obj);
            if !obj.is_empty() { new.step.init_unsaved_json(&obj); }
            if let (Some(o), Some(n)) = (old.step.shared_injury_result_mut(), new.step.shared_injury_result_mut()) {
                n.injury_context.suffered_injury = o.injury_context.suffered_injury;
                if let (Some(om), Some(nm)) = (o.injury_context.modified_injury_context.as_ref(),
                                               n.injury_context.modified_injury_context.as_mut()) {
                    nm.suffered_injury = om.suffered_injury;
                }
            }
        };
        for (old, new) in self.stack.steps.iter_mut().zip(stack.steps.iter_mut()) {
            carry(old, new);
        }
        if let (Some(old), Some(new)) = (self.current.as_mut(), current.as_mut()) {
            carry(old, new);
        }
        self.game = game;
        self.stack = stack;
        self.current = current;
        Ok(())
    }

    /// Java `GameState.initFrom` (:515-575) on a fresh GameState (R5.4f, the DB load and the
    /// backup load): the Game, the GameState keys, the step stack and the current step from
    /// Java's JSON; the dice from `seed`. No prompt is open: Java re-sends the game state with its
    /// dialog parameter when a coach rejoins, and the current step takes the answer.
    pub fn from_json(json: &serde_json::Value, seed: u64) -> Result<Self, String> {
        let mut game = Game::from_java_json(&json["game"])?;
        let rules = game.rules;
        Self::read_state_json(&mut game, json);
        let (stack, current) = Self::read_steps_json(rules, json)?;
        let mut gs = DriverGameState::from_game(game, seed);
        gs.waiting_for_command = current.is_some();
        gs.stack = stack;
        gs.current = current;
        Ok(gs)
    }

    /// Java `StepStack.initFrom` (top first in `steps`) and `stepFactory.forJsonValue` for the
    /// current step.
    fn read_steps_json(rules: Rules, json: &serde_json::Value) -> Result<(DriverStepStack, Option<DriverStepEntry>), String> {
        let mut steps = json["stepStack"]["steps"].as_array().cloned().unwrap_or_default();
        let mut current = match json.get("currentStep") {
            Some(step) if !step.is_null() => Some(DriverStepEntry::from_json(rules, step)?),
            _ => None,
        };
        // The Swarming wait (`self_on_stack`): Java wrote the current step a second time as the
        // stack top. Java's initFrom makes it a second instance, which `leave()` pops unseen
        // (StepSwarming.java:196); here it is the flag again.
        if let Some(c) = current.as_mut() {
            if c.step.id() == StepId::Swarming && steps.first() == json.get("currentStep") {
                steps.remove(0);
                c.self_on_stack = true;
            }
        }
        let mut stack = DriverStepStack::new_with_rules(rules);
        for step in steps.iter().rev() {
            stack.push(DriverStepEntry::from_json(rules, step)?);
        }
        Ok((stack, current))
    }

    /// The inverse of `write_state_json` (Java `GameState.initFrom` :515-575, R5.4e).
    fn read_state_json(game: &mut Game, json: &serde_json::Value) {
        let get_str = |v: &serde_json::Value| v.as_str().map(str::to_string);
        if let Some(status) = json["gameStatus"].as_str().and_then(ffb_model::enums::GameStatus::from_name) {
            game.status = status;
        }
        game.kicking_swarmers = json["swarmingPlayerActual"].as_i64().unwrap_or(0) as i32;
        // Head GameState.initFrom :464-467 (§U1.5 DODGE_BLOCK_SETTING).
        let read_settings = |v: &serde_json::Value| -> std::collections::BTreeMap<String, String> {
            v.as_object().map(|o| o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()).unwrap_or_default()
        };
        game.gameplay_settings_home = read_settings(&json["gameplaySettingsHome"]);
        game.gameplay_settings_away = read_settings(&json["gameplaySettingsAway"]);
        let pass = &json["passState"];
        // Java PassState.initFrom (:164-184).
        game.pass_catcher_id = get_str(&pass["catcherId"]);
        game.pass_result = get_str(&pass["passResult"]);
        game.pass_skill_used = pass["passSkillUsed"].as_bool().unwrap_or(false);
        game.pass_thrower_coordinate = pass.get("fieldCoordinateThrower").and_then(|c| {
            Some(ffb_model::types::FieldCoordinate::new(c.get("x")?.as_i64()? as i32, c.get("y")?.as_i64()? as i32))
        });
        game.pass_interceptor_id = get_str(&pass["interceptorId"]);
        game.interceptor_chosen = pass["interceptorChosen"].as_bool().unwrap_or(false);
        game.pass_deflection_successful = pass["interceptionSuccessfull"].as_bool().unwrap_or(false);
        game.original_bombardier = get_str(&pass["originalBomber"]);
        game.pass_old_turn_mode = pass["oldTurnMode"].as_str().and_then(ffb_model::enums::TurnMode::for_name_loaded);
        game.using_blast_it = pass["usingBlastIt"].as_bool();
        game.throw_two_bombs = pass["throwTwoBombs"].as_bool();
        game.allow_move_after_bomb = pass["allowMoveAfterBomb"].as_bool().unwrap_or(false);
        game.blitz_turn_state = json.get("blitzTurnState").filter(|v| !v.is_null()).map(|b| {
            let mut s = ffb_model::model::blitz_turn_state::BlitzTurnState::new(
                b["nrOfPlayersAllowed"].as_i64().unwrap_or(0) as i32, b["number"].as_i64().unwrap_or(0) as i32);
            s.amount = b["nrOfPlayers"].as_i64().unwrap_or(0) as i32;
            s.acting_player_was_changed = b["actingPlayerWasChanged"].as_bool().unwrap_or(false);
            s
        });
        game.prayer_state = ffb_model::model::prayer_state::PrayerState::from_json(&json["prayerState"]);
        let effects = &json["activeEffects"];
        game.old_weather = effects["weather"].as_str().and_then(ffb_model::enums::Weather::from_name);
        game.skip_restore_weather = effects["skipRestoreWeather"].as_bool().unwrap_or(false);
        let assists: Vec<String> = effects["teamIdsAdditionalAssist"].as_array()
            .map(|a| a.iter().filter_map(get_str).collect()).unwrap_or_default();
        game.home_additional_assists = assists.iter().filter(|t| **t == game.team_home.id).count() as i32;
        game.away_additional_assists = assists.iter().filter(|t| **t == game.team_away.id).count() as i32;
        game.stalling = effects["stalling"].as_bool().unwrap_or(false);
        game.active_shadowers = effects["playerIds"].as_array()
            .map(|a| a.iter().filter_map(get_str).collect()).unwrap_or_default();
        // ActiveEffects.initFrom :103-105: LEADERS, the registered leaders (GameState.hasLeader).
        game.active_leaders.clear();
        for id in effects["leaders"].as_array().map(|a| a.iter().filter_map(get_str).collect::<Vec<String>>())
            .unwrap_or_default() {
            game.add_leader(&id);
        }
    }

    /// The rest of Java `GameState.toJsonValue` (:475, :496-510): GAME_STATUS, PLAYER_IDS (the
    /// zapped players), SWARMING_PLAYER_ACTUAL, PASS_STATE, BLITZ_TURN_STATE when set,
    /// PRAYER_STATE, ACTIVE_EFFECTS. Rust keeps these on the Game.
    ///
    /// PassState (Java `PassState.toJsonValue` :144-161): Rust carries catcherId, interceptorId,
    /// interceptorChosen, the pass result, passSkillUsed, the deflection and the original
    /// bombardier as step parameters inside the pass sequence, not on a shared object, so they are
    /// written as Java's fresh values (null / false); the Game fields it does keep are written
    /// (oldTurnMode, usingBlastIt, throwTwoBombs, allowMoveAfterBomb). R5.4d gap: a Java
    /// PassState keeps the last pass's catcher / interceptor / result until the next StepPass.
    fn write_state_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        let g = &self.game;
        obj.insert("gameStatus".into(), g.status.name().into());
        let zapped: Vec<String> = g.zapped_players.iter().map(|z| z.original_player.id.clone()).collect();
        obj.insert("playerIds".into(), zapped.into());
        obj.insert("swarmingPlayerActual".into(), g.kicking_swarmers.into());
        // Head GameState.toJsonValue :403-404 (§U1.5 DODGE_BLOCK_SETTING), in data of a revision
        // that has it only.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING)
        {
            let to_json = |m: &std::collections::BTreeMap<String, String>| -> Value {
                Value::Object(m.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect())
            };
            obj.insert("gameplaySettingsHome".into(), to_json(&g.gameplay_settings_home));
            obj.insert("gameplaySettingsAway".into(), to_json(&g.gameplay_settings_away));
        }
        // Java PassState.toJsonValue (:144-161), R5.4d2: the game's pass state.
        let mut pass = serde_json::Map::new();
        pass.insert("catcherId".into(), g.pass_catcher_id.as_deref().into());
        pass.insert("passResult".into(), g.pass_result.as_deref().into());
        pass.insert("passSkillUsed".into(), g.pass_skill_used.into());
        // FIELD_COORDINATE_THROWER is a JsonObjectOption holding FieldCoordinate.toJsonValue()
        // (FieldCoordinate.java:271): the {"x", "y"} object, not the coordinate array.
        if let Some(c) = g.pass_thrower_coordinate {
            pass.insert("fieldCoordinateThrower".into(), serde_json::json!({ "x": c.x, "y": c.y }));
        }
        pass.insert("interceptorId".into(), g.pass_interceptor_id.as_deref().into());
        pass.insert("interceptorChosen".into(), g.interceptor_chosen.into());
        pass.insert("oldTurnMode".into(), g.pass_old_turn_mode.map(|m| m.name()).into());
        // Java writes deflectionSuccessful under INTERCEPTION_SUCCESSFUL (:155).
        pass.insert("interceptionSuccessfull".into(), g.pass_deflection_successful.into());
        pass.insert("originalBomber".into(), g.original_bombardier.as_deref().into());
        if let Some(v) = g.using_blast_it {
            pass.insert("usingBlastIt".into(), v.into());
        }
        if let Some(v) = g.throw_two_bombs {
            pass.insert("throwTwoBombs".into(), v.into());
        }
        pass.insert("allowMoveAfterBomb".into(), g.allow_move_after_bomb.into());
        obj.insert("passState".into(), Value::Object(pass));
        if let Some(b) = &g.blitz_turn_state {
            obj.insert("blitzTurnState".into(), b.to_json_value());
        }
        obj.insert("prayerState".into(), g.prayer_state.to_json_value());
        // Java ActiveEffects.toJsonValue (:111-120). Rust counts the Cheering Fans assists per
        // team; Java keeps one team id per assist (home first here). Leaders: Java's HashSet,
        // here sorted.
        let mut assists: Vec<String> = Vec::new();
        for _ in 0..g.home_additional_assists { assists.push(g.team_home.id.clone()); }
        for _ in 0..g.away_additional_assists { assists.push(g.team_away.id.clone()); }
        obj.insert("activeEffects".into(), serde_json::json!({
            "weather": g.old_weather.map(|w| w.name()),
            "skipRestoreWeather": g.skip_restore_weather,
            "teamIdsAdditionalAssist": assists,
            "stalling": g.stalling,
            "playerIds": g.active_shadowers,
            "leaders": g.active_leaders,
        }));
    }

    pub fn step_stack_digest(&self) -> String {
        let norm = |s: &str| s.replace('_', "").to_lowercase();
        // Java prints the IStepLabel value (`getLabel()`): RETRY_DODGE is "dodgeAgain" there.
        // ParityRunner.stepStackDigest prints `getId().name()`, the Java constant: MULTI_BLOCK_FORK
        // for Rust's MultipleBlockFork, whose Debug name read "multipleblockfork" (R9.1 bc s1207358).
        let entry = |e: &DriverStepEntry| format!("{}:{}",
            norm(&crate::factory::step_id_factory::StepIdFactory::java_constant(e.step.id())),
            e.label.as_deref().map(|l| norm(&crate::step::generator::sequence::labels::to_java(l)))
                .unwrap_or_else(|| "-".to_string()));
        let mut s = self.current.as_ref().map(entry).unwrap_or_else(|| "-".to_string());
        // Java's stack top is the current step itself while it waits after pushCurrentStepOnStack.
        if let Some(c) = self.current.as_ref().filter(|c| c.self_on_stack) {
            s.push(';');
            s.push_str(&entry(c));
        }
        for e in self.stack.steps.iter().rev() {
            s.push(';');
            s.push_str(&entry(e));
        }
        s
    }

    pub fn apply(&mut self, _side: TeamSide, action: Action) -> Result<Vec<GameEvent>, String> {
        self.apply_action(action);
        Ok(self.take_all_events())
    }

    /// The events since the last call: those the steps emitted and those bridged from the new
    /// reports. `apply` returns them; a harness that runs the engine without `apply` (the
    /// pregame, a concession) takes them here, so they are not returned by the next `apply` under
    /// its step (UPSTREAM_BACKLOG U6.1).
    pub fn take_all_events(&mut self) -> Vec<GameEvent> {
        let mut evs = self.take_events();
        // Dedup against what the steps emitted by hand. The ~20 hand-built `GameEvent::SkillUse`
        // sites that predated the bridge are gone (FINISH_BACKLOG R2.2b): with the report stream
        // identical to Java's, the bridge alone yields Java's skill uses, and the hand-built twins
        // either doubled them across `apply` calls or had no Java report at all. The dedup stays
        // as a guard for any variant a step and the bridge both raise.
        //
        // Each hand-emitted event cancels at most ONE bridged twin (a multiset match against the
        // step events only). The check used to run against the growing list, so two identical
        // reports in one action -- two interception rolls of one player and die, two doubled
        // injuries -- became one event (FINISH_BACKLOG R2.2b, bb2016 human seed 1).
        let mut hand: Vec<GameEvent> = evs.clone();
        for ev in self.drain_report_events() {
            if let Some(pos) = hand.iter().position(|h| h == &ev) {
                hand.remove(pos);
            } else {
                evs.push(ev);
            }
        }
        evs
    }

    /// Turn newly-added `ReportSkillUse` / `ReportReRoll` entries into coverage `GameEvent`s.
    ///
    /// Java records every skill use and every re-roll as a REPORT, and Rust's report list mirrors
    /// that closely — 107 `ReportSkillUse::new` sites against Java's 85 logical ones (Java's raw
    /// 159 is inflated by 34 classes duplicated across its three edition packages, where Rust
    /// serves all three from one shared step). But almost none of those reports reached the EVENT
    /// stream: a handful of steps hand-rolled a `GameEvent::SkillUse`, and `GameEvent::ReRoll` had
    /// **zero** emitters anywhere. So `harvest_coverage` under-reported skill usage by an order of
    /// magnitude, and re-rolls did not appear at all (BACKLOG E6).
    ///
    /// Deriving the events from the reports is the fix rather than adding ~100 emit sites: the
    /// report list is the thing that is already 1:1 with Java, so one watermark here cannot drift
    /// out of sync with it the way scattered `.with_event(...)` calls did. The list is append-only
    /// for the life of a game (nothing calls `report_list.clear()` mid-game), so a monotonic index
    /// is sufficient and cannot double-count.
    ///
    /// This is coverage only — no `GameEvent` is part of the state hash, so nothing here can move a
    /// parity verdict.
    fn drain_report_events(&mut self) -> Vec<GameEvent> {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::report::report_skill_use::ReportSkillUse;
        use ffb_model::report::report_re_roll::ReportReRoll;
        use ffb_model::report::report_leader::ReportLeader;
        use ffb_model::report::report_coin_throw::ReportCoinThrow;
        use ffb_model::report::report_receive_choice::ReportReceiveChoice;
        use ffb_model::report::mixed::report_select_blitz_target::ReportSelectBlitzTarget;
        use ffb_model::report::mixed::report_select_gaze_target::ReportSelectGazeTarget;
        use ffb_model::report::report_interception_roll::ReportInterceptionRoll;
        use ffb_model::report::bb2016::report_hypnotic_gaze_roll::ReportHypnoticGazeRoll;
        use ffb_model::report::mixed::report_hypnotic_gaze_roll::ReportHypnoticGazeRoll as ReportHypnoticGazeRollMixed;
        use ffb_model::report::mixed::report_turn_end::ReportTurnEnd;
        use ffb_model::report::bb2025::report_swarming_roll::ReportSwarmingRoll;
        use ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll;
        use ffb_model::report::mixed::report_look_into_my_eyes_roll::ReportLookIntoMyEyesRoll;
        use ffb_model::report::report_weeping_dagger_roll::ReportWeepingDaggerRoll;
        use ffb_model::report::report_piling_on::ReportPilingOn;
        use ffb_model::report::report_bribes_roll::ReportBribesRoll;
        use ffb_model::report::report_secret_weapon_ban::ReportSecretWeaponBan;
        use ffb_model::report::report_defecting_players::ReportDefectingPlayers;
        use ffb_model::report::report_riotous_rookies::ReportRiotousRookies;
        use ffb_model::report::bb2016::report_kickoff_throw_a_rock::ReportKickoffThrowARock;
        use ffb_model::report::report_bomb_explodes_after_catch::ReportBombExplodesAfterCatch;
        use ffb_model::report::report_petty_cash::ReportPettyCash;
        use ffb_model::report::report_master_chef_roll::ReportMasterChefRoll;
        use ffb_model::report::bb2016::report_no_players_to_field::ReportNoPlayersToField;
        use ffb_model::report::mixed::report_prayer_amount::ReportPrayerAmount;

        let reports = self.game.report_list.get_reports();
        if reports.len() <= self.reports_evented {
            // Defensive: if a list ever shrinks, resync rather than index past the end.
            self.reports_evented = reports.len();
            return Vec::new();
        }

        let mut out = Vec::new();
        for r in &reports[self.reports_evented..] {
            let any = r.as_ref() as &dyn std::any::Any;
            match r.get_id() {
                ReportId::SKILL_USE => {
                    if let Some(su) = any.downcast_ref::<ReportSkillUse>() {
                        out.push(GameEvent::SkillUse {
                            player_id: su.player_id.clone().unwrap_or_default(),
                            skill_id: su.skill as u16,
                            used: su.used,
                        });
                    }
                }
                ReportId::RE_ROLL => {
                    if let Some(rr) = any.downcast_ref::<ReportReRoll>() {
                        // Java reports the Pro roll as a `ReportReRoll` with source PRO and the die
                        // in `roll`; `GameEvent::ProRoll` has no emit site of its own (§H.52).
                        if rr.re_roll_source.name == "Pro" {
                            out.push(GameEvent::ProRoll {
                                player_id: rr.player_id.clone().unwrap_or_default(),
                                roll: rr.roll,
                                success: rr.successful,
                            });
                        }
                        // `ReportReRoll` carries the player, not the team; resolve the team the
                        // way the rest of the driver does. `rerolled_action` is not on the report
                        // in EITHER engine, so it is left empty rather than invented.
                        let team_id = rr
                            .player_id
                            .as_deref()
                            .map(|pid| {
                                if self.game.team_home.has_player(pid) {
                                    self.game.team_home.id.clone()
                                } else {
                                    self.game.team_away.id.clone()
                                }
                            })
                            .unwrap_or_default();
                        out.push(GameEvent::ReRoll {
                            team_id,
                            source: rr.re_roll_source.clone(),
                            rerolled_action: String::new(),
                        });
                    }
                }
                // ── the rest of the bridge (BACKLOG §H.52) ───────────────────────────
                // Everything below names a `GameEvent` variant that HAS no live construction site:
                // either none at all, or one in a dead edition twin (`step/bb2016|bb2020/*`,
                // `step/mixed/*` shadowed by the bb2025 glob in `make_step`) or in
                // `step/engine.rs`, which no `mod` declaration compiles. All of them ran the
                // mechanic and wrote the report; none of them ever reached the census in 33,000
                // games. Deriving them here is the same trade the two arms above already make: one
                // watermark that cannot drift, instead of ~20 scattered `.with_event(...)` calls.
                //
                // Only NON-live variants are bridged. A variant a live step already emits would
                // arrive twice whenever the two payloads differ in any field (`apply`'s dedup only
                // drops exact duplicates), so those keep their own emit site.
                ReportId::LEADER => {
                    if let Some(r) = any.downcast_ref::<ReportLeader>() {
                        out.push(GameEvent::Leader {
                            player_id: r.team_id.clone(),
                            reroll_available: r.leader_state == ffb_model::enums::LeaderState::Available,
                        });
                    }
                }
                ReportId::COIN_THROW => {
                    if let Some(r) = any.downcast_ref::<ReportCoinThrow>() {
                        // Java `ReportCoinThrow(coach, coinThrowHeads, coinChoiceHeads)`: the
                        // caller wins when the call matches the throw.
                        out.push(GameEvent::CoinThrow {
                            home_won: r.coin_throw_heads == r.coin_choice_heads,
                        });
                    }
                }
                ReportId::RECEIVE_CHOICE => {
                    if let Some(r) = any.downcast_ref::<ReportReceiveChoice>() {
                        out.push(GameEvent::ReceiveChoice {
                            team_id: r.team_id.clone(),
                            receive: r.receive_choice,
                        });
                    }
                }
                ReportId::SELECT_BLITZ_TARGET => {
                    if let Some(r) = any.downcast_ref::<ReportSelectBlitzTarget>() {
                        out.push(GameEvent::SelectBlitzTarget {
                            attacker_id: r.attacker.clone().unwrap_or_default(),
                            defender_id: r.defender.clone().unwrap_or_default(),
                        });
                    }
                }
                ReportId::SELECT_GAZE_TARGET => {
                    if let Some(r) = any.downcast_ref::<ReportSelectGazeTarget>() {
                        out.push(GameEvent::SelectGazeTarget {
                            attacker_id: r.attacker.clone().unwrap_or_default(),
                            defender_id: r.defender.clone().unwrap_or_default(),
                        });
                    }
                }
                ReportId::INTERCEPTION_ROLL => {
                    if let Some(r) = any.downcast_ref::<ReportInterceptionRoll>() {
                        out.push(GameEvent::InterceptionRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            target: r.base.minimum_roll,
                            roll: r.base.roll,
                            success: r.base.successful,
                        });
                    }
                }
                ReportId::HYPNOTIC_GAZE_ROLL => {
                    // Two distinct structs carry this id: bb2016's own and the `mixed` one the
                    // live bb2020/bb2025 steps write. The arm downcast to the bb2016 struct alone,
                    // so on every non-bb2016 game `downcast_ref` returned None and it never fired.
                    // The report names the gazer; the victim is the game's current defender.
                    let gaze = any.downcast_ref::<ReportHypnoticGazeRoll>()
                        .map(|r| (r.base.player_id.clone(), r.base.roll, r.base.successful))
                        .or_else(|| any.downcast_ref::<ReportHypnoticGazeRollMixed>()
                            .map(|r| (r.base.player_id.clone(), r.base.roll, r.base.successful)));
                    if let Some((player_id, roll, success)) = gaze {
                        out.push(GameEvent::HypnoticGazeRoll {
                            player_id: player_id.unwrap_or_default(),
                            target_id: self.game.defender_id.clone().unwrap_or_default(),
                            roll,
                            success,
                        });
                    }
                }
                ReportId::TURN_END => {
                    // Sweltering Heat faints players at the end of a drive. The engine records each
                    // one in the turn-end report and there is no `heatExhaustion` emit site, so the
                    // variant read 0 across 33,000 games for a mechanic that fires every hot game.
                    // TWO report types carry TURN_END: the mixed one and `bb2016::ReportTurnEnd`
                    // (which omits `heatRoll`, per H.56). A downcast to one type silently misses
                    // the other -- gating the report by edition without touching this bridge
                    // dropped bb2016's heatExhaustion events from 39,407 to ZERO while every one
                    // of the 330 gates stayed 100/100, because the event stream is not part of
                    // the compared state hash. Handle both.
                    if let Some(r) = any.downcast_ref::<ReportTurnEnd>() {
                        // bb2016 lists every ROLLED player; only the fainted ones are events.
                        for h in r.heat_exhaustions.iter().filter(|h| h.exhausted) {
                            out.push(GameEvent::HeatExhaustion { player_id: h.player_id.clone() });
                        }
                    } else if let Some(r) =
                        any.downcast_ref::<ffb_model::report::bb2016::report_turn_end::ReportTurnEnd>()
                    {
                        // bb2016 lists every ROLLED player; only the fainted ones are events.
                        for h in r.heat_exhaustions.iter().filter(|h| h.exhausted) {
                            out.push(GameEvent::HeatExhaustion { player_id: h.player_id.clone() });
                        }
                    }
                }
                ReportId::SWARMING_PLAYERS_ROLL => {
                    // The LIVE step is the bb2025 twin, which reports and does not emit; the
                    // `mixed` twin that emits is not dispatched by `make_step`.
                    if let Some(r) = any.downcast_ref::<ReportSwarmingRoll>() {
                        out.push(GameEvent::SwarmingPlayersRoll {
                            team_id: r.team_id.clone(),
                            roll: r.roll,
                        });
                    } else if let Some(r) = any.downcast_ref::<
                        ffb_model::report::mixed::report_swarming_roll::ReportSwarmingRoll>() {
                        // BB2016/BB2020 write the mixed report from the same live step.
                        out.push(GameEvent::SwarmingPlayersRoll {
                            team_id: r.team_id.clone().unwrap_or_default(),
                            roll: if r.roll >= 0 { r.roll } else { r.amount },
                        });
                    }
                }
                ReportId::ARGUE_THE_CALL => {
                    // `coachBanned` is set deep inside `argue_and_remove_secret_weapons`, which
                    // returns no `StepOutcome` to hang an event on; the report already carries the
                    // bit, so the bridge is the natural site.
                    // BB2016 writes the 4-field bb2016 class; read the same fields from either.
                    // FINISH_BACKLOG R2.2b: the ArgueTheCall event comes from here too, one per
                    // report. StepBribes emitted it itself and StepEndTurn (the secret-weapon argue,
                    // Java StepEndTurn's ReportArgueTheCallRoll) not at all, so end-of-drive argues
                    // never reached the event stream.
                    let argue: Option<(String, i32, bool, bool)> = if let Some(r) = any.downcast_ref::<ReportArgueTheCallRoll>() {
                        Some((r.player_id.clone().unwrap_or_default(), r.roll, r.successful, r.coach_banned))
                    } else if let Some(r) = any.downcast_ref::<
                        ffb_model::report::bb2016::report_argue_the_call_roll::ReportArgueTheCallRoll>() {
                        Some((r.player_id.clone(), r.roll, r.successful, r.coach_banned))
                    } else {
                        None
                    };
                    if let Some((pid, roll, success, _)) = &argue {
                        out.push(GameEvent::ArgueTheCall { player_id: pid.clone(), roll: *roll, success: *success });
                    }
                    let banned_pid = argue.and_then(|(pid, _, _, banned)| banned.then_some(pid));
                    {
                        if let Some(pid) = banned_pid {
                            let team_id = if self.game.team_home.players.iter().any(|p| p.id == pid) {
                                self.game.team_home.id.clone()
                            } else {
                                self.game.team_away.id.clone()
                            };
                            out.push(GameEvent::CoachBanned { team_id });
                        }
                    }
                }
                ReportId::CONFUSION_ROLL => {
                    // FINISH_BACKLOG R2.2b: one ConfusionRoll event per ReportConfusionRoll (Bone
                    // Head, Really Stupid, Wild Animal, Take Root, Unchannelled Fury, Animal
                    // Savagery -- Java's one report id). The behaviours' hand-built events missed
                    // Take Root and Animal Savagery and invented one on the no-roll re-entry.
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_confusion_roll::ReportConfusionRoll>() {
                        out.push(GameEvent::ConfusionRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                            confused: !r.base.successful,
                        });
                    }
                }
                // FINISH_BACKLOG R2.2b: one event per report for these five; the hand-built emits
                // missed whole editions (bb2016 Right Stuff, bb2016 / bb2025 Blitz, regeneration
                // outside the apothecary path, special effects that report without a die).
                ReportId::PLAYER_ACTION => {
                    // One PlayerAction event per ReportPlayerAction (change_player_action writes it
                    // as Java's UtilServerGame.changeActingPlayer does). The select steps' hand-built
                    // events missed gaze moves and other special actions (vampire bb2025: 106 v 127).
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_player_action::ReportPlayerAction>() {
                        out.push(GameEvent::PlayerAction {
                            player_id: r.acting_player_id.clone(),
                            action: r.player_action,
                        });
                    }
                }
                ReportId::DODGE_ROLL => {
                    // Both shapes (bb2016's and the mixed one) carry the same skill-roll base. The
                    // steps' hand-built events re-fired on the Diving Tackle re-evaluation, which
                    // Java does not report again (dwarf bb2025: 3 events for 1 report).
                    let base = any.downcast_ref::<ffb_model::report::mixed::report_dodge_roll::ReportDodgeRoll>()
                        .map(|r| &r.base)
                        .or_else(|| any.downcast_ref::<ffb_model::report::bb2016::report_dodge_roll::ReportDodgeRoll>().map(|r| &r.base));
                    if let Some(b) = base {
                        out.push(GameEvent::DodgeRoll {
                            player_id: b.player_id.clone().unwrap_or_default(),
                            target: b.minimum_roll,
                            roll: b.roll,
                            success: b.successful,
                            rerolled: b.re_rolled,
                        });
                    }
                }
                ReportId::RIGHT_STUFF_ROLL => {
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_right_stuff_roll::ReportRightStuffRoll>() {
                        out.push(GameEvent::RightStuffRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                            success: r.base.successful,
                        });
                    }
                }
                ReportId::REGENERATION_ROLL => {
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_regeneration_roll::ReportRegenerationRoll>() {
                        out.push(GameEvent::RegenerationRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                            success: r.base.successful,
                        });
                    }
                }
                ReportId::SPELL_EFFECT_ROLL => {
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_special_effect_roll::ReportSpecialEffectRoll>() {
                        out.push(GameEvent::SpellEffectRoll { roll: r.roll });
                    }
                }
                ReportId::BLITZ_ROLL => {
                    if let Some(r) = any.downcast_ref::<ffb_model::report::mixed::report_blitz_roll::ReportBlitzRoll>() {
                        out.push(GameEvent::BlitzRoll {
                            team_id: r.team_id.clone().unwrap_or_default(),
                            roll: r.roll,
                            limit: r.amount,
                        });
                    }
                }
                ReportId::KICKOFF_PITCH_INVASION => {
                    // bb2016's per-player report keeps its own KickoffPitchInvasionBb2016 event.
                    if let Some(r) = any.downcast_ref::<ffb_model::report::mixed::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion>() {
                        out.push(GameEvent::KickoffPitchInvasion { home_roll: r.roll_home, away_roll: r.roll_away });
                    }
                }
                ReportId::LOOK_INTO_MY_EYES_ROLL => {
                    if let Some(r) = any.downcast_ref::<ReportLookIntoMyEyesRoll>() {
                        out.push(GameEvent::LookIntoMyEyesRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                            success: r.base.successful,
                            rerolled: r.base.re_rolled,
                        });
                    }
                }
                // One event per ReportFoulAppearanceRoll, wherever it is written: the single
                // StepFoulAppearance hooks emitted theirs by hand and the multi-block hook
                // (AbstractStepModifierMultipleBlock.addReport) emitted none (cert18 star view:
                // bb2020 Grim Ironjaw, 5 reports / 4 events).
                ReportId::FOUL_APPEARANCE_ROLL => {
                    if let Some(r) = any.downcast_ref::<ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll>() {
                        out.push(GameEvent::FoulAppearanceRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                            failed: !r.base.successful,
                        });
                    }
                }
                ReportId::WEEPING_DAGGER_ROLL => {
                    if let Some(r) = any.downcast_ref::<ReportWeepingDaggerRoll>() {
                        out.push(GameEvent::WeepingDaggerRoll {
                            player_id: r.base.player_id.clone().unwrap_or_default(),
                            roll: r.base.roll,
                        });
                    }
                }
                ReportId::PILING_ON => {
                    if let Some(r) = any.downcast_ref::<ReportPilingOn>() {
                        // Java's report names the piler and whether the INJURY roll is the one
                        // being re-rolled; the victim is the current defender.
                        out.push(GameEvent::PilingOn {
                            player_id: r.player_id.clone(),
                            target_id: self.game.defender_id.clone().unwrap_or_default(),
                            rerolled: r.re_roll_injury,
                        });
                    }
                }
                ReportId::BRIBES_ROLL => {
                    if let Some(r) = any.downcast_ref::<ReportBribesRoll>() {
                        out.push(GameEvent::BribesRoll {
                            player_id: r.player_id.clone(),
                            roll: r.roll,
                            success: r.successful,
                        });
                    }
                }
                ReportId::SECRET_WEAPON_BAN => {
                    // One report carries every banned player; the event is per player.
                    if let Some(r) = any.downcast_ref::<ReportSecretWeaponBan>() {
                        for (i, pid) in r.player_ids.iter().enumerate() {
                            if r.bans.get(i).copied().unwrap_or(false) {
                                out.push(GameEvent::SecretWeaponBan { player_id: pid.clone() });
                            }
                        }
                    }
                }
                ReportId::DEFECTING_PLAYERS => {
                    if let Some(r) = any.downcast_ref::<ReportDefectingPlayers>() {
                        let ids: Vec<String> = r.player_ids.iter().enumerate()
                            .filter(|(i, _)| r.defectings.get(*i).copied().unwrap_or(false))
                            .map(|(_, p)| p.clone())
                            .collect();
                        out.push(GameEvent::DefectingPlayers { player_ids: ids });
                    }
                }
                ReportId::RIOTOUS_ROOKIES => {
                    if let Some(r) = any.downcast_ref::<ReportRiotousRookies>() {
                        out.push(GameEvent::RiotousRookies {
                            team_id: r.team_id.clone(),
                            player_count: r.amount,
                        });
                    }
                }
                ReportId::KICKOFF_THROW_A_ROCK => {
                    if let Some(r) = any.downcast_ref::<ReportKickoffThrowARock>() {
                        // One event per report, as the EVENTS verdict pairs them: bb2016's rock
                        // can hit a player on each team in ONE report; the event names the first
                        // (dwarf bb2016 seed 1000206: two victims gave two events to Java's one).
                        out.push(GameEvent::KickoffThrowARock { player_id: r.players_hit.first().cloned() });
                    }
                }
                ReportId::BOMB_EXPLODES_AFTER_CATCH => {
                    if let Some(r) = any.downcast_ref::<ReportBombExplodesAfterCatch>() {
                        if r.explodes {
                            let coord = self.game.field_model.player_coordinate(&r.catcher_id)
                                .unwrap_or_else(|| ffb_model::types::FieldCoordinate::new(0, 0));
                            out.push(GameEvent::BombExplodesAfterCatch {
                                player_id: r.catcher_id.clone(),
                                coord,
                            });
                        }
                    }
                }
                ReportId::PETTY_CASH => {
                    if let Some(r) = any.downcast_ref::<ReportPettyCash>() {
                        out.push(GameEvent::PettyCash {
                            team_id: r.team_id.clone(),
                            amount: r.gold,
                        });
                    }
                }
                ReportId::MASTER_CHEF_ROLL => {
                    if let Some(r) = any.downcast_ref::<ReportMasterChefRoll>() {
                        out.push(GameEvent::MasterChefRoll {
                            team_id: r.team_id.clone(),
                            roll: r.master_chef_roll.iter().sum(),
                            rerolls_stolen: r.re_rolls_stolen,
                        });
                    }
                }
                ReportId::NO_PLAYERS_TO_FIELD => {
                    if let Some(r) = any.downcast_ref::<ReportNoPlayersToField>() {
                        out.push(GameEvent::NoPlayersToField { team_id: Some(r.team_id.clone()) });
                    }
                }
                ReportId::PRAYER_AMOUNT => {
                    if let Some(r) = any.downcast_ref::<ReportPrayerAmount>() {
                        out.push(GameEvent::PrayerAmount {
                            tv_home: r.tv_home,
                            tv_away: r.tv_away,
                            prayer_amount: r.prayer_amount,
                            home_team_receives_prayers: r.home_team_receives_prayers,
                        });
                    }
                }
                _ => {}
            }
        }
        self.reports_evented = self.game.report_list.size();
        out
    }

    pub fn push_sequence(&mut self, seq: Vec<SequenceStep>) {
        self.collect_step_lines();
        if let (Some(log), Some(line)) = (&mut self.step_log, seq.first().and_then(|s| s.push_log.clone())) {
            log.push((crate::i_server_log_level::IServerLogLevel::DEBUG, line));
        }
        self.stack.push_sequence(seq);
    }

    /// Java: `gameState.getStepStack().clear()`. Also drops the separately-held
    /// running step — Java's `StepStack` has no split "current step" concept, so a
    /// faithful clear must reset both halves of this driver's split representation
    /// or the just-running step would resume after the stack is emptied.
    pub fn clear_step_stack(&mut self) {
        self.stack.clear();
        self.current = None;
        self.pending_prompt = None;
        self.forwarded = None;
    }

    /// Java `AbstractStep.handleCommand` CLIENT_CONCEDE_GAME -- every step handles it, so it lives
    /// here rather than in a step. REQUESTED: the playing coach gets DialogConcedeGameParameter
    /// while a concession is possible; CONFIRMED: that team concedes (legally or not, per
    /// `GameMechanic.isLegalConcession`); DENIED: hide the dialog. A concession clears the step
    /// stack and runs the EndGame sequence. Returns true when the game was conceded.
    pub fn concede_game(&mut self, status: ffb_model::model::ConcedeGameStatus, home_command: bool) -> bool {
        use ffb_model::model::ConcedeGameStatus;
        use crate::util::util_server_dialog::UtilServerDialog;
        // Java AbstractStep.handleConcedeGame: nothing happens unless ALLOW_CONCESSIONS (default
        // true) is enabled (§Q3.8: the option was never read).
        if !ffb_model::option::util_game_option::is_option_enabled(
            &self.game, ffb_model::option::game_option_id::ALLOW_CONCESSIONS)
        {
            return false;
        }
        let game = &mut self.game;
        match status {
            ConcedeGameStatus::REQUESTED => {
                if game.concession_possible && game.home_playing == home_command {
                    UtilServerDialog::show_dialog(game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConcedeGame(Default::default()), false);
                }
            }
            ConcedeGameStatus::CONFIRMED => {
                game.concession_possible = false;
                game.game_result.home.conceded = game.home_playing && home_command;
                game.game_result.away.conceded = !game.home_playing && !home_command;
                let acting_team = game.active_team().clone();
                game.conceded_legally = crate::mechanic::game_mechanic_for(game.rules).is_legal_concession(game, &acting_team);
            }
            ConcedeGameStatus::DENIED => UtilServerDialog::hide_dialog(game),
        }
        if self.game.game_result.home.conceded || self.game.game_result.away.conceded {
            self.clear_step_stack();
            self.waiting_for_command = false;
            self.push_end_game_sequence(false);
            self.drive();
            return true;
        }
        false
    }

    /// Java: `((EndGame) factory.forName("EndGame")).pushSequence(new EndGame.SequenceParams(gameState, adminMode))`.
    /// Reuses the same `end_game_sequence` helper the in-engine `StepEndTurn` variants push.
    /// Java `generator.pushSequence(new Select.SequenceParams(gameState, updatePersistence))`
    /// with the game's edition's Select generator (GameStateService.resetStepStack).
    pub fn push_select_sequence(&mut self, update_persistence: bool) {
        let seq = match self.game.rules {
            Rules::Bb2016 => crate::step::generator::bb2016::select::Select::build_sequence(
                &crate::step::generator::bb2016::select::SelectParams { update_persistence }),
            Rules::Bb2020 => crate::step::generator::bb2020::select::Select::build_sequence(
                &crate::step::generator::bb2020::select::SelectParams {
                    update_persistence, is_blitz_move: false, block_targets: Vec::new() }),
            Rules::Bb2025 | Rules::Common => crate::step::generator::bb2025::select::Select::build_sequence(
                &crate::step::generator::bb2025::select::SelectParams {
                    update_persistence, is_blitz_move: false, block_targets: Vec::new(), rules: Rules::Bb2025 }),
        };
        self.push_sequence(seq);
    }

    pub fn push_end_game_sequence(&mut self, admin_mode: bool) {
        let rules = self.game.rules;
        let revision = self.game.server_revision;
        self.push_sequence(crate::step::sequences::end_game_sequence_at(rules, admin_mode, revision));
    }

    fn apply_effects(&mut self, entry: &mut DriverStepEntry, outcome: &mut StepOutcome) {
        // bb2025 ChompRemovalObserver: Java adds ReportChompRemoved to the CURRENT step's result
        // the moment a player state / coordinate change drops a chomp. ReportList::add flushes the
        // queue before the next report; anything left belongs to the step that just ran.
        self.game.report_list.flush_chomp_removals();
        self.events.append(&mut outcome.events);
        let held: Vec<crate::injury::InjuryResult> =
            entry.step.held_injury_results_mut().into_iter().map(|ir| ir.clone()).collect();
        for ir in &held {
            self.stack.sync_injury_result(ir);
        }
        // Java: a step that calls `getStepStack().clear()` (StepResetToMove, Look Into My Eyes'
        // blitz cancel, StepSelectBlitzTarget's end turn, StepEndThenIStartedBlastin) or
        // `cleanupStepStack(label)` (StepEndKickTeamMate) does so before pushing its sequence.
        // The driver ignored `clear_stack` until 2026-12-05 (R4.6b).
        if outcome.clear_stack {
            self.stack.clear();
        }
        if let Some(label) = outcome.cleanup_to_label.take() {
            self.stack.cleanup_step_stack(&label);
        }
        for seq in outcome.pushes.drain(..) {
            // Java bb2020 / bb2025 `StepPass(GameState)`: `pGameState.setPassState(new PassState())`
            // -- building a pass sequence forgets PassState.usingBlastIt.
            if self.game.rules != Rules::Bb2016 && seq.iter().any(|s| s.step_id == StepId::Pass) {
                self.game.using_blast_it = None;
                // R5.4d2: the rest of the fresh PassState Java's constructor builds (populate
                // keeps only originalBombardier / throwTwoBombs / allowMoveAfterBomb).
                self.game.pass_catcher_id = None;
                self.game.interceptor_chosen = false;
                self.game.pass_interceptor_id = None;
                self.game.pass_old_turn_mode = None;
                self.game.pass_result = None;
                self.game.pass_skill_used = false;
                self.game.pass_thrower_coordinate = None;
                self.game.pass_deflection_successful = false;
            }
            // Java `pushSequence`'s DEBUG line, e.g. "push blockSequence onto stack" (R5.5b5d),
            // after what the step itself wrote while it ran.
            self.collect_step_lines();
            if let (Some(log), Some(line)) = (&mut self.step_log, seq.first().and_then(|s| s.push_log.clone())) {
                log.push((crate::i_server_log_level::IServerLogLevel::DEBUG, line));
            }
            self.stack.push_sequence(seq);
        }
        // Java AbstractStep.publishParameter: `setParameter(pParameter)` on the publishing step
        // itself first, then `stepStack.publishStepParameter(pParameter)` to the stack
        // (delivery stops at, but includes, the first consuming step — see stack.publish).
        for param in outcome.published.drain(..) {
            entry.step.set_parameter(&param);
            entry.step.set_parameter_in_game(&param, &mut self.game);
            let self_consumed = entry.step.consumes_parameter(&param);
            self.stack.publish(&param, self_consumed, &mut self.game);
        }
        // Pushes and publishes interleaved as the Java step made them (StepOutcome::ordered).
        for effect in outcome.ordered.drain(..) {
            match effect {
                crate::step::framework::OrderedEffect::Push(seq) => {
                    self.collect_step_lines();
                    if let (Some(log), Some(line)) = (&mut self.step_log, seq.first().and_then(|s| s.push_log.clone())) {
                        log.push((crate::i_server_log_level::IServerLogLevel::DEBUG, line));
                    }
                    self.stack.push_sequence(seq);
                }
                crate::step::framework::OrderedEffect::Publish(param) => {
                    entry.step.set_parameter(&param);
                    entry.step.set_parameter_in_game(&param, &mut self.game);
                    let self_consumed = entry.step.consumes_parameter(&param);
                    self.stack.publish(&param, self_consumed, &mut self.game);
                }
            }
        }
    }

    /// Java `pushCurrentStepOnStack()` (StepOutcome::push_self): re-insert the CURRENT step
    /// instance (fields intact) BELOW the sequences the same outcome pushed, so it resumes
    /// after they finish. `apply_effects` has already pushed `outcome.pushes` on top of the
    /// stack, so the instance is inserted underneath those freshly pushed entries.
    fn apply_push_self(&mut self, mut entry: DriverStepEntry, pushed_len: usize) {
        let insert_at = self.stack.len().saturating_sub(pushed_len);
        // Java's step keeps the result of the execution that pushed it (NEXT_STEP) while it waits
        // under the pushed sequence (R5.4: `stepResult.nextAction` in the game-state JSON).
        entry.re_pushed = true;
        self.stack.insert(insert_at, entry);
    }

    /// Java `pushCurrentStepOnStack()` with no NEXT_STEP and nothing pushed above it (`push_self`
    /// on a `Continue` outcome without `pushes`): the step stays current, waiting, and is ALSO
    /// the stack top (`self_on_stack`); true when this outcome is that wait. (A `Continue` that
    /// pushes a sequence over itself, StepKickoffReturn, keeps the `apply_push_self` path.) Any
    /// non-`Continue` outcome ends the step's turn as current: its Java `leave()` popped the copy
    /// (StepSwarming.java:196), so the flag goes with it.
    fn waits_with_self_on_stack(entry: &mut DriverStepEntry, outcome: &StepOutcome, pushed_len: usize) -> bool {
        if matches!(outcome.action, StepAction::Continue) {
            let waits = outcome.push_self && pushed_len == 0;
            if waits { entry.self_on_stack = true; }
            waits
        } else {
            entry.self_on_stack = false;
            false
        }
    }

    /// Whether a step is waiting for a command (Java: the current step can handle one). After the
    /// game has ended nothing waits, and Java's commands then fall on no step at all.
    pub fn has_waiting_step(&self) -> bool {
        self.current.is_some()
    }

    pub fn apply_action(&mut self, action: Action) {
        let mut entry = self.current.take().expect("apply_action() with no waiting step");
        let def_before_cmd = self.game.defender_id.clone();
        let pos_before_cmd = self.game.acting_player.player_id.clone()
            .and_then(|p| self.game.field_model.player_coordinate(&p)).map(|c| (c.x, c.y));
        // FFB_RR_STEPS also has to bracket handle_command, not just step execution: `use_reroll`
        // runs while the agent's answer is being applied, so the per-step wrapper below never saw
        // the decrement and the trace showed a bank that moved with no step responsible. Same
        // attribution gap as the Intercept die in ITER8 -- if a diagnostic only wraps one of the two
        // entry points, half the mutations are invisible.
        let rr_before_cmd = (self.game.turn_data_home.rerolls, self.game.turn_data_away.rerolls);
        // Java `AbstractStepWithReRoll.handleCommand` CLIENT_USE_SKILL arm (:61-67): a used
        // `canRerollSingleDieOncePerPeriod` skill sets the step's re-roll source to
        // `skill.getRerollSource(SINGLE_DIE)` and EXECUTE_STEPs -- the same path as an accepted
        // re-roll, with the skill as the source. Every Rust re-roll step records "TRR" when it
        // raises the offer, so the skill source rides on the game for exactly this one call and
        // `use_reroll` spends it instead (BACKLOG §M phase 2b(a)).
        let action = match action {
            Action::UseSkillReRoll { skill_id } => {
                self.game.command_re_roll_source =
                    Some(ffb_model::enums::ReRollSource::new(format!("{:?}", skill_id)));
                Action::UseReRoll { use_reroll: true }
            }
            Action::UseNamedReRoll { source } => {
                self.game.command_re_roll_source = Some(ffb_model::enums::ReRollSource::new(source));
                Action::UseReRoll { use_reroll: true }
            }
            Action::UseNamedProReRollForBlock { die_index, source } => {
                self.game.command_re_roll_source = Some(ffb_model::enums::ReRollSource::new(source));
                Action::UseProReRollForBlock { die_index }
            }
            other => other,
        };
        let mut outcome = entry.step.handle_command(&action, &mut self.game, &mut self.rng);
        self.game.command_re_roll_source = None;
        if std::env::var_os("FFB_RR_STEPS").is_some() {
            let rr_now = (self.game.turn_data_home.rerolls, self.game.turn_data_away.rerolls);
            if rr_now != rr_before_cmd {
                eprintln!("RRCMD step={:?} home {}->{} away {}->{} (half={} rng={})",
                    entry.step.id(), rr_before_cmd.0, rr_now.0, rr_before_cmd.1, rr_now.1,
                    self.game.half, self.rng.call_count);
            }
        }
        if std::env::var_os("FFB_POSCHG").is_some() {
            let now = self.game.acting_player.player_id.clone()
                .and_then(|p| self.game.field_model.player_coordinate(&p)).map(|c| (c.x, c.y));
            if now != pos_before_cmd {
                eprintln!("POSCHG(cmd) step={:?} pid={:?} {:?} -> {:?}", entry.step.id(),
                    self.game.acting_player.player_id, pos_before_cmd, now);
            }
        }
        if std::env::var_os("FFB_DEFCHG").is_some() && self.game.defender_id != def_before_cmd {
            eprintln!("DEFCHG(cmd) step={:?} {:?} -> {:?} (acting={:?} pa={:?})",
                entry.step.id(), def_before_cmd, self.game.defender_id,
                self.game.acting_player.player_id, self.game.acting_player.player_action);
        }
        let pushed_len: usize = outcome.pushes.iter().map(|s| s.len()).sum();
        self.apply_effects(&mut entry, &mut outcome);
        self.pending_prompt = None;
        if Self::waits_with_self_on_stack(&mut entry, &outcome, pushed_len) {
            self.dispatch(entry, action, outcome);
        } else if outcome.push_self {
            self.apply_push_self(entry, pushed_len);
            self.waiting_for_command = false;
        } else {
            self.dispatch(entry, action, outcome);
        }
        self.drive();
    }

    pub fn run_until_prompt(&mut self) { self.drive(); }

    fn drive(&mut self) {
        loop {
            // Java `executeStep`: `syncGameModel(fCurrentStep)` once the step has run.
            self.snapshot_reports();
            // Java: once StepEndGame flips the game to FINISHED the server tears the match down —
            // no further steps run. Rust pushes end_game_sequence ON TOP of whatever turn/kickoff
            // sequence was already queued for the (never-played) next turn, so without this guard the
            // driver kept popping those leftover steps after the game ended — a phantom EndTurn cycle
            // that re-ran KO recovery / PlayerLoss and corrupted the final state (seed 19: home_04
            // wrongly recovered from KO and the active team flipped to away). Halt and drop the stack.
            if self.game.is_finished() {
                self.stack.clear();
                self.current = None;
                self.pending_prompt = None;
                self.waiting_for_command = false;
                return;
            }
            if self.current.is_some() && (self.pending_prompt.is_some() || self.waiting_for_command) { return; }
            if self.current.is_none() {
                match self.stack.pop() {
                    Some(s) => {
                        // Java GameState.startNextStep: progressToNextStep(), then
                        // `debugLog.logCurrentStep(DEBUG, this)` before the step starts.
                        self.collect_step_lines();
                        if let Some(log) = &mut self.step_log {
                            log.push((crate::i_server_log_level::IServerLogLevel::DEBUG, format!("Current Step is {}",
                                crate::factory::step_id_factory::StepIdFactory::java_constant(s.step.id()))));
                        }
                        self.current = Some(s)
                    }
                    None => { self.pending_prompt = None; self.waiting_for_command = false; return; }
                }
            }
            let mut entry = self.current.take().unwrap();
            // R1.1b census: every step the driver runs, counted per thread (`take_step_counts`).
            STEP_COUNTS.with(|c| *c.borrow_mut().entry(format!("{:?}", entry.step.id())).or_default() += 1);
            // Step-dispatch trace, enabled via FFB_DRIVE_TRACE (companion to lib.rs's FFB_TRACE
            // dice/agent trace): one line per step the driver runs. This is the primary tool for
            // diagnosing silent stalls and premature game-ends in headless runs.
            if std::env::var_os("FFB_DRIVE_TRACE").is_some() {
                eprintln!("DRIVE step={:?} stack_len={} forwarded={} rng={}", entry.step.id(), self.stack.len(), self.forwarded.is_some(), self.rng.call_count);
            }
            // FFB_RNG_STEPS: a GLOBAL, ordered list of every step that actually consumed engine
            // dice, printed as `RNGSTEP <n> step=<id> <from>-><to>`. Unlike a drive-trace window
            // this needs no alignment: two builds can be diffed line for line and the first
            // differing entry IS the divergence. Windows bounded by RUST_STEP have produced three
            // wrong root causes in the §12 work (docs/BACKLOG.md).
            let rng_before_step = self.rng.call_count;
            // FFB_RR_STEPS: which step changed a team's re-roll bank. Same shape as
            // FFB_RNG_STEPS, and it exists for the same reason: the `r` field is in the state hash,
            // so an accounting error is a divergence, but nothing else says WHO changed it. Only
            // visible once an agent actually accepts re-rolls -- under the random contract the
            // counters never move.
            let rr_before_step = (self.game.turn_data_home.rerolls, self.game.turn_data_away.rerolls);
            let def_before_step = self.game.defender_id.clone();
            let pos_before_step = self.game.acting_player.player_id.clone()
                .and_then(|p| self.game.field_model.player_coordinate(&p)).map(|c| (c.x, c.y));
            // FFB_BALLCHG: every step that changes the ball's position or its loose/in-play
            // flags, printed as `BALLCHG step=<id> <before> -> <after>`. The dice-based traces
            // answer "which step rolled"; this one answers "what put the ball there", which is
            // the question when a scatter fires with no pick-up roll in front of it.
            let ball_before_step = (
                self.game.field_model.ball_coordinate.map(|c| (c.x, c.y)),
                self.game.field_model.ball_moving,
                self.game.field_model.ball_in_play,
            );
            let mut outcome = match self.forwarded.take() {
                Some(cmd) => {
                    let mut o = entry.step.handle_command(&cmd, &mut self.game, &mut self.rng);
                    if std::env::var_os("FFB_POSCHG").is_some() {
                let now = self.game.acting_player.player_id.clone()
                    .and_then(|p| self.game.field_model.player_coordinate(&p)).map(|c| (c.x, c.y));
                if now != pos_before_step {
                    eprintln!("POSCHG step={:?} pid={:?} {:?} -> {:?}", entry.step.id(),
                        self.game.acting_player.player_id, pos_before_step, now);
                }
            }
            if std::env::var_os("FFB_DEFCHG").is_some() && self.game.defender_id != def_before_step {
                        eprintln!("DEFCHG(fwd) step={:?} {:?} -> {:?} (acting={:?} pa={:?})",
                            entry.step.id(), def_before_step, self.game.defender_id,
                            self.game.acting_player.player_id, self.game.acting_player.player_action);
                    }
                    // Same as apply_action: a forwarded command's outcome carries events, pushed
                    // sequences, and published parameters too — dropping them silently diverged
                    // from every other dispatch path.
                    let pushed_len: usize = o.pushes.iter().map(|s| s.len()).sum();
                    self.apply_effects(&mut entry, &mut o);
                    if Self::waits_with_self_on_stack(&mut entry, &o, pushed_len) {
                        self.dispatch(entry, cmd, o);
                    } else if o.push_self {
                        self.apply_push_self(entry, pushed_len);
                        self.waiting_for_command = false;
                    } else {
                        self.dispatch(entry, cmd, o);
                    }
                    if self.pending_prompt.is_some() || self.waiting_for_command { return; }
                    continue;
                }
                None => entry.step.start(&mut self.game, &mut self.rng),
            };
            if std::env::var_os("FFB_DEFCHG").is_some() && self.game.defender_id != def_before_step {
                eprintln!("DEFCHG step={:?} {:?} -> {:?} (acting={:?} pa={:?})",
                    entry.step.id(), def_before_step, self.game.defender_id,
                    self.game.acting_player.player_id, self.game.acting_player.player_action);
            }
            if std::env::var_os("FFB_BALLCHG").is_some() {
                let ball_now = (
                    self.game.field_model.ball_coordinate.map(|c| (c.x, c.y)),
                    self.game.field_model.ball_moving,
                    self.game.field_model.ball_in_play,
                );
                if ball_now != ball_before_step {
                    eprintln!("BALLCHG step={:?} {:?} -> {:?} (rng={} acting={:?})",
                        entry.step.id(), ball_before_step, ball_now,
                        self.rng.call_count, self.game.acting_player.player_id);
                }
            }
            if std::env::var_os("FFB_RR_STEPS").is_some() {
                let rr_now = (self.game.turn_data_home.rerolls, self.game.turn_data_away.rerolls);
                if rr_now != rr_before_step {
                    eprintln!("RRSTEP step={:?} home {}->{} away {}->{} (half={} rng={})",
                        entry.step.id(), rr_before_step.0, rr_now.0, rr_before_step.1, rr_now.1,
                        self.game.half, self.rng.call_count);
                }
            }
            if std::env::var_os("FFB_RNG_STEPS").is_some() && self.rng.call_count != rng_before_step {
                self.rng_step_seq += 1;
                eprintln!("RNGSTEP {} step={:?} {}->{} pid={:?} pa={:?}", self.rng_step_seq,
                    entry.step.id(), rng_before_step, self.rng.call_count,
                    self.game.acting_player.player_id, self.game.acting_player.player_action);
            }
            let pushed_len: usize = outcome.pushes.iter().map(|s| s.len()).sum();
            self.apply_effects(&mut entry, &mut outcome);
            if Self::waits_with_self_on_stack(&mut entry, &outcome, pushed_len) {
                self.dispatch_after_start(entry, outcome);
            } else if outcome.push_self {
                self.apply_push_self(entry, pushed_len);
                self.waiting_for_command = false;
            } else {
                self.dispatch_after_start(entry, outcome);
            }
            if self.pending_prompt.is_some() || self.waiting_for_command { return; }
        }
    }

    /// `FFB_STEPTRACE`: one line per prompt, carrying the state the per-step hash CANNOT see —
    /// turn mode, acting side, each side's turn counter, the acting player with its DERIVED
    /// `acted()` next to the stored `has_acted`, and every on-pitch player's base:active.
    /// `JSTATE` in `ParityRunner` prints the identical fields at each harness iteration, so the
    /// two traces diff by eye at the activation where the recorded hashes first disagree. Built
    /// because ten iterations were spent inferring exactly this state from side effects.
    fn probe_state(&self, step: StepId, prompt: Option<&ffb_model::prompts::AgentPrompt>) {
        if std::env::var_os("FFB_STEPTRACE").is_none() {
            return;
        }
        let g = &self.game;
        let ap = &g.acting_player;
        let mut pl: Vec<String> = Vec::new();
        for (side, team) in [("H", &g.team_home), ("A", &g.team_away)] {
            for p in &team.players {
                let Some(c) = g.field_model.player_coordinate(&p.id) else { continue };
                if c.is_box_coordinate() {
                    continue;
                }
                let st = g.field_model.player_state(&p.id);
                pl.push(format!(
                    "{side}{}@{},{}:{}:{}",
                    p.nr, c.x, c.y,
                    st.map(|s| s.base()).unwrap_or(0),
                    st.map(|s| if s.is_active() { "a" } else { "i" }).unwrap_or("?")
                ));
            }
        }
        let jersey = |id: &str| -> String {
            g.team_home.players.iter().find(|p| p.id == id).map(|p| format!("H{}", p.nr))
                .or_else(|| g.team_away.players.iter().find(|p| p.id == id).map(|p| format!("A{}", p.nr)))
                .unwrap_or_else(|| id.to_string())
        };
        let pr = prompt
            .map(|p| {
                let d = format!("{p:?}");
                d.split(|c| c == ' ' || c == '{' || c == '(').next().unwrap_or("").to_string()
            })
            .unwrap_or_else(|| "-".into());
        eprintln!(
            "RSTATE step={step:?} prompt={pr} mode={:?} home={} tH={} tA={} ball={:?} moving={} inplay={} ap={} act={:?} acted={} moved={} cm={} pl=[{}]",
            g.turn_mode, g.home_playing, g.turn_data_home.turn_nr, g.turn_data_away.turn_nr,
            g.field_model.ball_coordinate, g.field_model.ball_moving, g.field_model.ball_in_play,
            ap.player_id.as_deref().map(jersey).unwrap_or_else(|| "null".into()),
            ap.player_action, ap.acted(), ap.has_moved, ap.current_move,
            pl.join(",")
        );
    }

    /// Q6.8 audit (FFB_REROLL_AUDIT): a bb2025 re-roll offer and the dialog shown with it. Java
    /// shows DialogReRollPropertiesParameter (or the block-roll dialog) wherever it offers one.
    fn audit_re_roll_dialog(&self, step: StepId, prompt: Option<&ffb_model::prompts::AgentPrompt>) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("FFB_REROLL_AUDIT").is_some()) {
            return;
        }
        if let Some(ffb_model::prompts::AgentPrompt::ReRollOffer { action, .. }) = prompt {
            let dialog = self.game.dialog_parameter.as_ref()
                .map(|d| { let t = format!("{d:?}"); t.split(|c| c == '(' || c == ' ' || c == '{').next().unwrap_or("").to_string() })
                .unwrap_or_else(|| "none".into());
            eprintln!("RRAUDIT rules={:?} step={step:?} action={action} dialog={dialog}", self.game.rules);
        }
    }

    fn dispatch(&mut self, entry: DriverStepEntry, action: Action, outcome: StepOutcome) {
        self.waiting_for_command = matches!(outcome.action, StepAction::Continue);
        match outcome.action {
            StepAction::NextStep => {}
            StepAction::Continue | StepAction::Repeat => {
                self.probe_state(entry.step.id(), outcome.prompt.as_ref());
                self.audit_re_roll_dialog(entry.step.id(), outcome.prompt.as_ref());
                self.pending_prompt = outcome.prompt;
                self.current = Some(entry);
            }
            StepAction::GotoLabel => {
                let label = outcome.goto_label.as_deref().unwrap_or("");
                if self.stack.goto_label(label).is_err() { eprintln!("FFB DRIVER ERROR: the goto came from {:?}", entry.step.id()); }
            }
            StepAction::NextStepAndRepeat => { self.forwarded = Some(action); }
            StepAction::GotoLabelAndRepeat => {
                let label = outcome.goto_label.as_deref().unwrap_or("");
                if self.stack.goto_label(label).is_err() { eprintln!("FFB DRIVER ERROR: the goto came from {:?}", entry.step.id()); }
                self.forwarded = Some(action);
            }
        }
    }

    fn dispatch_after_start(&mut self, entry: DriverStepEntry, outcome: StepOutcome) {
        self.waiting_for_command = matches!(outcome.action, StepAction::Continue);
        match outcome.action {
            StepAction::NextStep => {}
            StepAction::Continue | StepAction::Repeat => {
                self.probe_state(entry.step.id(), outcome.prompt.as_ref());
                self.audit_re_roll_dialog(entry.step.id(), outcome.prompt.as_ref());
                self.pending_prompt = outcome.prompt;
                self.current = Some(entry);
            }
            StepAction::GotoLabel | StepAction::GotoLabelAndRepeat => {
                let label = outcome.goto_label.as_deref().unwrap_or("");
                if self.stack.goto_label(label).is_err() { eprintln!("FFB DRIVER ERROR: the goto came from {:?}", entry.step.id()); }
            }
            // NextStepAndRepeat from start() has no command to forward — treat as NextStep.
            StepAction::NextStepAndRepeat => {}
        }
    }
}

/// Compatibility alias — keeps existing `use ffb_engine::step::GameState` imports working.
pub type GameState = DriverGameState;

/// Test helper — creates a fully-started game at the first prompt, used by agent.rs tests.
#[cfg(test)]
pub(crate) fn new_game(seed: u64) -> DriverGameState {
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;
    DriverGameState::new(test_team("home", 5), test_team("away", 7), Rules::Bb2025, seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R5.5b5d. Java GameState.startNextStep (:254-257, :263-266) writes
    /// `DebugLog.logCurrentStep` ("Current Step is " + StepId, DebugLog :276-281) for each step it
    /// pops and starts. The start-game sequence begins with INIT_START_GAME, which then waits for
    /// the two CLIENT_START_GAME commands; taking the lines switches the collection off.
    #[test]
    fn the_step_log_names_each_started_step_as_java_does() {
        use crate::step::framework::test_team;
        let game = Game::new(test_team("home", 5), test_team("away", 7), Rules::Bb2025);
        let mut gs = DriverGameState::from_game(game, 5);
        gs.begin_step_log();
        gs.stack.push_sequence(crate::step::sequences::start_game_sequence_for(Rules::Bb2025));
        gs.run_until_prompt();
        let lines = gs.take_step_log();
        assert_eq!(lines.first().map(|(_, l)| l.as_str()), Some("Current Step is INIT_START_GAME"), "{lines:?}");
        assert!(gs.take_step_log().is_empty(), "off once taken");
    }

    /// R5.5b5d. Java bb2025 Block.pushSequence (:20) writes "push blockSequence onto stack" before
    /// it pushes; the Rust generator tags its sequence and the driver writes the line at the push.
    /// Untagged sequences (and a closed log) write nothing.
    #[test]
    fn a_generator_push_writes_java_s_push_line() {
        use crate::step::framework::test_team;
        use crate::step::generator::bb2025::block::{Block, BlockParams};
        let game = Game::new(test_team("home", 5), test_team("away", 7), Rules::Bb2025);
        let mut gs = DriverGameState::from_game(game, 5);
        gs.push_sequence(Block::build_sequence(&BlockParams::default()));
        assert!(gs.take_step_log().is_empty(), "nothing is collected unless asked");
        gs.begin_step_log();
        gs.push_sequence(Block::build_sequence(&BlockParams::default()));
        gs.push_sequence(vec![SequenceStep::new(StepId::NextStep)]);
        assert_eq!(gs.take_step_log(), vec![(crate::i_server_log_level::IServerLogLevel::DEBUG,
            "push blockSequence onto stack".to_string())]);
        // A line a step writes itself (Game::debug_log) is collected while the log is on, only.
        gs.game.debug_log(crate::i_server_log_level::IServerLogLevel::DEBUG, "lost");
        gs.begin_step_log();
        gs.game.debug_log(crate::i_server_log_level::IServerLogLevel::WARN, "kept");
        assert_eq!(gs.take_step_log(), vec![(crate::i_server_log_level::IServerLogLevel::WARN, "kept".to_string())]);
    }

    /// StepId.java: the constant is the name in SCREAMING_SNAKE_CASE but for four steps.
    #[test]
    fn step_ids_print_as_their_java_constants() {
        use crate::factory::step_id_factory::StepIdFactory as F;
        assert_eq!(F::java_constant(StepId::InitSelecting), "INIT_SELECTING");
        assert_eq!(F::java_constant(StepId::ApplyKickoffResult), "APPLY_KICKOFF_RESULT");
        assert_eq!(F::java_constant(StepId::Jump), "JUMP");
        assert_eq!(F::java_constant(StepId::DropActingPlayer), "DROP_ACTING_PLAYER");
        assert_eq!(F::java_constant(StepId::KickTeamMateDoubleRolled), "KICK_TM_DOUBLE_ROLLED");
        assert_eq!(F::java_constant(StepId::ReportStabInjury), "REPORT_STAB_INJURY");
    }

    /// Java holds one InjuryResult by reference in every step it was published to: once the
    /// first DEFENDER StepApothecary has passed regeneration and reported, the second one (the
    /// enclosing inducement window's) sees that, not a fresh copy. A different result (`new`)
    /// is left alone.
    /// §Q3.8 Java AbstractStep.handleConcedeGame: with ALLOW_CONCESSIONS off, a confirmed
    /// concession does nothing.
    #[test]
    fn concessions_disabled_ignores_a_confirmed_concession() {
        let mut gs = new_game(1);
        gs.game.options.set(ffb_model::option::game_option_id::ALLOW_CONCESSIONS, "false");
        let home = gs.game.home_playing;
        assert!(!gs.concede_game(ffb_model::model::ConcedeGameStatus::CONFIRMED, home));
        assert!(!gs.game.game_result.home.conceded && !gs.game.game_result.away.conceded);
    }

    #[test]
    fn sync_injury_result_updates_holders_of_the_same_result_only() {
        use crate::injury::InjuryResult;
        use crate::step::bb2025::shared::step_apothecary::StepApothecary;
        use ffb_model::enums::ApothecaryMode;
        let shared = InjuryResult::new(ApothecaryMode::Defender);
        let other = InjuryResult::new(ApothecaryMode::Defender);
        let mut stack = DriverStepStack::new();
        for ir in [&shared, &other] {
            let mut s = StepApothecary::new();
            s.set_parameter(&StepParameter::ApothecaryMode(ApothecaryMode::Defender));
            s.set_parameter(&StepParameter::InjuryResult(Box::new(ir.clone())));
            stack.push(DriverStepEntry::new(Box::new(s)));
        }
        let mut done = shared.clone();
        done.passed_regeneration();
        done.set_already_reported(true);
        stack.sync_injury_result(&done);
        let held: Vec<(bool, bool)> = stack.steps.iter_mut()
            .map(|e| { let ir = e.step.shared_injury_result_mut().unwrap(); (ir.pre_regeneration, ir.already_reported) })
            .collect();
        assert_eq!(held, vec![(false, true), (true, false)]);
    }

    /// Java bb2020 MultiBlock (:33-55) has StepApothecary(ANIMAL_SAVAGERY) and the acting team's
    /// StepApothecaryMultiple on the stack when a lash-out's INJURY_RESULT is published; both keep
    /// the ONE object (StepApothecary :161-166, StepApothecaryMultiple :200-207). StepApothecary
    /// reports it first, and mixed StateMechanic.reportInjury (:154-164) sets alreadyReported, so
    /// StepApothecaryMultiple's NO_APOTHECARY report (:269-272) returns without a report.
    /// renegades_37730 bb2020 seed 1321422 i=67: Rust's list kept a stale copy and reported the
    /// lash-out a second time after the block results.
    #[test]
    fn sync_injury_result_reaches_an_apothecary_multiple_list() {
        use crate::injury::InjuryResult;
        use crate::step::bb2020::multiblock::step_apothecary_multiple::StepApothecaryMultiple;
        use crate::step::framework::test_team;
        use ffb_model::enums::{ApothecaryMode, ApothecaryStatus, PlayerState, PS_PRONE};
        use ffb_model::report::report_id::ReportId;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "away_10".into(), name: "away_10".into(), nr: 10, position_id: "lineman".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9, ..Default::default()
        });
        game.home_playing = false;
        game.field_model.set_player_coordinate("away_10", ffb_model::types::FieldCoordinate::new(14, 5));
        game.field_model.set_player_state("away_10", PlayerState::new(PS_PRONE));
        let mut lash_out = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        lash_out.injury_context_mut().defender_id = Some("away_10".into());
        lash_out.injury_context_mut().apothecary_status = ApothecaryStatus::NoApothecary;
        lash_out.injury_context_mut().injury = Some(PlayerState::new(PS_PRONE));

        let mut multi = StepApothecaryMultiple::default();
        multi.set_parameter(&StepParameter::ActingTeam(true));
        multi.set_parameter(&StepParameter::InjuryResult(Box::new(lash_out.clone())));
        let mut stack = DriverStepStack::new();
        stack.push(DriverStepEntry::new(Box::new(multi)));

        // StepApothecary(ANIMAL_SAVAGERY) reported its copy.
        let mut reported = lash_out.clone();
        reported.report(&mut game);
        assert!(reported.is_already_reported());
        stack.sync_injury_result(&reported);

        assert!(game.report_list.has_report(ReportId::INJURY));
        game.report_list.clear();
        let mut entry = stack.steps.pop().unwrap();
        entry.step.start(&mut game, &mut ffb_model::util::rng::GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::INJURY), "the shared result was already reported");
    }

    /// The report -> event bridge (§H.52). Every variant below had NO live construction site, so
    /// the mechanic ran, wrote its report, and the census saw nothing across 33,000 games. Adding
    /// the report is now enough to make the event appear.
    #[test]
    fn report_to_event_bridge_covers_the_variants_with_no_emit_site() {
        use ffb_model::report::report_coin_throw::ReportCoinThrow;
        use ffb_model::report::report_receive_choice::ReportReceiveChoice;
        use ffb_model::report::report_interception_roll::ReportInterceptionRoll;
        use ffb_model::report::mixed::report_select_blitz_target::ReportSelectBlitzTarget;
        use ffb_model::report::report_secret_weapon_ban::ReportSecretWeaponBan;

        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();

        // Java `ReportCoinThrow(coach, coinThrowHeads, coinChoiceHeads)`: the caller wins when the
        // call matches the throw.
        gs.game.report_list.add(ReportCoinThrow::new(true, "Home".into(), true));
        gs.game.report_list.add(ReportReceiveChoice::new("home".into(), true));
        gs.game.report_list.add(ReportSelectBlitzTarget::new(Some("home_01".into()), Some("away_02".into())));
        gs.game.report_list.add(ReportInterceptionRoll::new(
            Some("away_03".into()), false, 5, 4, false, vec![], false, false));
        let mut ban = ReportSecretWeaponBan::new();
        ban.add("home_11".into(), 8, true);
        ban.add("home_12".into(), 3, false);   // rolled but NOT banned — no event for this one
        gs.game.report_list.add(ban);

        let evs = gs.drain_report_events();
        assert!(evs.contains(&GameEvent::CoinThrow { home_won: true }), "{evs:?}");
        assert!(evs.contains(&GameEvent::ReceiveChoice { team_id: "home".into(), receive: true }));
        assert!(evs.contains(&GameEvent::SelectBlitzTarget {
            attacker_id: "home_01".into(), defender_id: "away_02".into() }));
        assert!(evs.contains(&GameEvent::InterceptionRoll {
            player_id: "away_03".into(), target: 4, roll: 5, success: false }));
        assert!(evs.contains(&GameEvent::SecretWeaponBan { player_id: "home_11".into() }));
        assert!(!evs.iter().any(|e| matches!(e, GameEvent::SecretWeaponBan { player_id } if player_id == "home_12")),
            "a weapon that rolled but was not banned raises no event: {evs:?}");

        // The watermark is monotonic: a second drain over the same reports yields nothing.
        assert!(gs.drain_report_events().is_empty());

        // Every ReportFoulAppearanceRoll bridges to one event, the multi-block form (with the
        // target id) included (cert18 star view: Grim Ironjaw, 5 reports / 4 events).
        gs.game.report_list.add(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
            Some("home_04".into()), false, 1, 2, false, vec![], Some("away_09".into())));
        let evs = gs.drain_report_events();
        assert_eq!(evs, vec![GameEvent::FoulAppearanceRoll { player_id: "home_04".into(), roll: 1, failed: true }]);
    }

    /// R2.2b: two reports that bridge to EQUAL events (an interception roll and its re-roll on
    /// the same die: the event has no reRolled field) are two events; `apply` used to keep one.
    #[test]
    fn equal_bridged_events_from_two_reports_are_both_kept() {
        use ffb_model::report::report_interception_roll::ReportInterceptionRoll;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        gs.game.report_list.add(ReportInterceptionRoll::new(Some("home_08".into()), false, 3, 6, false, vec![], false, false));
        gs.game.report_list.add(ReportInterceptionRoll::new(Some("home_08".into()), false, 3, 6, true, vec![], false, false));
        let evs = gs.apply(TeamSide::Home, Action::EndTurn).unwrap_or_default();
        let n = evs.iter().filter(|e| matches!(e, GameEvent::InterceptionRoll { .. })).count();
        assert_eq!(n, 2, "{evs:?}");
    }

    /// R2.3: one PlayerAction event per ReportPlayerAction, a gaze move's included.
    #[test]
    fn every_player_action_report_becomes_one_event() {
        use ffb_model::report::report_player_action::ReportPlayerAction;
        use ffb_model::enums::PlayerAction;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        gs.game.report_list.add(ReportPlayerAction::new("home_03".into(), PlayerAction::GazeMove));
        let evs = gs.drain_report_events();
        assert_eq!(evs, vec![GameEvent::PlayerAction { player_id: "home_03".into(), action: PlayerAction::GazeMove }]);
    }

    /// One KickoffThrowARock event per ReportKickoffThrowARock, however many players the bb2016
    /// rock hits (Java writes one report; the EVENTS verdict pairs one to one).
    #[test]
    fn a_rock_report_becomes_one_event_whatever_it_hits() {
        use ffb_model::report::bb2016::report_kickoff_throw_a_rock::ReportKickoffThrowARock;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        gs.game.report_list.add(ReportKickoffThrowARock::new(6, 6, vec!["h1".into(), "a1".into()]));
        gs.game.report_list.add(ReportKickoffThrowARock::new(1, 2, vec![]));
        let evs = gs.drain_report_events();
        assert_eq!(evs, vec![
            GameEvent::KickoffThrowARock { player_id: Some("h1".into()) },
            GameEvent::KickoffThrowARock { player_id: None },
        ]);
    }

    /// R2.2b: one ConfusionRoll event per ReportConfusionRoll, Take Root's included (it had none).
    #[test]
    fn every_confusion_report_becomes_one_event() {
        use ffb_model::report::report_confusion_roll::ReportConfusionRoll;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        gs.game.report_list.add(ReportConfusionRoll::new(Some("home_03".into()), false, 1, 2, false, Some("Take Root".into())));
        gs.game.report_list.add(ReportConfusionRoll::new(Some("home_03".into()), true, 5, 2, true, Some("Take Root".into())));
        let evs = gs.drain_report_events();
        assert_eq!(evs, vec![
            GameEvent::ConfusionRoll { player_id: "home_03".into(), roll: 1, confused: true },
            GameEvent::ConfusionRoll { player_id: "home_03".into(), roll: 5, confused: false },
        ]);
    }

    /// R2.2b: Right Stuff, regeneration, special effect, Blitz and (mixed) pitch-invasion reports
    /// each become one event.
    #[test]
    fn five_roll_reports_become_events() {
        use ffb_model::report::report_right_stuff_roll::ReportRightStuffRoll;
        use ffb_model::report::report_regeneration_roll::ReportRegenerationRoll;
        use ffb_model::report::mixed::report_blitz_roll::ReportBlitzRoll;
        use ffb_model::report::mixed::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        gs.game.report_list.add(ReportRightStuffRoll::new(Some("away_02".into()), false, 1, 2, false, vec![]));
        gs.game.report_list.add(ReportRegenerationRoll::new(Some("home_04".into()), true, 5, 4, false, vec![]));
        gs.game.report_list.add(ReportBlitzRoll::new(Some("home".into()), 3, 4));
        gs.game.report_list.add(ReportKickoffPitchInvasion::new(2, 6, 1, vec![]));
        let evs = gs.drain_report_events();
        assert!(evs.contains(&GameEvent::RightStuffRoll { player_id: "away_02".into(), roll: 1, success: false }), "{evs:?}");
        assert!(evs.contains(&GameEvent::RegenerationRoll { player_id: "home_04".into(), roll: 5, success: true }));
        assert!(evs.contains(&GameEvent::BlitzRoll { team_id: "home".into(), roll: 4, limit: 3 }));
        assert!(evs.contains(&GameEvent::KickoffPitchInvasion { home_roll: 2, away_roll: 6 }));
    }

    /// R2.2b: one ArgueTheCall event per argue report, whichever step wrote it (Java writes
    /// ReportArgueTheCallRoll in StepBribes AND in StepEndTurn's secret-weapon argue), plus the
    /// CoachBanned event when the report says so.
    #[test]
    fn every_argue_the_call_report_becomes_one_event() {
        use ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll;
        let mut gs = new_game(1);
        gs.reports_evented = gs.game.report_list.size();
        let pid = "home_11".to_string();
        gs.game.report_list.add(ReportArgueTheCallRoll::new(Some(pid.clone()), true, false, 6, false, false, 0));
        gs.game.report_list.add(ReportArgueTheCallRoll::new(Some(pid.clone()), false, true, 1, false, false, 0));
        let evs = gs.drain_report_events();
        let argues: Vec<_> = evs.iter().filter(|e| matches!(e, GameEvent::ArgueTheCall { .. })).collect();
        assert_eq!(argues, vec![
            &GameEvent::ArgueTheCall { player_id: pid.clone(), roll: 6, success: true },
            &GameEvent::ArgueTheCall { player_id: pid.clone(), roll: 1, success: false },
        ]);
        assert_eq!(evs.iter().filter(|e| matches!(e, GameEvent::CoachBanned { .. })).count(), 1);
    }

    /// R2.3: current step first, then the stack top first; ids and labels normalised the way
    /// ParityRunner.stepStackDigest normalises Java's (`INIT_SELECTING` / `endSelecting`).
    #[test]
    fn step_stack_digest_lists_current_then_stack_top_first() {
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.current = Some(DriverStepEntry::new(Box::new(NoOpStep(StepId::InitSelecting))));
        gs.stack.push(DriverStepEntry::labelled(Box::new(NoOpStep(StepId::EndSelecting)), "END_SELECTING"));
        gs.stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::StandUp))));
        assert_eq!(gs.step_stack_digest(), "initselecting:-;standup:-;endselecting:endselecting");
    }

    /// ParityRunner.stepStackDigest (:3212-3223) prints `getId().name()`: StepId.MULTI_BLOCK_FORK
    /// (StepId.java:132) is "multiblockfork", not the Rust variant's "multipleblockfork" (R9.1 bc
    /// s1207358 STATES differ at line 243).
    #[test]
    fn step_stack_digest_names_a_step_by_its_java_constant() {
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.current = Some(DriverStepEntry::new(Box::new(NoOpStep(StepId::MultipleBlockFork))));
        assert_eq!(gs.step_stack_digest(), "multiblockfork:-");
    }

    /// bc10 s1199224 tape line 31: Java StepSwarming `pushCurrentStepOnStack()`s and waits
    /// (StepSwarming.java:164-169), so the waiting step is ALSO the stack top -- the digest reads
    /// "swarming;swarming;..." and GameState.toJsonValue writes it on the stack too; `leave()`
    /// pops that copy before NEXT_STEP (:196). A step that waits with `push_self` mirrors it.
    #[test]
    fn a_step_waiting_after_pushing_itself_is_also_the_stack_top() {
        struct PushSelfWait;
        impl Step for PushSelfWait {
            fn id(&self) -> StepId { StepId::Swarming }
            fn start(&mut self, _g: &mut Game, _r: &mut GameRng) -> StepOutcome { StepOutcome::cont().push_self() }
            fn handle_command(&mut self, action: &Action, _g: &mut Game, _r: &mut GameRng) -> StepOutcome {
                // A placement keeps waiting (no push); the end of the turn leaves.
                if matches!(action, Action::ConfirmSetup) { StepOutcome::next() } else { StepOutcome::cont() }
            }
        }
        struct Wait;
        impl Step for Wait {
            fn id(&self) -> StepId { StepId::InitSelecting }
            fn start(&mut self, _g: &mut Game, _r: &mut GameRng) -> StepOutcome { StepOutcome::cont() }
            fn handle_command(&mut self, _a: &Action, _g: &mut Game, _r: &mut GameRng) -> StepOutcome { StepOutcome::cont() }
        }
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.current = None;
        gs.stack.push(DriverStepEntry::new(Box::new(Wait)));
        gs.stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::MasterChef))));
        gs.stack.push(DriverStepEntry::new(Box::new(PushSelfWait)));
        gs.drive();
        assert_eq!(gs.step_stack_digest(), "swarming:-;swarming:-;masterchef:-;initselecting:-");
        let json = gs.to_json_value();
        assert_eq!(json["stepStack"]["steps"][0], json["currentStep"], "the stack top is the current step");
        // Java initFrom reads the copy back as the stack top; the digest is unchanged.
        let loaded = DriverGameState::from_json(&json, 1).expect("load");
        assert_eq!(loaded.step_stack_digest(), gs.step_stack_digest());
        let reloaded = loaded.to_json_value();
        assert_eq!(reloaded["stepStack"]["steps"].as_array().unwrap().len(), 3);
        assert_eq!(reloaded["stepStack"]["steps"][0], reloaded["currentStep"]);
        gs.apply_action(Action::PlacePlayer { player_id: "x".into(), coord: ffb_model::types::FieldCoordinate::new(1, 1) });
        assert_eq!(gs.step_stack_digest(), "swarming:-;swarming:-;masterchef:-;initselecting:-", "still waiting");
        gs.apply_action(Action::ConfirmSetup);
        assert_eq!(gs.step_stack_digest(), "initselecting:-", "leave() popped the copy");
    }

    /// U5.1 (bc9 s1198824, tape line 34): ParityRunner.stepStackDigest prints `getLabel()`, the
    /// IStepLabel VALUE, and two values are not their constant's name (IStepLabel.java:44,49):
    /// RETRY_DODGE = "dodgeAgain", KICK_TM_DOUBLE_ROLLED = "kickTeamMateDoubleRolled".
    #[test]
    fn step_stack_digest_names_a_label_by_its_java_value() {
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.current = Some(DriverStepEntry::new(Box::new(NoOpStep(StepId::InitMoving))));
        gs.stack.push(DriverStepEntry::labelled(Box::new(NoOpStep(StepId::KickTeamMate)), "KICK_TM_DOUBLE_ROLLED"));
        gs.stack.push(DriverStepEntry::labelled(Box::new(NoOpStep(StepId::MoveDodge)), "RETRY_DODGE"));
        assert_eq!(gs.step_stack_digest(), "initmoving:-;movedodge:dodgeagain;kickteammate:kickteammatedoublerolled");
    }

    /// R5.4b: each step's `toJsonValue` keys, as Java wrote them in the game-state dumps
    /// (`java_step_json_keys.json`, `scripts/gen_step_json_keys.py`): a step built by
    /// `make_step_for` writes every key Java always writes and none Java never writes. The step
    /// ids not ported yet are listed; the list only shrinks.
    #[test]
    fn step_json_writes_the_java_keys() {
        const NOT_PORTED: &[&str] = &[];
        // Keys of Java `Boolean` fields (JsonBooleanOption skips a null) and of fields Java writes
        // only when set: present in every dumped instance because the sequence had set them,
        // absent in a step fresh from the factory.
        const BOOLEAN_OBJECTS: &[(&str, &str)] = &[
            ("stab", "usingStab"), // StepStab.StepState.usingStab
            ("ejectPlayer", "foulerHasBall"), // StepEjectPlayer.StepState.foulerHasBall
            ("endTurn", "touchdown"), // StepEndTurn.fTouchdown
            ("endTurn", "argueTheCallChoiceAway"), // StepEndTurn.fArgueTheCallChoiceAway
            ("endTurn", "useStarOfTheShow"), // StepEndTurn.useStarOfTheShow
            ("buyInducements", "inducementGoldHome"), // StepBuyInducements.availableInducementGoldHome
            ("endTurn", "bribesChoiceHome"), // bb2016 StepEndTurn.fBribesChoiceHome (:87-91)
            ("endTurn", "bribesChoiceAway"), // bb2016 StepEndTurn.fBribesChoiceAway
            ("rightStuff", "thrownPlayerHasBall"), // StepRightStuff.fThrownPlayerHasBall (:66)
            ("buyCardsAndInducements", "inducementGoldHome"), // bb2020 :765 `!= null`
            ("referee", "injuryResultDefender"), // StepReferee writes it only when set
            ("passBlock", "oldPlayerStates"), // StepPassBlock :298 `fOldPlayerStates != null`
        ];
        let table: serde_json::Value = serde_json::from_str(include_str!("java_step_json_keys.json")).unwrap();
        let mut problems = Vec::new();
        let mut failing = Vec::new();
        for (edition, steps) in table.as_object().unwrap() {
            let rules = match edition.as_str() {
                "bb2016" => Rules::Bb2016, "bb2020" => Rules::Bb2020, _ => Rules::Bb2025,
            };
            for (name, keys) in steps.as_object().unwrap() {
                let id = crate::factory::step_id_factory::StepIdFactory::for_name(name)
                    .unwrap_or_else(|| panic!("unknown step id {name}"));
                let always: std::collections::BTreeSet<&str> = keys["always"].as_array().unwrap()
                    .iter().map(|k| k.as_str().unwrap()).collect();
                let sometimes: std::collections::BTreeSet<&str> = keys["sometimes"].as_array().unwrap()
                    .iter().map(|k| k.as_str().unwrap()).collect();
                let mut obj = serde_json::Map::new();
                make_step_for(id, rules).json_fields(rules, &mut obj);
                let written: std::collections::BTreeSet<&str> = obj.keys().map(|k| k.as_str()).collect();
                let missing: Vec<&&str> = always.difference(&written)
                    .filter(|k| !BOOLEAN_OBJECTS.contains(&(name.as_str(), **k))).collect();
                let extra: Vec<&&str> = written.iter().filter(|k| !always.contains(*k) && !sometimes.contains(*k)).collect();
                let key = format!("{edition}:{name}");
                if NOT_PORTED.contains(&key.as_str()) {
                    if missing.is_empty() && extra.is_empty() {
                        problems.push(format!("{key}: ported, remove it from NOT_PORTED"));
                    }
                    continue;
                }
                if !missing.is_empty() || !extra.is_empty() {
                    problems.push(format!("{key}: missing {missing:?}, extra {extra:?}"));
                    failing.push(format!("\"{key}\","));
                }
            }
        }
        assert!(problems.is_empty(), "{}\nfailing: {}", problems.join("\n"), failing.join(" "));
    }

    /// R5.4c: Java's `initFrom` read back. Every sample of `java_step_json_samples.json` (real
    /// Java step JSON from game-state dumps, `scripts/gen_step_json_samples.py`) decoded by
    /// `DriverStepEntry::from_json` and encoded again gives the sample back. The step ids whose
    /// `init_json_fields` is not ported yet are listed; the list only shrinks.
    #[test]
    fn step_json_reads_back_the_java_json() {
        const NOT_PORTED: &[&str] = &[];
        let table: serde_json::Value = serde_json::from_str(include_str!("java_step_json_samples.json")).unwrap();
        let mut problems = Vec::new();
        let mut failing = std::collections::BTreeSet::new();
        for (edition, steps) in table.as_object().unwrap() {
            let rules = match edition.as_str() {
                "bb2016" => Rules::Bb2016, "bb2020" => Rules::Bb2020, _ => Rules::Bb2025,
            };
            for (name, samples) in steps.as_object().unwrap() {
                let key = format!("{edition}:{name}");
                let mut ok = true;
                for sample in samples.as_array().unwrap() {
                    let entry = DriverStepEntry::from_json(rules, sample).unwrap();
                    let back = entry.to_json_value(rules, false);
                    if &back != sample {
                        ok = false;
                        if !NOT_PORTED.contains(&key.as_str()) {
                            let diff: Vec<String> = sample.as_object().unwrap().iter()
                                .filter(|(k, v)| back.get(*k) != Some(*v))
                                .map(|(k, v)| format!("{k}: java {v} rust {}", back.get(k).map(|b| b.to_string()).unwrap_or("-".into())))
                                .chain(back.as_object().unwrap().keys().filter(|k| !sample.as_object().unwrap().contains_key(*k))
                                    .map(|k| format!("{k}: extra")))
                                .collect();
                            problems.push(format!("{key}: {}", diff.join("; ")));
                        }
                    }
                }
                if !ok {
                    failing.insert(format!("\"{key}\","));
                } else if NOT_PORTED.contains(&key.as_str()) {
                    problems.push(format!("{key}: reads back, remove it from NOT_PORTED"));
                }
            }
        }
        problems.dedup();
        assert!(problems.is_empty(), "{}\nfailing: {}", problems.join("\n"),
            failing.into_iter().collect::<Vec<_>>().join(" "));
    }

    /// R5.4a: GameState.toJsonValue writes the stack top first (StepStack.push inserts at 0,
    /// :36) and each step as AbstractStep.toJsonValue (:222-228): Java step name, IStepLabel
    /// value, a fresh StepResult.
    #[test]
    fn game_state_json_lists_the_stack_top_first_with_abstract_step_keys() {
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.current = Some(DriverStepEntry::new(Box::new(NoOpStep(StepId::InitSelecting))));
        gs.stack.push(DriverStepEntry::labelled(Box::new(NoOpStep(StepId::EndSelecting)), "END_SELECTING"));
        gs.stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::StandUp))));
        let json = gs.to_json_value();
        let steps = json["stepStack"]["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0]["stepId"], "standUp");
        assert_eq!(steps[0]["label"], serde_json::Value::Null);
        assert_eq!(steps[1]["stepId"], "endSelecting");
        assert_eq!(steps[1]["label"], "endSelecting");
        assert_eq!(json["currentStep"]["stepId"], "initSelecting");
        assert_eq!(steps[1]["stepResult"], serde_json::json!({
            "nextAction": "continue", "nextActionParameter": null, "reportList": { "reports": [] },
            "sound": null, "synchronize": true,
        }));
        // A step that pushed a sequence and re-inserted itself under it (Java
        // pushCurrentStepOnStack + NEXT_STEP, e.g. StepBlitzTurn) keeps the NEXT_STEP result.
        let mut repushed = DriverStepEntry::new(Box::new(NoOpStep(StepId::BlitzTurn)));
        repushed.re_pushed = true;
        gs.stack.push(repushed);
        let json = gs.to_json_value();
        assert_eq!(json["stepStack"]["steps"][0]["stepResult"]["nextAction"], "nextStep");
        assert_eq!(json["currentStep"]["stepResult"]["nextAction"], "continue");
    }

    /// R5.4e: Java `GameState.initFrom` (:515-575) restores what `toJsonValue` (:473-511) wrote:
    /// saving and reloading a game in place leaves its JSON, its state hash, its step stack and
    /// its open prompt unchanged.
    #[test]
    fn reload_from_json_restores_the_saved_game_state() {
        let mut gs = new_game(1);
        let before = gs.to_json_value();
        let hash = gs.state_hash_str();
        let digest = gs.step_stack_digest();
        let prompt = format!("{:?}", gs.current_prompt());
        gs.reload_from_json().expect("reload");
        let after = gs.to_json_value();
        if before != after {
            for (k, v) in before["game"].as_object().unwrap() {
                if after["game"][k] != *v { eprintln!("game.{k}: {v} -> {}", after["game"][k]); }
            }
            for (k, v) in before.as_object().unwrap() {
                if k != "game" && after[k] != *v { eprintln!("{k}: {v} -> {}", after[k]); }
            }
        }
        assert_eq!(before, after);
        assert_eq!(gs.state_hash_str(), hash, "{}", ffb_model::util::state_hash::state_string(&gs.game));
        assert_eq!(gs.step_stack_digest(), digest);
        assert_eq!(format!("{:?}", gs.current_prompt()), prompt);
    }

    /// R5.4f: Java `GameState.initFrom` (:515-575) on a fresh GameState reads back what
    /// `toJsonValue` (:473-511) wrote: the same JSON, the same step stack, the same state hash.
    #[test]
    fn from_json_builds_the_saved_game_state() {
        let gs = new_game(3);
        let json = gs.to_json_value();
        let loaded = DriverGameState::from_json(&json, 3).expect("load");
        assert_eq!(loaded.to_json_value(), json);
        assert_eq!(loaded.step_stack_digest(), gs.step_stack_digest());
        assert_eq!(loaded.state_hash_str(), gs.state_hash_str());
        assert!(loaded.current_prompt().is_none(), "a loaded game waits for the coach's command");
    }

    /// R5.4d2: Java `PassState.toJsonValue` (:144-161) / `initFrom` (:164-184) over the game's
    /// pass state: catcher, result name, pass-skill flag, the thrower square as a FieldCoordinate
    /// object (FIELD_COORDINATE_THROWER is a JsonObjectOption), interceptor, deflection under
    /// INTERCEPTION_SUCCESSFUL, original bomber; a reload restores them.
    #[test]
    fn game_state_json_writes_and_reads_the_pass_state() {
        let mut gs = new_game(1);
        gs.game.pass_catcher_id = Some("c1".into());
        gs.game.pass_result = Some("INACCURATE".into());
        gs.game.pass_skill_used = true;
        gs.game.pass_thrower_coordinate = Some(ffb_model::types::FieldCoordinate::new(20, 5));
        gs.game.pass_interceptor_id = Some("i1".into());
        gs.game.interceptor_chosen = true;
        gs.game.pass_deflection_successful = true;
        gs.game.original_bombardier = Some("b1".into());
        let json = gs.to_json_value();
        let pass = &json["passState"];
        assert_eq!(pass["catcherId"], "c1");
        assert_eq!(pass["passResult"], "INACCURATE");
        assert_eq!(pass["passSkillUsed"], true);
        assert_eq!(pass["fieldCoordinateThrower"], serde_json::json!({ "x": 20, "y": 5 }));
        assert_eq!(pass["interceptorId"], "i1");
        assert_eq!(pass["interceptorChosen"], true);
        assert_eq!(pass["interceptionSuccessfull"], true);
        assert_eq!(pass["originalBomber"], "b1");
        gs.reload_from_json().expect("reload");
        assert_eq!(gs.game.pass_catcher_id.as_deref(), Some("c1"));
        assert_eq!(gs.game.pass_result.as_deref(), Some("INACCURATE"));
        assert!(gs.game.pass_skill_used && gs.game.interceptor_chosen && gs.game.pass_deflection_successful);
        assert_eq!(gs.game.pass_thrower_coordinate, Some(ffb_model::types::FieldCoordinate::new(20, 5)));
        assert_eq!(gs.game.pass_interceptor_id.as_deref(), Some("i1"));
        assert_eq!(gs.game.original_bombardier.as_deref(), Some("b1"));
    }

    /// R5.4d2: Java bb2025 StepPass.setParameter CATCHER_ID writes the PassState (:121-123); the
    /// driver hands every published parameter to `set_parameter_in_game` as well.
    #[test]
    fn step_pass_catcher_id_reaches_the_game_pass_state() {
        let mut gs = new_game(1);
        gs.stack.clear();
        gs.stack.push(DriverStepEntry::new(Box::new(crate::step::bb2025::pass::step_pass::StepPass::new(
            "end".into(), "missed".into(), "saved".into()))));
        gs.stack.publish(&StepParameter::CatcherId(Some("c9".into())), false, &mut gs.game);
        assert_eq!(gs.game.pass_catcher_id.as_deref(), Some("c9"));
    }

    #[test]
    fn step_stack_clear_empties_stack() {
        let mut stack = DriverStepStack::new();
        stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::NoOp))));
        stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::NoOp))));
        assert_eq!(stack.len(), 2);
        stack.clear();
        assert!(stack.is_empty());
    }

    /// Java GameState.cleanupStepStack:330-343: pop until the labelled step is on top; with no
    /// such step every popped step goes back.
    #[test]
    fn cleanup_step_stack_pops_to_the_label_or_restores() {
        let entry = |label: Option<&str>| {
            let mut e = DriverStepEntry::new(Box::new(NoOpStep(StepId::NoOp)));
            e.label = label.map(|l| l.to_owned());
            e
        };
        let mut stack = DriverStepStack::new();
        stack.push(entry(None));
        stack.push(entry(Some("END_MOVING")));
        stack.push(entry(None));
        stack.push(entry(None));
        stack.cleanup_step_stack("END_MOVING");
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.peek().unwrap().label.as_deref(), Some("END_MOVING"));
        stack.cleanup_step_stack("NOWHERE");
        assert_eq!(stack.len(), 2);
    }

    #[test]
    fn clear_step_stack_drops_stack_and_current() {
        let mut gs = new_game(1);
        // A fresh game is parked waiting on a prompt — `current` is populated.
        assert!(gs.current_prompt().is_some());
        gs.stack.push(DriverStepEntry::new(Box::new(NoOpStep(StepId::NoOp))));
        assert!(!gs.stack.is_empty());

        gs.clear_step_stack();

        assert!(gs.stack.is_empty());
        assert!(gs.current.is_none());
        assert!(gs.pending_prompt.is_none());
    }

    #[test]
    fn make_step_for_routes_bb2016_spectators_but_not_bb2025() {
        // bb2016 Spectators (2D6 + fame) is a different class from the mixed bb2020+ (1D3).
        // make_step_for must route it for bb2016 only; every other edition uses make_step unchanged.
        use ffb_model::enums::Rules;
        // Round-trips its id in all editions (sanity).
        assert_eq!(make_step_for(StepId::Spectators, Rules::Bb2016).id(), StepId::Spectators);
        assert_eq!(make_step_for(StepId::Spectators, Rules::Bb2025).id(), StepId::Spectators);
        // A non-overridden step is identical across editions (delegates to make_step).
        assert_eq!(make_step_for(StepId::Weather, Rules::Bb2016).id(), StepId::Weather);
        assert_eq!(make_step_for(StepId::Weather, Rules::Bb2025).id(), StepId::Weather);
        // BB2016 kickoff chain (1-square gust etc.) is routed to the bb2016 impls; all round-trip.
        for id in [StepId::KickoffScatterRoll, StepId::KickoffResultRoll, StepId::ApplyKickoffResult, StepId::CatchScatterThrowIn] {
            assert_eq!(make_step_for(id, Rules::Bb2016).id(), id, "bb2016 routing of {id:?}");
            assert_eq!(make_step_for(id, Rules::Bb2025).id(), id, "bb2025 passthrough of {id:?}");
        }
    }

    /// FINISH_BACKLOG §R4.1. Java builds a step through `StepFactory`: of the step classes whose
    /// `@RulesCollection` is the game's edition or COMMON, the edition's own class wins. The table
    /// `java_step_dispatch.tsv` (scripts/gen_step_dispatch_table.py) holds that choice for every
    /// StepId and edition; `make_step_for` must build the same class: same folder under `step/`
    /// (bb2016 / bb2020 / bb2025 / mixed / action / game / phase ...) and same type name.
    ///
    /// The differences still open are listed in `java_step_dispatch_open.txt`. The test fails when
    /// the list on disk is not exactly today's differences, so a routed step must be removed from
    /// it and no new difference can appear unnoticed. The port is done when the file is empty.
    /// Regenerate it after routing a step: `FFB_WRITE_DISPATCH_OPEN=1 cargo test -p ffb-engine
    /// make_step_for_matches_the_java_dispatch_table`, then read the diff.
    #[test]
    fn make_step_for_matches_the_java_dispatch_table() {
        use crate::factory::step_id_factory::StepIdFactory;
        use ffb_model::enums::Rules;
        let table = include_str!("java_step_dispatch.tsv");
        let mut open: Vec<String> = Vec::new();
        let mut rows = 0;
        for line in table.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let f: Vec<&str> = line.split('\t').collect();
            assert_eq!(f.len(), 4, "malformed row: {line}");
            let (java_id, java_name, edition, java_path) = (f[0], f[1], f[2], f[3]);
            rows += 1;
            let rules = match edition {
                "bb2016" => Rules::Bb2016,
                "bb2020" => Rules::Bb2020,
                "bb2025" => Rules::Bb2025,
                other => panic!("unknown edition {other}"),
            };
            // A class directly under `step/` (StepGotoLabel) has no folder; its Rust twin is a
            // module directly under `step` (`step::step_goto_label::StepGotoLabel`).
            let java_parts: Vec<&str> = java_path.split('/').collect();
            let java_dir = if java_parts.len() > 1 { java_parts[0] } else { "" };
            let java_class = java_parts[java_parts.len() - 1].trim_end_matches(".java");
            let id = StepIdFactory::for_name(java_name)
                .unwrap_or_else(|| panic!("StepIdFactory::for_name(\"{java_name}\") is None"));
            let step = make_step_for(id, rules);
            let full = step.type_name();
            let tail = full.strip_prefix("ffb_engine::step::").unwrap_or(full);
            let rust_parts: Vec<&str> = tail.split("::").collect();
            let rust_dir = if rust_parts.len() > 2 { rust_parts[0] } else { "" };
            let rust_type = rust_parts[rust_parts.len() - 1];
            if step.id() != id || rust_dir != java_dir || rust_type != java_class {
                open.push(format!("{java_id}\t{edition}\tjava={java_dir}/{java_class}\trust={rust_dir}/{rust_type}"));
            }
        }
        assert!(rows > 400, "table not read ({rows} rows)");
        open.sort();
        let now = open.join("\n") + "\n";
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/step/java_step_dispatch_open.txt");
        if std::env::var("FFB_WRITE_DISPATCH_OPEN").is_ok() {
            std::fs::write(path, &now).unwrap();
        }
        let on_disk = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        let was: std::collections::BTreeSet<&str> = on_disk.lines().collect();
        let is: std::collections::BTreeSet<&str> = now.lines().collect();
        let closed: Vec<&&str> = was.difference(&is).collect();
        let new: Vec<&&str> = is.difference(&was).collect();
        assert!(closed.is_empty() && new.is_empty(),
            "java_step_dispatch_open.txt is out of date ({} open now).\nNo longer different (remove):\n{closed:#?}\nNewly different (a regression, or add):\n{new:#?}",
            is.len());
    }

    #[test]
    fn make_step_for_routes_bb2016_penalty_shootout_to_the_bb2016_step() {
        // Java bb2016/end/StepPenaltyShootout: d6 + re-rolls left per team until unequal, ONE report,
        // NEXT_STEP at once. The mixed step (bb2020/bb2025) shows a dialog both coaches confirm.
        use crate::step::framework::{test_team, StepAction};
        use ffb_model::enums::Rules;
        use ffb_model::report::report_id::ReportId;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.half = 3;
        game.game_result.home.score = 1;
        game.game_result.away.score = 1;
        let mut rng = GameRng::new(7);
        let mut step = make_step_for(StepId::PenaltyShootout, Rules::Bb2016);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
        assert!(outcome.prompt.is_none());
        assert_eq!(game.game_result.home.score + game.game_result.away.score, 3);
        assert!(game.report_list.has_report(ReportId::PENALTY_SHOOTOUT));
    }

    #[test]
    fn push_end_game_sequence_pushes_seven_steps_and_drives_to_finished() {
        let mut gs = new_game(2);
        // 3.2.0 bb2025 EndGame: seven steps (ASSIGN_TOUCHDOWNS joins from the switch of that name).
        gs.game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        gs.clear_step_stack();
        gs.push_end_game_sequence(true);
        assert_eq!(gs.stack.len(), 7);
        gs.run_until_prompt();
        assert!(gs.is_finished());
    }

    /// Java AbstractStep CLIENT_CONCEDE_GAME: REQUESTED by the playing coach shows the concede
    /// dialog; CONFIRMED concedes for the playing team and runs the EndGame sequence; a request
    /// from the other coach does nothing.
    #[test]
    fn conceding_ends_the_game_for_the_playing_team() {
        use ffb_model::model::ConcedeGameStatus;
        let mut gs = new_game(2);
        gs.game.concession_possible = true;
        let home = gs.game.home_playing;
        assert!(!gs.concede_game(ConcedeGameStatus::REQUESTED, !home));
        assert!(!matches!(gs.game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConcedeGame(_))),
            "only the playing coach may concede");
        assert!(!gs.concede_game(ConcedeGameStatus::REQUESTED, home));
        assert!(matches!(gs.game.dialog_parameter,
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ConcedeGame(_))));
        assert!(!gs.concede_game(ConcedeGameStatus::DENIED, home));
        assert!(gs.game.dialog_parameter.is_none());
        assert!(gs.concede_game(ConcedeGameStatus::CONFIRMED, home));
        let (conceded, other) = if home { (&gs.game.game_result.home, &gs.game.game_result.away) }
            else { (&gs.game.game_result.away, &gs.game.game_result.home) };
        assert!(conceded.conceded && !other.conceded);
        assert!(!gs.game.concession_possible);
        assert!(gs.is_finished() || gs.current_prompt().is_some(), "the EndGame sequence ran");
    }

    #[test]
    fn finished_game_drops_leftover_stack_without_running_it() {
        // Java: a FINISHED game runs no further steps. Rust pushes end_game_sequence ON TOP of a
        // leftover (never-played) next-turn sequence; once EndGame flips the game to Finished the
        // driver must drop those leftover steps instead of popping them (a phantom cycle that
        // re-ran KO recovery / PlayerLoss corrupted the final state — seed 19).
        let mut gs = new_game(2);
        gs.clear_step_stack();
        // Leftover steps beneath the end-game push; each rolls a die if it ever runs.
        gs.stack.push(DriverStepEntry::new(Box::new(RngStep)));
        gs.stack.push(DriverStepEntry::new(Box::new(RngStep)));
        gs.push_end_game_sequence(true);
        let rng_before = gs.rng.call_count;
        gs.run_until_prompt();
        assert!(gs.is_finished(), "EndGame flipped the game to Finished");
        assert!(gs.stack.is_empty(), "leftover steps were dropped once finished");
        assert!(gs.current.is_none());
        assert_eq!(gs.rng.call_count, rng_before,
            "leftover RngSteps never ran — no dice rolled after the game ended");
    }

    /// Exhaustive replacement for the per-file `id_is_*` tests: every `StepId`
    /// variant constructs via `make_step` and round-trips its `id()`.
    /// The wildcard-free `match` below fails to compile when a variant is added
    /// or removed, forcing this list (and the pinned count) to be updated.
    #[test]
    fn make_step_round_trips_every_step_id() {
        macro_rules! all_step_ids {
            ($($v:ident),* $(,)?) => {{
                #[allow(dead_code)]
                fn assert_exhaustive(id: StepId) {
                    match id { $(StepId::$v => {}),* }
                }
                [$(StepId::$v),*]
            }};
        }
        let ids = all_step_ids![
            InitStartGame, Spectators, Weather, Kickoff, Setup, KickoffScatterRoll, KickoffResultRoll,
            ApplyKickoffResult, EndKickoff, CoinChoice, ReceiveChoice, Touchback, InitSelecting, EndSelecting,
            InitActivation, StandUp, JumpUp, ResetFumblerooskie, InitMoving, Move, GoForIt, MoveDodge,
            FallDown, EndMoving, InitBlocking, BlockRoll, BlockChoice, BlockDodge, Pushback, Followup,
            BothDown, EndBlocking, DropFallingPlayers, PlaceBall, InitFouling, Foul, Referee, Bribes,
            EjectPlayer, EndFouling, InitPassing, Pass, DispatchPassing, Intercept, ResolvePass, HandOver,
            MissedPass, EndPassing, PickUp, CatchScatterThrowIn, Apothecary, EndTurn,
            EndGame, Mvp, NoOp, GotoLabel, NextStep, AlwaysHungry, DispatchScatterPlayer, EndScatterPlayer,
            EndThrowTeamMate, InitScatterPlayer, InitThrowTeamMate, RightStuff, ThrowTeamMate, FumbleTtmPass,
            InitKickoff, KickoffScatterRollAskAfter, KickoffAnimation, KickoffReturn, BuyCardsAndInducements,
            BuyInducements, BuyCards, PettyCash, BlitzTurn, Jump, Swarming, HypnoticGaze, Shadowing,
            BlockChainsaw, BreatheFire, Chomp, HitAndRun, Trickster, Juggernaut, BlockBallAndChain, MoveBallAndChain,
            DivingTackle, Dauntless, DauntlessMultiple, DoubleStrength, SetDefender, Stab, HandleDropPlayerContext,
            FoulChainsaw, FoulAppearance, FoulAppearanceMultiple, AnimalSavagery, Animosity, BoneHead,
            ReallyStupid, WildAnimal, TakeRoot, ForgoneStalling, CheckStalling, StallingPlayer, AutoGazeZoat,
            BalefulHex, BlackInk, Bombardier, Horns, GettingEven, ProjectileVomit, QuickBite, RaidingParty,
            SafeThrow, Swoop, Tentacles, Treacherous, UnchannelledFury, WisdomOfTheWhiteDwarf, Wrestle,
            HailMaryPass, PassBlock, DumpOff, DispatchDumpOff, InitInducement, EndInducement, WeatherMage,
            Wizard, ThrowARock, InitKickTeamMate, EndKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled,
            AssignTouchdowns, InitEndGame, Winnings, PlayerLoss, FanFactor, DedicatedFans, MasterChef,
            RiotousRookies, Prayer, Prayers, InitPunt, PuntDirection, PuntDistance, EndPunt,
            InitBomb, EndBomb, ResolveBomb, Bombardier2, SelectGazeTarget, SelectGazeTargetEnd, LookIntoMyEyes,
            InitLookIntoMyEyes, ApothecaryMultiple, BlockRollMultiple, MultipleBlockFork, ReportStabInjury, NextStepAndRepeat,
            InitFeeding, EndFeeding, EatTeamMate, AllYouCanEat, InitFuriousOutburst, FirstMoveFuriousOutburst,
            SecondMoveFuriousOutburst, EndFuriousOutburst, SpecialEffect, ConsumeParameter, SetActingPlayerAndTeam,
            SetActingTeam, StateMultipleRolls, SteadyFooting, PickMeUp, PileDriver, CatchOfTheDay,
            DropActingPlayer, DropDivingTackler, ThenIStartedBlastin, EndThenIStartedBlastin, ThrowKeg,
            EndThrowKeg, BlockStatistics, SelectBlitzTarget, SelectBlitzTargetEnd, RemoveTargetSelectionState,
            ResetToMove, PenaltyShootout, TrapDoor, Pro, BloodLust, PlayCard, CloudBurster,
            // §U1.5 upstream steps
            IllCarryYou, PlaceCarriedPlayer,
            // §U1.5 groups 6-12
            RecheckExplodeSkill,
            // §U1.5 groups wisdom-prayers-grit
            DwarfenWisdom,
            // §U1.5 group squig rage
            SquigRage, EndSquigRage,
        ];
        assert_eq!(ids.len(), 196 + 2 + 1 + 1 + 2, "StepId variant count changed - update this list and pin");
        for id in ids {
            assert_eq!(make_step(id).id(), id, "make_step({id:?}) built a step with a mismatched id");
        }
    }
}
