/// 1:1 translation of com.fumbbl.ffb.server.mechanic.bb2025.RollMechanic.
use ffb_mechanics::mechanics::{
    interpret_injury_total_bb2020, requires_si_table_bb2020, serious_injury_bb2025, si_sub_type_bb2025,
    SiSubType,
};
use ffb_model::enums::{
    ApothecaryMode, PlayerAction, PlayerState, ReRollProperty, SeriousInjuryKind, TurnMode,
    PS_BADLY_HURT, PS_RIP, PS_SERIOUS_INJURY,
};
use ffb_model::model::game::Game;
use ffb_model::model::injury_attribute::InjuryAttribute;
use ffb_model::model::player::Player;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::turn_data::TurnData;
use ffb_model::util::rng::GameRng;
use crate::injury::InjuryContext;
use crate::mechanic::roll_mechanic::{
    injury_modifier_sum, injury_outcome_to_player_state, RollMechanic as RollMechanicTrait,
};

/// BB2025 reduction thresholds: stat cannot be reduced below this value.
/// MA→1, ST→1, AG→6, PA→6, AV→3.
fn reduction_threshold(attr: InjuryAttribute) -> i32 {
    match attr {
        InjuryAttribute::MA => 1,
        InjuryAttribute::ST => 1,
        InjuryAttribute::AG => 6,
        InjuryAttribute::PA => 6,
        InjuryAttribute::AV => 3,
        InjuryAttribute::NI => 0,
    }
}

fn can_be_reduced(attr: InjuryAttribute, current_value: i32) -> bool {
    current_value > 0 && current_value != reduction_threshold(attr)
}

fn current_stat_value(attr: InjuryAttribute, player: &Player) -> i32 {
    match attr {
        InjuryAttribute::MA => player.movement,
        InjuryAttribute::ST => player.strength,
        InjuryAttribute::AG => player.agility,
        InjuryAttribute::PA => player.passing,
        InjuryAttribute::AV => player.armour,
        InjuryAttribute::NI => 0,
    }
}

/// BB2025 SI detail table: map d6 roll to SeriousInjuryKind, with stat-floor fallback.
/// `original_out` receives Java's `injuryContext.setOriginalSeriousInjury(originalInjury)` —
/// set only when the rolled injury cannot reduce its stat and SERIOUSLY_HURT replaces it.
fn map_si_roll_bb2025(game: &Game, ctx: &InjuryContext, si_roll: i32,
    original_out: &mut Option<SeriousInjuryKind>) -> Option<SeriousInjuryKind> {
    let mut original = serious_injury_bb2025(si_roll)?;
    // u15h BROKEN_SHOULDER: 3.2.0 `bb2025/RollMechanic.java` orderedInjuries ends with
    // DISLOCATED_SHOULDER; 1121 `bb2025/RollMechanic.java:95-102` with BROKEN_SHOULDER.
    if original == SeriousInjuryKind::DislocatedShoulderSt
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::BROKEN_SHOULDER)
    {
        original = SeriousInjuryKind::BrokenShoulderSt;
    }
    let attr = original.injury_attribute();
    let defender = ctx.defender_id.as_deref().and_then(|id| game.player(id));

    // If the stat can still be reduced, use the original injury. Otherwise SERIOUSLY_HURT.
    let reduceable = attr
        .filter(|a| *a != InjuryAttribute::NI)
        .and_then(|a| defender.map(|d| can_be_reduced(a, current_stat_value(a, d))))
        .unwrap_or(false);

    if reduceable {
        Some(original)
    } else {
        *original_out = Some(original);
        Some(SeriousInjuryKind::SeriouslyHurt)
    }
}

fn interpret_si_from_rolls(
    game: &Game,
    ctx: &InjuryContext,
    cas_roll: i32,
    si_roll: i32,
    original_out: &mut Option<SeriousInjuryKind>,
) -> Option<SeriousInjuryKind> {
    if requires_si_table_bb2020(cas_roll) {
        return map_si_roll_bb2025(game, ctx, si_roll, original_out);
    }
    si_sub_type_bb2025(cas_roll).map(|st| match st {
        SiSubType::SeriousInjury => SeriousInjuryKind::SeriousInjuryNi,
        SiSubType::SeriouslyHurt => SeriousInjuryKind::SeriouslyHurt,
    })
}

/// BB2025: d16 total (after modifiers) → PlayerState base constant.
fn map_casualty_roll_bb2025(roll: i32) -> u32 {
    if roll >= 15 { PS_RIP }
    else if roll >= 9 { PS_SERIOUS_INJURY }
    else { PS_BADLY_HURT }
}

/// §U1.5 PASS_BLOCK_TEAM_RE_ROLL (n317 a7f1bfe9a, PR #348): bb2025 with the switch on.
pub fn pass_block_team_re_roll(game: &Game) -> bool {
    game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::PASS_BLOCK_TEAM_RE_ROLL)
}

/// 1121 bb2025 `RollMechanic.isHomeTeamActive` (:570-573): during a PASS_BLOCK homePlaying is
/// switched to the pass blocking team, but the thrower's team is still the active one. 3.2.0 (and
/// every other edition) reads `homePlaying`.
pub fn re_roll_home_team(game: &Game) -> bool {
    if pass_block_team_re_roll(game) {
        game.home_playing != (game.turn_mode == TurnMode::PassBlock)
    } else {
        game.home_playing
    }
}

/// 1121 bb2025 `RollMechanic.findReRollTeam` (:575-577).
pub fn re_roll_team(game: &Game) -> &ffb_model::model::Team {
    if re_roll_home_team(game) { &game.team_home } else { &game.team_away }
}

/// 1121 bb2025 `RollMechanic.findReRollTurnData` (:579-581).
pub fn re_roll_turn_data(game: &Game) -> &TurnData {
    if re_roll_home_team(game) { &game.turn_data_home } else { &game.turn_data_away }
}

/// [`re_roll_turn_data`], mutable.
pub fn re_roll_turn_data_mut(game: &mut Game) -> &mut TurnData {
    if re_roll_home_team(game) { &mut game.turn_data_home } else { &mut game.turn_data_away }
}

pub struct RollMechanic;

impl RollMechanic {
    pub fn new() -> Self { Self }

    fn modes_prohibiting_re_rolls() -> &'static [TurnMode] {
        &[
            TurnMode::Kickoff,
            TurnMode::PassBlock,
            TurnMode::DumpOff,
            TurnMode::QuickSnap,
            TurnMode::BetweenTurns,
        ]
    }
}

impl Default for RollMechanic {
    fn default() -> Self { Self::new() }
}

impl RollMechanicTrait for RollMechanic {
    fn roll_casualty(&self, rng: &mut GameRng) -> [i32; 2] {
        [rng.die(16), rng.d6()]
    }

    fn interpret_injury_roll(&self, game: &Game, ctx: &mut InjuryContext) -> Option<PlayerState> {
        if game.is_finished() { return None; }
        let defender = ctx.defender_id.as_deref().and_then(|id| game.player(id));

        if defender.map(|d| d.has_skill_property(NamedProperties::PREVENT_DAMAGING_INJURY_MODIFICATIONS)).unwrap_or(false) {
            ctx.injury_modifiers.clear();
        }

        let injury_roll = match ctx.injury_roll {
            // No roll: forced injury (e.g. eaten) — return whatever is pre-set
            None => return ctx.injury,
            Some(r) => r,
        };

        // Java :110-111: isStunty from the injury MODIFIERS (`isRegisteredToSkillWithProperty(
        // isHurtMoreEasily)`: Stunty's "Stunty" modifier), not the defender's skills (FUMBBL 1965609).
        let is_stunty = crate::mechanic::injury_calc::has_stunty_injury_modifier(ctx);
        let has_thick_skull = defender
            .map(|d| d.has_skill_property(NamedProperties::CONVERT_KO_TO_STUN_ON_8))
            .unwrap_or(false);

        let total = injury_roll[0] + injury_roll[1] + injury_modifier_sum(ctx);

        // BB2025 shares the BB2020 injury table
        // Java records that Thick Skull ACTUALLY converted the result: the branch that returns
        // STUNNED also does `defender.getSkillWithProperty(convertKOToStunOn8).getInjuryModifiers()
        // .forEach(injuryContext::addInjuryModifier)`, so the report names the skill that saved the
        // player. The modifier is value 0 (`common/ThickSkull.java` registers
        // `StaticInjuryModifier("Thick Skull", 0)` whose `appliesToContext` is always false, i.e. it
        // is only ever added HERE), so this cannot move a total (H.50).
        if has_thick_skull && ((total == 7 && is_stunty) || (total == 8 && !is_stunty)) {
            ctx.add_injury_modifier(ffb_mechanics::modifiers::Modifier::new(
                "Thick Skull", 0, game.rules));
        }
        interpret_injury_total_bb2020(total, is_stunty, has_thick_skull)
            .and_then(injury_outcome_to_player_state)
    }

    fn interpret_casualty_roll_and_add_modifiers(
        &self,
        game: &Game,
        ctx: &mut InjuryContext,
        defender: &Player,
        _is_decay_roll: bool,
    ) -> Option<PlayerState> {
        // Java bb2025 RollMechanic :145-147: `if (player instanceof ZappedPlayer) return
        // BADLY_HURT` -- the casualty dice are already rolled, no modifiers are added.
        if game.is_zapped_player(&defender.id) {
            return Some(PlayerState::new(PS_BADLY_HURT));
        }
        let roll = ctx.casualty_roll?;
        let modifiers = ffb_mechanics::modifiers::CasualtyModifierFactory::new().find_modifiers(defender);
        ctx.add_casualty_modifiers(modifiers);
        let total = roll[0] + ctx.casualty_modifier_sum();
        Some(PlayerState::new(map_casualty_roll_bb2025(total)))
    }

    fn interpret_serious_injury_roll(
        &self,
        game: &Game,
        ctx: &mut InjuryContext,
    ) -> Option<SeriousInjuryKind> {
        let roll = ctx.casualty_roll?;
        let cas_roll = roll[0] + ctx.casualty_modifier_sum();
        let mut original = None;
        let si = interpret_si_from_rolls(game, ctx, cas_roll, roll[1], &mut original);
        if original.is_some() { ctx.original_serious_injury = original; }
        si
    }

    fn interpret_serious_injury_roll_decay(
        &self,
        game: &Game,
        ctx: &mut InjuryContext,
        _use_decay: bool,
    ) -> Option<SeriousInjuryKind> {
        // BB2025: decay path delegates to normal path
        self.interpret_serious_injury_roll(game, ctx)
    }

    fn interpret_serious_injury_roll_explicit(
        &self,
        game: &Game,
        ctx: &InjuryContext,
        roll: [i32; 2],
    ) -> Option<SeriousInjuryKind> {
        let cas_roll = roll[0] + ctx.casualty_modifier_sum();
        interpret_si_from_rolls(game, ctx, cas_roll, roll[1], &mut None)
    }

    fn multi_block_attacker_modifier(&self) -> i32 { -2 }
    fn multi_block_defender_modifier(&self) -> i32 { 0 }

    fn minimum_loner_roll(&self, player: &Player) -> i32 {
        player.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL)
    }

    fn minimum_pro_roll(&self) -> i32 { 3 }

    fn allows_team_re_roll(&self, mode: TurnMode) -> bool {
        !Self::modes_prohibiting_re_rolls().contains(&mode)
    }

    fn find_additional_re_roll_property(&self, turn_data: &TurnData) -> Option<ReRollProperty> {
        if turn_data.rerolls_brilliant_coaching_one_drive > 0 {
            return Some(ReRollProperty::BrilliantCoaching);
        }
        if turn_data.rerolls_pump_up_the_crowd_one_drive > 0 {
            return Some(ReRollProperty::PumpUpTheCrowd);
        }
        if turn_data.reroll_show_star_one_drive > 0 {
            return Some(ReRollProperty::ShowStar);
        }
        None
    }

    fn is_mascot_available(&self, game: &Game, player: &Player) -> bool {
        // Java bb2025 RollMechanic.isMascotAvailable: the ACTIVE team's inducement set must hold a
        // CONDITIONAL_REROLL inducement (Team Mascot) with uses left, AND a team re-roll must be
        // available. The stub skipped the inducement half, so every team "had" a mascot whenever
        // it had a re-roll — which made StepBlockRoll's dialog think the attacker held an actual
        // re-roll and report the attacker's team as choosing on dice-against (orc_vs_human
        // bb2025 seed 3, blockRoll.choosingTeamId).
        // 1121 :536 (n317): `findReRollTurnData(game).getInducementSet()`.
        let inducement_set = &re_roll_turn_data(game).inducement_set;
        inducement_set.get_inducements().iter()
            .any(|ind| ind.has_usage(ffb_model::inducement::usage::Usage::CONDITIONAL_REROLL) && ind.get_uses_left() > 0)
            && self.is_team_re_roll_available_amount(game, player, 1)
    }

    fn get_attacker_base_strength(
        &self,
        _game: &Game,
        attacker: &Player,
        _defender: &Player,
        is_multi_block: bool,
    ) -> i32 {
        let mut strength = attacker.strength_with_modifiers();
        if is_multi_block {
            strength += self.multi_block_attacker_modifier();
        }
        strength.max(1)
    }

    fn get_total_attacker_strength(
        &self,
        game: &Game,
        attacker: &Player,
        defender: &Player,
        is_multi_block: bool,
        successful_dauntless: bool,
        double_target_strength: bool,
        defender_strength: i32,
    ) -> i32 {
        let mut strength = self.get_attacker_base_strength(game, attacker, defender, is_multi_block);

        if successful_dauntless {
            let target = if double_target_strength { 2 * defender_strength } else { defender_strength };
            strength = strength.max(target);
        }

        // BB2025: addStrengthOnBlitz is applied in getTotalAttackerStrength (not base)
        let action = game.acting_player.player_action;
        let is_blitz_action = action.map(|a| a == PlayerAction::Blitz || a.is_blitz_move()).unwrap_or(false);
        if is_blitz_action && attacker.has_skill_property(NamedProperties::ADD_STRENGTH_ON_BLITZ) {
            strength += 1;
        }

        // Java findBlockStrength(game, attacker, strength, defender, ...) by PLAYER (a shared square
        // must not swap the attacker; cert26 star wood elf v vampire bb2020 1210928).
        if game.field_model.player_coordinates.contains_key(&attacker.id)
            && game.field_model.player_coordinates.contains_key(&defender.id)
        {
            strength = crate::util::server_util_player::ServerUtilPlayer::find_block_strength_of(
                game, &attacker.id, strength, &defender.id, is_multi_block,
            );
        }

        strength
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PS_BADLY_HURT, PS_RIP, PS_SERIOUS_INJURY};
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;

    fn make_game() -> Game {
        Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        )
    }

    /// 3.2.0 bb2025 RollMechanic prohibits team re-rolls in PASS_BLOCK. 1121 (n317 a7f1bfe9a,
    /// :67-72 without PASS_BLOCK, :545-581 findReRollTeam / findReRollTurnData; §U1.5
    /// PASS_BLOCK_TEAM_RE_ROLL): the thrower's team (not playing during the pass block) may use
    /// its own team re-rolls, the pass blockers may not, and the re-roll is spent from the
    /// thrower's turn data.
    #[test]
    fn the_thrower_s_team_re_rolls_in_a_pass_block_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let m = RollMechanic::new();
        for (rev, allowed) in [(ServerRevision::base(), false), (ServerRevision::at("1121").unwrap(), true)] {
            let mut g = make_game();
            g.server_revision = rev;
            let thrower_mate = Player { id: "h1".into(), name: "h1".into(), ..Default::default() };
            let blocker = Player { id: "a1".into(), name: "a1".into(), ..Default::default() };
            g.team_home.players.push(thrower_mate.clone());
            g.team_away.players.push(blocker.clone());
            g.set_turn_mode(TurnMode::PassBlock);
            g.home_playing = false; // the pass blocking (away) team plays
            g.turn_data_home.rerolls = 2;
            g.turn_data_away.rerolls = 2;
            assert_eq!(m.is_team_re_roll_available(&g, &thrower_mate), allowed, "{rev:?}");
            assert!(!m.is_team_re_roll_available(&g, &blocker), "{rev:?}: never the pass blockers'");
            if allowed {
                let mut rng = GameRng::new(1);
                assert!(crate::step::util_server_re_roll::use_reroll(
                    &mut g, &ffb_model::enums::ReRollSource::new("TRR"), "h1", &mut rng));
                assert_eq!((g.turn_data_home.rerolls, g.turn_data_away.rerolls), (1, 2),
                    "spent from the thrower's turn data");
            }
        }
    }

    /// 1121 bb2025 RollMechanic.isProReRollAvailable (:526-530, n281 43a845f6c): a pass block
    /// during a dump-off is not an activation, so Pro cannot be used; its team re-rolls can.
    #[test]
    fn no_pro_but_team_re_rolls_in_a_dump_off_pass_block() {
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let m = RollMechanic::new();
        let mut g = make_game();
        let pro = Player { id: "h1".into(), name: "h1".into(),
            starting_skills: vec![SkillWithValue::new(SkillId::Pro)], ..Default::default() };
        g.team_home.players.push(pro.clone());
        g.field_model.set_player_coordinate("h1", ffb_model::types::FieldCoordinate::new(5, 5));
        g.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        g.home_playing = true;
        g.turn_data_home.rerolls = 1;
        g.acting_player.set_player("h1".into(), PlayerAction::Move);
        g.set_turn_mode(TurnMode::DumpOffPassBlock);
        assert!(!m.is_pro_re_roll_available(&g, &pro));
        assert!(m.is_team_re_roll_available(&g, &pro), "DUMP_OFF_PASS_BLOCK is not prohibiting");
    }

    /// Java bb2025 `isMascotAvailable` needs a CONDITIONAL_REROLL inducement with uses left on
    /// the active team ON TOP of an available team re-roll; a re-roll alone is not a mascot.
    #[test]
    fn mascot_needs_the_inducement_not_just_a_team_re_roll() {
        let m = RollMechanic::new();
        let mut g = make_game();
        g.home_playing = true;
        g.turn_data_home.rerolls = 3;
        let p = Player::default();
        assert!(!m.is_mascot_available(&g, &p), "no Team Mascot inducement → no mascot re-roll");
    }

    /// Java bb2025 RollMechanic.interpretCasualtyRollAndAddModifiers :145-147: a ZappedPlayer
    /// is BADLY_HURT whatever the casualty roll, and no casualty modifier is added.
    #[test]
    fn a_frog_casualty_is_always_badly_hurt() {
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        use ffb_model::enums::ApothecaryMode;
        let mut game = make_game();
        let original = Player { id: "f".into(), name: "f".into(), ..Default::default() };
        game.team_home.players.push(original.clone());
        game.add_zapped_player(ZappedPlayer::new(original.clone(), ZappedPosition::new_bb2020("pos".into(), "frog".into())));
        let m = RollMechanic::new();
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.casualty_roll = Some([16, 6]);
        assert_eq!(m.interpret_casualty_roll_and_add_modifiers(&game, &mut ctx, &original, false).map(|s| s.base()),
            Some(PS_BADLY_HURT));
        assert_eq!(ctx.casualty_modifier_sum(), 0);
        // Not zapped: a 16 is dead.
        game.remove_zapped_player("f");
        assert_eq!(m.interpret_casualty_roll_and_add_modifiers(&game, &mut ctx, &original, false).map(|s| s.base()),
            Some(PS_RIP));
    }

    /// u15h BROKEN_SHOULDER: the SI table's 6 is DISLOCATED_SHOULDER in 3.2.0
    /// (`bb2025/RollMechanic.java` orderedInjuries, last entry) and BROKEN_SHOULDER at 1121
    /// (`bb2025/RollMechanic.java:95-102`, upstream `1c7a152b2`).
    #[test]
    fn the_si_table_six_is_a_broken_shoulder_from_the_switch_on() {
        use ffb_model::enums::ApothecaryMode;
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = make_game();
        game.team_home.players.push(Player { id: "d".into(), name: "d".into(), strength: 3, ..Default::default() });
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("d".into());
        let mut original = None;
        game.server_revision = ServerRevision::base();
        assert_eq!(map_si_roll_bb2025(&game, &ctx, 6, &mut original), Some(SeriousInjuryKind::DislocatedShoulderSt));
        game.server_revision = ServerRevision::at("1121").unwrap();
        assert_eq!(map_si_roll_bb2025(&game, &ctx, 6, &mut original), Some(SeriousInjuryKind::BrokenShoulderSt));
        assert_eq!(original, None);
        // At the ST floor the original injury is kept as the original serious injury.
        game.team_home.players[0].strength = 1;
        assert_eq!(map_si_roll_bb2025(&game, &ctx, 6, &mut original), Some(SeriousInjuryKind::SeriouslyHurt));
        assert_eq!(original, Some(SeriousInjuryKind::BrokenShoulderSt));
    }

    #[test]
    fn roll_casualty_range() {
        let m = RollMechanic::new();
        let mut rng = GameRng::new(42);
        for _ in 0..20 {
            let [d16, d6] = m.roll_casualty(&mut rng);
            assert!((1..=16).contains(&d16));
            assert!((1..=6).contains(&d6));
        }
    }

    #[test]
    fn multi_block_modifiers() {
        let m = RollMechanic::new();
        assert_eq!(m.multi_block_attacker_modifier(), -2);
        assert_eq!(m.multi_block_defender_modifier(), 0);
    }

    #[test]
    fn minimum_pro_roll_is_3() {
        let m = RollMechanic::new();
        assert_eq!(m.minimum_pro_roll(), 3);
    }

    #[test]
    fn allows_re_roll_bb2025_modes() {
        let m = RollMechanic::new();
        // Prohibited
        for mode in [TurnMode::Kickoff, TurnMode::PassBlock, TurnMode::DumpOff, TurnMode::QuickSnap, TurnMode::BetweenTurns] {
            assert!(!m.allows_team_re_roll(mode), "{mode:?} should be prohibited");
        }
        // Allowed
        for mode in [TurnMode::Regular, TurnMode::Blitz] {
            assert!(m.allows_team_re_roll(mode), "{mode:?} should be allowed");
        }
    }

    #[test]
    fn find_additional_reroll_brilliant_coaching() {
        let m = RollMechanic::new();
        let mut td = TurnData::default();
        td.rerolls_brilliant_coaching_one_drive = 1;
        assert_eq!(m.find_additional_re_roll_property(&td), Some(ReRollProperty::BrilliantCoaching));
    }

    #[test]
    fn find_additional_reroll_pump_up_crowd() {
        let m = RollMechanic::new();
        let mut td = TurnData::default();
        td.rerolls_pump_up_the_crowd_one_drive = 1;
        assert_eq!(m.find_additional_re_roll_property(&td), Some(ReRollProperty::PumpUpTheCrowd));
    }

    #[test]
    fn find_additional_reroll_show_star() {
        let m = RollMechanic::new();
        let mut td = TurnData::default();
        td.reroll_show_star_one_drive = 1;
        assert_eq!(m.find_additional_re_roll_property(&td), Some(ReRollProperty::ShowStar));
    }

    #[test]
    fn find_additional_reroll_none() {
        let m = RollMechanic::new();
        let td = TurnData::default();
        assert_eq!(m.find_additional_re_roll_property(&td), None);
    }

    #[test]
    fn interpret_casualty_badly_hurt_below_9() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.casualty_roll = Some([8, 1]);
        let p = Player::default();
        let result = m.interpret_casualty_roll_and_add_modifiers(&g, &mut ctx, &p, false).unwrap();
        assert_eq!(result.base(), PS_BADLY_HURT);
    }

    #[test]
    fn interpret_casualty_serious_injury_at_9() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.casualty_roll = Some([9, 1]);
        let p = Player::default();
        let result = m.interpret_casualty_roll_and_add_modifiers(&g, &mut ctx, &p, false).unwrap();
        assert_eq!(result.base(), PS_SERIOUS_INJURY);
    }

    #[test]
    fn interpret_casualty_rip_at_15() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.casualty_roll = Some([15, 2]);
        let p = Player::default();
        let result = m.interpret_casualty_roll_and_add_modifiers(&g, &mut ctx, &p, false).unwrap();
        assert_eq!(result.base(), PS_RIP);
    }

    #[test]
    fn interpret_si_roll_seriously_hurt() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.casualty_roll = Some([9, 1]);
        assert_eq!(m.interpret_serious_injury_roll(&g, &mut ctx.clone()), Some(SeriousInjuryKind::SeriouslyHurt));
        ctx.casualty_roll = Some([10, 6]);
        assert_eq!(m.interpret_serious_injury_roll(&g, &mut ctx.clone()), Some(SeriousInjuryKind::SeriouslyHurt));
    }

    #[test]
    fn interpret_si_roll_ni() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.casualty_roll = Some([11, 1]);
        assert_eq!(m.interpret_serious_injury_roll(&g, &mut ctx.clone()), Some(SeriousInjuryKind::SeriousInjuryNi));
        ctx.casualty_roll = Some([12, 3]);
        assert_eq!(m.interpret_serious_injury_roll(&g, &mut ctx.clone()), Some(SeriousInjuryKind::SeriousInjuryNi));
    }

    #[test]
    fn interpret_si_roll_detail_table_defender_at_threshold_falls_back() {
        // Defender whose AV is already at the reduction threshold (3) cannot be reduced
        // further → the d6=1 HeadInjury(AV) detail result falls back to SeriouslyHurt.
        // (Was previously written against a MISSING defender — a Rust-defensive branch with
        // no Java twin: Java's currentValue derefs the defender unconditionally, and a
        // defender is always set during a serious-injury roll.)
        let m = RollMechanic::new();
        let mut g = make_game();
        let mut defender = Player::default();
        defender.id = "d1".into();
        defender.armour = 3;
        g.team_away.players.push(defender);
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.defender_id = Some("d1".into());
        ctx.casualty_roll = Some([13, 1]); // d6=1 → HeadInjuryAv
        assert_eq!(m.interpret_serious_injury_roll(&g, &mut ctx.clone()), Some(SeriousInjuryKind::SeriouslyHurt));
    }

    #[test]
    fn interpret_injury_roll_forced_returns_preset() {
        use ffb_model::enums::PS_STUNNED;
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.injury = Some(PlayerState::new(PS_STUNNED));
        // injury_roll = None → forced injury
        let result = m.interpret_injury_roll(&g, &mut ctx);
        assert_eq!(result.map(|s| s.base()), Some(PS_STUNNED));
    }

    #[test]
    fn interpret_injury_roll_total_2_is_stunned() {
        use ffb_model::enums::PS_STUNNED;
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.injury_roll = Some([1, 1]); // total 2 → stunned
        let result = m.interpret_injury_roll(&g, &mut ctx).unwrap();
        assert_eq!(result.base(), PS_STUNNED);
    }

    #[test]
    fn interpret_injury_roll_total_10_is_casualty() {
        let m = RollMechanic::new();
        let g = make_game();
        let mut ctx = InjuryContext::new(ApothecaryMode::Attacker);
        ctx.injury_roll = Some([5, 5]); // total 10 → casualty → None
        assert!(m.interpret_injury_roll(&g, &mut ctx).is_none());
    }

    /// Java bb2025 RollMechanic :110-111: `isStunty` is read from the injury MODIFIERS (one
    /// registered to an isHurtMoreEasily skill, i.e. Stunty's "Stunty" modifier), not from the
    /// defender's skills. InjuryTypeBitten adds only the Niggling modifier, so a bitten Stunty
    /// player rolling 9 is KO, not Badly Hurt (FUMBBL 1965609 cmd 867).
    #[test]
    fn a_stunty_defender_without_the_stunty_modifier_rolls_the_normal_table() {
        use ffb_model::enums::{PS_BADLY_HURT, PS_KNOCKED_OUT};
        use ffb_model::model::skill_def::SkillWithValue;
        let m = RollMechanic::new();
        let mut g = make_game();
        let mut defender = Player::default();
        defender.id = "d1".into();
        defender.starting_skills.push(SkillWithValue::new(ffb_model::enums::SkillId::Stunty));
        g.team_away.players.push(defender);
        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("d1".into());
        ctx.injury_roll = Some([6, 3]);
        assert_eq!(m.interpret_injury_roll(&g, &mut ctx.clone()).map(|s| s.base()), Some(PS_KNOCKED_OUT));
        ctx.add_injury_modifier(ffb_mechanics::modifiers::Modifier::new("Stunty", 0, g.rules));
        assert_eq!(m.interpret_injury_roll(&g, &mut ctx).map(|s| s.base()), Some(PS_BADLY_HURT));
    }
}
