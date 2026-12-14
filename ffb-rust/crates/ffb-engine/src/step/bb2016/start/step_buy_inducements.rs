/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.start.StepBuyInducements`.
///
/// Step in start game sequence to buy inducements (BB2016).
/// - Receives INDUCEMENT_GOLD_HOME / INDUCEMENT_GOLD_AWAY from preceding StepBuyCards.
/// - If INDUCEMENTS option disabled: skip to leaveStep.
/// - If USE_PREDEFINED_INDUCEMENTS: auto-apply team inducement sets.
/// - If gold < 50,000: mark that team done.
/// - Shows dialog for each team still buying.
/// - On CLIENT_BUY_INDUCEMENTS: apply inducement set, add star players / mercenaries.
/// - leaveStep: push Inducement + RiotousRookies sequences; record petty_cash_used.
///
/// Receives: INDUCEMENT_GOLD_HOME, INDUCEMENT_GOLD_AWAY.
///
/// The catalog is data-driven from `data/inducements/bb2016_inducements.json` (see
/// `util_inducement_catalog`) rather than a ported `InducementTypeFactory`. Dialogs are shown
/// sequentially (home first, then away) via `AgentPrompt::BuyInducements`; `USE_PREDEFINED_INDUCEMENTS`
/// still auto-skips (predefined-set application is out of scope for this pass).
/// Star players and mercenaries: `Action::BuyInducements` carries the command's star-player and
///   mercenary position ids (+ mercenary skills); they are hired with `add_star_players` /
///   `add_mercenaries` as Java's `handleCommand` does.
use std::collections::HashMap;
use ffb_model::enums::{InducementPhase, PlayerType, PlayerState, PS_RESERVE};
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::skill_def::SkillId;
use ffb_model::model::turn_data::TurnData;
use ffb_model::option::game_option_id::{
    INDUCEMENTS, USE_PREDEFINED_INDUCEMENTS, ALLOW_STAR_ON_BOTH_TEAMS,
    INDUCEMENT_MERCENARIES_EXTRA_COST, INDUCEMENT_MERCENARIES_SKILL_COST,
};
use ffb_model::option::util_game_option::{is_option_enabled, get_int_option};
use ffb_model::report::report_double_hired_star_player::ReportDoubleHiredStarPlayer;
use crate::step::game::start::util_inducement_catalog::{offered_players, roster_of};
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::common::inducement::{Inducement, InducementParams};
use crate::step::generator::common::riotous_rookies::RiotousRookies;
use crate::step::game::start::util_inducement_sequence::UtilInducementSequence;

const MINIMUM_PETTY_CASH_FOR_INDUCEMENTS: i32 = 50_000;

/// §Q2.8: what the bb2016 buy dialog offers -- the InducementTypeFactory types with a cost option,
/// availability > 0 and not `card`, priced by `getActualCostId(team)`.
fn offered_inducements(game: &Game, team: &ffb_model::model::team::Team) -> Vec<(String, i32)> {
    ffb_model::factory::inducement_type_factory::all_types_in(game.rules)
        .into_iter()
        .filter(|t| t.id != "card" && t.availability(team, &game.options) > 0)
        .filter_map(|t| t.actual_cost_id(team)
            .map(|cost_id| (t.id.clone(), ffb_model::option::util_game_option::get_int_option(game, cost_id))))
        .collect()
}

/// Java: `StepBuyInducements` (bb2016/start).
pub struct StepBuyInducements {
    /// Java: `fInducementGoldHome`
    inducement_gold_home: i32,
    /// Java: `fInducementGoldAway`
    inducement_gold_away: i32,
    /// Java: `fInducementsSelectedHome`
    inducements_selected_home: bool,
    /// Java: `fInducementsSelectedAway`
    inducements_selected_away: bool,
    /// Java: `fGoldUsedHome`
    gold_used_home: i32,
    /// Java: `fGoldUsedAway`
    gold_used_away: i32,
    /// Java: `fReportedHome`
    reported_home: bool,
    /// Java: `fReportedAway`
    reported_away: bool,
}

impl StepBuyInducements {
    pub fn new() -> Self {
        Self {
            inducement_gold_home: 0,
            inducement_gold_away: 0,
            inducements_selected_home: false,
            inducements_selected_away: false,
            gold_used_home: 0,
            gold_used_away: 0,
            reported_home: false,
            reported_away: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: if (!INDUCEMENTS) → leaveStep (skip inducement buying entirely)
        if !is_option_enabled(game, INDUCEMENTS) {
            self.inducements_selected_home = true;
            self.inducements_selected_away = true;
            return self.leave_step(game);
        }

        // Java :160-190: with USE_PREDEFINED_INDUCEMENTS the team's predefined InducementSet (read
        // from an <inducementSet> in the team XML; the parity teams have none, so Java's
        // `getInducementSet()` is null and nothing is applied) is added and its gold counted as
        // used -- and then, unlike the plain branch, there is NO minimum-gold check: the step goes
        // on to the reports and the buy dialog all the same (bb2016 human_sk, options gate: Java
        // asked and the biased agents bought, Rust skipped the step). The predefined sets
        // themselves need a Rust Team inducement set (HARDENING §Q2.10).
        if !is_option_enabled(game, USE_PREDEFINED_INDUCEMENTS) {
            // Auto-skip if under minimum.
            if self.inducement_gold_home < MINIMUM_PETTY_CASH_FOR_INDUCEMENTS {
                self.inducements_selected_home = true;
            }
            if self.inducement_gold_away < MINIMUM_PETTY_CASH_FOR_INDUCEMENTS {
                self.inducements_selected_away = true;
            }
        }

        // Java: if (fInducementsSelectedHome && !fReportedHome) { fReportedHome = true; addReport(generateReport(home)); }
        if self.inducements_selected_home && !self.reported_home {
            self.reported_home = true;
            let report = self.generate_report(game, true);
            game.report_list.add(report);
        }
        if self.inducements_selected_away && !self.reported_away {
            self.reported_away = true;
            let report = self.generate_report(game, false);
            game.report_list.add(report);
        }

        if self.inducements_selected_home && self.inducements_selected_away {
            return self.leave_step(game);
        }

        // Java: when neither team has decided, the HIGHER-TV team (TeamResult values, strict `>`,
        // so away on a tie) is asked first; otherwise whichever team is still open.
        let home_first = if !self.inducements_selected_home && !self.inducements_selected_away {
            game.game_result.home.team_value > game.game_result.away.team_value
        } else {
            !self.inducements_selected_home
        };
        // The dialog's star-player and mercenary tables are read off the roster, as the client does.
        // Java :200-213: `showDialog(new DialogBuyInducementsParameter(teamId, gold), false)` -- the
        // dialog goes on the game (U6.2 compares it with Java's).
        let (dialog_team_id, dialog_gold) = if home_first {
            (game.team_home.id.clone(), self.inducement_gold_home)
        } else {
            (game.team_away.id.clone(), self.inducement_gold_away)
        };
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::BuyInducements(
                ffb_model::dialog::dialog_buy_inducements_parameter::DialogBuyInducementsParameter {
                    team_id: Some(dialog_team_id),
                    available_gold: dialog_gold,
                }),
            false,
        );
        let (team, budget) = if home_first {
            (&game.team_home, self.inducement_gold_home)
        } else {
            (&game.team_away, self.inducement_gold_away)
        };
        let available = offered_inducements(game, team);
        let (star_players, mercenaries, mercenary_skill_cost) = offered_players(game, team);
        StepOutcome::cont().with_prompt(AgentPrompt::BuyInducements {
            team_id: team.id.clone(),
            available,
            budget,
            star_players,
            mercenaries,
            mercenary_skill_cost,
            // bb2016's buy step hires no Infamous Coaching Staff.
            staff: Vec::new(),
        })
    }

    /// Java: `generateReport(Team)` — tallies inducement/star/mercenary counts bought by the
    /// team and reports the gold spent.
    fn generate_report(&self, game: &Game, home: bool) -> ffb_model::report::bb2016::report_inducements_bought::ReportInducementsBought {
        use ffb_model::report::bb2016::report_inducements_bought::ReportInducementsBought;
        let (team_id, inducement_set, gold_used) = if home {
            (game.team_home.id.clone(), &game.turn_data_home.inducement_set, self.gold_used_home)
        } else {
            (game.team_away.id.clone(), &game.turn_data_away.inducement_set, self.gold_used_away)
        };
        let mut nr_of_inducements = 0;
        let mut nr_of_stars = 0;
        let mut nr_of_mercenaries = 0;
        for inducement in inducement_set.get_inducements() {
            if inducement.has_usage(Usage::STAR) {
                nr_of_stars = inducement.get_value();
            } else if inducement.has_usage(Usage::LONER) {
                nr_of_mercenaries = inducement.get_value();
            } else {
                nr_of_inducements += inducement.get_value();
            }
        }
        ReportInducementsBought::new(team_id, nr_of_inducements, nr_of_stars, nr_of_mercenaries, gold_used)
    }

    fn leave_step(&self, game: &mut Game) -> StepOutcome {
        let home_tv = game.game_result.home.team_value;
        let away_tv = game.game_result.away.team_value;
        let (first_home, second_home) = if home_tv > away_tv { (true, false) } else { (false, true) };
        let seq1 = Inducement::build_sequence(&InducementParams {
            inducement_phase: InducementPhase::AfterInducementsPurchased,
            home_team: first_home,
            check_forgo: false,
        });
        let seq2 = Inducement::build_sequence(&InducementParams {
            inducement_phase: InducementPhase::AfterInducementsPurchased,
            home_team: second_home,
            check_forgo: false,
        });
        let seq_rr = RiotousRookies::build_sequence();
        // Java: restGold = max(0, inducementGold - goldUsed);
        //       setPettyCashUsed(max(0, calculateInducementGold(game, side) - restGold))
        // i.e. only the gold actually SPENT counts as used petty cash (0 when nothing is bought).
        let rest_home = (self.inducement_gold_home - self.gold_used_home).max(0);
        let max_home = UtilInducementSequence::calculate_inducement_gold(Some(game), true);
        game.game_result.home.petty_cash_used = (max_home - rest_home).max(0);
        let rest_away = (self.inducement_gold_away - self.gold_used_away).max(0);
        let max_away = UtilInducementSequence::calculate_inducement_gold(Some(game), false);
        game.game_result.away.petty_cash_used = (max_away - rest_away).max(0);
        StepOutcome::next().push_seq(seq1).push_seq(seq2).push_seq(seq_rr)
    }

    /// Java: `addStarPlayers(Team, String[] positionIds)` -- hires the roster's star positions:
    /// a new player per position (id `<teamId>S<n>`, the position's name, the next shirt number,
    /// type from the position), put into the reserve box. A star the other team already fields
    /// (matched by name) is, unless ALLOW_STAR_ON_BOTH_TEAMS, not hired: one star is taken off
    /// both teams' STAR inducement and `ReportDoubleHiredStarPlayer` is added.
    ///
    /// Unlike bb2020 / bb2025, the bb2016 step does NOT take the star off the other team's server
    /// model: it only sends the clients `sendRemovePlayer` (Java :364-373 has no
    /// `otherTeam.removePlayer` / `getFieldModel().remove`). The server game keeps him.
    ///
    /// Java `sendRemovePlayer` / `UtilServerSteps.sendAddedPlayers` are client commands; the engine
    /// has no server communication layer (as `StepRiotousRookies`). The DbTransaction is empty.
    fn add_star_players(&self, game: &mut Game, home: bool, position_ids: &[String]) {
        if position_ids.is_empty() {
            return;
        }
        let Some(roster) = roster_of(game, if home { &game.team_home } else { &game.team_away }) else { return };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };

        let other_team_star_player_by_name: HashMap<String, String> = {
            let other_team = if home { &game.team_away } else { &game.team_home };
            other_team.players.iter()
                .filter(|p| p.player_type == PlayerType::Star)
                .map(|p| (p.name.clone(), p.id.clone()))
                .collect()
        };

        let mut added_players = 0;
        let mut removed_player_list: Vec<String> = Vec::new();
        for position_id in position_ids {
            // Java: `roster.getPositionById(id)` (an unknown id is a NullPointerException there).
            let Some(position) = roster.position(position_id) else { continue };
            let other_team_star_player = other_team_star_player_by_name.get(&position.name);
            if !is_option_enabled(game, ALLOW_STAR_ON_BOTH_TEAMS) && other_team_star_player.is_some() {
                removed_player_list.push(position.name.clone());
            } else {
                added_players += 1;
                let team = if home { &mut game.team_home } else { &mut game.team_away };
                // Java: `pTeam.getMaxPlayerNr() + 1`.
                let nr = team.players.iter().map(|p| p.nr).fold(0, i32::max) + 1;
                let star_player = Player::from_position(
                    format!("{team_id}S{added_players}"), position.name.clone(), nr, position);
                let player_id = star_player.id.clone();
                team.players.push(star_player);
                game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
                UtilBox::put_player_into_box(game, &player_id);
            }
        }

        if !removed_player_list.is_empty() {
            let removed = removed_player_list.len() as i32;
            Self::remove_star_player_inducements(&mut game.turn_data_home, removed);
            Self::remove_star_player_inducements(&mut game.turn_data_away, removed);
            for player_name in &removed_player_list {
                game.report_list.add(ReportDoubleHiredStarPlayer::new(player_name.clone()));
            }
        }
    }

    /// Java: `addMercenaries(Team, String[] positionIds, Skill[] skills)` -- nothing unless both
    /// arrays are provided. Per position: a new player (id `<teamId>M<n>`, name
    /// `Merc <position name> <k>` with k counting per position, the next shirt number, type
    /// MERCENARY, Loner, plus `skills[i]` when not null), put into the reserve box. The bb2016
    /// step does not price them: the gold is the client's (see `handle_command`).
    fn add_mercenaries(&self, game: &mut Game, home: bool, position_ids: &[String], skills: &[Option<SkillId>]) {
        if position_ids.is_empty() || skills.is_empty() {
            return;
        }
        let Some(roster) = roster_of(game, if home { &game.team_home } else { &game.team_away }) else { return };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let mut added_players = 0;
        let mut nr_by_position: HashMap<String, i32> = HashMap::new();

        for (i, position_id) in position_ids.iter().enumerate() {
            // Java: `roster.getPositionById(id)` (an unknown id is a NullPointerException there).
            let Some(position) = roster.position(position_id) else { continue };
            added_players += 1;
            let merc_nr = {
                let entry = nr_by_position.entry(position.id.clone()).or_insert(0);
                *entry += 1;
                *entry
            };
            let team = if home { &mut game.team_home } else { &mut game.team_away };
            let nr = team.players.iter().map(|p| p.nr).fold(0, i32::max) + 1;
            let mut mercenary = Player::from_position(
                format!("{team_id}M{added_players}"), format!("Merc {} {}", position.name, merc_nr), nr, position);
            mercenary.player_type = PlayerType::Mercenary;
            mercenary.add_skill(SkillId::Loner);
            if let Some(Some(skill)) = skills.get(i) {
                mercenary.add_skill(*skill);
            }
            let player_id = mercenary.id.clone();
            team.players.push(mercenary);
            game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
            UtilBox::put_player_into_box(game, &player_id);
        }
    }

    /// Java: `removeStarPlayerInducements(TurnData, int removed)` — reduces the star-player
    /// inducement count; removes the inducement entirely if the count reaches zero or below.
    fn remove_star_player_inducements(turn_data: &mut TurnData, removed: i32) {
        if let Some(type_id) = turn_data.inducement_set.for_usage(Usage::STAR).map(|s| s.to_string()) {
            let current = turn_data.inducement_set.get(&type_id).map_or(0, |i| i.get_value());
            let new_val = current - removed;
            if new_val <= 0 {
                turn_data.inducement_set.remove_inducement(&type_id);
            } else if let Some(mut ind) = turn_data.inducement_set.get(&type_id) {
                ind.value = new_val;
                turn_data.inducement_set.add_inducement(ind);
            }
        }
    }
}

impl Default for StepBuyInducements {
    fn default() -> Self { Self::new() }
}

impl Step for StepBuyInducements {
    fn id(&self) -> StepId { StepId::BuyInducements }

    /// Java `bb2016.start.StepBuyInducements.toJsonValue` (:388-399): INDUCEMENT_GOLD_AWAY,
    /// INDUCEMENT_GOLD_HOME, INDUCEMENTS_SELECTED_AWAY, INDUCEMENTS_SELECTED_HOME, GOLD_USED_AWAY,
    /// GOLD_USED_HOME, REPORTED_AWAY, REPORTED_HOME.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("inducementGoldAway".into(), self.inducement_gold_away.into());
        obj.insert("inducementGoldHome".into(), self.inducement_gold_home.into());
        obj.insert("inducementsSelectedAway".into(), self.inducements_selected_away.into());
        obj.insert("inducementsSelectedHome".into(), self.inducements_selected_home.into());
        obj.insert("goldUsedAway".into(), self.gold_used_away.into());
        obj.insert("goldUsedHome".into(), self.gold_used_home.into());
        obj.insert("reportedAway".into(), self.reported_away.into());
        obj.insert("reportedHome".into(), self.reported_home.into());
    }

    /// Java `initFrom` (:402-414), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.inducement_gold_away = j.i32("inducementGoldAway");
        self.inducement_gold_home = j.i32("inducementGoldHome");
        self.inducements_selected_away = j.bool("inducementsSelectedAway");
        self.inducements_selected_home = j.bool("inducementsSelectedHome");
        self.gold_used_away = j.i32("goldUsedAway");
        self.gold_used_home = j.i32("goldUsedHome");
        self.reported_away = j.bool("reportedAway");
        self.reported_home = j.bool("reportedHome");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_BUY_INDUCEMENTS → inducement set, addStarPlayers, addMercenaries, fGoldUsed.
        let mut events = Vec::new();
        if let Action::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids,
                                        mercenary_skills, .. } = action {
            // Java: `turnData.getInducementSet().add(command.getInducementSet())` and
            // `fGoldUsed = fInducementGold - command.getAvailableGold()` -- the client sends the gold
            // it has left, i.e. its gold minus the cost (`getActualCostId(team)` options) of what it
            // bought, which is what is charged here (§Q2.8). The bb2016 server neither prices the
            // purchase itself nor checks it against the team's gold.
            let types = ffb_model::factory::inducement_type_factory::all_types_in(game.rules);
            let mut set = ffb_model::model::inducement_set::InducementSet::new();
            for purchase in purchases {
                if let Some(t) = types.iter().find(|t| t.id == purchase.id) {
                    set.add_inducement(ffb_model::inducement::inducement::Inducement::new(
                        t.id.clone(), purchase.count as i32, t.usages.clone()));
                }
            }
            let team = if *home { &game.team_home } else { &game.team_away };
            let team_id = team.id.clone();
            let mut cost: i32 = set.get_inducements().iter()
                .filter_map(|i| types.iter().find(|t| t.id == i.type_id)
                    .and_then(|t| t.actual_cost_id(team))
                    .map(|cost_id| i.get_value() * ffb_model::option::util_game_option::get_int_option(game, cost_id)))
                .sum();
            // The client's gold for the hired players (Java AbstractBuyInducementsDialog
            // .recalculateGold): a ticked star's position cost; a ticked mercenary's position cost
            // + INDUCEMENT_MERCENARIES_EXTRA_COST, + INDUCEMENT_MERCENARIES_SKILL_COST with a skill.
            if !star_player_position_ids.is_empty() || !mercenary_position_ids.is_empty() {
                if let Some(roster) = roster_of(game, team) {
                    let merc_extra_cost = get_int_option(game, INDUCEMENT_MERCENARIES_EXTRA_COST);
                    let merc_skill_cost = get_int_option(game, INDUCEMENT_MERCENARIES_SKILL_COST);
                    for position_id in star_player_position_ids {
                        cost += roster.position(position_id).map_or(0, |p| p.cost);
                    }
                    for (i, position_id) in mercenary_position_ids.iter().enumerate() {
                        let Some(position) = roster.position(position_id) else { continue };
                        cost += position.cost + merc_extra_cost;
                        if matches!(mercenary_skills.get(i), Some(Some(_))) {
                            cost += merc_skill_cost;
                        }
                    }
                }
            }
            let mut bought: Vec<GameEvent> = set.get_inducements().iter()
                .map(|i| GameEvent::BuyInducement {
                    team_id: team_id.clone(), inducement_id: i.type_id.clone(), count: i.get_value() as u32 })
                .collect();
            bought.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
            events.extend(bought);
            if *home {
                game.turn_data_home.inducement_set.add(&set);
            } else {
                game.turn_data_away.inducement_set.add(&set);
            }
            self.add_star_players(game, *home, star_player_position_ids);
            self.add_mercenaries(game, *home, mercenary_position_ids, mercenary_skills);
            if *home {
                self.gold_used_home = cost;
                self.inducements_selected_home = true;
            } else {
                self.gold_used_away = cost;
                self.inducements_selected_away = true;
            }
        }
        let mut out = self.execute_step(game);
        for ev in events { out = out.with_event(ev); }
        out
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::InducementGoldHome(v) => { self.inducement_gold_home = *v; true }
            StepParameter::InducementGoldAway(v) => { self.inducement_gold_away = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::inducement::inducement::Inducement as InducementModel;

    /// Java bb2016 StepBuyInducements.toJsonValue :388-399, initFrom :402-414.
    #[test]
    fn json_round_trip() {
        let mut step = StepBuyInducements::new();
        step.inducement_gold_away = 10000;
        step.inducement_gold_home = 20000;
        step.inducements_selected_away = true;
        step.inducements_selected_home = true;
        step.gold_used_away = 3000;
        step.gold_used_home = 4000;
        step.reported_away = true;
        step.reported_home = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["inducementGoldAway"], serde_json::json!(10000));
        assert_eq!(obj["inducementGoldHome"], serde_json::json!(20000));
        assert_eq!(obj["inducementsSelectedAway"], serde_json::json!(true));
        assert_eq!(obj["inducementsSelectedHome"], serde_json::json!(true));
        assert_eq!(obj["goldUsedAway"], serde_json::json!(3000));
        assert_eq!(obj["goldUsedHome"], serde_json::json!(4000));
        assert_eq!(obj["reportedAway"], serde_json::json!(true));
        assert_eq!(obj["reportedHome"], serde_json::json!(true));
        let mut back = StepBuyInducements::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!((back.inducement_gold_away, back.inducement_gold_home), (10000, 20000));
        assert!(back.inducements_selected_away && back.inducements_selected_home);
        assert_eq!((back.gold_used_away, back.gold_used_home), (3000, 4000));
        assert!(back.reported_away && back.reported_home);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn make_game_with_rosters() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.team_home.roster_id = "human".into();
        game.team_away.roster_id = "orc".into();
        game
    }

    #[test]
    fn both_under_minimum_skips_to_next() {
        let mut game = make_game();
        let mut step = StepBuyInducements::new();
        // Both teams have 0 gold → both auto-selected
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    /// Java bb2016 StepBuyInducements :160-190: with USE_PREDEFINED_INDUCEMENTS (and no predefined
    /// set on the team) the minimum-gold check is skipped and the buy dialog is shown anyway.
    #[test]
    fn predefined_inducements_still_ask_for_the_buy_dialog() {
        use ffb_model::option::game_option_id::{INDUCEMENTS, USE_PREDEFINED_INDUCEMENTS};
        let mut game = make_game_with_rosters();
        game.options.set(INDUCEMENTS, "true");
        game.options.set(USE_PREDEFINED_INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::BuyInducements { .. })), "{:?}", out.prompt);
    }

    #[test]
    fn set_parameter_inducement_gold_home() {
        let mut step = StepBuyInducements::new();
        assert!(step.set_parameter(&StepParameter::InducementGoldHome(100_000)));
        assert_eq!(step.inducement_gold_home, 100_000);
    }

    #[test]
    fn set_parameter_inducement_gold_away() {
        let mut step = StepBuyInducements::new();
        assert!(step.set_parameter(&StepParameter::InducementGoldAway(75_000)));
        assert_eq!(step.inducement_gold_away, 75_000);
    }

    #[test]
    fn both_rich_returns_continue_when_inducements_enabled() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 150_000;
        step.inducement_gold_away = 150_000;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Dialog would be shown — until generator deferred, fall to Continue
        assert!(matches!(out.action, StepAction::Continue));
    }

    #[test]
    fn both_under_minimum_pushes_three_sequences() {
        let mut game = make_game();
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Two Inducement sequences + one RiotousRookies
        assert_eq!(out.pushes.len(), 3);
    }

    #[test]
    fn leave_step_sets_petty_cash_used() {
        let mut game = make_game();
        // Set TV diff so home gets petty cash
        game.game_result.home.team_value = 800_000;
        game.game_result.away.team_value = 1_000_000;
        game.game_result.away.petty_cash_transferred = 0;
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        // UtilInducementSequence: home gets 200k petty cash
        assert_eq!(game.game_result.home.petty_cash_used, 200_000);
        assert_eq!(game.game_result.away.petty_cash_used, 0);
    }

    /// Java: `StepBuyInducements.executeStep` adds a `ReportInducementsBought` for each team
    /// as soon as it's marked selected (guarded by `fReportedHome`/`fReportedAway` so it's
    /// added exactly once) — this was previously entirely missing from the translation.
    #[test]
    fn auto_skip_under_minimum_adds_inducements_bought_report_for_both_teams() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        // Both teams start with 0 gold → both auto-selected on first execute_step call.
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        let count = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::INDUCEMENTS_BOUGHT)
            .count();
        assert_eq!(count, 2, "expected one ReportInducementsBought per team, got {count}");
    }

    #[test]
    fn inducements_disabled_skips_to_next_step() {
        let mut game = make_game();
        // INDUCEMENTS factory default is `true`, so disable it explicitly to exercise the skip path.
        game.options.set(INDUCEMENTS, "false");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 150_000;
        step.inducement_gold_away = 150_000;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    // ── dialog + purchase flow tests ──────────────────────────────────────────

    #[test]
    fn higher_tv_team_gets_buy_inducements_prompt_first() {
        // Java: `if (homeTV > awayTV)` ask home, else away — on the TeamResult team values.
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let prompt_team = |home_tv: i32, away_tv: i32| {
            let mut game = make_game();
            game.options.set(INDUCEMENTS, "true");
            game.game_result.home.team_value = home_tv;
            game.game_result.away.team_value = away_tv;
            let mut step = StepBuyInducements::new();
            step.inducement_gold_home = 200_000;
            step.inducement_gold_away = 200_000;
            match step.start(&mut game, &mut GameRng::new(0)).prompt {
                Some(AgentPrompt::BuyInducements { team_id, budget, .. }) => {
                    assert_eq!(budget, 200_000);
                    team_id
                }
                other => panic!("expected BuyInducements prompt, got {other:?}"),
            }
        };
        assert_eq!(prompt_team(1_100_000, 1_000_000), "home");
        assert_eq!(prompt_team(1_000_000, 1_100_000), "away");
        assert_eq!(prompt_team(1_000_000, 1_000_000), "away", "a tie asks away first (strict >)");
    }

    /// Java :205-206: `showDialog(new DialogBuyInducementsParameter(awayId, fInducementGoldAway))`
    /// -- the dialog the coach answers is on the game, with the team and its gold.
    #[test]
    fn the_buy_inducements_dialog_is_shown_on_the_game() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 150_000;
        step.inducement_gold_away = 250_000;
        step.start(&mut game, &mut GameRng::new(0));
        match &game.dialog_parameter {
            Some(DialogParameter::BuyInducements(p)) => {
                assert_eq!(p.team_id.as_deref(), Some("away"));
                assert_eq!(p.available_gold, 250_000);
            }
            other => panic!("expected the BuyInducements dialog on the game, got {other:?}"),
        }
    }

    #[test]
    fn buy_inducements_prompt_lists_filtered_catalog() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 200_000;
        step.inducement_gold_away = 200_000;
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(AgentPrompt::BuyInducements { available, .. }) => {
                // Java costs come from the options: bribes INDUCEMENT_BRIBES_COST (100k).
                assert!(available.iter().any(|(id, cost)| id == "bribes" && *cost == 100_000));
                // Java bb2016 igor: available unless the roster HAS an apothecary (no roster here).
                assert!(available.iter().any(|(id, _)| id == "igor"));
                // starPlayers has no cost option -- a position choice, never listed.
                assert!(!available.iter().any(|(id, _)| id == "starPlayers"));
            }
            other => panic!("expected BuyInducements prompt, got {other:?}"),
        }
    }

    #[test]
    fn handle_buy_inducements_applies_purchase_and_marks_home_selected() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use crate::action::InducementPurchase;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 200_000;
        step.inducement_gold_away = 0;
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &Action::BuyInducements {
                home: true,
                purchases: vec![InducementPurchase { id: "bribes".into(), count: 1 }],
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(step.inducements_selected_home);
        // Java: `turnData.getInducementSet().add(command set)`.
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 1);
        assert_eq!(step.gold_used_home, 100_000);
    }

    #[test]
    fn handle_buy_inducements_leaves_the_treasury_alone() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use crate::action::InducementPurchase;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        game.team_home.treasury = 500_000;
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 200_000;
        step.handle_command(
            &Action::BuyInducements {
                home: true,
                purchases: vec![InducementPurchase { id: "bribes".into(), count: 1 }],
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        // Java's StepBuyInducements never touches the treasury (leaveStep books the rest gold).
        assert_eq!(game.team_home.treasury, 500_000);
    }

    #[test]
    fn handle_buy_inducements_routes_wizard_to_inducement_set() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use crate::action::InducementPurchase;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 200_000;
        step.handle_command(
            &Action::BuyInducements {
                home: true,
                purchases: vec![InducementPurchase { id: "wizard".into(), count: 1 }],
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.turn_data_home.inducement_set.get("wizard").map(|i| i.get_value()), Some(1));
    }

    #[test]
    fn handle_buy_inducements_charges_every_unit_as_sent() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use crate::action::InducementPurchase;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 150_000;
        step.handle_command(
            &Action::BuyInducements {
                home: true,
                purchases: vec![InducementPurchase { id: "bribes".into(), count: 3 }], // 300,000 requested
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        // Java: fGoldUsed = gold - the client's remaining gold, i.e. the full cost of what it
        // sent (the client keeps within budget).
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 3);
        assert_eq!(step.gold_used_home, 300_000);
    }

    #[test]
    fn both_teams_buying_advances_to_next_step_after_both_purchase() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use crate::action::InducementPurchase;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 200_000;
        step.inducement_gold_away = 200_000;
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &Action::BuyInducements {
                home: true,
                purchases: vec![InducementPurchase { id: "bribes".into(), count: 1 }],
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        let out = step.handle_command(
            &Action::BuyInducements {
                home: false,
                purchases: vec![InducementPurchase { id: "wizard".into(), count: 1 }],
                star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
            },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 1);
        assert_eq!(game.turn_data_away.inducement_set.get("wizard").map(|i| i.get_value()), Some(1));
    }

    // ── add_star_players tests ────────────────────────────────────────────────

    #[test]
    fn add_star_players_empty_list_does_nothing() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let before = game.team_home.players.len();
        step.add_star_players(&mut game, true, &[]);
        assert_eq!(game.team_home.players.len(), before);
    }

    #[test]
    fn add_star_players_unknown_position_does_nothing() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let before = game.team_home.players.len();
        step.add_star_players(&mut game, true, &["unknown_position_id".into()]);
        assert_eq!(game.team_home.players.len(), before);
    }

    /// Java `updatePosition`: a player without a type takes the position's (`setType(
    /// fPosition.getType())`) -- STAR for a star position; addStarPlayers sets none itself.
    #[test]
    fn add_star_players_takes_the_player_type_from_the_position() {
        let step = StepBuyInducements::new();
        let mut game = make_game();
        game.team_home.roster = Some(Box::new(test_hire_roster()));
        step.add_star_players(&mut game, true, &["griff".to_string(), "lineman".to_string()]);
        assert_eq!(game.team_home.players.len(), 2);
        assert_eq!(game.team_home.players[0].player_type, PlayerType::Star);
        assert_eq!(game.team_home.players[1].player_type, PlayerType::Regular);
    }

    // ── hiring through the command (Java handleCommand CLIENT_BUY_INDUCEMENTS) ────────────────

    use crate::step::game::start::util_inducement_catalog::{selected_player_inducements, test_hire_roster};
    use ffb_model::data::loader::find_position;

    /// Both teams carry the hire test roster and have `gold` to spend; home (higher TV) is asked
    /// first. The step is started and stands at home's dialog.
    fn hire_game(gold: i32) -> (Game, StepBuyInducements) {
        let mut game = make_game();
        game.team_home.roster = Some(Box::new(test_hire_roster()));
        game.team_away.roster = Some(Box::new(test_hire_roster()));
        game.team_home.team_value = 1_300_000;
        game.team_away.team_value = 1_000_000;
        game.game_result.home.team_value = 1_300_000;
        game.game_result.away.team_value = 1_000_000;
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = gold;
        step.inducement_gold_away = gold;
        step.start(&mut game, &mut GameRng::new(0));
        (game, step)
    }

    /// The command a Java client sends for these ticks: the position ids plus the `starPlayers` /
    /// `mercenaries` counts in the InducementSet (`getSelectedInducements`).
    fn hire(home: bool, stars: &[&str], mercs: &[(&str, Option<SkillId>)]) -> Action {
        Action::BuyInducements {
            home,
            purchases: selected_player_inducements(Rules::Bb2016, stars.len(), mercs.len()),
            star_player_position_ids: stars.iter().map(|s| s.to_string()).collect(),
            mercenary_position_ids: mercs.iter().map(|(id, _)| id.to_string()).collect(),
            mercenary_skills: mercs.iter().map(|(_, skill)| *skill).collect(), staff_position_ids: vec![],
        }
    }

    fn bought_reports(game: &Game) -> Vec<serde_json::Value> {
        use ffb_model::report::report_id::ReportId;
        game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::INDUCEMENTS_BOUGHT)
            .map(|r| r.to_json().unwrap())
            .collect()
    }

    #[test]
    fn prompt_offers_the_roster_stars_and_mercenaries() {
        let mut game = make_game();
        game.team_away.roster = Some(Box::new(test_hire_roster()));
        let mut step = StepBuyInducements::new();
        step.inducement_gold_home = 300_000;
        step.inducement_gold_away = 300_000;
        match step.start(&mut game, &mut GameRng::new(0)).prompt {
            Some(AgentPrompt::BuyInducements { team_id, star_players, mercenaries, mercenary_skill_cost, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(star_players, vec![("griff".to_string(), 280_000)]);
                assert_eq!(mercenaries, vec![("lineman".to_string(), 80_000), ("lineman".to_string(), 80_000),
                    ("blitzer".to_string(), 120_000)]);
                assert_eq!(mercenary_skill_cost, 50_000);
            }
            other => panic!("expected the buy prompt, got {other:?}"),
        }
    }

    /// Java handleCommand + addStarPlayers (:325): the star joins as `<teamId>S1`, type STAR, a
    /// boxed reserve; the gold used is what the client spent (the position's cost); team value and
    /// treasury are not touched.
    #[test]
    fn hiring_one_star_player() {
        let (mut game, mut step) = hire_game(300_000);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert!(step.inducements_selected_home);
        assert_eq!(step.gold_used_home, 280_000);
        let star = &game.team_home.players[0];
        assert_eq!((star.id.as_str(), star.name.as_str(), star.nr), ("homeS1", "Griff Oberwald", 1));
        assert_eq!(star.player_type, PlayerType::Star);
        assert_eq!(game.field_model.player_state("homeS1").map(|s| s.base()), Some(PS_RESERVE));
        assert!(game.field_model.player_coordinate("homeS1").is_some(), "boxed as a reserve");
        assert_eq!(game.team_home.team_value, 1_300_000);
        assert_eq!(game.game_result.home.team_value, 1_300_000);
        assert_eq!(game.team_home.treasury, 0);
        let report = &bought_reports(&game)[0];
        assert_eq!(report["teamId"], "home");
        assert_eq!(report["nrOfStars"], 1);
        assert_eq!(report["gold"], 280_000);
    }

    /// Java addMercenaries (:268) + the client's gold (`recalculateGold`): position cost +
    /// INDUCEMENT_MERCENARIES_EXTRA_COST (30k), + INDUCEMENT_MERCENARIES_SKILL_COST (50k) with a
    /// skill; "Merc <position> <k>", `<teamId>M<n>`, type MERCENARY, Loner.
    #[test]
    fn hiring_mercenaries_without_and_with_an_extra_skill() {
        let (mut game, mut step) = hire_game(300_000);
        step.handle_command(&hire(true, &[], &[("lineman", None)]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.gold_used_home, 80_000);
        let merc = &game.team_home.players[0];
        assert_eq!((merc.id.as_str(), merc.name.as_str()), ("homeM1", "Merc Human Lineman 1"));
        assert_eq!(merc.player_type, PlayerType::Mercenary);
        assert!(merc.has_skill(SkillId::Loner) && !merc.has_skill(SkillId::Block));
        assert_eq!(bought_reports(&game)[0]["nrOfMercenaries"], 1);

        let (mut game, mut step) = hire_game(300_000);
        step.handle_command(
            &hire(true, &[], &[("lineman", Some(SkillId::Block)), ("lineman", None)]),
            &mut game, &mut GameRng::new(0));
        assert_eq!(step.gold_used_home, 130_000 + 80_000);
        assert!(game.team_home.players[0].has_skill(SkillId::Block));
        assert_eq!(game.team_home.players[1].name, "Merc Human Lineman 2");
        assert_eq!(game.team_home.players[1].id, "homeM2");
        assert!(!game.team_home.players[1].has_skill(SkillId::Block));
    }

    /// The bb2016 step has no gold check at all: `fGoldUsed = fInducementGold -
    /// command.getAvailableGold()` trusts the client, and leaveStep clamps the rest gold at 0.
    #[test]
    fn hiring_beyond_the_gold_is_not_checked_by_the_bb2016_server() {
        let (mut game, mut step) = hire_game(100_000);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.gold_used_home, 280_000);
        assert_eq!(game.team_home.players.len(), 1);
    }

    /// Java addStarPlayers with ALLOW_STAR_ON_BOTH_TEAMS off (the default): the second team does
    /// not get the star, one star comes off both teams' STAR inducement and
    /// ReportDoubleHiredStarPlayer is added. The bb2016 server only tells the CLIENTS to remove
    /// the first team's star (`sendRemovePlayer`, :369); its own game keeps him on that team.
    #[test]
    fn a_star_both_teams_hire_when_not_allowed_on_both_teams() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 1);
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert!(game.team_away.players.is_empty(), "the second team does not get him");
        assert_eq!(game.team_home.players.len(), 1, "bb2016: the server model keeps the first team's star");
        assert!(game.field_model.player_state("homeS1").is_some());
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 0);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 0);
        assert_eq!((step.gold_used_home, step.gold_used_away), (280_000, 280_000));
        let double: Vec<_> = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::DOUBLE_HIRED_STAR_PLAYER).collect();
        assert_eq!(double.len(), 1);
        assert_eq!(double[0].to_json().unwrap()["starPlayerName"], "Griff Oberwald");
        assert_eq!(bought_reports(&game)[1]["nrOfStars"], 0);
    }

    /// With ALLOW_STAR_ON_BOTH_TEAMS on, both teams field the star.
    #[test]
    fn a_star_both_teams_hire_plays_for_both_when_allowed() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000);
        game.options.set(ALLOW_STAR_ON_BOTH_TEAMS, "true");
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_home.players[0].id, "homeS1");
        assert_eq!(game.team_away.players[0].id, "awayS1");
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 1);
        assert!(!game.report_list.has_report(ReportId::DOUBLE_HIRED_STAR_PLAYER));
    }

    /// Empty star / mercenary lists: the purchase it always was.
    #[test]
    fn empty_hire_lists_behave_as_before() {
        use crate::action::InducementPurchase;
        let (mut game, mut step) = hire_game(300_000);
        step.handle_command(&Action::BuyInducements {
            home: true,
            purchases: vec![InducementPurchase { id: "bribes".into(), count: 1 }],
            star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
        }, &mut game, &mut GameRng::new(0));
        assert!(game.team_home.players.is_empty() && game.team_away.players.is_empty());
        assert_eq!(step.gold_used_home, 100_000);
        assert_eq!(bought_reports(&game)[0]["nrOfStars"], 0);
    }

    #[test]
    fn add_star_players_sets_id_with_team_prefix() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_star_players(&mut game, true, &[pos_id.clone()]);
            let added = game.team_home.players.last().unwrap();
            assert!(added.id.starts_with("home"), "id '{}' should start with team id", added.id);
        }
    }

    #[test]
    fn add_star_players_sets_stats_from_position() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            let pos = find_position("human", pos_id, Rules::Bb2016).unwrap();
            step.add_star_players(&mut game, true, &[pos_id.clone()]);
            let added = game.team_home.players.last().unwrap();
            assert_eq!(added.movement, pos.ma);
            assert_eq!(added.strength, pos.st);
            assert_eq!(added.agility, pos.ag);
        }
    }

    #[test]
    fn add_star_players_placed_in_reserve() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_star_players(&mut game, true, &[pos_id.clone()]);
            let added = game.team_home.players.last().unwrap();
            let state = game.field_model.player_state(&added.id);
            assert!(state.map_or(false, |s| s.base() == PS_RESERVE));
        }
    }

    #[test]
    fn add_star_players_wires_starting_skills() {
        use ffb_model::enums::Rules;
        use ffb_model::data::loader::find_position;
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("skaven");
        // Skaven have skills like Block on linemen; find a position with skills
        let pos_with_skills = positions.iter()
            .find(|id| find_position("skaven", id, Rules::Bb2016)
                .map(|p| !p.skills.is_empty())
                .unwrap_or(false));
        if let Some(pos_id) = pos_with_skills {
            let pos = find_position("skaven", pos_id, Rules::Bb2016).unwrap();
            step.add_star_players(&mut game, true, &[pos_id.clone()]);
            let added = game.team_home.players.last().unwrap();
            assert!(!added.starting_skills.is_empty(),
                "star player should have starting_skills from position; position had {:?}", pos.skills);
        }
    }

    #[test]
    fn add_mercenaries_wires_starting_skills() {
        use ffb_model::enums::Rules;
        use ffb_model::data::loader::find_position;
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("skaven");
        let pos_with_skills = positions.iter()
            .find(|id| find_position("skaven", id, Rules::Bb2016)
                .map(|p| !p.skills.is_empty())
                .unwrap_or(false));
        if let Some(pos_id) = pos_with_skills {
            let pos = find_position("skaven", pos_id, Rules::Bb2016).unwrap();
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[None]);
            let added = game.team_home.players.last().unwrap();
            assert!(!added.starting_skills.is_empty(),
                "mercenary should have starting_skills from position; position had {:?}", pos.skills);
        }
    }

    // ── add_mercenaries tests ─────────────────────────────────────────────────

    #[test]
    fn add_mercenaries_empty_list_does_nothing() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let before = game.team_home.players.len();
        step.add_mercenaries(&mut game, true, &[], &[]);
        assert_eq!(game.team_home.players.len(), before);
    }

    #[test]
    fn add_mercenaries_adds_player_with_mercenary_type() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[None]);
            let added = game.team_home.players.last().unwrap();
            assert_eq!(added.player_type, PlayerType::Mercenary);
        }
    }

    #[test]
    fn add_mercenaries_has_loner_skill() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[None]);
            let added = game.team_home.players.last().unwrap();
            assert!(added.has_skill(SkillId::Loner), "mercenary should have Loner skill");
        }
    }

    #[test]
    fn add_mercenaries_name_contains_merc_prefix() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[None]);
            let added = game.team_home.players.last().unwrap();
            assert!(added.name.starts_with("Merc "), "name '{}' should start with 'Merc '", added.name);
        }
    }

    #[test]
    fn add_mercenaries_extra_skill_added() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[Some(SkillId::Block)]);
            let added = game.team_home.players.last().unwrap();
            assert!(added.has_skill(SkillId::Block), "mercenary should have extra Block skill");
        }
    }

    #[test]
    fn add_mercenaries_placed_in_reserve() {
        let step = StepBuyInducements::new();
        let mut game = make_game_with_rosters();
        let positions = bb2016_position_ids_for("human");
        if let Some(pos_id) = positions.first() {
            step.add_mercenaries(&mut game, true, &[pos_id.clone()], &[None]);
            let added = game.team_home.players.last().unwrap();
            let state = game.field_model.player_state(&added.id);
            assert!(state.map_or(false, |s| s.base() == PS_RESERVE));
        }
    }

    // ── remove_star_player_inducements tests ─────────────────────────────────

    #[test]
    fn remove_star_player_inducements_reduces_value() {
        let mut game = make_game();
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("starPlayers", 3, vec![Usage::STAR]));
        StepBuyInducements::remove_star_player_inducements(&mut game.turn_data_home, 1);
        assert_eq!(game.turn_data_home.inducement_set.get("starPlayers").map(|i| i.get_value()), Some(2));
    }

    #[test]
    fn remove_star_player_inducements_removes_when_zero() {
        let mut game = make_game();
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("starPlayers", 1, vec![Usage::STAR]));
        StepBuyInducements::remove_star_player_inducements(&mut game.turn_data_home, 1);
        assert!(game.turn_data_home.inducement_set.get("starPlayers").is_none());
    }

    #[test]
    fn remove_star_player_inducements_no_op_when_not_present() {
        let mut game = make_game();
        // Should not panic when no star inducement present.
        StepBuyInducements::remove_star_player_inducements(&mut game.turn_data_home, 1);
    }

    // ── helper ────────────────────────────────────────────────────────────────

    /// Returns a list of non-star position IDs for the given bb2016 roster.
    fn bb2016_position_ids_for(roster_id: &str) -> Vec<String> {
        use ffb_model::data::loader::bb2016_rosters;
        bb2016_rosters()
            .into_iter()
            .find(|r| r.id == roster_id)
            .map(|r| r.positions.into_iter()
                .filter(|p| p.player_type == "Regular" || p.player_type == "Irregular")
                .map(|p| p.id)
                .collect())
            .unwrap_or_default()
    }
}
