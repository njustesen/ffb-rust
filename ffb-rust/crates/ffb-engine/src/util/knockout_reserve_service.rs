//! 1:1 translation of upstream `com.fumbbl.ffb.server.util.bb2025.KnockoutReserveService`
//! (§U1.5 BRETONNIAN_PASTRIES, PR #381 merged af63f5f66 on master 2026-12-05; text at the head
//! 25e2eec3e). Not in 3.2.0: only the switch-gated bb2025 StepApothecary /
//! StepApothecaryMultiple call it.
//!
//! Offers and resolves inducements with `Usage::KNOCKOUT_RESERVE` (Bretonnian Pastries): once a
//! player is Knocked Out, the coach of the player's team may use the inducement to move the
//! player to the Reserves box on a successful roll. The inducement is offered in the apothecary
//! dialog, together with the apothecaries if the coach is asked about them, or on its own if not.
//!
//! Java's `isAnswer` also checks `UtilServerSteps.checkCommandIsFromPlayerTeam`; Rust actions
//! carry no sender, so that check is the server's (`apothecary_answer_reaches_step`, from the
//! APOTHECARY_SENDER switch, which ships in the same merge).

use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::dialog::dialog_use_apothecary_parameter::DialogUseApothecaryParameter;
use ffb_model::enums::{ApothecaryStatus, PlayerState, PS_RESERVE};
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::inducement_set::InducementSet;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::bb2025::report_bretonnian_pastries_roll::ReportBretonnianPastriesRoll;
use ffb_model::util::rng::GameRng;

use crate::injury::InjuryResult;

/// Java `availableInducement(set)` (:37-39): the knockout reserve inducement of the set that
/// still has uses left.
pub fn available_inducement(inducement_set: &InducementSet) -> Option<String> {
    inducement_set.for_usage(Usage::KNOCKOUT_RESERVE)
        .filter(|t| inducement_set.has_uses_left(t))
        .map(str::to_string)
}

/// Java `isEligible(injuryResult)` (:44-46): the injury is a knock out.
pub fn is_eligible(injury_result: &InjuryResult) -> bool {
    injury_result.injury_context.is_knocked_out()
}

/// Java `inducementFor(injuryResult, set)` (:51-53).
pub fn inducement_for(injury_result: &InjuryResult, inducement_set: &InducementSet) -> Option<String> {
    if is_eligible(injury_result) { available_inducement(inducement_set) } else { None }
}

/// Java `offerWithoutApothecary(step, injuryResult, type)` (:59-65): the apothecary dialog with
/// the inducement as the only option, to the coach of the injured player; WAIT_FOR_PASTRIES_USE,
/// CONTINUE. Returns the prompt of the shown dialog (the caller returns `cont()` with it).
pub fn offer_without_apothecary(game: &mut Game, injury_result: &mut InjuryResult, inducement_type: &str) -> AgentPrompt {
    let ctx = &mut injury_result.injury_context;
    let player_id = ctx.defender_id.clone().unwrap_or_default();
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
        DialogParameter::UseApothecary(DialogUseApothecaryParameter {
            player_id: Some(player_id.clone()),
            player_state: ctx.injury,
            serious_injury: ctx.serious_injury,
            apothecary_types: Vec::new(),
            knockout_reserve_inducement: Some(inducement_type.to_string()),
        }), true);
    ctx.apothecary_status = ApothecaryStatus::WaitForPastriesUse;
    AgentPrompt::UseApothecary { player_id, apothecary_type: "team".to_string() }
}

/// Java `isAnswer(gameState, receivedCommand, injuredPlayer)` (:72-79) for a CLIENT_USE_INDUCEMENT:
/// the first player id is the injured player, the type carries KNOCKOUT_RESERVE. (The sender
/// check is the server's, see the module doc.)
pub fn is_answer(game: &Game, inducement_type: Option<&str>, player_ids: &[String], injured_player_id: &str) -> bool {
    player_ids.first().is_some_and(|p| p == injured_player_id)
        && inducement_type.is_some_and(|t| has_usage(game, t, Usage::KNOCKOUT_RESERVE))
}

/// The game's `InducementTypeFactory.forName`: the edition's collection as the game's server
/// revision has it.
fn inducement_type_in(game: &Game, name: &str) -> Option<ffb_model::inducement::inducement_collection::InducementTypeEntry> {
    let _loading = ffb_model::model::server_revision::LoadingRevision::set(game.server_revision);
    ffb_model::factory::inducement_type_factory::for_name_in(game.rules, name)
}

/// Java `inducementType.hasUsage(usage)` for an inducement type named in a command, looked up as
/// the game's server revision has the edition's collection. An unknown name has no usage.
pub fn has_usage(game: &Game, inducement_type: &str, usage: Usage) -> bool {
    inducement_type_in(game, inducement_type).is_some_and(|t| t.usages.contains(&usage))
}

/// Java `decline(injuryResult)` (:84-86).
pub fn decline(injury_result: &mut InjuryResult) {
    injury_result.injury_context.apothecary_status = ApothecaryStatus::DoNotUsePastries;
}

/// Java `resetOffer(injuryResult)` (:93-101): WAIT_FOR_APOTHECARY_USE -> DO_REQUEST,
/// WAIT_FOR_PASTRIES_USE -> NO_APOTHECARY, other statuses kept.
pub fn reset_offer(injury_result: &mut InjuryResult) {
    let ctx = &mut injury_result.injury_context;
    match ctx.apothecary_status {
        ApothecaryStatus::WaitForApothecaryUse => ctx.apothecary_status = ApothecaryStatus::DoRequest,
        ApothecaryStatus::WaitForPastriesUse => ctx.apothecary_status = ApothecaryStatus::NoApothecary,
        _ => {}
    }
}

/// Java `use(step, injuryResult, injuredPlayer, inducementType, inducementSet)` (:111-130): the
/// offer is reset; the inducement (of the injured player's team) is consumed, ReportInducement,
/// a d6, ReportBretonnianPastriesRoll; on MINIMUM_ROLL or more the injury becomes RESERVE and the
/// status USE_PASTRIES. Returns whether the roll succeeded.
pub fn use_inducement(
    game: &mut Game,
    rng: &mut GameRng,
    injury_result: &mut InjuryResult,
    injured_player_id: &str,
    inducement_type: Option<&str>,
) -> bool {
    reset_offer(injury_result);
    let Some(t) = inducement_type
        .and_then(|t| inducement_type_in(game, t))
        .filter(|t| t.usages.contains(&Usage::KNOCKOUT_RESERVE))
    else {
        return false;
    };
    let home = game.team_home.has_player(injured_player_id);
    let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
    let td = if home { &mut game.turn_data_home } else { &mut game.turn_data_away };
    if !crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(&t.id, 1, &mut td.inducement_set) {
        return false;
    }
    game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(team_id.clone(), t.id.clone(), 1));
    let roll = rng.d6();
    let successful = roll >= ReportBretonnianPastriesRoll::MINIMUM_ROLL;
    game.report_list.add(ReportBretonnianPastriesRoll::new(Some(team_id), Some(injured_player_id.to_string()), roll, successful));
    if successful {
        injury_result.injury_context.set_injury(PlayerState::new(PS_RESERVE));
        injury_result.injury_context.apothecary_status = ApothecaryStatus::UsePastries;
    }
    successful
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, PS_KNOCKED_OUT};
    use ffb_model::inducement::inducement::Inducement;
    use ffb_model::model::server_revision::{LoadingRevision, ServerRevision};

    fn game_with_pastries(n: i32) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "home_0".into(), name: "home_0".into(), ..Default::default()
        });
        game.server_revision = ServerRevision::newest();
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("bretonnianPastries", n, vec![Usage::KNOCKOUT_RESERVE]));
        game
    }

    fn knocked_out(player: &str) -> InjuryResult {
        let mut ir = InjuryResult::new(ffb_model::enums::ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some(player.to_string());
        ir.injury_context.set_injury(PlayerState::new(PS_KNOCKED_OUT));
        ir.injury_context.apothecary_status = ApothecaryStatus::WaitForPastriesUse;
        ir
    }

    fn rng(roll: i32) -> GameRng {
        let mut rng = GameRng::new(1);
        rng.add_test_roll(ffb_model::util::rng::GENERAL_DICE_CATEGORY, roll);
        rng
    }

    /// Java `inducementFor`: offered for a knock out with uses left, not for a casualty or a
    /// used-up inducement.
    #[test]
    fn the_inducement_is_offered_for_a_knock_out_with_uses_left() {
        let game = game_with_pastries(1);
        let set = &game.turn_data_home.inducement_set;
        assert_eq!(inducement_for(&knocked_out("home_0"), set).as_deref(), Some("bretonnianPastries"));
        let mut cas = knocked_out("home_0");
        cas.injury_context.set_injury(PlayerState::new(ffb_model::enums::PS_BADLY_HURT));
        assert_eq!(inducement_for(&cas, set), None);
        assert_eq!(inducement_for(&knocked_out("home_0"), &InducementSet::default()), None);
    }

    /// Java `use` :111-130 + `resetOffer`: a 2+ puts the player in Reserves (USE_PASTRIES) and
    /// spends the inducement with both reports; a 1 spends it too but resets the offer.
    #[test]
    fn a_two_moves_the_player_to_reserves_and_a_one_resets_the_offer() {
        let _loading = LoadingRevision::set(ServerRevision::newest());
        let mut game = game_with_pastries(2);
        let mut ir = knocked_out("home_0");
        assert!(use_inducement(&mut game, &mut rng(2), &mut ir, "home_0", Some("bretonnianPastries")));
        assert_eq!(ir.injury_context.apothecary_status, ApothecaryStatus::UsePastries);
        assert_eq!(ir.injury_context.injury.map(|s| s.base()), Some(PS_RESERVE));
        assert_eq!(game.turn_data_home.inducement_set.get("bretonnianPastries").unwrap().get_uses(), 1);
        let ids: Vec<_> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert!(ids.ends_with(&[ffb_model::report::report_id::ReportId::INDUCEMENT,
                                ffb_model::report::report_id::ReportId::BRETONNIAN_PASTRIES_ROLL]), "{ids:?}");
        let mut ir = knocked_out("home_0");
        assert!(!use_inducement(&mut game, &mut rng(1), &mut ir, "home_0", Some("bretonnianPastries")));
        assert_eq!(ir.injury_context.apothecary_status, ApothecaryStatus::NoApothecary);
        assert_eq!(ir.injury_context.injury.map(|s| s.base()), Some(PS_KNOCKED_OUT));
        // used up: nothing is rolled
        let mut ir = knocked_out("home_0");
        assert!(!use_inducement(&mut game, &mut rng(6), &mut ir, "home_0", Some("bretonnianPastries")));
        assert_eq!(ir.injury_context.apothecary_status, ApothecaryStatus::NoApothecary);
    }

    /// U9.3: u14head KnockoutReserveService.java:120-124 with ReportBretonnianPastriesRoll
    /// .MINIMUM_ROLL = 2 (:23): the report carries the injured player's team, the player, the d6
    /// and `roll >= 2`.
    #[test]
    fn the_pastries_roll_report_carries_team_player_roll_and_success() {
        use ffb_model::report::i_report::IReport;
        use ffb_model::report::report_id::ReportId;
        let _loading = LoadingRevision::set(ServerRevision::at("u14head").unwrap());
        for (roll, successful) in [(1, false), (2, true), (6, true)] {
            let mut game = game_with_pastries(1);
            game.server_revision = ServerRevision::at("u14head").unwrap();
            let mut ir = knocked_out("home_0");
            assert_eq!(use_inducement(&mut game, &mut rng(roll), &mut ir, "home_0", Some("bretonnianPastries")), successful);
            let reports: Vec<_> = game.report_list.get_reports().iter()
                .filter(|r| r.get_id() == ReportId::BRETONNIAN_PASTRIES_ROLL).filter_map(|r| r.to_json()).collect();
            assert_eq!(reports.len(), 1);
            let r = &reports[0];
            assert_eq!((r["teamId"].as_str(), r["playerId"].as_str(), r["roll"].as_i64(), r["successful"].as_bool()),
                (Some(game.team_home.id.as_str()), Some("home_0"), Some(roll as i64), Some(successful)), "roll {roll}");
        }
    }

    /// Java `isAnswer`: for the injured player, with a KNOCKOUT_RESERVE type.
    #[test]
    fn an_answer_names_the_injured_player_and_the_pastries() {
        let _loading = LoadingRevision::set(ServerRevision::newest());
        let game = game_with_pastries(1);
        let p = vec!["home_0".to_string()];
        assert!(is_answer(&game, Some("bretonnianPastries"), &p, "home_0"));
        assert!(!is_answer(&game, Some("bretonnianPastries"), &["home_1".to_string()], "home_0"));
        assert!(!is_answer(&game, Some("bribes"), &p, "home_0"));
        assert!(!is_answer(&game, None, &p, "home_0"));
        assert!(!is_answer(&game, Some("bretonnianPastries"), &[], "home_0"));
    }
}
