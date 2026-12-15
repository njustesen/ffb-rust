// Utility helpers — partial 1:1 translations of com.fumbbl.ffb.server.util.*
// and mechanic calculators; see TRANSLATION_TRACKER.md.

pub mod rng;
pub mod agility_calc;
pub mod block_dice_calc;
pub mod block_result_calc;
pub mod catch_calc;
pub mod foul_calc;
pub mod kickoff_event_calc;
pub mod movement_calc;
pub mod pass_calc;
pub mod passing_distance_calc;
pub mod post_match_calc;
pub mod roll_calc;
pub mod scatter_calc;
pub mod server_util_block;
pub mod server_util_player;
pub mod special_roll_calc;
pub mod stat_calc;
pub mod throw_in_calc;
pub mod util_server_cards;
pub mod util_server_catch_scatter_throw_in;
pub mod util_server_db;
pub mod util_server_dialog;
pub mod util_server_game;
pub mod util_server_inducement_use;
pub mod util_server_player_move;
pub mod util_server_player_swoop;
pub mod util_server_pushback;
pub mod util_range_ruler;
pub mod util_server_re_roll;
pub mod util_server_setup;
pub mod util_server_start_game;
pub mod util_server_timer;
pub mod weather_calc;
/// Upstream after 3.2.0 (§U1.5 TURN_ACTION_LIMIT / FEEDING_VICTIM_SERVICE).
pub mod turn_action_limit_service;
pub mod feeding_victim_service;
pub mod offered_skill_service;
pub mod agility_modifier_selection_service;
pub mod dodge_modifier_selection_service;
pub mod pickup_modifier_selection_service;
pub mod optional_roll_modifier_service;
pub mod catch_modifier_selection_service;
pub mod interception_modifier_selection_service;
pub mod right_stuff_modifier_selection_service;
pub mod jump_up_modifier_selection_service;
pub mod jump_modifier_selection_service;
/// Upstream after 3.2.0 (§U1.5 BRETONNIAN_PASTRIES): bb2025 KnockoutReserveService.
pub mod knockout_reserve_service;
/// Upstream after 3.2.0 (§U1.5 TRICKSTER_GAZE): bb2025 TricksterService.
pub mod trickster_service;

pub use server_util_block::ServerUtilBlock;
pub use util_server_player_move::UtilServerPlayerMove;
