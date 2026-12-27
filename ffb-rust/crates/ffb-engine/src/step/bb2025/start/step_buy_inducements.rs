/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.start.StepBuyInducements`.
///
/// Handles pre-game inducement (and Prayers of Nuffle) purchase dialogs for both coaches, then
/// pushes the post-purchase Kickoff/Inducement/RiotousRookies/Prayers sequences.
///
/// Costs, maxima and availability come from the bb2025 `InducementTypeFactory` types (§Q2.8):
/// `getActualCostId(team)` options, `availability(team, options)` with the per-type overrides
/// (`InducementTypeEntry`). `handleTeamInducements` adds the bought set to the turn's
/// InducementSet and charges `inducementCosts`, as Java does, then hires the command's star
/// players (`addStarPlayers`) and mercenaries (`addMercenaries`) and charges them. Not modelled
/// yet: infamous staff (`addStaff`; the action carries no staff position ids).
///
/// Java phase machine: INIT → determine underdog, set phase HOME or AWAY, compute that side's
/// budget → show dialog → on response, swap to the other team (computing its budget) or, once
/// both sides have shopped, DONE → leaveStep() (push Kickoff + Inducement×2 + RiotousRookies +
/// Prayers sequences; record used gold and prayers bought; auto-grant Bribery and Corruption /
/// Bugman's XXXXXX inducements).
///
/// "Prayers of Nuffle" purchases (`AgentPrompt::BuyPrayersAndInducements.prayers`, catalog id
/// `"prayers"`) are tracked via `prayers_bought_home`/`prayers_bought_away` (Java:
/// `prayersBoughtHome`/`prayersBoughtAway`) rather than the `InducementSet`, and published as
/// `StepParameter::PrayersBoughtHome`/`PrayersBoughtAway` for the `Prayers` step to consume.
///
/// Parallel mode (`INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV`, equal TV): both sides'
/// budgets are computed up front, but this translation still resolves the dialogs sequentially
/// (home then away) rather than truly simultaneously — the driver only supports one pending
/// prompt at a time. This is a known, narrower-path simplification.
use std::collections::HashMap;
use ffb_model::enums::{InducementPhase, PlayerState, PlayerType, SkillId, PS_RESERVE};
use ffb_model::events::GameEvent;
use ffb_model::model::player::Player;
use ffb_model::model::turn_data::TurnData;
use ffb_model::report::report_double_hired_star_player::ReportDoubleHiredStarPlayer;
use ffb_model::util::util_box::UtilBox;
use crate::step::game::start::util_inducement_catalog::{offered_players, roster_of};
use ffb_model::inducement::inducement::Inducement as InducementModel;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_model::model::special_rule::SpecialRule;
use ffb_model::option::game_option_id::{
    INDUCEMENTS, FREE_INDUCEMENT_CASH, USE_PREDEFINED_INDUCEMENTS,
    INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV, INDUCEMENTS_ALLOW_OVERDOG_SPENDING,
    INDUCEMENTS_ALWAYS_USE_TREASURY, ALLOW_STAR_ON_BOTH_TEAMS,
    INDUCEMENT_MERCENARIES_EXTRA_COST, INDUCEMENT_MERCENARIES_SKILL_COST,
};
use ffb_model::option::game_option_id;
use ffb_model::option::util_game_option::{is_option_enabled, get_int_option};
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::bb2025::report_prayers_and_inducements_bought::ReportPrayersAndInducementsBought;
use ffb_model::report::mixed::report_bribery_and_corruption_re_roll::ReportBriberyAndCorruptionReRoll;
use ffb_model::util::rng::GameRng;
use crate::action::{Action, InducementPurchase};
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::common::inducement::{Inducement, InducementParams};
use crate::step::generator::common::riotous_rookies::RiotousRookies;
use crate::step::generator::sequence::SequenceStep;
use crate::step::game::start::util_minimum_inducement_cost::minimum_inducement_cost;

/// Java `game.getFactory(INDUCEMENT_TYPE).allTypes()` for BB2025: the base collection plus the
/// bb2025 sub-types, sorted by name -- as the game's server revision has them (§U1.5
/// `DWARFEN_WISDOM`: josefBugman / dwarfenWisdom, Bugman's XXXXXX reworked).
fn bb2025_inducement_types(game: &Game) -> Vec<ffb_model::inducement::inducement_collection::InducementTypeEntry> {
    let _loading = ffb_model::model::server_revision::LoadingRevision::set(game.server_revision);
    ffb_model::factory::inducement_type_factory::all_types_in(ffb_model::enums::Rules::Bb2025)
}

/// Java: `StepBuyInducements.MAX_UNDERDOG_ALLOWANCE` — the most treasury an underdog may add to
/// its petty cash.
pub const MAX_UNDERDOG_ALLOWANCE: i32 = 50_000;

/// Java `StepBuyInducements.leaveStep`: grant the special-rule / skill-derived inducements that
/// exist regardless of any purchase — Bribery and Corruption (special rule → REROLL_ARGUE) and
/// Bugman's XXXXXX (a canReRollOnesOnKORecovery player → REROLL_ONES_ON_KOS). Dice-free; a pure
/// function of the drafted rosters. Extracted so the parity start sequence — which omits the
/// petty-cash/shopping steps (see `sequences::start_game_sequence`) — can still apply the exact
/// same grant Java's leaveStep does (dwarf seed 2: the Deathroller's argue natural-1 must be
/// re-rollable via the team's Bribery and Corruption).
pub fn grant_special_rule_inducements(game: &mut Game) {
    // Java: allTypes filtered by Usage.REROLL_ARGUE → "briberyAndCorruption".
    let bnc_name = SpecialRule::BRIBERY_AND_CORRUPTION.get_rule_name();
    if game.team_home.special_rules.iter().any(|r| r == bnc_name) {
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
        game.report_list.add(ReportBriberyAndCorruptionReRoll::new(
            Some(game.team_home.id.clone()), "ADDED".into()));
    }
    if game.team_away.special_rules.iter().any(|r| r == bnc_name) {
        game.turn_data_away.inducement_set.add_inducement(
            InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
        game.report_list.add(ReportBriberyAndCorruptionReRoll::new(
            Some(game.team_away.id.clone()), "ADDED".into()));
    }
    // §U1.5 DWARFEN_WISDOM (0909 StepBuyInducements.java:659-665, 713-725): bb2025 no longer
    // grants Bugman's XXXXXX for a canReRollOnesOnKORecovery player; a bought Josef Bugman
    // (Usage.BUGMAN) is replaced by Bugman's XXXXXX (ADD_TO_KO_RECOVERY) and Dwarfen Wisdom
    // (RESETUP_D3_PLAYERS), one each. (bb2020's StepBuyCardsAndInducements keeps the grant.)
    if game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_WISDOM)
    {
        replace_bugman_inducement(&mut game.turn_data_home);
        replace_bugman_inducement(&mut game.turn_data_away);
        return;
    }
    // Java: allTypes filtered by Usage.REROLL_ONES_ON_KOS → "bugmansXXXXXX".
    let prop = NamedProperties::CAN_RE_ROLL_ONES_ON_KO_RECOVERY;
    if game.team_home.players.iter().any(|p| p.has_skill_property(prop)) {
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("bugmansXXXXXX", 1, vec![Usage::REROLL_ONES_ON_KOS]));
    }
    if game.team_away.players.iter().any(|p| p.has_skill_property(prop)) {
        game.turn_data_away.inducement_set.add_inducement(
            InducementModel::new("bugmansXXXXXX", 1, vec![Usage::REROLL_ONES_ON_KOS]));
    }
}

/// Upstream 0909 `StepBuyInducements.replaceBugmanInducement` (:713-725): the first inducement
/// with Usage.BUGMAN is removed and Bugman's XXXXXX + Dwarfen Wisdom (value 1 each) added.
fn replace_bugman_inducement(turn_data: &mut TurnData) {
    let source = turn_data.inducement_set.for_usage(Usage::BUGMAN).map(|s| s.to_string());
    if let Some(source) = source {
        turn_data.inducement_set.remove_inducement(&source);
        turn_data.inducement_set.add_inducement(
            InducementModel::new("bugmansXXXXXX", 1, vec![Usage::ADD_TO_KO_RECOVERY]));
        turn_data.inducement_set.add_inducement(
            InducementModel::new("dwarfenWisdom", 1, vec![Usage::RESETUP_D3_PLAYERS]));
    }
}

/// Handles pre-game inducement purchase dialogs for both coaches.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.start.StepBuyInducements`.
pub struct StepBuyInducements {
    /// Java: availableInducementGoldHome (Integer nullable)
    pub available_inducement_gold_home: Option<i32>,
    /// Java: availableInducementGoldAway (Integer nullable)
    pub available_inducement_gold_away: Option<i32>,
    /// Java: usedInducementGoldHome (Integer, init 0)
    pub used_inducement_gold_home: i32,
    /// Java: usedInducementGoldAway (Integer, init 0)
    pub used_inducement_gold_away: i32,
    /// Java: transient pettyCash (the dialog's petty-cash share, set by getAvailableGold)
    pub petty_cash: i32,
    /// Java: transient treasury (the dialog's treasury share, set by getAvailableGold)
    pub treasury: i32,
    /// Java: parallel
    pub parallel: bool,
    /// Java: phase (Phase private enum: INIT/HOME/AWAY/DONE) — stored as name
    pub phase_name: String,
    /// Java: prayersBoughtHome
    pub prayers_bought_home: i32,
    /// Java: prayersBoughtAway
    pub prayers_bought_away: i32,
    /// Java: buyInducementCommands (List<ClientCommandBuyInducements>) — stored as JSON blobs.
    /// Unused in this translation: parallel-mode buffering is not implemented (see module docs).
    pub buy_inducement_commands: Vec<String>,
    /// The dialog `showDialog` opened and that is still waiting for its answer:
    /// (home?, availableGold). Java hands it to `UtilServerDialog.showDialog`; here it becomes
    /// the step's prompt.
    dialog: Option<(bool, i32, bool)>,
}

impl StepBuyInducements {
    pub fn new() -> Self {
        Self {
            available_inducement_gold_home: None,
            available_inducement_gold_away: None,
            used_inducement_gold_home: 0,
            used_inducement_gold_away: 0,
            petty_cash: 0,
            treasury: 0,
            parallel: false,
            phase_name: "INIT".to_string(),
            prayers_bought_home: 0,
            prayers_bought_away: 0,
            buy_inducement_commands: Vec::new(),
            dialog: None,
        }
    }

    /// Java: `executeStep()` — main state machine dispatch.
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        self.dialog = None;
        match self.phase_name.as_str() {
            "INIT" => self.init(game),
            "HOME" | "AWAY" => self.swap_team(game),
            _ => {}
        }

        if self.phase_name == "DONE" {
            return self.leave_step(game);
        }
        if let Some((home, available_gold, uses_treasury)) = self.dialog {
            // Java showDialog(...): UtilServerDialog.showDialog(getGameState(), new
            // DialogBuyPrayersAndInducementsParameter(team.getId(), availableGold, usesUnlimitedTreasury,
            // pettyCash, treasury), false)
            let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::BuyPrayersAndInducements(
                    ffb_model::dialog::dialog_buy_prayers_and_inducements_parameter::DialogBuyPrayersAndInducementsParameter {
                        team_id: Some(team_id),
                        available_gold,
                        petty_cash: self.petty_cash,
                        treasury: self.treasury,
                        uses_treasury,
                    },
                ),
                false,
            );
        }
        self.build_prompt(game)
    }

    /// Java: `init(Game game)`. The team that does NOT receive petty cash (the overdog) is asked
    /// first, from its treasury when overdog spending is allowed; with equal team values and
    /// no reason to spend, the phase is DONE without any dialog.
    fn init(&mut self, game: &mut Game) {
        if !is_option_enabled(game, INDUCEMENTS) {
            self.phase_name = "DONE".into();
            return;
        }
        // Java: USE_PREDEFINED_INDUCEMENTS applies the teams' predefined sets and goes DONE.
        // no-op: predefined sets are not modelled (see module docs); DONE without a dialog.
        if is_option_enabled(game, USE_PREDEFINED_INDUCEMENTS) {
            self.phase_name = "DONE".into();
            return;
        }

        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH);
        let allow_inducements_on_even_ctv =
            is_option_enabled(game, INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV) || free_cash > 0;
        let mut same_tv = false;

        let overdog_home = if game.game_result.home.petty_cash_from_tv_diff > 0 {
            self.phase_name = "AWAY".into();
            false
        } else if game.game_result.away.petty_cash_from_tv_diff > 0 {
            self.phase_name = "HOME".into();
            true
        } else if allow_inducements_on_even_ctv {
            self.phase_name = "HOME".into();
            self.parallel = true;
            same_tv = true;
            true
        } else {
            self.phase_name = "DONE".into();
            self.available_inducement_gold_home = Some(0);
            self.available_inducement_gold_away = Some(0);
            return;
        };

        let allow_overdog_spending = is_option_enabled(game, INDUCEMENTS_ALLOW_OVERDOG_SPENDING);
        if !self.show_dialog(game, overdog_home, free_cash, true, allow_overdog_spending || same_tv) {
            self.swap_team(game);
        }
    }

    /// Java: `getAvailableGold(int freeCash, boolean useUnlimitedTreasury, boolean allowSpending)`
    /// for the team whose phase is active. Sets the transient `petty_cash` / `treasury` split the
    /// dialog carries, and records the team's available gold.
    fn get_available_gold(&mut self, game: &Game, free_cash: i32, use_unlimited_treasury: bool,
                          allow_spending: bool) -> i32 {
        let home = self.phase_name == "HOME";
        let (team_treasury, petty_from_tv_diff, other_used) = if home {
            (game.team_home.treasury, game.game_result.home.petty_cash_from_tv_diff, self.used_inducement_gold_away)
        } else {
            (game.team_away.treasury, game.game_result.away.petty_cash_from_tv_diff, self.used_inducement_gold_home)
        };
        let available = if allow_spending {
            if use_unlimited_treasury {
                self.treasury = free_cash + team_treasury;
                self.petty_cash = 0;
                self.treasury
            } else {
                self.petty_cash = (other_used - free_cash).max(0) + petty_from_tv_diff + free_cash;
                // Upstream b7f707453 (§U1.5 n53, u14head StepBuyInducements.java getAvailableGold):
                // INDUCEMENTS_ALLOW_UNDERDOG_SPENDING off (default on) lets no treasury in.
                let max_underdog_allowance = if is_option_enabled(game, game_option_id::INDUCEMENTS_ALLOW_UNDERDOG_SPENDING) {
                    MAX_UNDERDOG_ALLOWANCE
                } else {
                    0
                };
                self.treasury = max_underdog_allowance.min(team_treasury);
                self.petty_cash + self.treasury
            }
        } else {
            self.petty_cash = 0;
            self.treasury = 0;
            0
        };
        if home {
            self.available_inducement_gold_home = Some(available);
        } else {
            self.available_inducement_gold_away = Some(available);
        }
        available
    }

    /// Java: `showDialog(Team, freeCash, usesUnlimitedTreasury, allowSpending)` — computes the
    /// team's gold and opens its dialog when it can afford the cheapest inducement.
    fn show_dialog(&mut self, game: &Game, home: bool, free_cash: i32, uses_unlimited_treasury: bool,
                   allow_spending: bool) -> bool {
        let available_gold = self.get_available_gold(game, free_cash, uses_unlimited_treasury, allow_spending);
        let team = if home { &game.team_home } else { &game.team_away };
        let can_buy_inducements = minimum_inducement_cost(game, team) <= available_gold;
        if can_buy_inducements {
            self.dialog = Some((home, available_gold, uses_unlimited_treasury));
            return true;
        }
        false
    }

    /// Java: `swapTeam()` — move to the team that has not been visited yet and show its dialog,
    /// or go DONE once both have been (or the second team cannot afford anything).
    fn swap_team(&mut self, game: &Game) {
        let home = if self.phase_name == "HOME" && self.available_inducement_gold_away.is_none() {
            self.phase_name = "AWAY".into();
            false
        } else if self.phase_name == "AWAY" && self.available_inducement_gold_home.is_none() {
            self.phase_name = "HOME".into();
            true
        } else {
            self.phase_name = "DONE".into();
            return;
        };
        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH);
        let unlimited = self.parallel || is_option_enabled(game, INDUCEMENTS_ALWAYS_USE_TREASURY);
        if !self.show_dialog(game, home, free_cash, unlimited, true) {
            self.phase_name = "DONE".into();
        }
    }

    /// The open `DialogBuyPrayersAndInducementsParameter` as a prompt. Its budget is the
    /// dialog's `availableGold`.
    fn build_prompt(&self, game: &Game) -> StepOutcome {
        let (home, budget) = match self.dialog {
            Some((home, budget, _)) => (home, budget),
            // Java never leaves executeStep in HOME/AWAY without an open dialog.
            None => return StepOutcome::cont(),
        };
        let team = if home { &game.team_home } else { &game.team_away };
        // §Q2.8: the types the Java dialog lets the coach buy -- every type of the bb2025
        // InducementTypeFactory with a cost option (`getActualCostId(team)`), availability > 0 and
        // not `card`, priced by that option (as `inducementCosts` charges it). Stars, mercenaries
        // and (R3.4d) infamous staff are position choices the dialog reads off the roster
        // (`offered_players`, `offered_staff`).
        let full: Vec<(String, i32)> = bb2025_inducement_types(game).into_iter()
            .filter(|t| t.id != "card" && t.availability(team, &game.options) > 0)
            .filter_map(|t| t.actual_cost_id(team).map(|cost_id| (t.id.clone(), get_int_option(game, cost_id))))
            .collect();
        let (prayers, available): (Vec<_>, Vec<_>) = full.into_iter().partition(|(id, _)| id == "prayers");
        let (star_players, mercenaries, mercenary_skill_cost) = offered_players(game, team);
        StepOutcome::cont().with_prompt(AgentPrompt::BuyPrayersAndInducements {
            team_id: team.id.clone(),
            available,
            prayers,
            budget,
            star_players,
            mercenaries,
            mercenary_skill_cost,
            staff: crate::step::game::start::util_inducement_catalog::offered_staff(game, team),
        })
    }

    /// Java: `generateReport(Team, gold, newTv, boughtPrayers)`.
    fn generate_report(game: &Game, home: bool, gold: i32, new_tv: i32, bought_prayers: i32)
        -> ReportPrayersAndInducementsBought
    {
        let (team_id, inducement_set) = if home {
            (game.team_home.id.clone(), &game.turn_data_home.inducement_set)
        } else {
            (game.team_away.id.clone(), &game.turn_data_away.inducement_set)
        };
        let mut nr_of_inducements = bought_prayers;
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
        ReportPrayersAndInducementsBought::new(team_id, nr_of_inducements, nr_of_stars, nr_of_mercenaries, gold, new_tv)
    }

    /// Java: `handleTeamInducements(TurnData, Team, ClientCommandBuyInducements, int)` —
    /// extracts the Prayers of Nuffle purchase (tracked separately, see module docs) and
    /// applies the remaining purchases via the shared catalog helper. Returns a
    /// `GameEvent::BuyInducement` per inducement id actually purchased (including "prayers"),
    /// so coverage tooling can see that a purchase happened.
    fn apply_purchase(&mut self, game: &mut Game, home: bool, purchases: &[InducementPurchase],
                      star_player_position_ids: &[String], mercenary_position_ids: &[String],
                      mercenary_skills: &[Option<SkillId>], staff_position_ids: &[String]) -> Vec<GameEvent> {
        // Java `handleTeamInducements`: the command's InducementSet (one Inducement per type, the
        // last one for a repeated type, as `addInducement` keys by type).
        let types = bb2025_inducement_types(game);
        let mut inducement_set = ffb_model::model::inducement_set::InducementSet::new();
        for purchase in purchases {
            if let Some(t) = types.iter().find(|t| t.id == purchase.id) {
                inducement_set.add_inducement(InducementModel::new(t.id.clone(), purchase.count as i32, t.usages.clone()));
            }
        }
        let team = if home { &game.team_home } else { &game.team_away };
        let team_id = team.id.clone();
        // Java `inducementCosts(team, set)`: value × the `getActualCostId(team)` option, for every
        // inducement whose type has a cost id (prayers included -- they are removed only after).
        let inducement_cost: i32 = inducement_set.get_inducements().iter()
            .filter_map(|i| types.iter().find(|t| t.id == i.type_id)
                .and_then(|t| t.actual_cost_id(team))
                .map(|cost_id| i.get_value() * get_int_option(game, cost_id)))
            .sum();
        // Java: the GAME_MODIFICATION type (prayers) leaves the set; its value is the prayers bought.
        if let Some(prayers) = inducement_set.get("prayers") {
            inducement_set.remove_inducement("prayers");
            if home { self.prayers_bought_home = prayers.get_value(); } else { self.prayers_bought_away = prayers.get_value(); }
        }
        let mut events: Vec<GameEvent> = inducement_set.get_inducements().iter()
            .map(|i| GameEvent::BuyInducement {
                team_id: team_id.clone(), inducement_id: i.type_id.clone(), count: i.get_value() as u32,
            })
            .collect();
        events.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        let prayers_bought = if home { self.prayers_bought_home } else { self.prayers_bought_away };
        if prayers_bought > 0 {
            events.push(GameEvent::BuyInducement {
                team_id: team_id.clone(), inducement_id: "prayers".to_string(), count: prayers_bought as u32,
            });
        }
        // Java: `turnData.getInducementSet().add(inducementSet)`, then
        // `starCost = addStarPlayers(..)`, `staffCost = addStaff(..)`,
        // `mercCost = addMercenaries(..)`, `usedInducementGold = starCost + mercCost + inducementCost
        // + staffCost`.
        if home {
            game.turn_data_home.inducement_set.add(&inducement_set);
        } else {
            game.turn_data_away.inducement_set.add(&inducement_set);
        }
        let star_cost = self.add_star_players(game, home, star_player_position_ids);
        let staff_cost = self.add_staff(game, home, staff_position_ids);
        let merc_cost = self.add_mercenaries(game, home, mercenary_position_ids, mercenary_skills);
        let used_inducement_gold = star_cost + merc_cost + inducement_cost + staff_cost;
        // Java: `throw new FantasyFootballException(..)` when a team spends more than its
        // available gold (the client keeps within it). With no hired players this stays the check
        // it was (debug builds only); a hire is always checked.
        let available = if home { self.available_inducement_gold_home } else { self.available_inducement_gold_away };
        let available_inducement_gold = available.unwrap_or(0);
        if star_cost + merc_cost + staff_cost > 0 {
            assert!(used_inducement_gold <= available_inducement_gold,
                "Team {team_id} spent more gold than should be available, spent {used_inducement_gold} vs available {available_inducement_gold}");
        } else {
            debug_assert!(used_inducement_gold <= available_inducement_gold, "{team_id} overspent inducement gold");
        }
        if home {
            self.used_inducement_gold_home = used_inducement_gold;
        } else {
            self.used_inducement_gold_away = used_inducement_gold;
        }
        events
    }

    /// Java: `addStarPlayers(Team, String[] positionIds)` -- hires the roster's star positions:
    /// a new player per position (id `<teamId>S<n>`, the position's name, the next shirt number,
    /// type from the position), put into the reserve box. Returns the sum of the position costs --
    /// charged for a star the other team already fields too. Such a star (matched by name) is,
    /// unless ALLOW_STAR_ON_BOTH_TEAMS, not hired but REMOVED from the other team, one star taken
    /// off both teams' STAR inducement, and reported (`ReportDoubleHiredStarPlayer`).
    ///
    /// Java `sendRemovePlayer` / `UtilServerSteps.sendAddedPlayers` are client commands; the engine
    /// has no server communication layer (as `StepRiotousRookies`).
    fn add_star_players(&self, game: &mut Game, home: bool, position_ids: &[String]) -> i32 {
        let mut sum = 0;
        if position_ids.is_empty() {
            return sum;
        }
        let Some(roster) = roster_of(game, if home { &game.team_home } else { &game.team_away }) else { return sum };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };

        let other_team_star_player_by_name: HashMap<String, String> = {
            let other_team = if home { &game.team_away } else { &game.team_home };
            other_team.players.iter()
                .filter(|p| p.player_type == PlayerType::Star)
                .map(|p| (p.name.clone(), p.id.clone()))
                .collect()
        };

        let mut added_players = 0;
        let mut removed_player_list: Vec<(String, String)> = Vec::new();
        for position_id in position_ids {
            // Java: `roster.getPositionById(id)` (an unknown id is a NullPointerException there).
            let Some(position) = roster.position(position_id) else { continue };
            sum += position.cost;
            let other_team_star_player = other_team_star_player_by_name.get(&position.name);
            if !is_option_enabled(game, ALLOW_STAR_ON_BOTH_TEAMS) && other_team_star_player.is_some() {
                removed_player_list.push((other_team_star_player.unwrap().clone(), position.name.clone()));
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
            Self::remove_duplicate_player_inducements(&mut game.turn_data_home, removed, Usage::STAR);
            Self::remove_duplicate_player_inducements(&mut game.turn_data_away, removed, Usage::STAR);
            for (player_id, player_name) in &removed_player_list {
                let other_team = if home { &mut game.team_away } else { &mut game.team_home };
                other_team.players.retain(|p| &p.id != player_id);
                game.field_model.remove_player(player_id);
                game.report_list.add(ReportDoubleHiredStarPlayer::new(player_name.clone()));
            }
        }
        sum
    }

    /// Java: `addStaff(Team, List<String> positionIds)` (:495-552) -- `addStarPlayers` for the
    /// infamous coaching staff: a new player per position (id `<teamId>I<n>`, the position's name,
    /// the next shirt number), put into the reserve box; the position costs summed. A staff
    /// member the other team already has (type INFAMOUS_STAFF, matched by name) is, unless
    /// ALLOW_STAFF_ON_BOTH_TEAMS, removed from the other team instead, one taken off both teams'
    /// STAFF inducement, and reported (`ReportDoubleHiredStaff`).
    fn add_staff(&self, game: &mut Game, home: bool, position_ids: &[String]) -> i32 {
        let mut sum = 0;
        if position_ids.is_empty() {
            return sum;
        }
        let Some(roster) = roster_of(game, if home { &game.team_home } else { &game.team_away }) else { return sum };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let other_team_staff_by_name: HashMap<String, String> = {
            let other_team = if home { &game.team_away } else { &game.team_home };
            other_team.players.iter()
                .filter(|p| p.player_type == PlayerType::InfamousStaff)
                .map(|p| (p.name.clone(), p.id.clone()))
                .collect()
        };
        let mut added_players = 0;
        let mut removed_player_list: Vec<(String, String)> = Vec::new();
        for position_id in position_ids {
            // Java: `roster.getPositionById(id)` (an unknown id is a NullPointerException there).
            let Some(position) = roster.position(position_id) else { continue };
            sum += position.cost;
            let other_team_staff = other_team_staff_by_name.get(&position.name);
            if !is_option_enabled(game, ffb_model::option::game_option_id::ALLOW_STAFF_ON_BOTH_TEAMS)
                && other_team_staff.is_some()
            {
                removed_player_list.push((other_team_staff.unwrap().clone(), position.name.clone()));
            } else {
                added_players += 1;
                let team = if home { &mut game.team_home } else { &mut game.team_away };
                let nr = team.players.iter().map(|p| p.nr).fold(0, i32::max) + 1;
                let staff = Player::from_position(format!("{team_id}I{added_players}"), position.name.clone(), nr, position);
                let player_id = staff.id.clone();
                team.players.push(staff);
                game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
                UtilBox::put_player_into_box(game, &player_id);
            }
        }
        if !removed_player_list.is_empty() {
            let removed = removed_player_list.len() as i32;
            Self::remove_duplicate_player_inducements(&mut game.turn_data_home, removed, Usage::STAFF);
            Self::remove_duplicate_player_inducements(&mut game.turn_data_away, removed, Usage::STAFF);
            for (player_id, player_name) in &removed_player_list {
                let other_team = if home { &mut game.team_away } else { &mut game.team_home };
                other_team.players.retain(|p| &p.id != player_id);
                game.field_model.remove_player(player_id);
                game.report_list.add(ffb_model::report::mixed::report_double_hired_staff::ReportDoubleHiredStaff::new(Some(player_name.clone())));
            }
        }
        sum
    }

    /// Java: `addMercenaries(Team, String[] positionIds, Skill[] skills)` -- nothing unless both
    /// arrays are provided. Per position: a new player (id `<teamId>M<n>`, name
    /// `Merc <position name> <k>` with k counting per position, the next shirt number, type
    /// MERCENARY, Loner, plus `skills[i]` when not null), put into the reserve box. Returns the
    /// gold: position cost + INDUCEMENT_MERCENARIES_EXTRA_COST each, +
    /// INDUCEMENT_MERCENARIES_SKILL_COST for each extra skill.
    fn add_mercenaries(&self, game: &mut Game, home: bool, position_ids: &[String], skills: &[Option<SkillId>]) -> i32 {
        let mut sum = 0;
        if position_ids.is_empty() || skills.is_empty() {
            return sum;
        }
        let Some(roster) = roster_of(game, if home { &game.team_home } else { &game.team_away }) else { return sum };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let mut added_players = 0;
        let mut nr_by_position: HashMap<String, i32> = HashMap::new();

        let extra_cost = get_int_option(game, INDUCEMENT_MERCENARIES_EXTRA_COST);
        let skill_cost = get_int_option(game, INDUCEMENT_MERCENARIES_SKILL_COST);

        for (i, position_id) in position_ids.iter().enumerate() {
            // Java: `roster.getPositionById(id)` (an unknown id is a NullPointerException there).
            let Some(position) = roster.position(position_id) else { continue };
            sum += position.cost + extra_cost;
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
                sum += skill_cost;
                mercenary.add_skill(*skill);
            }
            let player_id = mercenary.id.clone();
            team.players.push(mercenary);
            game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
            UtilBox::put_player_into_box(game, &player_id);
        }
        sum
    }

    /// Java: `removeDuplicatePlayerInducements(TurnData, int removed, Usage)` -- takes `removed`
    /// off the first inducement with that usage and drops it at 0 or below.
    fn remove_duplicate_player_inducements(turn_data: &mut TurnData, removed: i32, usage: Usage) {
        if let Some(type_id) = turn_data.inducement_set.for_usage(usage).map(|s| s.to_string()) {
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

    /// Java: `leaveStep()` — push sequences, record gold spent / prayers bought, NEXT_STEP.
    fn leave_step(&mut self, game: &mut Game) -> StepOutcome {
        let new_tv_home = game.team_home.team_value + self.used_inducement_gold_home;
        let new_tv_away = game.team_away.team_value + self.used_inducement_gold_away;

        if self.parallel {
            let report = Self::generate_report(game, true, self.used_inducement_gold_home, new_tv_home,
                self.prayers_bought_home);
            game.report_list.add(report);
            let report = Self::generate_report(game, false, self.used_inducement_gold_away, new_tv_away,
                self.prayers_bought_away);
            game.report_list.add(report);
        }

        // Java: `Kickoff.pushSequence(new Kickoff.SequenceParams(gameState, true))` — the
        // game-opening kickoff with the coin toss, in the certified form (see
        // `sequences::opening_kickoff_sequence_for`).
        let mut seq_kickoff = crate::step::sequences::opening_kickoff_sequence_for(game.rules);
        crate::step::sequences::apply_ask_for_kick_after_roll(&mut seq_kickoff, game);
        crate::step::sequences::apply_dwarfen_wisdom(&mut seq_kickoff, game);
        let (first_home, second_home) = if new_tv_home > new_tv_away { (true, false) } else { (false, true) };
        let seq_first = Inducement::build_sequence(&InducementParams {
            inducement_phase: InducementPhase::AfterInducementsPurchased,
            home_team: first_home,
            check_forgo: false,
        });
        let seq_second = Inducement::build_sequence(&InducementParams {
            inducement_phase: InducementPhase::AfterInducementsPurchased,
            home_team: second_home,
            check_forgo: false,
        });
        let seq_riotous = RiotousRookies::build_sequence();
        // Java: `Sequence prayerSequence = new Sequence(...); prayerSequence.add(StepId.PRAYERS);`
        let seq_prayers = vec![SequenceStep::new(StepId::Prayers)];

        // Java: treasury / petty-cash bookkeeping. A team without petty cash (or when the treasury
        // is always used) spent its treasury; the underdog splits its spend via
        // setUnderDogCashValues.
        let always_use_treasury = is_option_enabled(game, INDUCEMENTS_ALWAYS_USE_TREASURY);
        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH);
        if game.game_result.home.petty_cash_from_tv_diff == 0 || always_use_treasury {
            game.game_result.home.treasury_spent_on_inducements = (self.used_inducement_gold_home - free_cash).max(0);
        } else {
            self.set_under_dog_cash_values(game, true, free_cash);
        }
        if game.game_result.away.petty_cash_from_tv_diff == 0 || always_use_treasury {
            game.game_result.away.treasury_spent_on_inducements = (self.used_inducement_gold_away - free_cash).max(0);
        } else {
            self.set_under_dog_cash_values(game, false, free_cash);
        }

        grant_special_rule_inducements(game);

        self.phase_name = "DONE".into();

        StepOutcome::next()
            .publish(StepParameter::TvHome(new_tv_home))
            .publish(StepParameter::TvAway(new_tv_away))
            .publish(StepParameter::PrayersBoughtHome(self.prayers_bought_home))
            .publish(StepParameter::PrayersBoughtAway(self.prayers_bought_away))
            .push_seq(seq_kickoff)
            .push_seq(seq_first)
            .push_seq(seq_second)
            .push_seq(seq_riotous)
            .push_seq(seq_prayers)
    }

    /// Java: `setUnderDogCashValues(TeamResult, usedInducementGold, availableInducementGold,
    /// freeCash)`. Uses the transient `treasury` share of the last dialog shown, as Java does.
    fn set_under_dog_cash_values(&self, game: &mut Game, home: bool, free_cash: i32) {
        let (used, available) = if home {
            (self.used_inducement_gold_home, self.available_inducement_gold_home.unwrap_or(0))
        } else {
            (self.used_inducement_gold_away, self.available_inducement_gold_away.unwrap_or(0))
        };
        let unspent = available - used;
        let unspent_allowance = unspent.min(self.treasury);
        let treasury_spent = self.treasury - unspent_allowance;
        let used_petty_cash = used - treasury_spent - free_cash;
        let result = if home { &mut game.game_result.home } else { &mut game.game_result.away };
        result.treasury_spent_on_inducements = treasury_spent;
        result.petty_cash_used = used_petty_cash.min(available - free_cash);
    }
}

impl Default for StepBuyInducements {
    fn default() -> Self { Self::new() }
}

impl Step for StepBuyInducements {
    fn id(&self) -> StepId { StepId::BuyInducements }

    /// Java `toJsonValue` (:705-723): INDUCEMENT_GOLD_AWAY / _HOME only when set (Integers),
    /// INDUCEMENT_COMMANDS (the buffered parallel-mode commands' JSON), STEP_PHASE
    /// (`phase.name()`), INDUCEMENTS_SELECTED_PARALLEL.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(gold) = self.available_inducement_gold_away {
            obj.insert("inducementGoldAway".into(), gold.into());
        }
        if let Some(gold) = self.available_inducement_gold_home {
            obj.insert("inducementGoldHome".into(), gold.into());
        }
        obj.insert("inducementCommands".into(), serde_json::Value::Array(self.buy_inducement_commands.iter()
            .map(|c| serde_json::from_str(c).unwrap_or_else(|_| serde_json::Value::from(c.as_str()))).collect()));
        obj.insert("stepPhase".into(), self.phase_name.as_str().into());
        obj.insert("inducementsSelectedParallel".into(), self.parallel.into());
    }

    /// Java `bb2025.start.StepBuyInducements.initFrom`: INDUCEMENT_GOLD_AWAY / _HOME,
    /// INDUCEMENT_COMMANDS (each kept as its JSON text, as `json_fields` writes it back),
    /// STEP_PHASE, INDUCEMENTS_SELECTED_PARALLEL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.available_inducement_gold_away = j.opt_i32("inducementGoldAway");
        self.available_inducement_gold_home = j.opt_i32("inducementGoldHome");
        self.buy_inducement_commands = obj.get("inducementCommands").and_then(|v| v.as_array())
            .map(|a| a.iter().map(|c| match c {
                serde_json::Value::String(s) if serde_json::from_str::<serde_json::Value>(s).is_err() => s.clone(),
                other => other.to_string(),
            }).collect())
            .unwrap_or_default();
        if let Some(phase) = j.opt_str("stepPhase") {
            self.phase_name = phase;
        }
        self.parallel = j.bool("inducementsSelectedParallel");
    }

    /// m34: the used gold and the prayers bought have no key in Java's `toJsonValue`; written
    /// here for the fast-core bridge only (`DriverGameState::step_stack_unsaved_json`). No
    /// `init_unsaved_json`: a reload loses them as before.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("usedInducementGoldHome".into(), self.used_inducement_gold_home.into());
        obj.insert("usedInducementGoldAway".into(), self.used_inducement_gold_away.into());
        obj.insert("prayersBoughtHome".into(), self.prayers_bought_home.into());
        obj.insert("prayersBoughtAway".into(), self.prayers_bought_away.into());
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_BUY_INDUCEMENTS → handleBuyInducements, then (not parallel) report this
        // team's purchase straight away: `addReport(generateReport(team, used, newTv, prayers))`.
        // headless: parallel-mode buffering not implemented — see module docs.
        let mut events = Vec::new();
        // Java: any other command is UNHANDLED -- executeStep does not run again.
        if !matches!(action, Action::BuyInducements { .. }) {
            return self.build_prompt(game);
        }
        if let Action::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids,
                                        mercenary_skills, staff_position_ids } = action {
            events = self.apply_purchase(game, *home, purchases, star_player_position_ids,
                mercenary_position_ids, mercenary_skills, staff_position_ids);
            if !self.parallel {
                let (used, prayers, team_value) = if *home {
                    (self.used_inducement_gold_home, self.prayers_bought_home, game.team_home.team_value)
                } else {
                    (self.used_inducement_gold_away, self.prayers_bought_away, game.team_away.team_value)
                };
                let report = Self::generate_report(game, *home, used, team_value + used, prayers);
                game.report_list.add(report);
            }
        }
        let mut out = self.execute_step(game);
        for ev in events { out = out.with_event(ev); }
        out
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_game_with_petty_cash(petty_home: i32, petty_away: i32) -> Game {
        let mut game = make_game();
        game.game_result.home.petty_cash_from_tv_diff = petty_home;
        game.game_result.away.petty_cash_from_tv_diff = petty_away;
        game
    }

    /// 0909 StepBuyInducements.leaveStep :659-665 + replaceBugmanInducement :713-725: a bought
    /// josefBugman (Usage.BUGMAN) becomes bugmansXXXXXX (ADD_TO_KO_RECOVERY) + dwarfenWisdom
    /// (RESETUP_D3_PLAYERS); a set without one is untouched. At 3.2.0 (:640-660) the josefBugman
    /// type does not exist and nothing is replaced.
    #[test]
    fn a_bought_josef_bugman_is_replaced_from_the_dwarfen_wisdom_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, replaced) in [("3.2.0", false), ("0909", true)] {
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            game.turn_data_home.inducement_set.add_inducement(InducementModel::new("josefBugman", 1, vec![Usage::BUGMAN]));
            grant_special_rule_inducements(&mut game);
            let home = &game.turn_data_home.inducement_set;
            assert_eq!(home.for_usage(Usage::BUGMAN).is_none(), replaced, "{rev}");
            assert_eq!(home.for_usage(Usage::RESETUP_D3_PLAYERS).is_some(), replaced, "{rev}");
            assert_eq!(home.for_usage(Usage::ADD_TO_KO_RECOVERY).is_some(), replaced, "{rev}");
            assert!(game.turn_data_away.inducement_set.for_usage(Usage::RESETUP_D3_PLAYERS).is_none());
        }
    }

    #[test]
    fn initial_phase_is_init() {
        let step = StepBuyInducements::new();
        assert_eq!(step.phase_name, "INIT");
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepBuyInducements::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

    #[test]
    fn inducements_disabled_skips_to_next_step() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        // INDUCEMENTS factory default is `true`, so disable it explicitly to exercise the skip path.
        game.options.set(INDUCEMENTS, "false");
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.phase_name, "DONE");
    }

    #[test]
    fn equal_tv_no_treasury_spending_skips_to_next_step() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game();
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.available_inducement_gold_home, Some(0));
        assert_eq!(step.available_inducement_gold_away, Some(0));
    }

    /// A purchase without hired players (empty star / mercenary lists).
    fn buy(home: bool, purchases: Vec<InducementPurchase>) -> Action {
        Action::BuyInducements {
            home, purchases,
            star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
        }
    }

    fn answer(step: &mut StepBuyInducements, game: &mut Game, home: bool,
              purchases: Vec<InducementPurchase>) -> StepOutcome {
        step.handle_command(&buy(home, purchases), game, &mut GameRng::new(0))
    }

    // ── hiring star players and mercenaries (Java addStarPlayers / addMercenaries) ──────────

    use crate::step::game::start::util_inducement_catalog::{selected_player_inducements, test_hire_roster};

    /// Home is the underdog with `petty_home` petty cash, away the overdog with `treasury_away`;
    /// both teams carry the hire test roster. The step is started and stands at away's dialog.
    fn hire_game(petty_home: i32, treasury_away: i32) -> (Game, StepBuyInducements) {
        let mut game = make_game_with_petty_cash(petty_home, 0);
        game.team_home.roster = Some(Box::new(test_hire_roster()));
        game.team_away.roster = Some(Box::new(test_hire_roster()));
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_300_000;
        game.team_away.treasury = treasury_away;
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        (game, step)
    }

    /// The command a Java client sends for these ticks: the position ids plus the `starPlayers` /
    /// `mercenaries` counts in the InducementSet (`getSelectedInducements`).
    fn hire(home: bool, stars: &[&str], mercs: &[(&str, Option<SkillId>)]) -> Action {
        Action::BuyInducements {
            home,
            purchases: selected_player_inducements(Rules::Bb2025, stars.len(), mercs.len()),
            star_player_position_ids: stars.iter().map(|s| s.to_string()).collect(),
            mercenary_position_ids: mercs.iter().map(|(id, _)| id.to_string()).collect(),
            mercenary_skills: mercs.iter().map(|(_, skill)| *skill).collect(), staff_position_ids: vec![],
        }
    }

    /// The dialog's hire tables (Java StarPlayerTableModel / MercenaryTableModel.buildRowData):
    /// the roster's STAR positions at their cost; one mercenary row per free slot of every other
    /// position at cost + INDUCEMENT_MERCENARIES_EXTRA_COST (30k), sorted by cost; a BIG_GUY only
    /// below the roster's maxBigGuys (0 here); the extra-skill surcharge (50k).
    #[test]
    fn prompt_offers_the_roster_stars_and_mercenaries() {
        let (mut game, _) = hire_game(300_000, 0);
        // One lineman already on the away team: 2 - 1 free lineman slots.
        let roster = test_hire_roster();
        game.team_away.players.push(Player::from_position("a1", "a1", 1, roster.position("lineman").unwrap()));
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, star_players, mercenaries, mercenary_skill_cost, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(star_players, vec![("griff".to_string(), 280_000)]);
                assert_eq!(mercenaries, vec![("lineman".to_string(), 80_000), ("blitzer".to_string(), 120_000)]);
                assert_eq!(mercenary_skill_cost, 50_000);
            }
            other => panic!("expected the buy prompt, got {other:?}"),
        }
    }

    /// Java addStarPlayers: gold = the position's cost; the player is `<teamId>S1`, named after
    /// the position, type STAR (from the position), next shirt number, RESERVE in the box. The
    /// team value and treasury are not touched; the report carries team value + gold used.
    #[test]
    fn hiring_one_star_player() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        let out = step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.used_inducement_gold_home, 280_000);
        assert_eq!(game.team_home.players.len(), 1);
        let star = &game.team_home.players[0];
        assert_eq!(star.id, "homeS1");
        assert_eq!(star.name, "Griff Oberwald");
        assert_eq!(star.position_id, "griff");
        assert_eq!(star.player_type, PlayerType::Star);
        assert_eq!(star.nr, 1);
        assert!(star.has_skill(SkillId::Block) && star.has_skill(SkillId::Dodge));
        assert_eq!(game.field_model.player_state("homeS1").map(|s| s.base()), Some(PS_RESERVE));
        assert!(game.field_model.player_coordinate("homeS1").is_some(), "boxed as a reserve");
        assert_eq!(game.team_home.team_value, 1_000_000);
        assert_eq!(game.team_home.treasury, 0);
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 1);
        let report = game.report_list.get_reports()[1].to_json().unwrap();
        assert_eq!(report["teamId"], "home");
        assert_eq!(report["nrOfStars"], 1);
        assert_eq!(report["nrOfMercenaries"], 0);
        assert_eq!(report["gold"], 280_000);
        assert_eq!(report["teamValue"], 1_280_000);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::TvHome(1_280_000))));
        // Underdog: all of it petty cash (Java setUnderDogCashValues).
        assert_eq!(game.game_result.home.petty_cash_used, 280_000);
        assert_eq!(game.game_result.home.treasury_spent_on_inducements, 0);
    }

    /// Java addMercenaries without a skill: position cost + INDUCEMENT_MERCENARIES_EXTRA_COST
    /// (50k + 30k); `<teamId>M1`, "Merc <position name> 1", type MERCENARY, Loner.
    #[test]
    fn hiring_a_mercenary_without_an_extra_skill() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&hire(true, &[], &[("lineman", None)]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.used_inducement_gold_home, 80_000);
        let merc = &game.team_home.players[0];
        assert_eq!(merc.id, "homeM1");
        assert_eq!(merc.name, "Merc Human Lineman 1");
        assert_eq!(merc.player_type, PlayerType::Mercenary);
        assert!(merc.has_skill(SkillId::Loner));
        assert!(!merc.has_skill(SkillId::Block));
        assert_eq!(game.field_model.player_state("homeM1").map(|s| s.base()), Some(PS_RESERVE));
        assert!(game.field_model.player_coordinate("homeM1").is_some());
        let report = game.report_list.get_reports()[1].to_json().unwrap();
        assert_eq!(report["nrOfMercenaries"], 1);
        assert_eq!(report["nrOfStars"], 0);
        assert_eq!(report["gold"], 80_000);
    }

    /// Java addMercenaries with `pSkills[i] != null`: + INDUCEMENT_MERCENARIES_SKILL_COST (50k)
    /// and the skill; a second mercenary of the same position is "... 2" with the next id and nr.
    #[test]
    fn hiring_mercenaries_with_an_extra_skill() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(
            &hire(true, &[], &[("lineman", Some(SkillId::Block)), ("lineman", None)]),
            &mut game, &mut GameRng::new(0));
        // (50k + 30k + 50k) + (50k + 30k)
        assert_eq!(step.used_inducement_gold_home, 210_000);
        let (first, second) = (&game.team_home.players[0], &game.team_home.players[1]);
        assert_eq!((first.id.as_str(), first.name.as_str(), first.nr), ("homeM1", "Merc Human Lineman 1", 1));
        assert_eq!((second.id.as_str(), second.name.as_str(), second.nr), ("homeM2", "Merc Human Lineman 2", 2));
        assert!(first.has_skill(SkillId::Loner) && first.has_skill(SkillId::Block));
        assert!(second.has_skill(SkillId::Loner) && !second.has_skill(SkillId::Block));
        // The option values are read, not constants.
        let (mut game, mut step) = hire_game(300_000, 0);
        game.options.set(INDUCEMENT_MERCENARIES_EXTRA_COST, "10000");
        game.options.set(INDUCEMENT_MERCENARIES_SKILL_COST, "20000");
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&hire(true, &[], &[("blitzer", Some(SkillId::Dodge))]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.used_inducement_gold_home, 90_000 + 10_000 + 20_000);
    }

    /// Java addMercenaries returns 0 unless BOTH arrays are provided (`ArrayTool.isProvided`).
    #[test]
    fn mercenary_positions_without_a_skill_array_hire_nobody() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&Action::BuyInducements {
            home: true, purchases: vec![], star_player_position_ids: vec![],
            mercenary_position_ids: vec!["lineman".into()], mercenary_skills: vec![], staff_position_ids: vec![],
        }, &mut game, &mut GameRng::new(0));
        assert!(game.team_home.players.is_empty());
        assert_eq!(step.used_inducement_gold_home, 0);
    }

    /// Java handleTeamInducements: star + mercenary + inducement gold above the available gold
    /// throws FantasyFootballException("... spent more gold than should be available ...").
    #[test]
    #[should_panic(expected = "spent more gold than should be available, spent 380000 vs available 300000")]
    fn hiring_beyond_the_available_gold_is_rejected() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        let mut action = hire(true, &["griff"], &[]);
        if let Action::BuyInducements { purchases, .. } = &mut action {
            purchases.push(InducementPurchase { id: "bribes".into(), count: 1 });
        }
        step.handle_command(&action, &mut game, &mut GameRng::new(0));
    }

    /// Java addStarPlayers with ALLOW_STAR_ON_BOTH_TEAMS off (the default): a star the other team
    /// already hired is NOT added; the other team's copy is removed (team + field model), one star
    /// is taken off both teams' STAR inducement, ReportDoubleHiredStarPlayer is added -- and the
    /// position's cost is still charged to both.
    #[test]
    fn a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000, 300_000);
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_away.players.len(), 1);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 1);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert!(game.team_away.players.is_empty(), "the other team's star is removed");
        assert!(game.team_home.players.is_empty(), "and the hiring team does not get him");
        assert!(game.field_model.player_state("awayS1").is_none());
        assert!(game.field_model.player_coordinate("awayS1").is_none());
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 0);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 0);
        assert_eq!(step.used_inducement_gold_away, 280_000);
        assert_eq!(step.used_inducement_gold_home, 280_000);
        let reports = game.report_list.get_reports();
        let double: Vec<_> = reports.iter().filter(|r| r.get_id() == ReportId::DOUBLE_HIRED_STAR_PLAYER).collect();
        assert_eq!(double.len(), 1);
        assert_eq!(double[0].to_json().unwrap()["starPlayerName"], "Griff Oberwald");
        // Reported before the hiring team's purchase report, whose star count is already 0.
        let ids: Vec<ReportId> = reports.iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::PRAYERS_AND_INDUCEMENTS_BOUGHT, ReportId::DOUBLE_HIRED_STAR_PLAYER,
            ReportId::PRAYERS_AND_INDUCEMENTS_BOUGHT]);
        assert_eq!(reports[2].to_json().unwrap()["nrOfStars"], 0);
        assert_eq!(reports[2].to_json().unwrap()["gold"], 280_000);
    }

    /// Java bb2025 StepBuyInducements.addStaff (:495-552): the staff member joins the hiring team
    /// (id `<team>I1`, reserve box) at its cost; when the other team has him already (and
    /// ALLOW_STAFF_ON_BOTH_TEAMS is off) he leaves that team instead, one STAFF inducement comes
    /// off both teams and ReportDoubleHiredStaff is written.
    #[test]
    fn infamous_staff_join_and_are_lost_to_both_when_hired_twice() {
        use ffb_model::model::roster_position::RosterPosition;
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000, 300_000);
        let mut roster = test_hire_roster();
        roster.positions.push(RosterPosition {
            id: "coach".into(), name: "Infamous Coach".into(), player_type: PlayerType::InfamousStaff,
            quantity: 1, cost: 100_000, ..Default::default()
        });
        game.team_home.roster = Some(Box::new(roster.clone()));
        game.team_away.roster = Some(Box::new(roster));
        let staff = |home: bool| Action::BuyInducements {
            home, purchases: vec![], star_player_position_ids: vec![], mercenary_position_ids: vec![],
            mercenary_skills: vec![], staff_position_ids: vec!["coach".into()],
        };
        step.handle_command(&staff(false), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_away.players.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["awayI1"]);
        assert_eq!(game.field_model.player_state("awayI1").map(|s| s.base()), Some(PS_RESERVE));
        assert_eq!(step.used_inducement_gold_away, 100_000);

        step.handle_command(&staff(true), &mut game, &mut GameRng::new(0));
        assert!(game.team_away.players.is_empty(), "the other team's staff member leaves");
        assert!(game.team_home.players.is_empty(), "and the hiring team does not get him");
        assert_eq!(step.used_inducement_gold_home, 100_000);
        assert!(game.report_list.has_report(ReportId::DOUBLE_HIRED_STAFF));
    }

    /// With ALLOW_STAR_ON_BOTH_TEAMS on, both teams field the star.
    #[test]
    fn a_star_both_teams_hire_plays_for_both_when_allowed() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000, 300_000);
        game.options.set(ALLOW_STAR_ON_BOTH_TEAMS, "true");
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_away.players.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["awayS1"]);
        assert_eq!(game.team_home.players.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["homeS1"]);
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 1);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 1);
        assert!(!game.report_list.has_report(ReportId::DOUBLE_HIRED_STAR_PLAYER));
    }

    /// An action with empty star / mercenary lists is the purchase it always was: nobody joins
    /// either team and only the inducements are charged.
    #[test]
    fn empty_hire_lists_behave_as_before() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true, vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.team_home.players.is_empty() && game.team_away.players.is_empty());
        assert_eq!(step.used_inducement_gold_home, 100_000);
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 0);
        let report = game.report_list.get_reports()[1].to_json().unwrap();
        assert_eq!((report["nrOfStars"].as_i64(), report["nrOfMercenaries"].as_i64()), (Some(0), Some(0)));
    }

    /// Java `init`: the team WITHOUT petty cash (the overdog) is asked first, from its treasury
    /// (overdog spending is allowed by default, `useUnlimitedTreasury = true`).
    #[test]
    fn overdog_is_asked_first_from_its_treasury() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        game.team_away.treasury = 30_000;
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.phase_name, "AWAY");
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(budget, 30_000);
            }
            other => panic!("expected BuyPrayersAndInducements prompt, got {other:?}"),
        }
    }

    /// Java `minimumInducementCost` is 0 (the INDUCEMENT_DUMMY-priced types), so even an overdog
    /// with no treasury at all is shown its dialog — Java reports a purchase for both teams in
    /// every unequal-TV parity game.
    #[test]
    fn overdog_with_no_gold_is_still_shown_its_dialog() {
        let mut game = make_game_with_petty_cash(5_000, 0);
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(budget, 0);
            }
            other => panic!("expected the overdog's dialog, got {other:?}"),
        }
    }

    #[test]
    fn prompt_lists_prayers_separately_from_available() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.options.set(INDUCEMENTS, "true");
        // Prayers are buyable only with INDUCEMENT_PRAYERS_MAX > 0 (factory default 0).
        game.options.set(ffb_model::option::game_option_id::INDUCEMENT_PRAYERS_MAX, "3");
        let mut step = StepBuyInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { available, prayers, .. }) => {
                assert!(prayers.iter().any(|(id, _)| id == "prayers"));
                assert!(!available.iter().any(|(id, _)| id == "prayers"));
                // Java costs come from the options: bribes INDUCEMENT_BRIBES_COST (100k).
                assert!(available.iter().any(|(id, cost)| id == "bribes" && *cost == 100_000));
                // INDUCEMENT_DUMMY-limited types (availability 0) are not offered.
                assert!(!available.iter().any(|(id, _)| id == "throwARock"));
            }
            other => panic!("expected BuyPrayersAndInducements prompt, got {other:?}"),
        }
    }

    /// Java `getAvailableGold` for the underdog: max(overdogSpend - freeCash, 0) + its petty cash
    /// from the TV difference + freeCash, plus at most MAX_UNDERDOG_ALLOWANCE of its treasury.
    #[test]
    fn underdog_is_asked_second_with_petty_cash_plus_capped_treasury() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        game.team_home.treasury = 80_000;
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = answer(&mut step, &mut game, false, vec![]);
        assert_eq!(step.phase_name, "HOME");
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "home");
                assert_eq!(budget, 100_000 + MAX_UNDERDOG_ALLOWANCE);
            }
            other => panic!("expected BuyPrayersAndInducements prompt for home, got {other:?}"),
        }
    }

    /// §U1.5 option INDUCEMENTS_ALLOW_UNDERDOG_SPENDING (upstream b7f707453, u14head
    /// StepBuyInducements.getAvailableGold): set false, the underdog gets its petty cash only.
    #[test]
    fn underdog_spending_disallowed_adds_no_treasury() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        game.team_home.treasury = 80_000;
        game.options.set("inducementsAllowUnderdogSpending", "false");
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        let out = answer(&mut step, &mut game, false, vec![]);
        match out.prompt {
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "home");
                assert_eq!(budget, 100_000);
            }
            other => panic!("expected BuyPrayersAndInducements prompt for home, got {other:?}"),
        }
    }

    /// Java `handleCommand` (not parallel): each answer is reported immediately, so the overdog's
    /// report precedes the underdog's, and Bribery and Corruption comes after both (leaveStep).
    #[test]
    fn each_answer_is_reported_in_answer_order() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_petty_cash(5_000, 0);
        game.team_home.team_value = 1_095_000;
        game.team_away.team_value = 1_100_000;
        game.team_home.special_rules.push("Bribery and Corruption".into());
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true, vec![]);
        assert_eq!(out.action, StepAction::NextStep);
        let reports = game.report_list.get_reports();
        let ids: Vec<ReportId> = reports.iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![
            ReportId::PRAYERS_AND_INDUCEMENTS_BOUGHT,
            ReportId::PRAYERS_AND_INDUCEMENTS_BOUGHT,
            ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL,
        ]);
        let first = reports[0].to_json().unwrap();
        assert_eq!(first["teamId"], "away");
        assert_eq!(first["gold"], 0);
        assert_eq!(first["teamValue"], 1_100_000);
        let second = reports[1].to_json().unwrap();
        assert_eq!(second["teamId"], "home");
        assert_eq!(second["teamValue"], 1_095_000);
    }

    #[test]
    fn both_sides_submitting_advances_to_next_step() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true,
            vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert_eq!(out.action, StepAction::NextStep);
        // Java `turnData.getInducementSet().add(set)`: the bribe lives in the turn's InducementSet.
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 1);
    }

    /// Java `handleTeamInducements` charges `value × getActualCostId(team)` and never touches the
    /// team's treasury (leaveStep records `treasurySpentOnInducements` instead).
    #[test]
    fn purchase_tracks_used_gold_and_leaves_the_treasury_alone() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.team_home.treasury = 500_000;
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert_eq!(game.team_home.treasury, 500_000);
        assert_eq!(step.used_inducement_gold_home, 100_000);
    }

    #[test]
    fn prayers_purchase_tracked_separately_from_inducement_set() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "prayers".into(), count: 2 }]);
        assert_eq!(step.prayers_bought_home, 2);
        assert!(game.turn_data_home.inducement_set.get("prayers").is_none());
        // 2 × INDUCEMENT_PRAYERS_COST (factory default 50k): charged before the prayers leave the set.
        assert_eq!(step.used_inducement_gold_home, 100_000);
    }

    /// Java takes the command's prayer count as sent (`prayersBought = prayers.getValue()`); the
    /// client enforces the maximum.
    #[test]
    fn prayers_purchase_value_is_taken_as_sent() {
        let mut game = make_game_with_petty_cash(1_000_000, 0);
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "prayers".into(), count: 4 }]);
        assert_eq!(step.prayers_bought_home, 4);
    }

    #[test]
    fn leave_step_publishes_prayers_bought_parameters() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true,
            vec![InducementPurchase { id: "prayers".into(), count: 1 }]);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PrayersBoughtHome(1))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PrayersBoughtAway(0))));
    }

    /// The pushed kickoff is the certified game-opening kickoff (coin toss first).
    #[test]
    fn leave_step_pushes_the_opening_kickoff_with_the_coin_toss() {
        let mut game = make_game_with_petty_cash(5_000, 0);
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true, vec![]);
        let kickoff = &out.pushes[0];
        assert_eq!(kickoff[0].step_id, StepId::CoinChoice);
        // From DWARFEN_WISDOM (0909) the two StepDwarfenWisdom follow the setups.
        let mut expected = crate::step::sequences::opening_kickoff_sequence_for(Rules::Bb2025);
        crate::step::sequences::apply_dwarfen_wisdom(&mut expected, &game);
        assert_eq!(kickoff.len(), expected.len());
    }
    #[test]
    fn leave_step_pushes_kickoff_inducements_riotous_and_prayers_sequences() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &buy(true, vec![]),
            &mut game,
            &mut GameRng::new(0),
        );
        let out = step.handle_command(
            &buy(false, vec![]),
            &mut game,
            &mut GameRng::new(0),
        );
        // Kickoff + 2×Inducement + RiotousRookies + Prayers = 5 sequences.
        assert_eq!(out.pushes.len(), 5);
    }

    #[test]
    fn bribery_and_corruption_special_rule_grants_inducement_on_leave_step() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.options.set(INDUCEMENTS, "true");
        game.team_home.special_rules.push("Bribery and Corruption".into());
        let mut step = StepBuyInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        step.handle_command(
            &buy(true, vec![]),
            &mut game,
            &mut GameRng::new(0),
        );
        step.handle_command(
            &buy(false, vec![]),
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(game.turn_data_home.inducement_set.get("briberyAndCorruption").is_some());
        assert!(game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL));
    }
}
