/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.start.StepBuyCardsAndInducements`.
///
/// Step in start game sequence to buy cards and inducements (BB2020).
///
/// Sets stepParameter INDUCEMENT_GOLD_AWAY / INDUCEMENT_GOLD_HOME for all steps on the stack.
///
/// Java phase machine:
///   INIT → determine who has petty cash (or both via allowEvenCTV), set phase HOME or AWAY.
///   HOME / AWAY → show card/inducement dialog; handle CLIENT_SELECT_CARD_TO_BUY /
///                 CLIENT_BUY_INDUCEMENTS; swap team on completion.
///   DONE → leaveStep() — push Kickoff + Inducement(AFTER_INDUCEMENTS_PURCHASED) × 2 +
///           RiotousRookies sequences; record treasury/pettyCash spent; NEXT_STEP.
///
/// Inducement purchases are data-driven from `data/inducements/bb2020_inducements.json` (fixed
/// costs; see `util_inducement_catalog`) rather than a ported `InducementTypeFactory`. Dialogs
/// are shown sequentially (whichever team's `phase` is active) via `AgentPrompt::BuyInducements`.
///
/// In "parallel" mode (equal-TV games with allowEvenCTV option set) both teams' budgets are
/// computed up front, but — since the driver only supports one pending prompt at a time — this
/// translation still resolves the dialogs sequentially rather than truly simultaneously; the
/// `buy_inducement_commands` buffer is unused (a known, narrower-path simplification).
///
/// USE_PREDEFINED_INDUCEMENTS: skips the dialog; applying the predefined sets needs Java's
/// Team.getInducementSet() on the Rust Team (HARDENING_BACKLOG §Q2.10).
/// Cards: Java's bb2020 `Cards` (`inducement/bb2020/Cards.java`) is an EMPTY set, so `buildDecks`
/// builds no deck and no card can be bought or handled in a bb2020 game (§Q3.3): the card paths
/// below have nothing to do, by construction, not by omission.
/// Star players and mercenaries: `Action::BuyInducements` carries the command's star-player and
///   mercenary position ids (+ mercenary skills); `handleBuyInducements` hires them
///   (`add_star_players` / `add_mercenaries`) and charges them with the inducements.
/// headless: the action has no staff position ids -- `add_staff` is implemented but never called
///   from a prompt (infamous staff purchasing is still open, HARDENING_BACKLOG §Q2.8).
/// BriberyAndCorruption: adds 1 briberyAndCorruption inducement if team has the special rule.
/// rerollOnesOnKOs: adds 1 bugmansXXXXXX inducement if any team player has canReRollOnesOnKORecovery.
use std::collections::HashMap;
use ffb_model::data::loader::find_position;
use ffb_model::enums::{InducementPhase, PlayerType, PlayerState, PS_RESERVE};
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::skill_def::{SkillId, SkillWithValue};
use ffb_model::model::turn_data::TurnData;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::util_box::UtilBox;
use ffb_model::report::bb2020::report_cards_and_inducements_bought::ReportCardsAndInducementsBought;
use ffb_model::report::mixed::report_bribery_and_corruption_re_roll::ReportBriberyAndCorruptionReRoll;
use ffb_model::option::game_option_id::{
    INDUCEMENTS, FREE_INDUCEMENT_CASH, FREE_CARD_CASH,
    INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV, INDUCEMENTS_ALLOW_OVERDOG_SPENDING,
    USE_PREDEFINED_INDUCEMENTS, INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG,
    ALLOW_STAR_ON_BOTH_TEAMS, ALLOW_STAFF_ON_BOTH_TEAMS,
    INDUCEMENT_MERCENARIES_EXTRA_COST, INDUCEMENT_MERCENARIES_SKILL_COST,
    INDUCEMENTS_ALWAYS_USE_TREASURY,
};
use ffb_model::option::util_game_option::{is_option_enabled, get_int_option};
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::sequence::SequenceStep;
use crate::step::generator::common::inducement::InducementParams;
use crate::step::generator::common::{Inducement, RiotousRookies};
use crate::step::game::start::util_minimum_inducement_cost::minimum_inducement_cost;
use crate::step::game::start::util_inducement_catalog::{offered_players, roster_of};
use ffb_model::report::report_double_hired_star_player::ReportDoubleHiredStarPlayer;

/// Phase enum mirroring the private inner `Phase` in Java.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Java: INIT
    Init,
    /// Java: HOME — home team is buying.
    Home,
    /// Java: AWAY — away team is buying.
    Away,
    /// Java: DONE — both done; ready to leave step.
    Done,
}

impl Phase {
    fn from_name(s: &str) -> Self {
        match s {
            "HOME"  => Phase::Home,
            "AWAY"  => Phase::Away,
            "DONE"  => Phase::Done,
            _       => Phase::Init,
        }
    }

    fn as_name(self) -> &'static str {
        match self {
            Phase::Init => "INIT",
            Phase::Home => "HOME",
            Phase::Away => "AWAY",
            Phase::Done => "DONE",
        }
    }
}

/// Java: `StepBuyCardsAndInducements` (bb2020/start).
pub struct StepBuyCardsAndInducements {
    /// Java: `availableInducementGoldHome` — None until set.
    pub available_inducement_gold_home: Option<i32>,
    /// Java: `availableInducementGoldAway` — None until set.
    pub available_inducement_gold_away: Option<i32>,
    /// Java: `usedInducementGoldHome` (init 0).
    pub used_inducement_gold_home: i32,
    /// Java: `usedInducementGoldAway` (init 0).
    pub used_inducement_gold_away: i32,
    /// Java: `parallel` — true when both teams buy simultaneously (equal CTV).
    pub parallel: bool,
    /// Java: `phase` — current buying phase.
    pub phase: Phase,
    /// Java: `buyInducementCommands` — buffered in parallel mode.
    pub buy_inducement_commands: Vec<String>,
    /// Java: `currentSelection` — the card the coach just chose (None = not choosing card).
    pub current_selection: Option<String>,
    /// The dialog `showDialog` opened and that is still waiting for its answer:
    /// (home?, availableGold). Java hands it to `UtilServerDialog.showDialog`; here it becomes
    /// the step's prompt.
    dialog: Option<(bool, i32)>,
}

impl StepBuyCardsAndInducements {
    pub fn new() -> Self {
        Self {
            available_inducement_gold_home: None,
            available_inducement_gold_away: None,
            used_inducement_gold_home: 0,
            used_inducement_gold_away: 0,
            parallel: false,
            phase: Phase::Init,
            buy_inducement_commands: Vec::new(),
            current_selection: None,
            dialog: None,
        }
    }

    /// Java: `executeStep()` — main state machine dispatch.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.dialog = None;
        match self.phase {
            Phase::Init => self.init(game),
            Phase::Home | Phase::Away => {
                if self.current_selection.is_some() {
                    self.handle_card()
                } else {
                    self.swap_team(game)
                }
            }
            Phase::Done => {}
        }

        if self.phase == Phase::Done {
            self.leave_step(game, rng)
        } else {
            self.build_prompt(game)
        }
    }

    /// Java: `getAvailableGold(int freeCash, boolean useTreasury, boolean allowSpending)` for the
    /// team whose phase is active: its treasury (plus free cash), or the overdog's spend plus its
    /// own petty cash from the team-value difference.
    fn get_available_gold(&mut self, game: &Game, free_cash: i32, use_treasury: bool, allow_spending: bool) -> i32 {
        let home = self.phase == Phase::Home;
        let available = if !allow_spending {
            0
        } else if home {
            if use_treasury { free_cash + game.team_home.treasury }
            else { self.used_inducement_gold_away + game.game_result.home.petty_cash_from_tv_diff }
        } else if use_treasury {
            free_cash + game.team_away.treasury
        } else {
            self.used_inducement_gold_home + game.game_result.away.petty_cash_from_tv_diff
        };
        if home {
            self.available_inducement_gold_home = Some(available);
        } else {
            self.available_inducement_gold_away = Some(available);
        }
        available
    }

    /// Java: `showDialog(Team, freeCash, usesTreasury, allowSpending)` — opens the team's dialog
    /// when it can buy a card or afford the cheapest inducement.
    ///
    /// `canBuyCards` needs `MAX_NR_OF_CARDS > 0`, gold of at least CARDS_SPECIAL_PLAY_COST (100k)
    /// and a deck with more than one card. Java then draws card choices with six `rollDice` calls
    /// (`updateChoices`); the card system is not ported (see module docs), so this translation
    /// cannot take that branch. No drafted squad reaches it: the largest treasury is 50k and no
    /// team-value gap reaches 100k (checked over every cross game of 2026-11-12's sweep).
    fn show_dialog(&mut self, game: &mut Game, home: bool, free_cash: i32, uses_treasury: bool, allow_spending: bool) -> bool {
        let available_gold = self.get_available_gold(game, free_cash, uses_treasury, allow_spending);
        let team = if home { &game.team_home } else { &game.team_away };
        let can_buy_inducements = minimum_inducement_cost(game, team) <= available_gold;
        if can_buy_inducements {
            self.dialog = Some((home, available_gold));
            // Java :316-317 `UtilServerDialog.showDialog(createDialogParameter(...), false)`: the
            // dialog goes on the game (U6.2 compares it with Java's).
            let parameter = Self::create_dialog_parameter(game, team.id.clone(), available_gold, uses_treasury);
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, parameter, false);
            return true;
        }
        false
    }

    /// Java `createDialogParameter(teamId, availableGold, canBuyCards, cardSlots, cardPrice,
    /// usesTreasury)` (:420-432) with `canBuyCards` false (see `show_dialog`): no card choices are
    /// drawn, and `nrOfCardsPerType` holds every bb2020 card type's deck size -- zero, as Java's
    /// `buildDecks` (:410-418) builds an empty deck per `CardTypeFactory` type (bb2020 Cards is empty).
    fn create_dialog_parameter(game: &Game, team_id: String, available_gold: i32, uses_treasury: bool)
        -> ffb_model::dialog::dialog_parameter_factory::DialogParameter {
        use ffb_model::inducement::bb2020::card_type::CardType as Bb2020CardType;
        use ffb_model::inducement::card_type::CardType as _;
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::BuyCardsAndInducements(
            ffb_model::dialog::dialog_buy_cards_and_inducements_parameter::DialogBuyCardsAndInducementsParameter {
                team_id: Some(team_id),
                available_gold,
                card_slots: get_int_option(game, ffb_model::option::game_option_id::MAX_NR_OF_CARDS),
                card_price: get_int_option(game, ffb_model::option::game_option_id::CARDS_SPECIAL_PLAY_COST),
                nr_of_cards_per_type: [Bb2020CardType::MAGIC_ITEM, Bb2020CardType::DIRTY_TRICK].iter()
                    .map(|t| (Some(t.get_name().to_string()), 0)).collect(),
                card_choices: Some(Default::default()),
                can_buy_cards: false,
                uses_treasury,
            })
    }

    /// The open `DialogBuyCardsAndInducementsParameter` as a prompt. Card drawing/choice is out of
    /// scope (see module docs), so `available` here only carries the catalog-driven inducements.
    fn build_prompt(&self, game: &Game) -> StepOutcome {
        let (home, budget) = match self.dialog {
            Some(d) => d,
            // Java never leaves executeStep in HOME/AWAY without an open dialog.
            None => return StepOutcome::cont(),
        };
        let team = if home { &game.team_home } else { &game.team_away };
        // §Q2.8: the bb2020 InducementTypeFactory types with a cost option, availability > 0 and
        // not `card`, priced by `getActualCostId(team)` (as `inducementCosts` charges them).
        let available: Vec<(String, i32)> = ffb_model::factory::inducement_type_factory::all_types_in(game.rules)
            .into_iter()
            .filter(|t| t.id != "card" && t.availability(team, &game.options) > 0)
            .filter_map(|t| t.actual_cost_id(team)
                .map(|cost_id| (t.id.clone(), ffb_model::option::util_game_option::get_int_option(game, cost_id))))
            .collect();
        // The dialog's star-player, mercenary and (R3.4d) infamous-staff tables, read off the
        // roster as the client does.
        let (star_players, mercenaries, mercenary_skill_cost) = offered_players(game, team);
        StepOutcome::cont().with_prompt(AgentPrompt::BuyInducements {
            team_id: team.id.clone(),
            available,
            budget,
            star_players,
            mercenaries,
            mercenary_skill_cost,
            staff: crate::step::game::start::util_inducement_catalog::offered_staff(game, team),
        })
    }

    /// Java: `handleBuyInducements(Game, ClientCommandBuyInducements)` — adds the command's
    /// inducement set to the turn data, hires its star players and mercenaries, and records the
    /// gold used (infamous staff: no action field, see module docs). Returns a
    /// `GameEvent::BuyInducement` per inducement id actually purchased.
    fn apply_purchase(&mut self, game: &mut Game, home: bool, purchases: &[crate::action::InducementPurchase],
                      star_player_position_ids: &[String], mercenary_position_ids: &[String],
                      mercenary_skills: &[Option<SkillId>], staff_position_ids: &[String]) -> Vec<GameEvent> {
        // Java `handleBuyInducements`: `turnData.getInducementSet().add(command set)`, then
        // `usedInducementGold = star + merc + inducementCosts(team, set) + staff` (assigned).
        let types = ffb_model::factory::inducement_type_factory::all_types_in(game.rules);
        let mut set = ffb_model::model::inducement_set::InducementSet::new();
        for purchase in purchases {
            if let Some(t) = types.iter().find(|t| t.id == purchase.id) {
                set.add_inducement(ffb_model::inducement::inducement::Inducement::new(
                    t.id.clone(), purchase.count as i32, t.usages.clone()));
            }
        }
        let team = if home { &game.team_home } else { &game.team_away };
        let team_id = team.id.clone();
        let inducement_cost: i32 = set.get_inducements().iter()
            .filter_map(|i| types.iter().find(|t| t.id == i.type_id)
                .and_then(|t| t.actual_cost_id(team))
                .map(|cost_id| i.get_value() * ffb_model::option::util_game_option::get_int_option(game, cost_id)))
            .sum();
        let mut events: Vec<GameEvent> = set.get_inducements().iter()
            .map(|i| GameEvent::BuyInducement {
                team_id: team_id.clone(), inducement_id: i.type_id.clone(), count: i.get_value() as u32 })
            .collect();
        events.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        if home {
            game.turn_data_home.inducement_set.add(&set);
        } else {
            game.turn_data_away.inducement_set.add(&set);
        }
        // Java :166-171: `starCost = addStarPlayers(..)`, `staffCost = addStaff(..)`,
        // `mercCost = addMercenaries(..)`, then
        // `usedInducementGold = starCost + mercCost + inducementCost + staffCost`. R3.4d: the staff
        // ids are on the action now (the step never hired staff before).
        let star_cost = self.add_star_players(game, home, star_player_position_ids);
        let staff_cost = self.add_staff(game, home, staff_position_ids.to_vec());
        let merc_cost = self.add_mercenaries(game, home, mercenary_position_ids, mercenary_skills);
        let used_inducement_gold = star_cost + merc_cost + inducement_cost + staff_cost;
        let available_inducement_gold = if home {
            self.used_inducement_gold_home = used_inducement_gold;
            self.available_inducement_gold_home
        } else {
            self.used_inducement_gold_away = used_inducement_gold;
            self.available_inducement_gold_away
        }.unwrap_or(0);
        // Java: `throw new FantasyFootballException(..)` when the gold used exceeds the gold
        // available (both shown plus the card cost; no card is ever bought in bb2020). Checked
        // when players were hired; a purchase without a hire is taken as sent, as before.
        if star_cost + merc_cost + staff_cost > 0 {
            assert!(used_inducement_gold <= available_inducement_gold,
                "Team {team_id} spent more gold than should be available, spent {used_inducement_gold} vs available {available_inducement_gold}");
        }
        events
    }

    /// Java: `init(Game game)` — determine who has petty cash and set initial phase.
    fn init(&mut self, game: &mut Game) {
        // Java: if (!INDUCEMENTS) → phase = DONE
        if !is_option_enabled(game, INDUCEMENTS) {
            self.phase = Phase::Done;
            self.available_inducement_gold_home = Some(0);
            self.available_inducement_gold_away = Some(0);
            return;
        }

        // Java: if (USE_PREDEFINED_INDUCEMENTS) → apply predefined sets, skip dialog
        // Not applied yet: needs Team.getInducementSet() on the Rust Team (§Q2.10).
        if is_option_enabled(game, USE_PREDEFINED_INDUCEMENTS) {
            self.phase = Phase::Done;
            self.available_inducement_gold_home = Some(0);
            self.available_inducement_gold_away = Some(0);
            return;
        }
        // Java buildDecks(): bb2020 Cards is empty, so there is no deck to build.

        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH) + get_int_option(game, FREE_CARD_CASH);

        let petty_home = game.game_result.home.petty_cash_from_tv_diff;
        let petty_away = game.game_result.away.petty_cash_from_tv_diff;

        let allow_even_ctv = is_option_enabled(game, INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV)
            || free_cash > 0;
        let mut same_tv = false;

        // Java: the team WITHOUT petty cash is the overdog and is asked first.
        let overdog_home = if petty_home > 0 {
            self.phase = Phase::Away;
            false
        } else if petty_away > 0 {
            self.phase = Phase::Home;
            true
        } else if allow_even_ctv {
            self.phase = Phase::Home;
            self.parallel = true;
            same_tv = true;
            true
        } else {
            // Equal TV and no treasury spending: skip.
            self.available_inducement_gold_home = Some(0);
            self.available_inducement_gold_away = Some(0);
            self.phase = Phase::Done;
            return;
        };

        let allow_overdog = is_option_enabled(game, INDUCEMENTS_ALLOW_OVERDOG_SPENDING);
        if !self.show_dialog(game, overdog_home, free_cash, true, allow_overdog || same_tv) {
            self.swap_team(game);
        }
    }

    /// Java: `handleCard()` — apply the selected card and refresh choices.
    fn handle_card(&mut self) {
        // Java: deduct cardPrice from gold, add chosen card to inducement set, call
        // updateChoices() to draw the next pair. Unreachable: bb2020 Cards is empty in Java, so no
        // card choice is ever offered (§Q3.3).
        self.current_selection = None;
    }

    /// Java: `swapTeam()` — move to the next team (computing its budget on first visit) or DONE.
    fn swap_team(&mut self, game: &mut Game) {
        let home = match self.phase {
            Phase::Home if self.available_inducement_gold_away.is_none() => {
                self.phase = Phase::Away;
                false
            }
            Phase::Away if self.available_inducement_gold_home.is_none() => {
                self.phase = Phase::Home;
                true
            }
            _ => {
                self.phase = Phase::Done;
                return;
            }
        };
        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH) + get_int_option(game, FREE_CARD_CASH);
        let uses_treasury = self.parallel || is_option_enabled(game, INDUCEMENTS_ALWAYS_USE_TREASURY);
        if !self.show_dialog(game, home, free_cash, uses_treasury, true) {
            self.phase = Phase::Done;
        }
    }

    /// Java: `generateReport(Team, gold, newTv)`.
    fn generate_report(game: &Game, home: bool, gold: i32, new_tv: i32) -> ReportCardsAndInducementsBought {
        let (team_id, inducement_set) = if home {
            (game.team_home.id.clone(), &game.turn_data_home.inducement_set)
        } else {
            (game.team_away.id.clone(), &game.turn_data_away.inducement_set)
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
        // `inducementSet.getAllCards().length`: no card is ever bought (card system not ported).
        ReportCardsAndInducementsBought::new(team_id, 0, nr_of_inducements, nr_of_stars, nr_of_mercenaries, gold, new_tv)
    }

    /// Java: `leaveStep()` — push sequences, record gold spent, NEXT_STEP.
    fn leave_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // no-op: apply buffered buyInducementCommands — `buy_inducement_commands` buffering is
        // unused in this translation; purchases are applied immediately in `handle_command` /
        // `apply_purchase` instead (see module docs on parallel-mode simplification).

        let new_tv_home = game.team_home.team_value
            + self.used_inducement_gold_home;
        let new_tv_away = game.team_away.team_value
            + self.used_inducement_gold_away;

        // Java: if parallel → addReport for both teams now (serial: already reported per-command).
        if self.parallel {
            let report = Self::generate_report(game, true, self.used_inducement_gold_home, new_tv_home);
            game.report_list.add(report);
            let report = Self::generate_report(game, false, self.used_inducement_gold_away, new_tv_away);
            game.report_list.add(report);
        }

        // Java: ((Kickoff) factory.forName(Kickoff)).pushSequence(new Kickoff.SequenceParams(gameState, true))
        // — the game-opening kickoff with the coin toss, in the certified form (see
        // `sequences::opening_kickoff_sequence_for`).
        let seq_kickoff = crate::step::sequences::opening_kickoff_sequence_for(game.rules);

        // Java: push Inducement(AFTER_INDUCEMENTS_PURCHASED) × 2.
        // Order: if newTvHome > newTvAway → home first; else away first.
        let (first_home, second_home) = if new_tv_home > new_tv_away {
            (true, false)
        } else {
            (false, true)
        };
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

        // Java: push RiotousRookies sequence.
        let seq_riotous = RiotousRookies::build_sequence();

        // Java: check INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG option → push PRAYERS step.
        let use_prayers = is_option_enabled(game, INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG);
        let seq_prayers = if use_prayers {
            Some(vec![SequenceStep::with_params(StepId::Prayers, vec![
                StepParameter::TvHome(new_tv_home),
                StepParameter::TvAway(new_tv_away),
            ])])
        } else {
            None
        };

        // Java: a team without petty cash (or when the treasury is always used) spent treasury;
        // the underdog's spend is all petty cash (`setPettyCashUsed(usedInducementGold)`).
        let always_use_treasury = is_option_enabled(game, INDUCEMENTS_ALWAYS_USE_TREASURY);
        let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH) + get_int_option(game, FREE_CARD_CASH);
        if game.game_result.home.petty_cash_from_tv_diff == 0 || always_use_treasury {
            game.game_result.home.treasury_spent_on_inducements = (self.used_inducement_gold_home - free_cash).max(0);
        } else {
            game.game_result.home.petty_cash_used = self.used_inducement_gold_home;
        }
        if game.game_result.away.petty_cash_from_tv_diff == 0 || always_use_treasury {
            game.game_result.away.treasury_spent_on_inducements = (self.used_inducement_gold_away - free_cash).max(0);
        } else {
            game.game_result.away.petty_cash_used = self.used_inducement_gold_away;
        }

        // Java: inducementTypeFactory.allTypes() filtered by Usage.REROLL_ARGUE → "briberyAndCorruption".
        // If team has BriberyAndCorruption special rule → add 1 briberyAndCorruption inducement.
        {
            use ffb_model::inducement::inducement::Inducement as InducementModel;
            use ffb_model::inducement::usage::Usage;
            use ffb_model::model::special_rule::SpecialRule;
            let bnc_name = SpecialRule::BRIBERY_AND_CORRUPTION.get_rule_name();
            if game.team_home.special_rules.iter().any(|r| r == bnc_name) {
                game.turn_data_home.inducement_set.add_inducement(
                    InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
                // Java: getResult().addReport(new ReportBriberyAndCorruptionReRoll(teamHome.getId(), BriberyAndCorruptionAction.ADDED))
                game.report_list.add(ReportBriberyAndCorruptionReRoll::new(
                    Some(game.team_home.id.clone()),
                    "ADDED".into(),
                ));
            }
            if game.team_away.special_rules.iter().any(|r| r == bnc_name) {
                game.turn_data_away.inducement_set.add_inducement(
                    InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
                // Java: getResult().addReport(new ReportBriberyAndCorruptionReRoll(teamAway.getId(), BriberyAndCorruptionAction.ADDED))
                game.report_list.add(ReportBriberyAndCorruptionReRoll::new(
                    Some(game.team_away.id.clone()),
                    "ADDED".into(),
                ));
            }
        }

        // Java: inducementTypeFactory.allTypes() filtered by Usage.REROLL_ONES_ON_KOS → "bugmansXXXXXX".
        // If any home/away player has canReRollOnesOnKORecovery → add 1 bugmansXXXXXX inducement.
        {
            use ffb_model::inducement::inducement::Inducement as InducementModel;
            use ffb_model::inducement::usage::Usage;
            use ffb_model::model::property::NamedProperties;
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

        // Java: publishParameter(TV_HOME / TV_AWAY) only together with the PRAYERS sequence.
        // Java: setNextAction(StepAction.NEXT_STEP)
        let mut out = StepOutcome::next()
            .push_seq(seq_kickoff)
            .push_seq(seq_first)
            .push_seq(seq_second)
            .push_seq(seq_riotous);
        if let Some(seq) = seq_prayers {
            out = out.push_seq(seq)
                .publish(StepParameter::TvHome(new_tv_home))
                .publish(StepParameter::TvAway(new_tv_away));
        }
        out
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

    /// Java: `addStaff(Team, List<String> positionIds)` — creates InfamousStaff players from
    /// roster positions. Removes duplicate staff from the opposing team if ALLOW_STAFF_ON_BOTH_TEAMS
    /// is disabled. Returns the cost sum.
    ///
    /// engine: GameEvent::PlayerAdded emitted (Phase ZT — requires method to propagate events).
    /// A removed duplicate is reported (`ReportDoubleHiredStaff`, Java :609).
    fn add_staff(&self, game: &mut Game, home: bool, position_ids: Vec<String>) -> i32 {
        let mut sum = 0i32;
        if position_ids.is_empty() { return sum; }

        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        let roster_id = if home { game.team_home.roster_id.clone() } else { game.team_away.roster_id.clone() };
        let allow_both = is_option_enabled(game, ALLOW_STAFF_ON_BOTH_TEAMS);

        let other_staff_by_name: HashMap<String, String> = {
            let other = if home { &game.team_away } else { &game.team_home };
            other.players.iter()
                .filter(|p| p.player_type == PlayerType::InfamousStaff)
                .map(|p| (p.name.clone(), p.id.clone()))
                .collect()
        };

        let mut to_add: Vec<Player> = Vec::new();
        let mut removed_ids: Vec<String> = Vec::new();
        let mut current_max_nr = {
            let team = if home { &game.team_home } else { &game.team_away };
            team.players.iter().map(|p| p.nr).max().unwrap_or(0)
        };

        // Java :565/:580 `pTeam.getRoster().getPositionById(id)` -- the TEAM's roster, which carries
        // positions spliced in by the parity hire gate (R3.4d); the static roster data has its
        // staff in a separate list `find_position` never searched.
        let _ = &roster_id;
        let roster = {
            let team = if home { &game.team_home } else { &game.team_away };
            crate::step::game::start::util_inducement_catalog::roster_of(game, team)
        };
        for position_id in &position_ids {
            let Some(position) = roster.as_ref().and_then(|r| r.position(position_id)).cloned() else { continue };
            sum += position.cost;
            if !allow_both {
                if let Some(other_id) = other_staff_by_name.get(&position.name) {
                    removed_ids.push(other_id.clone());
                    continue;
                }
            }
            current_max_nr += 1;
            let idx = to_add.len() + 1;
            // Java :589-595: `updatePosition(position)`, name = position name, nr = max + 1, the
            // position's gender (all three are what `Player::from_position` takes).
            let mut player = Player::from_position(
                format!("{}I{}", team_id, idx), position.name.clone(), current_max_nr, &position);
            player.player_type = PlayerType::InfamousStaff;
            to_add.push(player);
        }

        let removed_count = removed_ids.len() as i32;
        for id in &removed_ids {
            let name = game.player(id).map(|p| p.name.clone());
            if home {
                game.team_away.players.retain(|p| &p.id != id);
            } else {
                game.team_home.players.retain(|p| &p.id != id);
            }
            game.field_model.remove_player(id);
            // no-op: server.getCommunication().sendRemovePlayer() — headless engine
            // Java :609: `getResult().addReport(new ReportDoubleHiredStaff(player.getName()))`.
            game.report_list.add(ffb_model::report::mixed::report_double_hired_staff::ReportDoubleHiredStaff::new(name));
        }
        if removed_count > 0 {
            Self::remove_duplicate_player_inducements(&mut game.turn_data_home, removed_count, Usage::STAFF);
            Self::remove_duplicate_player_inducements(&mut game.turn_data_away, removed_count, Usage::STAFF);
        }

        for player in to_add {
            let player_id = player.id.clone();
            if home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
            game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
            UtilBox::put_player_into_box(game, &player_id);
        }
        // engine: emit GameEvent::PlayerAdded per player (Phase ZT — requires method to propagate events)
        sum
    }

    /// Java: `removeDuplicatePlayerInducements(TurnData, int removed, Usage usage)` — reduces the
    /// inducement count for the first matching usage; removes it if count reaches zero or below.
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
}

impl Default for StepBuyCardsAndInducements {
    fn default() -> Self { Self::new() }
}

impl Step for StepBuyCardsAndInducements {
    fn id(&self) -> StepId { StepId::BuyCardsAndInducements }

    /// Java bb2020.start.StepBuyCardsAndInducements `toJsonValue` (:760-787):
    /// INDUCEMENT_GOLD_AWAY / _HOME only when set (Integers), CARD_CHOICES, CARDS_USED,
    /// CARD_SELECTION when set (`CardType.name()`), INDUCEMENT_COMMANDS (the buffered
    /// parallel-mode commands' JSON), STEP_PHASE (`phase.name()`), INDUCEMENTS_SELECTED_PARALLEL.
    /// No card can be drawn or bought in a bb2020 game (the bb2020 `Cards` set is empty, see the
    /// module doc), so Java's `cardChoices` stays `new CardChoices()` (written `{}`) and
    /// `usedCards` stays empty: Rust keeps no fields for them and writes those values.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(gold) = self.available_inducement_gold_away {
            obj.insert("inducementGoldAway".into(), gold.into());
        }
        if let Some(gold) = self.available_inducement_gold_home {
            obj.insert("inducementGoldHome".into(), gold.into());
        }
        obj.insert("cardChoices".into(), serde_json::json!({}));
        obj.insert("cardsUsed".into(), serde_json::json!([]));
        if let Some(selection) = &self.current_selection {
            obj.insert("cardSelection".into(), selection.as_str().into());
        }
        obj.insert("inducementCommands".into(), serde_json::Value::Array(self.buy_inducement_commands.iter()
            .map(|c| serde_json::from_str(c).unwrap_or_else(|_| serde_json::Value::from(c.as_str()))).collect()));
        obj.insert("stepPhase".into(), self.phase.as_name().into());
        obj.insert("inducementsSelectedParallel".into(), self.parallel.into());
    }

    /// Java bb2020.start.StepBuyCardsAndInducements `initFrom` (:790-822): INDUCEMENT_GOLD_AWAY /
    /// _HOME, CARD_CHOICES and CARDS_USED (no Rust fields: no card exists in a bb2020 game, see
    /// `json_fields`; R5.4c gap if a sample ever carries cards), CARD_SELECTION,
    /// INDUCEMENT_COMMANDS (kept as their JSON text, as `json_fields` writes them back), STEP_PHASE,
    /// INDUCEMENTS_SELECTED_PARALLEL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.available_inducement_gold_away = j.opt_i32("inducementGoldAway");
        self.available_inducement_gold_home = j.opt_i32("inducementGoldHome");
        self.current_selection = j.opt_str("cardSelection");
        if let Some(commands) = obj.get("inducementCommands").and_then(serde_json::Value::as_array) {
            self.buy_inducement_commands.extend(commands.iter().map(|c| match c {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            }));
        }
        self.phase = Phase::from_name(&j.opt_str("stepPhase").unwrap_or_default());
        self.parallel = j.bool("inducementsSelectedParallel");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: super.start(); executeStep()
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: commandStatus = super.handleCommand(...)
        // Java: switch (pReceivedCommand.getId()):
        //   CLIENT_SELECT_CARD_TO_BUY → currentSelection = command.getSelection(); EXECUTE_STEP
        //   CLIENT_BUY_INDUCEMENTS →
        //     if parallel: buffer command
        //     else: handleBuyInducements + addReport
        //     EXECUTE_STEP
        let mut events = Vec::new();
        if let Action::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids,
                                        mercenary_skills, staff_position_ids } = action {
            events = self.apply_purchase(game, *home, purchases, star_player_position_ids,
                mercenary_position_ids, mercenary_skills, staff_position_ids);
            if !self.parallel {
                // Java: `getNewTv(used, turnData, team)` = team value + gold used + card cost
                // (no card is ever bought here), then `addReport(generateReport(team, used, newTv))`.
                let (used, team_value) = if *home {
                    (self.used_inducement_gold_home, game.team_home.team_value)
                } else {
                    (self.used_inducement_gold_away, game.team_away.team_value)
                };
                let report = Self::generate_report(game, *home, used, team_value + used);
                game.report_list.add(report);
            }
        }
        let mut out = self.execute_step(game, rng);
        for ev in events { out = out.with_event(ev); }
        out
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::InducementPurchase;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    fn make_game_with_petty_cash(petty_home: i32, petty_away: i32) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.game_result.home.petty_cash_from_tv_diff = petty_home;
        game.game_result.away.petty_cash_from_tv_diff = petty_away;
        game
    }

    #[test]
    fn initial_phase_is_init() {
        let step = StepBuyCardsAndInducements::new();
        assert_eq!(step.phase, Phase::Init);
    }

    #[test]
    fn equal_tv_no_petty_cash_advances_to_done_and_next_step() {
        // Both teams equal TV → no inducements → should reach Done and return NextStep.
        let mut game = make_game();
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.phase, Phase::Done);
    }

    /// Java leaveStep publishes TV_HOME / TV_AWAY only together with the PRAYERS sequence
    /// (INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG), and never INDUCEMENT_GOLD_*.
    #[test]
    fn tv_is_published_only_with_the_prayers_sequence() {
        let mut game = make_game();
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::TvHome(_))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::InducementGoldHome(_))));

        let mut game = make_game();
        game.options.set(INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG, "false");
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::TvHome(_))));
        // Kickoff + 2 × Inducement + RiotousRookies, no Prayers.
        assert_eq!(out.pushes.len(), 4);
    }
    #[test]
    fn equal_tv_pushes_two_inducement_sequences_and_riotous_rookies() {
        let mut game = make_game();
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Expect: 1 × Kickoff + 2 × Inducement(AFTER_INDUCEMENTS_PURCHASED) + 1 × RiotousRookies +
        // 1 × Prayers = 5 sequences. The Prayers sequence is pushed because
        // INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG has factory default `true`.
        assert_eq!(out.pushes.len(), 5, "expected Kickoff + 2 Inducement + RiotousRookies + Prayers sequences");
    }

    #[test]
    fn phase_is_done_after_equal_tv_start() {
        let mut game = make_game();
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.phase, Phase::Done);
    }

    fn answer(step: &mut StepBuyCardsAndInducements, game: &mut Game, home: bool,
              purchases: Vec<InducementPurchase>) -> StepOutcome {
        step.handle_command(&buy(home, purchases), game, &mut GameRng::new(0))
    }

    /// A purchase without hired players (empty star / mercenary lists).
    fn buy(home: bool, purchases: Vec<InducementPurchase>) -> Action {
        Action::BuyInducements {
            home, purchases,
            star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
        }
    }

    // ── hiring star players and mercenaries (Java addStarPlayers / addMercenaries) ──────────

    use crate::step::game::start::util_inducement_catalog::{selected_player_inducements, test_hire_roster};

    /// Home is the underdog with `petty_home` petty cash, away the overdog with `treasury_away`;
    /// both teams carry the hire test roster. The step is started and stands at away's dialog.
    fn hire_game(petty_home: i32, treasury_away: i32) -> (Game, StepBuyCardsAndInducements) {
        let mut game = make_game_with_petty_cash(petty_home, 0);
        game.team_home.roster = Some(Box::new(test_hire_roster()));
        game.team_away.roster = Some(Box::new(test_hire_roster()));
        game.team_home.team_value = 1_000_000;
        game.team_away.team_value = 1_300_000;
        game.team_away.treasury = treasury_away;
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        (game, step)
    }

    /// The command a Java client sends for these ticks: the position ids plus the `starPlayers` /
    /// `mercenaries` counts in the InducementSet (`getSelectedInducements`).
    fn hire(home: bool, stars: &[&str], mercs: &[(&str, Option<SkillId>)]) -> Action {
        Action::BuyInducements {
            home,
            purchases: selected_player_inducements(Rules::Bb2020, stars.len(), mercs.len()),
            star_player_position_ids: stars.iter().map(|s| s.to_string()).collect(),
            mercenary_position_ids: mercs.iter().map(|(id, _)| id.to_string()).collect(),
            mercenary_skills: mercs.iter().map(|(_, skill)| *skill).collect(), staff_position_ids: vec![],
        }
    }

    /// Java showDialog (:306-319) puts `createDialogParameter` (:420-432) on the game:
    /// DialogBuyCardsAndInducementsParameter(teamId, canBuyCards=false, cardSlots=MAX_NR_OF_CARDS,
    /// availableGold, cardChoices, cardPrice=CARDS_SPECIAL_PLAY_COST, usesTreasury) with one
    /// `nrOfCardsPerType` entry of size 0 per bb2020 card type (buildDecks :410-418, empty decks).
    #[test]
    fn the_buy_dialog_is_put_on_the_game() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let (game, _step) = hire_game(300_000, 0);
        match &game.dialog_parameter {
            Some(DialogParameter::BuyCardsAndInducements(p)) => {
                assert_eq!(p.team_id.as_deref(), Some("away"));
                assert!(!p.can_buy_cards && p.uses_treasury);
                assert_eq!(p.card_slots, get_int_option(&game, ffb_model::option::game_option_id::MAX_NR_OF_CARDS));
                let mut types: Vec<(Option<String>, i32)> = p.nr_of_cards_per_type.clone();
                types.sort();
                assert_eq!(types, vec![(Some("dirtyTrick".to_string()), 0), (Some("magicItem".to_string()), 0)]);
            }
            other => panic!("expected the buy dialog on the game, got {other:?}"),
        }
    }

    #[test]
    fn prompt_offers_the_roster_stars_and_mercenaries() {
        let (game, step) = hire_game(300_000, 0);
        match step.build_prompt(&game).prompt {
            Some(AgentPrompt::BuyInducements { team_id, star_players, mercenaries, mercenary_skill_cost, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(star_players, vec![("griff".to_string(), 280_000)]);
                // Two lineman slots and one blitzer slot, at cost + 30k; the big guy is not offered.
                assert_eq!(mercenaries, vec![("lineman".to_string(), 80_000), ("lineman".to_string(), 80_000),
                    ("blitzer".to_string(), 120_000)]);
                assert_eq!(mercenary_skill_cost, 50_000);
            }
            other => panic!("expected the buy prompt, got {other:?}"),
        }
    }

    /// Java addStarPlayers (:498): gold = the position's cost; the player is `<teamId>S1`, named
    /// after the position, type STAR (from the position), RESERVE in the box. Team value and
    /// treasury are not touched; the report's team value is team value + gold used (getNewTv).
    #[test]
    fn hiring_one_star_player() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        let out = step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.used_inducement_gold_home, 280_000);
        assert_eq!(game.team_home.players.len(), 1);
        let star = &game.team_home.players[0];
        assert_eq!((star.id.as_str(), star.name.as_str(), star.nr), ("homeS1", "Griff Oberwald", 1));
        assert_eq!(star.player_type, PlayerType::Star);
        assert_eq!(game.field_model.player_state("homeS1").map(|s| s.base()), Some(PS_RESERVE));
        assert!(game.field_model.player_coordinate("homeS1").is_some(), "boxed as a reserve");
        assert_eq!(game.team_home.team_value, 1_000_000);
        assert_eq!(game.team_home.treasury, 0);
        let report = game.report_list.get_reports()[1].to_json().unwrap();
        assert_eq!(report["teamId"], "home");
        assert_eq!(report["nrOfStars"], 1);
        assert_eq!(report["gold"], 280_000);
        assert_eq!(report["teamValue"], 1_280_000);
        // Underdog: `setPettyCashUsed(usedInducementGold)`.
        assert_eq!(game.game_result.home.petty_cash_used, 280_000);
    }

    /// Java addMercenaries (:434): position cost + INDUCEMENT_MERCENARIES_EXTRA_COST (30k), and
    /// + INDUCEMENT_MERCENARIES_SKILL_COST (50k) with an extra skill.
    #[test]
    fn hiring_mercenaries_without_and_with_an_extra_skill() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&hire(true, &[], &[("lineman", None)]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.used_inducement_gold_home, 80_000);
        let merc = &game.team_home.players[0];
        assert_eq!((merc.id.as_str(), merc.name.as_str()), ("homeM1", "Merc Human Lineman 1"));
        assert_eq!(merc.player_type, PlayerType::Mercenary);
        assert!(merc.has_skill(SkillId::Loner) && !merc.has_skill(SkillId::Block));
        assert_eq!(game.report_list.get_reports()[1].to_json().unwrap()["nrOfMercenaries"], 1);

        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&hire(true, &[], &[("lineman", Some(SkillId::Block))]), &mut game, &mut GameRng::new(0));
        assert_eq!(step.used_inducement_gold_home, 130_000);
        assert!(game.team_home.players[0].has_skill(SkillId::Loner));
        assert!(game.team_home.players[0].has_skill(SkillId::Block));
    }

    /// Java handleBuyInducements: gold used above the gold available throws.
    #[test]
    #[should_panic(expected = "spent more gold than should be available, spent 280000 vs available 200000")]
    fn hiring_beyond_the_available_gold_is_rejected() {
        let (mut game, mut step) = hire_game(200_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
    }

    /// ALLOW_STAR_ON_BOTH_TEAMS off (default): the star leaves the other team, nobody gets him,
    /// both STAR inducements lose one, ReportDoubleHiredStarPlayer, both teams are charged.
    #[test]
    fn a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000, 300_000);
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_away.players.len(), 1);
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert!(game.team_away.players.is_empty() && game.team_home.players.is_empty());
        assert!(game.field_model.player_state("awayS1").is_none());
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::STAR), 0);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::STAR), 0);
        assert_eq!((step.used_inducement_gold_away, step.used_inducement_gold_home), (280_000, 280_000));
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::CARDS_AND_INDUCEMENTS_BOUGHT, ReportId::DOUBLE_HIRED_STAR_PLAYER,
            ReportId::CARDS_AND_INDUCEMENTS_BOUGHT]);
    }

    /// ALLOW_STAR_ON_BOTH_TEAMS on: both teams field him.
    #[test]
    fn a_star_both_teams_hire_plays_for_both_when_allowed() {
        use ffb_model::report::report_id::ReportId;
        let (mut game, mut step) = hire_game(300_000, 300_000);
        game.options.set(ALLOW_STAR_ON_BOTH_TEAMS, "true");
        step.handle_command(&hire(false, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        step.handle_command(&hire(true, &["griff"], &[]), &mut game, &mut GameRng::new(0));
        assert_eq!(game.team_away.players[0].id, "awayS1");
        assert_eq!(game.team_home.players[0].id, "homeS1");
        assert!(!game.report_list.has_report(ReportId::DOUBLE_HIRED_STAR_PLAYER));
    }

    /// Empty star / mercenary lists: the purchase it always was.
    #[test]
    fn empty_hire_lists_behave_as_before() {
        let (mut game, mut step) = hire_game(300_000, 0);
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert!(game.team_home.players.is_empty() && game.team_away.players.is_empty());
        assert_eq!(step.used_inducement_gold_home, 100_000);
    }

    /// Java `init`: home has petty cash, so AWAY is the overdog and is asked first, from its
    /// treasury; the underdog's gold is not computed until `swapTeam`.
    #[test]
    fn home_underdog_means_away_overdog_is_asked_first() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.phase, Phase::Away);
        assert_eq!(step.available_inducement_gold_away, Some(0));
        assert_eq!(step.available_inducement_gold_home, None);
    }

    #[test]
    fn away_underdog_means_home_overdog_is_asked_first() {
        let mut game = make_game_with_petty_cash(0, 80_000);
        game.team_home.treasury = 40_000;
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.phase, Phase::Home);
        assert_eq!(step.available_inducement_gold_home, Some(40_000));
    }

    #[test]
    fn inducements_disabled_skips_to_done() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        // INDUCEMENTS factory default is `true`, so disable it explicitly to exercise the skip path.
        game.options.set(INDUCEMENTS, "false");
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.phase, Phase::Done);
        assert_eq!(step.available_inducement_gold_home, Some(0));
        assert_eq!(step.available_inducement_gold_away, Some(0));
    }

    /// Java `getAvailableGold(useTreasury = false)` for the underdog: the overdog's spend plus
    /// its petty cash from the TV difference.
    #[test]
    fn underdog_gold_is_overdog_spend_plus_petty_cash() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        assert_eq!(step.phase, Phase::Home);
        assert_eq!(step.available_inducement_gold_home, Some(100_000));
    }

    /// Free inducement and card cash go to the treasury-funded (overdog) budget only; the
    /// underdog's petty-cash budget does not add them.
    #[test]
    fn free_cash_is_added_to_the_overdog_treasury_budget() {
        use ffb_model::option::game_option_id::{FREE_INDUCEMENT_CASH, FREE_CARD_CASH};
        let mut game = make_game_with_petty_cash(100_000, 0);
        game.options.set(FREE_INDUCEMENT_CASH, "20000");
        game.options.set(FREE_CARD_CASH, "10000");
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.available_inducement_gold_away, Some(30_000));
        answer(&mut step, &mut game, false, vec![]);
        assert_eq!(step.available_inducement_gold_home, Some(100_000));
    }

    /// Equal TV with treasury spending allowed: parallel mode; home first from its treasury, then
    /// away also from its treasury (`parallel` forces useTreasury).
    #[test]
    fn allow_even_ctv_enables_parallel_mode() {
        use ffb_model::option::game_option_id::INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV;
        let mut game = make_game();
        game.options.set(INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV, "true");
        game.team_home.treasury = 50_000;
        game.team_away.treasury = 30_000;
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(step.parallel);
        assert_eq!(step.available_inducement_gold_home, Some(50_000));
        answer(&mut step, &mut game, true, vec![]);
        assert_eq!(step.available_inducement_gold_away, Some(30_000));
    }
    #[test]
    fn phase_name_round_trips() {
        for (phase, name) in [
            (Phase::Init, "INIT"),
            (Phase::Home, "HOME"),
            (Phase::Away, "AWAY"),
            (Phase::Done, "DONE"),
        ] {
            assert_eq!(phase.as_name(), name);
            assert_eq!(Phase::from_name(name), phase);
        }
    }

    #[test]
    fn bribery_and_corruption_adds_report_for_home_team() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        // Give home team the Bribery and Corruption special rule.
        game.team_home.special_rules.push("Bribery and Corruption".into());
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL),
            "team with BriberyAndCorruption must add BRIBERY_AND_CORRUPTION_RE_ROLL report");
    }

    #[test]
    fn no_bribery_rule_does_not_add_bnc_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        // No special rules on either team.
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL),
            "team without BriberyAndCorruption must NOT add BRIBERY_AND_CORRUPTION_RE_ROLL report");
    }

    // ── dialog + purchase flow tests ──────────────────────────────────────────

    /// The overdog's dialog is shown even with 0 gold (Java `minimumInducementCost` is 0); the
    /// underdog follows with its petty cash.
    #[test]
    fn overdog_then_underdog_get_buy_inducements_prompts() {
        let mut game = make_game_with_petty_cash(100_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        match out.prompt {
            Some(AgentPrompt::BuyInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "away");
                assert_eq!(budget, 0);
            }
            other => panic!("expected BuyInducements prompt for away, got {other:?}"),
        }
        let out = answer(&mut step, &mut game, false, vec![]);
        match out.prompt {
            Some(AgentPrompt::BuyInducements { team_id, budget, .. }) => {
                assert_eq!(team_id, "home");
                assert_eq!(budget, 100_000);
            }
            other => panic!("expected BuyInducements prompt for home, got {other:?}"),
        }
    }

    /// Java `handleCommand` (not parallel) reports each answer immediately: the overdog's report
    /// first, with `teamValue` = team value + gold used.
    #[test]
    fn each_answer_is_reported_in_answer_order() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game_with_petty_cash(5_000, 0);
        game.team_home.team_value = 1_095_000;
        game.team_away.team_value = 1_100_000;
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true, vec![]);
        assert_eq!(out.action, StepAction::NextStep);
        let reports = game.report_list.get_reports();
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().all(|r| r.get_id() == ReportId::CARDS_AND_INDUCEMENTS_BOUGHT));
        let first = reports[0].to_json().unwrap();
        assert_eq!(first["teamId"], "away");
        assert_eq!(first["teamValue"], 1_100_000);
        assert_eq!(reports[1].to_json().unwrap()["teamId"], "home");
    }

    #[test]
    fn both_sides_submitting_advances_to_next_step() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        let out = answer(&mut step, &mut game, true,
            vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert_eq!(out.action, StepAction::NextStep);
        // Java `turnData.getInducementSet().add(set)`: the bribe lives in the turn's InducementSet.
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 1);
    }

    /// Java `handleBuyInducements` charges `inducementCosts` and never touches the treasury.
    #[test]
    fn purchase_tracks_used_gold_and_leaves_the_treasury_alone() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.team_home.treasury = 500_000;
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "bribes".into(), count: 1 }]);
        assert_eq!(game.team_home.treasury, 500_000);
        assert_eq!(step.used_inducement_gold_home, 100_000);
    }

    #[test]
    fn purchase_routes_weather_mage_into_inducement_set() {
        let mut game = make_game_with_petty_cash(200_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "weatherMage".into(), count: 1 }]);
        assert_eq!(game.turn_data_home.inducement_set.get("weatherMage").map(|i| i.get_value()), Some(1));
    }

    /// Java applies the command's set as sent and charges every unit (the client keeps within
    /// budget; Java throws otherwise): 2 bribes = 2 × INDUCEMENT_BRIBES_COST.
    #[test]
    fn purchase_charges_every_unit_as_sent() {
        let mut game = make_game_with_petty_cash(250_000, 0);
        let mut step = StepBuyCardsAndInducements::new();
        step.start(&mut game, &mut GameRng::new(0));
        answer(&mut step, &mut game, false, vec![]);
        answer(&mut step, &mut game, true, vec![InducementPurchase { id: "bribes".into(), count: 2 }]);
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 2);
        assert_eq!(step.used_inducement_gold_home, 200_000);
    }
    #[test]
    fn leave_step_pushes_kickoff_and_inducement_sequences_after_both_submit() {
        use ffb_model::option::game_option_id::INDUCEMENTS;
        let mut game = make_game_with_petty_cash(200_000, 0);
        game.options.set(INDUCEMENTS, "true");
        let mut step = StepBuyCardsAndInducements::new();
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
        // Kickoff + 2×Inducement + RiotousRookies + Prayers = 5 sequences (Prayers pushed because
        // INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG has factory default `true`).
        assert_eq!(out.pushes.len(), 5);
    }

    // ── add_star_players tests ─────────────────────────────────────────────────

    fn bb2020_position_ids_for(roster_id: &str) -> Vec<String> {
        use ffb_model::data::loader::bb2020_rosters;
        bb2020_rosters()
            .into_iter()
            .find(|r| r.id == roster_id)
            .map(|r| r.positions.into_iter()
                .filter(|p| p.player_type == "Regular" || p.player_type == "Irregular")
                .map(|p| p.id)
                .collect())
            .unwrap_or_default()
    }

    fn make_game_bb2020(roster_id: &str) -> Game {
        use ffb_model::data::loader::bb2020_rosters;
        let roster = bb2020_rosters().into_iter().find(|r| r.id == roster_id).unwrap();
        let mut home = test_team("home", 0);
        home.roster_id = roster.id.clone();
        let mut away = test_team("away", 0);
        away.roster_id = roster.id.clone();
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn add_star_players_empty_returns_zero() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game();
        let cost = step.add_star_players(&mut game, true, &[]);
        assert_eq!(cost, 0);
        assert_eq!(game.team_home.players.len(), 0);
    }

    #[test]
    fn add_star_players_unknown_position_skipped() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game_bb2020("human.lrb6");
        let cost = step.add_star_players(&mut game, true, &["NONEXISTENT".to_string()]);
        assert_eq!(cost, 0);
        assert_eq!(game.team_home.players.len(), 0);
    }

    /// Java `updatePosition`: a player without a type takes the position's (`setType(
    /// fPosition.getType())`) -- STAR for a star position; addStarPlayers sets none itself.
    #[test]
    fn add_star_players_takes_the_player_type_from_the_position() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game();
        game.team_home.roster = Some(Box::new(test_hire_roster()));
        step.add_star_players(&mut game, true, &["griff".to_string(), "lineman".to_string()]);
        assert_eq!(game.team_home.players.len(), 2);
        assert_eq!(game.team_home.players[0].player_type, PlayerType::Star);
        assert_eq!(game.team_home.players[1].player_type, PlayerType::Regular);
    }

    #[test]
    fn add_star_players_id_uses_team_prefix_s() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_star_players(&mut game, true, &[pos_ids[0].clone()]);
        assert!(game.team_home.players[0].id.starts_with("home"),
            "player id must start with team id 'home'");
        assert!(game.team_home.players[0].id.contains('S'),
            "player id must contain 'S' for Star");
    }

    #[test]
    fn add_star_players_returns_position_cost() {
        use ffb_model::data::loader::bb2020_rosters;
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        let pos_cost = bb2020_rosters().into_iter()
            .find(|r| r.id == roster_id).unwrap()
            .positions.into_iter()
            .find(|p| p.id == pos_ids[0]).unwrap()
            .cost;
        let cost = step.add_star_players(&mut game, true, &[pos_ids[0].clone()]);
        assert_eq!(cost, pos_cost);
    }

    #[test]
    fn add_star_players_copies_stats_from_position() {
        use ffb_model::data::loader::bb2020_rosters;
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        let pos = bb2020_rosters().into_iter()
            .find(|r| r.id == roster_id).unwrap()
            .positions.into_iter()
            .find(|p| p.id == pos_ids[0]).unwrap();
        step.add_star_players(&mut game, true, &[pos_ids[0].clone()]);
        let p = &game.team_home.players[0];
        assert_eq!(p.movement, pos.ma);
        assert_eq!(p.strength, pos.st);
        assert_eq!(p.agility, pos.ag);
    }

    #[test]
    fn add_star_players_placed_in_reserve() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_star_players(&mut game, true, &[pos_ids[0].clone()]);
        let player_id = &game.team_home.players[0].id;
        let state = game.field_model.player_state(player_id);
        assert!(state.is_some(), "player must be placed in field_model");
    }

    // ── add_mercenaries tests ──────────────────────────────────────────────────

    #[test]
    fn add_mercenaries_empty_returns_zero() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game();
        let cost = step.add_mercenaries(&mut game, true, &[], &[]);
        assert_eq!(cost, 0);
        assert_eq!(game.team_home.players.len(), 0);
    }

    #[test]
    fn add_mercenaries_adds_loner_skill() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_mercenaries(&mut game, true, &[pos_ids[0].clone()], &[None]);
        assert_eq!(game.team_home.players.len(), 1);
        assert!(game.team_home.players[0].has_skill(SkillId::Loner),
            "mercenary must have Loner skill");
    }

    #[test]
    fn add_mercenaries_player_type_is_mercenary() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_mercenaries(&mut game, true, &[pos_ids[0].clone()], &[None]);
        assert_eq!(game.team_home.players[0].player_type, PlayerType::Mercenary);
    }

    #[test]
    fn add_mercenaries_with_extra_skill_adds_it() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_mercenaries(&mut game, true, &[pos_ids[0].clone()], &[Some(SkillId::Dodge)]);
        let p = &game.team_home.players[0];
        assert!(p.has_skill(SkillId::Loner), "must have Loner");
        assert!(p.has_skill(SkillId::Dodge), "must have extra skill Dodge");
    }

    #[test]
    fn add_mercenaries_extra_cost_option_applied() {
        use ffb_model::option::game_option_id::INDUCEMENT_MERCENARIES_EXTRA_COST;
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        game.options.set(INDUCEMENT_MERCENARIES_EXTRA_COST, "30000");
        let step = StepBuyCardsAndInducements::new();
        use ffb_model::data::loader::bb2020_rosters;
        let pos_cost = bb2020_rosters().into_iter()
            .find(|r| r.id == roster_id).unwrap()
            .positions.into_iter()
            .find(|p| p.id == pos_ids[0]).unwrap()
            .cost;
        let cost = step.add_mercenaries(&mut game, true, &[pos_ids[0].clone()], &[None]);
        assert_eq!(cost, pos_cost + 30_000);
    }

    // ── add_staff tests ────────────────────────────────────────────────────────

    #[test]
    fn add_staff_empty_returns_zero() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game();
        let cost = step.add_staff(&mut game, true, vec![]);
        assert_eq!(cost, 0);
        assert_eq!(game.team_home.players.len(), 0);
    }

    #[test]
    fn add_staff_unknown_position_skipped() {
        let step = StepBuyCardsAndInducements::new();
        let mut game = make_game_bb2020("human.lrb6");
        let cost = step.add_staff(&mut game, true, vec!["NONEXISTENT".to_string()]);
        assert_eq!(cost, 0);
        assert_eq!(game.team_home.players.len(), 0);
    }

    #[test]
    fn add_staff_adds_infamous_staff_type() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_staff(&mut game, true, vec![pos_ids[0].clone()]);
        assert_eq!(game.team_home.players.len(), 1);
        assert_eq!(game.team_home.players[0].player_type, PlayerType::InfamousStaff);
    }

    #[test]
    fn add_staff_id_uses_team_prefix_i() {
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        step.add_staff(&mut game, true, vec![pos_ids[0].clone()]);
        let player_id = &game.team_home.players[0].id;
        assert!(player_id.starts_with("home"), "id must start with team id");
        assert!(player_id.contains('I'), "id must contain 'I' for InfamousStaff");
    }

    /// Java addStaff :582-610: with ALLOW_STAFF_ON_BOTH_TEAMS off, the second team's hire of a
    /// staff the other team has removes that staff and reports ReportDoubleHiredStaff(name).
    #[test]
    fn a_staff_both_teams_hire_is_removed_and_reported() {
        use ffb_model::report::report_id::ReportId;
        let step = StepBuyCardsAndInducements::new();
        let roster_id = "human.lrb6";
        let pos_ids = bb2020_position_ids_for(roster_id);
        let mut game = make_game_bb2020(roster_id);
        game.options.set(ALLOW_STAFF_ON_BOTH_TEAMS, "false");
        step.add_staff(&mut game, false, vec![pos_ids[0].clone()]);
        let name = game.team_away.players[0].name.clone();
        step.add_staff(&mut game, true, vec![pos_ids[0].clone()]);
        assert!(game.team_away.players.is_empty() && game.team_home.players.is_empty());
        let reports: Vec<_> = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ReportId::DOUBLE_HIRED_STAFF)
            .map(|r| r.to_json().expect("json"))
            .collect();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0]["name"], serde_json::json!(name));
    }

    // ── remove_duplicate_player_inducements tests ──────────────────────────────

    #[test]
    fn remove_duplicate_player_inducements_no_op_when_not_present() {
        let mut game = make_game();
        // Should not panic when no inducement with STAR usage is present.
        StepBuyCardsAndInducements::remove_duplicate_player_inducements(
            &mut game.turn_data_home, 1, Usage::STAR,
        );
    }
}
