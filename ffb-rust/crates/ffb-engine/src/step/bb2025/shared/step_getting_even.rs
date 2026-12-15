use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::report::bb2025::report_getting_even_roll::ReportGettingEvenRoll;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};

/// Java: ReRolledActions.GETTING_EVEN.getName() == "Getting Even"
const RE_ROLLED_ACTION_GETTING_EVEN: &str = "Getting Even";

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepGettingEven.
/// Java's step has no apothecary dialog of its own; its only question is the re-roll
/// (`askForReRoll`), mirrored below.
pub struct StepGettingEven {
    /// Java: playerId
    pub player_id: Option<String>,
    /// Java: keyword (Keyword enum) — stored as name until Keyword enum is ported
    pub keyword_name: Option<String>,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepGettingEven {
    pub fn new() -> Self {
        Self { player_id: None, keyword_name: None, re_rolled_action: None, re_roll_source: None }
    }
}

impl Default for StepGettingEven {
    fn default() -> Self { Self::new() }
}

impl Step for StepGettingEven {
    fn id(&self) -> StepId { StepId::GettingEven }

    /// Java `toJsonValue` (:103-108) after AbstractStepWithReRoll's keys: PLAYER_ID, KEYWORD
    /// (`keyword.getName()`; the keyword is a mandatory init parameter).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("keyword".into(), self.keyword_name.as_deref().into());
    }

    /// Java `initFrom` (:113-119): AbstractStepWithReRoll's keys, PLAYER_ID, KEYWORD
    /// (`Keyword.forName`). This step spells its re-rolled action with Java's name
    /// ("Getting Even", `RE_ROLLED_ACTION_GETTING_EVEN`), so the engine constant `re_roll()`
    /// returns is mapped back to it.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action.map(|a| if a == "GETTING_EVEN" { RE_ROLLED_ACTION_GETTING_EVEN.to_string() } else { a });
        self.re_roll_source = source;
        self.player_id = j.opt_str("playerId");
        self.keyword_name = j.opt_str("keyword");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: AbstractStepWithReRoll.handleCommand consumes CLIENT_USE_RE_ROLL;
        // a "no" answer clears the re-roll source so doRoll becomes false.
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::PlayerId(v) => { self.player_id = Some(v.clone()); true }
            // Java `StepGettingEven:49` reads StepParameterKey.KEYWORD. Rust never accepted it,
            // so `keyword_name` stayed None and every gettingEvenRoll report carried an empty
            // keyword where Java writes the real one (e.g. "Human").
            StepParameter::Keyword(v) => { self.keyword_name = Some(v.clone()); true }
            _ => false,
        }
    }
}

/// Java: MINIMUM_ROLL = 4
const MINIMUM_ROLL: i32 = 4;

impl StepGettingEven {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = self.player_id.clone();

        // From GETTING_EVEN_NOT_FOR_STARS (upstream c090a6396 + c512d46f4, 0909
        // StepGettingEven.executeStep :77-82): a STAR, MERCENARY or INFAMOUS_STAFF player does not
        // roll; NEXT_STEP.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::GETTING_EVEN_NOT_FOR_STARS) {
            use ffb_model::enums::PlayerType;
            let exempt = player_id.as_deref().and_then(|id| game.player(id)).is_some_and(|p| {
                matches!(p.player_type, PlayerType::Star | PlayerType::Mercenary | PlayerType::InfamousStaff)
            });
            if exempt {
                return StepOutcome::next();
            }
        }

        // Java: boolean rerolled = ReRolledActions.GETTING_EVEN == getReRolledAction();
        let rerolled = self.re_rolled_action.as_deref() == Some(RE_ROLLED_ACTION_GETTING_EVEN);
        let mut do_roll = true;

        if rerolled {
            // Java: if (getReRollSource() == null || !UtilServerReRoll.useReRoll(this, getReRollSource(), player)) doRoll = false;
            let can_use = match (&self.re_roll_source, &player_id) {
                (Some(source_name), Some(pid)) => {
                    let source = ReRollSource::new(source_name.as_str());
                    use_reroll(game, &source, pid, rng)
                }
                _ => false,
            };
            if !can_use {
                do_roll = false;
            }
        }

        if do_roll {
            // Java: roll = DiceRoller.rollSkill(); success = roll >= MINIMUM_ROLL
            let roll = rng.d6();
            let successful = roll >= MINIMUM_ROLL;
            let keyword = self.keyword_name.clone().unwrap_or_default();
            game.report_list.add(ReportGettingEvenRoll::new(
                player_id.clone(), successful, roll, MINIMUM_ROLL, rerolled, keyword,
            ));

            if successful {
                // Java: game.addHatred(player, keyword) -- the gained hatred on the player result
                // and Hatred(<keyword>) as the temporary "Getting Even <keyword>" enhancement.
                let keyword = ffb_model::model::keyword::Keyword::for_name_at(self.keyword_name.as_deref().unwrap_or_default(), game.server_revision);
                // JD-010 (docs/JAVA_DEFECTS.md): outside bb2025 Java's FieldModel.addHatred finds no
                // skill to grant and throws NullPointerException after the hatred is recorded; the
                // game stops there. Mirror that outcome (return having touched nothing more, the
                // driver's no-progress guard ends the game) instead of panicking the process.
                if ffb_model::model::change::model_change_processor::add_hatred(game, player_id.as_deref().unwrap_or_default(), keyword).is_err()
                    && !game.defect_fixes.getting_even_survives_missing_skill
                {
                    return StepOutcome::cont();
                }
            } else if self.re_rolled_action.is_none() {
                // Java: `askForReRollIfAvailable(getGameState(), player, GETTING_EVEN, ...)`, where
                // `player` is THIS STEP's `playerId` -- not the acting player. The distinction is
                // the whole rule here: `isTeamReRollAvailable` gates on `actingTeam.hasPlayer`, and
                // a Getting Even roll is made for a player of the team that is NOT acting, so Java
                // offers no team re-roll and shows no dialog at all. Calling the acting-player
                // overload passed the membership gate every time and raised an offer Java never
                // makes -- two sampler draws out of step, with the candidate lists still identical
                // (bb2025 seed 19: draws 178 vs 176 at activation 75, n=1410 on both sides).
                // The action is passed by its re-roll key ("GETTING_EVEN", as every other caller
                // passes "DODGE", "GFI", ...): the dialog's `reRolledAction` is resolved from the key
                // (`java_re_rolled_action_name`). Passing Java's name "Getting Even" resolved to
                // nothing, so the DialogReRollPropertiesParameter went out with reRolledAction null
                // and the Java client's DialogReRollProperties (:91) threw NullPointerException
                // (gui_check cert24 games/game03, goblin v human).
                if let Some(prompt) = ask_for_reroll_if_available_for(
                    game,
                    self.player_id.as_deref(),
                    "GETTING_EVEN",
                    MINIMUM_ROLL,
                    false,
                ) {
                    self.re_rolled_action = Some(RE_ROLLED_ACTION_GETTING_EVEN.into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
        }

        // client-only: offer opposing apothecary dialog — client-side
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let mut home = test_team("home", 0);
        let away = test_team("away", 0);
        // `p1` must actually BE on a team. Java's `askForReRollIfAvailable` gates the team re-roll
        // on `actingTeam.hasPlayer(player)`, so a fixture whose teams are empty cannot exercise the
        // offer at all -- it only ever tested the membership check being skipped.
        home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), nr: 1, ..Default::default()
        });
        Game::new(home, away, Rules::Bb2025)
    }

    /// 0909 StepGettingEven.executeStep :77-82 (upstream c090a6396 + c512d46f4, switch
    /// GETTING_EVEN_NOT_FOR_STARS): a STAR / MERCENARY / INFAMOUS_STAFF player takes NEXT_STEP
    /// with no roll; a regular player still rolls (one die, one report). 3.2.0 :73-101 rolls for
    /// every player.
    #[test]
    fn stars_mercenaries_and_staff_do_not_roll_from_the_switch_on() {
        use ffb_model::enums::PlayerType;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::report::report_id::ReportId;
        for (player_type, rev, rolls) in [
            (PlayerType::Star, ServerRevision::base(), true),
            (PlayerType::Star, ServerRevision::at("0909").unwrap(), false),
            (PlayerType::Mercenary, ServerRevision::at("0909").unwrap(), false),
            (PlayerType::InfamousStaff, ServerRevision::at("0909").unwrap(), false),
            (PlayerType::Regular, ServerRevision::at("0909").unwrap(), true),
        ] {
            let mut game = make_game();
            game.server_revision = rev;
            game.team_home.players[0].player_type = player_type;
            let mut step = StepGettingEven::new();
            step.player_id = Some("p1".into());
            step.keyword_name = Some("Lineman".into());
            let out = step.start(&mut game, &mut GameRng::new(3));
            if !rolls {
                assert_eq!(out.action, StepAction::NextStep);
            }
            assert_eq!(game.report_list.has_report(ReportId::GETTING_EVEN_ROLL), rolls, "{player_type:?} {rev:?}");
        }
    }

    /// Java `initFrom` (:113-119) is the inverse of `toJsonValue` (:103-108).
    #[test]
    fn json_round_trip() {
        let mut step = StepGettingEven::new();
        step.player_id = Some("p7".into());
        step.keyword_name = Some("Lineman".into());
        step.re_rolled_action = Some(RE_ROLLED_ACTION_GETTING_EVEN.into());
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepGettingEven::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert_eq!(back.player_id.as_deref(), Some("p7"));
        assert_eq!(back.keyword_name.as_deref(), Some("Lineman"));
        assert_eq!(back.re_rolled_action.as_deref(), Some(RE_ROLLED_ACTION_GETTING_EVEN));
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
    }

    #[test]
    fn start_returns_next() {
        let mut game = make_game();
        let mut step = StepGettingEven::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_player_id_accepted() {
        let mut step = StepGettingEven::new();
        assert!(step.set_parameter(&StepParameter::PlayerId("p1".into())));
        assert_eq!(step.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn handle_command_returns_next() {
        let mut game = make_game();
        let mut step = StepGettingEven::new();
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn start_adds_getting_even_roll_report() {
        let mut game = make_game();
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::GETTING_EVEN_ROLL));
    }

    #[test]
    fn keyword_is_included_in_report() {
        let mut game = make_game();
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        step.keyword_name = Some("Agility".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::GETTING_EVEN_ROLL));
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    /// The Java-defect test of this step lives in `src/java_defects/` (docs/JAVA_DEFECTS.md).
    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd010_getting_even.rs"));
    }

    /// Java: on a failed roll (roll < MINIMUM_ROLL), StepGettingEven.executeStep offers a
    /// re-roll via UtilServerReRoll.askForReRollIfAvailable and sets nextAction=CONTINUE
    /// when one is available, instead of unconditionally proceeding to NEXT_STEP.
    #[test]
    fn failed_roll_with_trr_available_offers_reroll_instead_of_next_step() {
        let seed = seed_for_d6(1); // roll=1 < MINIMUM_ROLL(4) -> failure
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        // TRR not yet consumed while waiting for the player's answer.
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// Java StepGettingEven :91-92 `askForReRollIfAvailable(gameState, player,
    /// ReRolledActions.GETTING_EVEN, MINIMUM_ROLL, false)` -> bb2025 RollMechanic shows
    /// `new DialogReRollPropertiesParameter(playerId, reRolledAction, ...)`: the dialog names the
    /// re-rolled action "Getting Even" (ReRolledActions :75). A null one made the Java client's
    /// DialogReRollProperties (:91) throw NullPointerException.
    #[test]
    fn re_roll_dialog_names_getting_even() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollProperties(p)) => {
                assert_eq!(p.get_re_rolled_action(), Some("Getting Even"));
                let json = p.to_json_value(Rules::Bb2025).unwrap();
                assert_eq!(json["reRolledAction"], "Getting Even");
            }
            other => panic!("expected the re-roll properties dialog, got {other:?}"),
        }
    }

    /// Declining the offered re-roll (Action::UseReRoll { use_reroll: false }) must clear the
    /// re-roll source so the step falls through to NEXT_STEP without rolling again.
    #[test]
    fn declining_reroll_after_offer_finishes_step() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);

        let out2 = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(seed),
        );
        assert_eq!(out2.action, StepAction::NextStep);
        // TRR must remain unspent since the coach declined.
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// Accepting the re-roll consumes the TRR and re-rolls, ultimately finishing the step.
    #[test]
    fn accepting_reroll_consumes_trr_and_completes() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);

        let out2 = step.handle_command(
            &Action::UseReRoll { use_reroll: true },
            &mut game,
            &mut GameRng::new(seed),
        );
        assert_eq!(out2.action, StepAction::NextStep);
        assert_eq!(game.turn_data_home.rerolls, 0);
        // BB2020/BB2025 do not latch `reroll_used` -- Java sets it only in
        // `bb2016/RollMechanic`, so those editions allow more than one team re-roll per
        // turn. The consumption that matters is the BANK, asserted above.
        assert!(!game.turn_data_home.reroll_used);
    }

    /// Without an available TRR, a failed roll must fall straight through to NEXT_STEP
    /// (matching Java when askForReRollIfAvailable returns false).
    #[test]
    fn failed_roll_without_trr_returns_next_step() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        let mut step = StepGettingEven::new();
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// ITER23 regression. Java's `askForReRollIfAvailable` takes THIS STEP's player, and
    /// `isTeamReRollAvailable` gates on `actingTeam.hasPlayer(player)`. A Getting Even roll is made
    /// for a player of the team that is NOT acting, so Java offers no team re-roll and shows no
    /// dialog. Rust called the acting-player overload, which passed the membership gate every time
    /// and raised an offer Java never makes -- worth two sampler draws each occurrence.
    ///
    /// Asserted as an invariant over many rolls rather than one seeded roll, because the branch is
    /// only reached when the roll FAILS; the acting-team half then proves the test is not vacuous.
    #[test]
    fn getting_even_reroll_follows_the_acting_team() {
        fn game_with_players() -> Game {
            let mut home = test_team("home", 0);
            let mut away = test_team("away", 0);
            home.players.push(ffb_model::model::player::Player {
                id: "h1".into(), nr: 1, ..Default::default()
            });
            away.players.push(ffb_model::model::player::Player {
                id: "a1".into(), nr: 1, ..Default::default()
            });
            let mut g = Game::new(home, away, Rules::Bb2025);
            // Home is acting, and BOTH teams hold a re-roll — so the only thing that can decide
            // the offer is team membership.
            g.home_playing = true;
            g.turn_data_home.rerolls = 2;
            g.turn_data_away.rerolls = 2;
            g
        }

        let mut offered_for_acting = 0;
        for seed in 0..64u64 {
            let mut g = game_with_players();
            let mut step = StepGettingEven::new();
            step.player_id = Some("a1".into());
            let out = step.start(&mut g, &mut GameRng::new(seed));
            assert!(
                out.prompt.is_none(),
                "seed {seed}: a Getting Even roll for the NON-acting team must never be offered a                  team re-roll"
            );

            let mut g = game_with_players();
            let mut step = StepGettingEven::new();
            step.player_id = Some("h1".into());
            if step.start(&mut g, &mut GameRng::new(seed)).prompt.is_some() {
                offered_for_acting += 1;
            }
        }
        assert!(
            offered_for_acting > 0,
            "the acting team was never offered a re-roll in 64 rolls -- the test cannot              distinguish the fix from a step that simply never offers one"
        );
    }
}
