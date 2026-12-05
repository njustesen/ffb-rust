/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.SneakyGitBehaviour.
///
/// SneakyGit registers two step modifiers:
///   1. StepEjectPlayer - switches ejection from BANNED to KNOCKED_OUT when the
///      SNEAKY_GIT_BAN_TO_KO game option is enabled; skips ejection entirely when
///      ArgueTheCall succeeded and the player was not already a casualty.
///   2. StepReferee - skips the doubles check on the armour roll when SneakyGit is
///      active and the armour was not broken.
///
/// Both modifiers are headless-safe: game-option/prayer-state branches are marked
/// with // headless: and fall back to safe defaults.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::step::action::foul::step_referee::StepRefereeHookState;
use crate::step::framework::{StepId, StepOutcome};
use crate::skill_behaviour::registry::SkillRegistry;
use ffb_model::enums::{SkillId, SendToBoxReason, PS_KNOCKED_OUT, PS_BANNED};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;

// -- HookState for StepEjectPlayer ---------------------------------------------

/// Step-local state exposed to step modifiers by StepEjectPlayer.
/// Java: StepEjectPlayer.StepState
pub struct StepEjectPlayerHookState {
    pub argue_the_call_successful: Option<bool>,
    pub officious_ref: bool,
}

impl StepEjectPlayerHookState {
    pub fn new() -> Self {
        Self {
            argue_the_call_successful: None,
            officious_ref: false,
        }
    }
}

impl Default for StepEjectPlayerHookState {
    fn default() -> Self { Self::new() }
}

// -- SneakyGitBehaviour --------------------------------------------------------

pub struct SneakyGitBehaviour;

impl SneakyGitBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SneakyGitEjectPlayerModifier));
        sb.register_step_modifier(Box::new(SneakyGitRefereeModifier));
        registry.register(SkillId::SneakyGit, sb);
    }
}

impl Default for SneakyGitBehaviour {
    fn default() -> Self { Self::new() }
}

// -- SneakyGitEjectPlayerModifier ----------------------------------------------

/// Java: StepModifier<StepEjectPlayer, StepEjectPlayer.StepState>
pub struct SneakyGitEjectPlayerModifier;

impl StepModifierTrait for SneakyGitEjectPlayerModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::EjectPlayer }
    fn priority(&self) -> i32 { 0 }

    /// Java: SneakyGitBehaviour.handleExecuteStepHook(StepEjectPlayer step, StepState state)
    fn handle_execute_step(
        &self,
        game: &mut Game,
        _rng: &mut GameRng,
        step_state: &mut dyn std::any::Any,
    ) -> bool {
        let state = step_state
            .downcast_mut::<StepEjectPlayerHookState>()
            .expect("SneakyGitEjectPlayerModifier: step_state must be StepEjectPlayerHookState");

        let player_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return false,
        };
        let player_state = match game.field_model.player_state(&player_id) {
            Some(ps) => ps,
            None => return false,
        };

        // Java: boolean wasCased = playerState.isCasualty()
        let was_cased = player_state.is_casualty();

        // Java: SendToBoxReason reason = SendToBoxReason.FOUL_BAN;
        let reason = if state.officious_ref {
            SendToBoxReason::OficiousRef
        } else if game.acting_player.player_id.as_deref()
            == game.original_bombardier.as_deref()
            && game.original_bombardier.is_some()
        {
            SendToBoxReason::ThrewTwoBombs
        } else {
            SendToBoxReason::FoulBan
        };

        let has_sneaky_git = game.player(&player_id)
            .map(|p| p.has_skill(SkillId::SneakyGit))
            .unwrap_or(false);

        // Java: game.getOptions().getGameOption(GameOptionId.SNEAKY_GIT_BAN_TO_KO).isEnabled()
        let sneaky_git_ban_to_ko = game.options.is_enabled("sneakyGitBanToKo");

        let turn_nr = game.turn_data().turn_nr;
        let half = game.half;
        let is_home = game.team_home.player(&player_id).is_some();

        if has_sneaky_git && sneaky_git_ban_to_ko {
            // Java: playerState.changeBase(PlayerState.KNOCKED_OUT)
            game.field_model.set_player_state(&player_id, player_state.change_base(PS_KNOCKED_OUT));
            let tr = game.game_result.team_result_mut(is_home);
            tr.player_result_mut(&player_id).send_to_box_reason = Some(reason);
            tr.player_result_mut(&player_id).send_to_box_turn = turn_nr;
            tr.player_result_mut(&player_id).send_to_box_half = half;
        } else if (state.argue_the_call_successful.is_none()
            || !state.argue_the_call_successful.unwrap_or(false))
            && !was_cased
        {
            // Java: playerState.changeBase(PlayerState.BANNED)
            game.field_model.set_player_state(&player_id, player_state.change_base(PS_BANNED));
            let tr = game.game_result.team_result_mut(is_home);
            tr.player_result_mut(&player_id).send_to_box_reason = Some(reason);
            tr.player_result_mut(&player_id).send_to_box_turn = turn_nr;
            tr.player_result_mut(&player_id).send_to_box_half = half;
        }
        // Java: return false;
        false
    }
}

// -- SneakyGitRefereeModifier --------------------------------------------------

/// Java: StepModifier<StepReferee, StepReferee.StepState>
pub struct SneakyGitRefereeModifier;

impl StepModifierTrait for SneakyGitRefereeModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Referee }
    fn priority(&self) -> i32 { 0 }

    /// Java: SneakyGitBehaviour.handleExecuteStepHook(StepReferee step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepRefereeHookState>().expect("StepRefereeHookState");
        hs.outcome = referee(game, rng, hs, RefereeRules::BB2025);
        false
    }
}

/// Where the bb2020 and bb2025 referee hooks differ.
pub struct RefereeRules {
    /// bb2020 :97 `(armorRoll[0] == armorRoll[1]) && !UtilCards.hasSkill(actingPlayer, skill)`.
    pub sneaky_git_hides_armour_double: bool,
    /// bb2025 :104 `refereeSpotsFoul |= (underScrutiny && isArmorBroken())` (bb2020: `|= underScrutiny`).
    pub scrutiny_needs_broken_armour: bool,
}

impl RefereeRules {
    pub const BB2020: RefereeRules = RefereeRules { sneaky_git_hides_armour_double: true, scrutiny_needs_broken_armour: false };
    pub const BB2025: RefereeRules = RefereeRules { sneaky_git_hides_armour_double: false, scrutiny_needs_broken_armour: true };
}

/// `!game.isActive(foulBreaksArmourWithoutRoll) && (!hasSkill || armourBroken || (hasSkill &&
/// SNEAKY_GIT_BAN_TO_KO))`: whether the armour dice are looked at (all three editions).
pub fn armour_dice_checked(game: &Game, has_sneaky_git: bool, armour_broken: bool) -> bool {
    !game.is_active(ffb_model::model::property::named_properties::NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL)
        && (!has_sneaky_git || armour_broken || game.options.is_enabled("sneakyGitBanToKo"))
}

/// The bb2020 / bb2025 referee. `None` = Java's NullPointerException on a missing armour roll
/// (JD-002): nothing changes and the step parks, so the driver ends the game where Java does.
pub fn referee(game: &mut Game, rng: &mut GameRng, hs: &StepRefereeHookState, rules: RefereeRules) -> Option<StepOutcome> {
    use ffb_model::events::GameEvent;
    let ctx = hs.injury_result_defender.as_ref()?.injury_context().clone();
    let Some(player_id) = game.acting_player.player_id.clone() else { return Some(StepOutcome::next()) };
    let has_sneaky_git = game.player(&player_id).map(|p| p.has_skill(SkillId::SneakyGit)).unwrap_or(false);
    let mut spotted = false;
    if armour_dice_checked(game, has_sneaky_git, ctx.is_armor_broken()) {
        match ctx.get_armor_roll() {
            Some(armor) => spotted = armor[0] == armor[1] && !(rules.sneaky_git_hides_armour_double && has_sneaky_git),
            None => {
                if !game.defect_fixes.referee_survives_missing_armour_roll {
                    return Some(StepOutcome::cont());
                }
            }
        }
    }
    if !spotted && ctx.is_armor_broken() {
        if let Some(injury) = ctx.get_injury_roll() {
            spotted = injury[0] == injury[1];
        }
    }
    let under_scrutiny = game.player_team_id(&player_id)
        .map(|team_id| game.prayer_state.is_under_scrutiny(team_id))
        .unwrap_or(false);
    spotted |= under_scrutiny && (!rules.scrutiny_needs_broken_armour || ctx.is_armor_broken());
    game.report_list.add(ffb_model::report::mixed::report_referee::ReportReferee::new(spotted, under_scrutiny));
    let mut events = vec![GameEvent::RefereeSpotsFoul { referee_spots_foul: spotted, under_scrutiny }];
    // The Biased Referee (SPOT_FOUL) of the opponent: one d6 each until a 5+.
    if !spotted {
        let count = if game.home_playing {
            game.turn_data_away.inducement_set.value(ffb_model::inducement::usage::Usage::SPOT_FOUL)
        } else {
            game.turn_data_home.inducement_set.value(ffb_model::inducement::usage::Usage::SPOT_FOUL)
        };
        for _ in 0..count {
            let roll = rng.d6();
            spotted = roll > 4;
            game.report_list.add(ffb_model::report::mixed::report_biased_ref::ReportBiasedRef::new(spotted, roll));
            events.push(GameEvent::BiasedRefRoll { roll, referee_spots_foul: spotted });
            if spotted {
                break;
            }
        }
    }
    // Java SneakyGitBehaviour:121-123 `if (refereeSpotsFoul) setSound(SoundId.WHISTLE)`.
    if spotted {
        game.step_sound = Some(ffb_model::model::SoundId::WHISTLE);
    }
    let mut out = if spotted { StepOutcome::next() } else { StepOutcome::goto(&hs.goto_label_on_end) };
    for e in events {
        out = out.with_event(e);
    }
    Some(out)
}

// -- Tests --------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PS_STANDING, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;
    use crate::step::framework::test_team;

    fn make_game_with_fouler(player_id: &str, has_sneaky_git: bool) -> Game {
        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: player_id.into(),
            name: "fouler".into(),
            nr: 1,
            starting_skills: if has_sneaky_git {
                vec![SkillWithValue { skill_id: SkillId::SneakyGit, value: None }]
            } else {
                vec![]
            },
            ..Default::default()
        });
        let mut game = Game::new(home, test_team("away", 0), Rules::Bb2025);
        game.acting_player.player_id = Some(player_id.into());
        game.home_playing = true;
        game.field_model.set_player_state(
            player_id,
            ffb_model::enums::PlayerState::new(PS_STANDING),
        );
        game.field_model.set_player_coordinate(player_id, FieldCoordinate::new(5, 5));
        game
    }

    #[test]
    fn register_into_adds_two_step_modifiers() {
        let mut reg = SkillRegistry::empty();
        SneakyGitBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::SneakyGit).expect("SneakyGit must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 2);
    }

    #[test]
    fn eject_player_modifier_applies_to_correct_step() {
        let m = SneakyGitEjectPlayerModifier;
        assert!(m.applies_to(StepId::EjectPlayer));
        assert!(!m.applies_to(StepId::Referee));
    }

    #[test]
    fn referee_modifier_applies_to_correct_step() {
        let m = SneakyGitRefereeModifier;
        assert!(m.applies_to(StepId::Referee));
        assert!(!m.applies_to(StepId::EjectPlayer));
    }

    #[test]
    fn no_argue_the_call_and_not_cased_sets_banned() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        let mut hook = StepEjectPlayerHookState {
            argue_the_call_successful: None,
            officious_ref: false,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let ps = game.field_model.player_state("p1").expect("player state must exist");
        assert_eq!(ps.base(), PS_BANNED);
    }

    #[test]
    fn argue_the_call_successful_prevents_ban() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        let mut hook = StepEjectPlayerHookState {
            argue_the_call_successful: Some(true),
            officious_ref: false,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let ps = game.field_model.player_state("p1").expect("player state must exist");
        assert_ne!(ps.base(), PS_BANNED);
    }

    #[test]
    fn officious_ref_reason_is_set_correctly() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        let mut hook = StepEjectPlayerHookState {
            argue_the_call_successful: None,
            officious_ref: true,
        };
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let pr = game.game_result.home.player_result("p1").expect("player result must exist");
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::OficiousRef));
    }

    #[test]
    fn foul_ban_reason_is_default() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        let mut hook = StepEjectPlayerHookState::new();
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let pr = game.game_result.home.player_result("p1").expect("player result must exist");
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::FoulBan));
    }

    #[test]
    fn threw_two_bombs_reason_when_original_bombardier() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        game.original_bombardier = Some("p1".into());
        let mut hook = StepEjectPlayerHookState::new();
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let pr = game.game_result.home.player_result("p1").expect("player result must exist");
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::ThrewTwoBombs));
    }

    #[test]
    fn modifier_returns_false() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        let mut hook = StepEjectPlayerHookState::new();
        let result = m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        assert!(!result);
    }

    #[test]
    fn send_to_box_turn_and_half_recorded() {
        let m = SneakyGitEjectPlayerModifier;
        let mut game = make_game_with_fouler("p1", false);
        game.turn_data_home.turn_nr = 4;
        game.half = 2;
        let mut hook = StepEjectPlayerHookState::new();
        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hook);
        let pr = game.game_result.home.player_result("p1").expect("player result must exist");
        assert_eq!(pr.send_to_box_turn, 4);
        assert_eq!(pr.send_to_box_half, 2);
    }

    #[test]
    fn referee_modifier_returns_false() {
        let m = SneakyGitRefereeModifier;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        let mut state = StepRefereeHookState::default();
        let result = m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut state);
        assert!(!result);
    }

    /// Java SneakyGitBehaviour (all editions) :93: `!game.isActive(foulBreaksArmourWithoutRoll)`
    /// -- with the bb2016 Blatant Foul card in play the armour dice are not looked at (Rust had
    /// the term stubbed to false); and `UtilGameOption.isOptionEnabled(SNEAKY_GIT_BAN_TO_KO)` lets
    /// a Sneaky Git's unbroken armour double be checked (stubbed to false too).
    #[test]
    fn the_armour_dice_check_reads_the_card_and_the_option() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        assert!(armour_dice_checked(&game, false, false));
        assert!(!armour_dice_checked(&game, true, false), "a Sneaky Git hides an unbroken armour double");
        assert!(armour_dice_checked(&game, true, true));
        game.options.set("sneakyGitBanToKo", "true");
        assert!(armour_dice_checked(&game, true, false), "SNEAKY_GIT_BAN_TO_KO looks at it after all");
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        game.turn_data_home.inducement_set.activate_card("Blatant Foul");
        assert!(!armour_dice_checked(&game, false, false), "Blatant Foul: no armour dice to look at");
    }

    /// The editions' referee classes are registered (bb2016 had none before).
    #[test]
    fn each_edition_registers_a_referee_hook() {
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let sb = reg.get(SkillId::SneakyGit).expect("registered");
            let referee = sb.get_step_modifiers().iter().find(|m| m.applies_to(StepId::Referee)).expect("referee hook");
            assert!(referee.type_name().contains(module), "{rules:?}: {}", referee.type_name());
        }
    }

    #[test]
    fn hook_state_defaults_are_correct() {
        let h = StepEjectPlayerHookState::new();
        assert!(h.argue_the_call_successful.is_none());
        assert!(!h.officious_ref);
    }
}
