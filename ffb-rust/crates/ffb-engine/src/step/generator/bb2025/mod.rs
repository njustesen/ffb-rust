pub mod activation_sequence_builder;

/// The server revision a bb2025 generator is built with: `game.server_revision` for a BB2025
/// game, `ServerRevision::base()` otherwise. The upstream switches gate changes to the
/// `generator/bb2025` classes, which Java builds only for BB2025 games; the Rust generators are
/// also reached for other editions from shared steps, where no switch may change the sequence.
pub fn bb2025_revision(game: &ffb_model::model::game::Game) -> ffb_model::model::server_revision::ServerRevision {
    if game.rules == ffb_model::enums::Rules::Bb2025 {
        game.server_revision
    } else {
        ffb_model::model::server_revision::ServerRevision::base()
    }
}
pub mod auto_gaze_zoat;
pub mod baleful_hex;
pub mod black_ink;
pub mod blitz_block;
pub mod blitz_move;
pub mod block;
pub mod bomb;
pub mod carried_player_scatter;
pub mod catch_of_the_day;
pub mod ill_carry_you;
pub mod squig_rage;
pub mod end_game;
pub mod end_player_action;
pub mod end_turn;
pub mod foul;
pub mod furious_outburst;
pub mod kickoff;
pub mod look_into_my_eyes;
pub mod move_;
pub mod multi_block;
pub mod pass;
pub mod punt;
pub mod raiding_party;
pub mod scatter_player;
pub mod select;
pub mod select_blitz_target;
pub mod special_effect;
pub mod start_game;
pub mod then_i_started_blastin;
pub mod throw_a_rock;
pub mod throw_keg;
pub mod throw_team_mate;
pub mod treacherous;

pub use activation_sequence_builder::ActivationSequenceBuilder;
pub use auto_gaze_zoat::AutoGazeZoat;
pub use baleful_hex::BalefulHex;
pub use black_ink::BlackInk;
pub use blitz_block::BlitzBlock;
pub use blitz_move::BlitzMove;
pub use block::Block;
pub use bomb::Bomb;
pub use catch_of_the_day::CatchOfTheDay;
pub use end_game::EndGame;
pub use end_player_action::EndPlayerAction;
pub use end_turn::EndTurn;
pub use foul::Foul;
pub use furious_outburst::FuriousOutburst;
pub use kickoff::Kickoff;
pub use look_into_my_eyes::LookIntoMyEyes;
pub use move_::Move;
pub use multi_block::MultiBlock;
pub use pass::Pass;
pub use punt::Punt;
pub use raiding_party::RaidingParty;
pub use scatter_player::ScatterPlayer;
pub use select::Select;
pub use select_blitz_target::SelectBlitzTarget;
pub use special_effect::SpecialEffect;
pub use start_game::StartGame;
pub use then_i_started_blastin::ThenIStartedBlastin;
pub use throw_a_rock::ThrowARock;
pub use throw_keg::ThrowKeg;
pub use throw_team_mate::ThrowTeamMate;
pub use treacherous::Treacherous;
