/// 1:1 translation of com.fumbbl.ffb.server.mechanic.StateMechanic (abstract base).
///
/// Java abstract class → Rust trait. Concrete edition implementations:
///   bb2025::StateMechanic (BB2025), mixed::StateMechanic (BB2016/BB2020).
///
/// Java methods take `IStep` for report emission + game state access.
/// In Rust the methods take `&mut Game` directly.
/// Notes:
///   - add_apothecaries / add_re_rolls: wired via TurnData.inducement_set
///   - ReportLeader: caller responsibility — emitted when update_leader_re_rolls_for_team returns Some
///   - ReportPumpUpTheCrowdReRoll: wired via GameEvent::PumpUpTheCrowdReRoll in handle_injury_side_effects
use ffb_model::enums::LeaderState;
use ffb_model::enums::SeriousInjuryKind;
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::model::field_model::FieldModel;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::inducement::usage::Usage;
use ffb_model::injury::context::InjuryModification;
use ffb_model::report::SkipInjuryParts;
use ffb_model::report::mixed::report_injury::ReportInjury;
use crate::injury::InjuryContext;
use crate::injury::InjuryResult;

pub trait StateMechanic: Send + Sync {
    // ── Abstract (edition-specific) ───────────────────────────────────────────

    /// Java: updateLeaderReRollsForTeam(TurnData, Team, FieldModel, IStep).
    /// `home_team` selects which TurnData + Team to use.
    /// Returns Some(new_state) when the leader state changed (caller adds ReportLeader).
    /// Returns None when no change.
    fn update_leader_re_rolls_for_team(
        &self,
        game: &mut Game,
        home_team: bool,
    ) -> Option<LeaderState>;

    /// Java: startHalf(IStep, int).
    /// Mutates game state: half counter, turn numbers, home_playing, ball cleared,
    /// leader state reset. Returns inducement-registration events (wandering apos, extra training).
    fn start_half(&self, game: &mut Game, half: i32) -> Vec<GameEvent>;

    /// Java: reportInjury(IStep, InjuryResult).
    /// 1:1 translation of bb2025/StateMechanic.reportInjury().
    ///
    /// Returns the `GameEvent::Injury` corresponding to the ReportInjury that was
    /// actually added (None when the injury was already reported) so the calling
    /// step can attach it to its `StepOutcome` — fires exactly once per injury,
    /// mirroring Java's `fAlreadyReported` guard.
    fn report_injury(&self, game: &mut Game, injury_result: &mut InjuryResult) -> Option<GameEvent> {
        let ctx = injury_result.injury_context();
        let pre_regen = injury_result.is_pre_regeneration();
        // DECLINED_MODIFICATION_REPORTED_ONCE (n391 a23d4af39, master 12-04; bb2025
        // StateMechanic.java:132 at u14head): a declined modification is handled specially only
        // before regeneration; afterwards only the cas part is reported like any other injury.
        let declined_handled = pre_regen || !game.server_revision
            .is_on(ffb_model::model::server_revision::sw::DECLINED_MODIFICATION_REPORTED_ONCE);
        // Java `playSound = false` only for a modified context not reported yet.
        let play_sound = !(ctx.modification == InjuryModification::NONE
            && ctx.modified_injury_context.is_some()
            && declined_handled
            && !injury_result.is_already_reported());

        // Determine which parts of the injury to skip in the report.
        let mut skip = if pre_regen { SkipInjuryParts::Cas } else { SkipInjuryParts::EverythingButCas };

        if ctx.modification != InjuryModification::NONE {
            // injuryContext IS a ModifiedInjuryContext
            if ctx.modification == InjuryModification::INJURY {
                skip = if pre_regen { SkipInjuryParts::ArmourAndCas } else { SkipInjuryParts::EverythingButCas };
            }
        } else if injury_result.injury_context().modified_injury_context.is_some() && declined_handled {
            let mod_ctx_modification = injury_result.injury_context()
                .modified_injury_context.as_ref().unwrap().modification;
            if injury_result.is_already_reported() {
                skip = match mod_ctx_modification {
                    InjuryModification::ARMOUR => if pre_regen { SkipInjuryParts::ArmourAndCas } else { SkipInjuryParts::Armour },
                    InjuryModification::INJURY => SkipInjuryParts::ArmourAndInjury,
                    InjuryModification::NONE => skip,
                };
                injury_result.set_already_reported(false);
            } else {
                // playSound = false (client-only: no-op in headless)
                skip = match mod_ctx_modification {
                    InjuryModification::ARMOUR => SkipInjuryParts::Injury,
                    InjuryModification::INJURY => SkipInjuryParts::Cas,
                    InjuryModification::NONE => skip,
                };
            }
        }

        self.add_injury_report_with_sound(game, injury_result, skip, play_sound)
    }

    /// `add_injury_report`, then Java's `if (playSound) step.getResult().setSound(injuryContext
    /// .getSound())` when the report was added (bb2025 / mixed StateMechanic.reportInjury).
    fn add_injury_report_with_sound(&self, game: &mut Game, injury_result: &mut InjuryResult, skip: SkipInjuryParts, play_sound: bool) -> Option<GameEvent> {
        let reported_before = injury_result.is_already_reported();
        let event = self.add_injury_report(game, injury_result, skip);
        if !reported_before && play_sound {
            game.step_sound = injury_result.injury_context().sound;
        }
        event
    }

    /// The shared tail of `reportInjury`: the `alreadyReported` guard, the `ReportInjury`, and the
    /// coverage event. `skip` is the edition's `SkipInjuryParts` decision (bb2025's in the default
    /// `report_injury`, Java `mixed/StateMechanic.reportInjury`'s in the mixed override).
    fn add_injury_report(&self, game: &mut Game, injury_result: &mut InjuryResult, skip: SkipInjuryParts) -> Option<GameEvent> {
        if injury_result.is_already_reported() {
            return None;
        }

        // Java has TWO ReportInjury classes and BB2016 uses its own: `bb2016/ReportInjury`
        // stops at INJURY_MODIFIERS, while `mixed/ReportInjury` also writes SERIOUS_INJURY_OLD,
        // CASUALTY_MODIFIERS and SKIP_INJURY_PARTS. Every bb2016 injury was being serialised
        // through the mixed shape, so it carried three keys Java never writes -- one payload
        // diff on each of ~390,000 bb2016 injury reports.
        if game.rules == ffb_model::enums::Rules::Bb2016 {
            game.report_list.add_boxed(Box::new(build_report_injury_bb2016(
                injury_result.injury_context(),
                game.rules,
            )));
        } else {
            let report = build_report_injury(injury_result.injury_context(), skip, game.rules);
            game.report_list.add(report);
        }
        // Java: step.getResult().setSound() — client-only, no-op in headless
        injury_result.set_already_reported(true);

        // Coverage event mirroring the ReportInjury just added: armor-held injuries carry
        // armor_roll only (injury_roll None); broken armor carries both rolls plus the
        // KO/casualty outcome and serious-injury kind.
        let ctx = injury_result.injury_context();
        // A DEAD player carries no `serious_injury`: the casualty tier sets the state to PS_RIP
        // (`casualty_tier_bb2020`/`_bb2025`, roll >= 15) while `si_sub_type_*` returns None for
        // 15-16, so the kind is never filled in. Report it from the resulting state instead —
        // 8,700 coverage games showed 7,071 casualties and ZERO deaths, which no d16 table can
        // produce. Read-only: the context is left exactly as the engine built it.
        let serious_injury = ctx.serious_injury.or_else(|| {
            ctx.get_player_state()
                .filter(|s| s.base() == ffb_model::enums::PS_RIP)
                .map(|_| SeriousInjuryKind::Dead)
        });
        Some(GameEvent::Injury {
            player_id: ctx.defender_id.clone().unwrap_or_default(),
            armor_roll: ctx.armor_roll,
            injury_roll: ctx.injury_roll,
            serious_injury,
            was_ko: ctx.is_knocked_out(),
            was_cas: ctx.is_casualty(),
        })
    }

    /// Java: handlePumpUp(IStep, InjuryResult).
    /// Returns true if a pump-up re-roll was granted.
    /// Takes `&InjuryContext` (both `injury::InjuryResult` and `injury_result::InjuryResult` expose this via `.injury_context()`).
    fn handle_pump_up(&self, game: &mut Game, injury_context: &InjuryContext) -> bool;

    // ── Concrete helpers (shared, from base class) ────────────────────────────

    /// Java: `addApothecaries(IStep, boolean)`.
    /// Sets apothecaries from team, then adds wandering apothecaries and plague doctors
    /// from InducementSet (if any).
    ///
    /// Returns `GameEvent::Inducement` for each registered inducement (wandering apo, plague doctor).
    fn add_apothecaries(&self, game: &mut Game, home_team: bool) -> Vec<GameEvent> {
        let mut events = Vec::new();
        if home_team {
            let apo = game.team_home.apothecaries;
            game.turn_data_home.apothecaries = apo;
            let team_id = game.team_home.id.clone();
            let wandering = game.turn_data_home.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::APOTHECARY))
                .filter(|ind| ind.value > 0);
            if let Some(w) = wandering {
                game.turn_data_home.apothecaries += w.value;
                game.turn_data_home.wandering_apothecaries = w.value;
                game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                    team_id.clone(), w.type_id.clone(), w.value));
                // Java: pStep.getResult().addReport(new ReportInducement(team.getId(), entry.getKey(), ...))
                events.push(GameEvent::Inducement {
                    team_id: team_id.clone(),
                    inducement_type: w.type_id.clone(),
                    value: w.value,
                });
            }
            let plague = game.turn_data_home.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::APOTHECARY_JOURNEYMEN))
                .filter(|ind| ind.value > 0);
            if let Some(p) = plague {
                game.turn_data_home.plague_doctors = p.value;
                events.push(GameEvent::Inducement {
                    team_id,
                    inducement_type: p.type_id.clone(),
                    value: p.value,
                });
            }
        } else {
            let apo = game.team_away.apothecaries;
            game.turn_data_away.apothecaries = apo;
            let team_id = game.team_away.id.clone();
            let wandering = game.turn_data_away.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::APOTHECARY))
                .filter(|ind| ind.value > 0);
            if let Some(w) = wandering {
                game.turn_data_away.apothecaries += w.value;
                game.turn_data_away.wandering_apothecaries = w.value;
                game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                    team_id.clone(), w.type_id.clone(), w.value));
                events.push(GameEvent::Inducement {
                    team_id: team_id.clone(),
                    inducement_type: w.type_id.clone(),
                    value: w.value,
                });
            }
            let plague = game.turn_data_away.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::APOTHECARY_JOURNEYMEN))
                .filter(|ind| ind.value > 0);
            if let Some(p) = plague {
                game.turn_data_away.plague_doctors = p.value;
                events.push(GameEvent::Inducement {
                    team_id,
                    inducement_type: p.type_id.clone(),
                    value: p.value,
                });
            }
        }
        events
    }

    /// Java: `addReRolls(IStep, boolean)`.
    /// Sets rerolls from team, then adds extra training re-rolls from InducementSet (if any).
    ///
    /// Returns `GameEvent::Inducement` for each registered extra-training inducement.
    fn add_re_rolls(&self, game: &mut Game, home_team: bool) -> Vec<GameEvent> {
        let mut events = Vec::new();
        if home_team {
            let rr = game.team_home.rerolls;
            game.turn_data_home.rerolls = rr;
            let team_id = game.team_home.id.clone();
            let extra = game.turn_data_home.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::REROLL))
                .filter(|ind| ind.value > 0);
            if let Some(e) = extra {
                game.turn_data_home.rerolls += e.value;
                // Java: `addReport(new ReportInducement(team.getId(), type, extraTraining.getValue()))`.
                game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                    team_id.clone(), e.type_id.clone(), e.value));
                // Java: pStep.getResult().addReport(new ReportInducement(team.getId(), entry.getKey(), ...))
                events.push(GameEvent::Inducement {
                    team_id,
                    inducement_type: e.type_id.clone(),
                    value: e.value,
                });
            }
        } else {
            let rr = game.team_away.rerolls;
            game.turn_data_away.rerolls = rr;
            let team_id = game.team_away.id.clone();
            let extra = game.turn_data_away.inducement_set.get_inducements()
                .into_iter()
                .find(|ind| ind.has_usage(Usage::REROLL))
                .filter(|ind| ind.value > 0);
            if let Some(e) = extra {
                game.turn_data_away.rerolls += e.value;
                game.report_list.add(ffb_model::report::report_inducement::ReportInducement::new(
                    team_id.clone(), e.type_id.clone(), e.value));
                events.push(GameEvent::Inducement {
                    team_id,
                    inducement_type: e.type_id.clone(),
                    value: e.value,
                });
            }
        }
        events
    }

    /// Java: resetSpecialSkillAtEndOfDrive(Game).
    fn reset_special_skill_at_end_of_drive(&self, game: &mut Game) {
        use ffb_model::enums::SkillUsageType;
        let rules = game.rules;
        for p in game.team_home.players.iter_mut().chain(game.team_away.players.iter_mut()) {
            p.reset_used_skills_in(SkillUsageType::OncePerDrive, rules);
        }
    }

    // ── Shared utility ────────────────────────────────────────────────────────

    /// True if any player from `team` is on the playing field (not in the box)
    /// and has the `grantsTeamReRollWhenOnPitch` skill property.
    fn team_has_leader_on_field(&self, team: &Team, field_model: &FieldModel) -> bool {
        team.players.iter().any(|p| {
            field_model
                .player_coordinate(&p.id)
                .map(|c| !c.is_box_coordinate())
                .unwrap_or(false)
                && p.has_skill_property(NamedProperties::GRANTS_TEAM_RE_ROLL_WHEN_ON_PITCH)
        })
    }
}

/// Java `SeriousInjury.getName()` of the edition's enum — what `ReportInjury` serialises as
/// `seriousInjury` ("Seriously Hurt (MNG)", bb2016 "Smashed Collar Bone (-ST)", ...). The Rust
/// context stores the edition-neutral `SeriousInjuryKind`; this is the display half of each
/// edition's `serious_injury.rs`.
pub fn serious_injury_display_name(kind: ffb_model::enums::SeriousInjuryKind, _rules: ffb_model::enums::Rules) -> String {
    // Not in any edition's Java enum: keep the Rust name so the report diff shows it.
    kind.java_name().map(str::to_string).unwrap_or_else(|| format!("{kind:?}"))
}

/// The `SeriousInjuryKind` of a Java `SeriousInjury.getName()` (the inverse of
/// `serious_injury_display_name`, R5.4c).
pub fn serious_injury_from_display_name(name: &str) -> Option<ffb_model::enums::SeriousInjuryKind> {
    ffb_model::enums::SeriousInjuryKind::from_java_name(name)
}

/// Java `InjuryType.getName()` for a report whose injury type recorded no report name: Java's
/// names are the lower-camel class names ("block", "foul"), so derive that from the class name.
fn fallback_java_type_name(class_name: &str) -> String {
    let mut c = class_name.chars();
    match c.next() {
        Some(first) => first.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Java: ReportInjury.init(InjuryContext, SkipInjuryParts) — builds a ReportInjury from context.
///
/// Three report-layer fixes (H.50): `injuryType` is Java's `InjuryType.getName()` ("block", not
/// the class name "Block"); the modifier lists carry the modifier NAMES (Java serialises
/// `getName()`), not the `Debug` of the whole `Modifier` struct; and serious injuries carry the
/// edition's display name. None of these values is read back by the engine.
fn build_report_injury(ctx: &InjuryContext, skip: SkipInjuryParts, rules: ffb_model::enums::Rules) -> ReportInjury {
    let injury_type = ctx.java_type_name.clone()
        .unwrap_or_else(|| fallback_java_type_name(ctx.injury_type_name.as_deref().unwrap_or_default()));
    ReportInjury::new(
        ctx.attacker_id.clone(),
        ctx.defender_id.clone(),
        injury_type,
        ctx.armor_broken,
        ctx.armor_modifiers.iter().map(|m| m.name.to_string()).collect(),
        ctx.armor_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.injury_modifiers.iter().map(|m| m.name.to_string()).collect(),
        ctx.injury_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.casualty_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.serious_injury.map(|s| serious_injury_display_name(s, rules)),
        ctx.casualty_roll_decay.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.serious_injury_decay.map(|s| serious_injury_display_name(s, rules)),
        ctx.original_serious_injury.map(|s| serious_injury_display_name(s, rules)),
        ctx.injury,
        ctx.injury_decay,
        ctx.casualty_modifiers.iter().map(|m| m.name.to_string()).collect(),
        skip.to_string(),
    )
}

/// Java `bb2016/ReportInjury.init(InjuryContext)` -- the BB2016 twin of `build_report_injury`.
/// Same values, minus the three BB2020+ entries (`seriousInjuryOld`, `casualtyModifiers`,
/// `skipInjuryParts`), which the BB2016 class does not serialise.
fn build_report_injury_bb2016(
    ctx: &InjuryContext,
    rules: ffb_model::enums::Rules,
) -> ffb_model::report::bb2016::report_injury::ReportInjury {
    use ffb_model::report::bb2016::report_injury::ReportInjury as ReportInjuryBb2016;
    let injury_type = ctx.java_type_name.clone()
        .unwrap_or_else(|| fallback_java_type_name(ctx.injury_type_name.as_deref().unwrap_or_default()));
    ReportInjuryBb2016::new(
        ctx.defender_id.clone().unwrap_or_default(),
        injury_type,
        ctx.armor_broken,
        ctx.armor_modifiers.iter().map(|m| m.name.to_string()).collect(),
        ctx.armor_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.injury_modifiers.iter().map(|m| m.name.to_string()).collect(),
        ctx.injury_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.casualty_roll.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.serious_injury.map(|s| serious_injury_display_name(s, rules)),
        ctx.casualty_roll_decay.map(|r| r.to_vec()).unwrap_or_default(),
        ctx.serious_injury_decay.map(|s| serious_injury_display_name(s, rules)),
        ctx.injury,
        ctx.injury_decay,
        ctx.attacker_id.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{LeaderState, Rules, ApothecaryMode};
    use ffb_model::report::ReportId;
    use ffb_model::model::game::Game;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::types::RSV_HOME_X;

    struct TestMechanic;
    impl StateMechanic for TestMechanic {
        fn update_leader_re_rolls_for_team(&self, _g: &mut Game, _home: bool) -> Option<LeaderState> { None }
        fn start_half(&self, _g: &mut Game, _half: i32) -> Vec<GameEvent> { vec![] }
        fn handle_pump_up(&self, _g: &mut Game, _ctx: &InjuryContext) -> bool { false }
    }

    fn make_game() -> Game {
        Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        )
    }

    #[test]
    fn report_injury_emits_to_report_list() {
        let m = TestMechanic;
        let mut g = make_game();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("p1".into());
        ir.injury_context.injury_type_name = Some("REGULAR".into());
        m.report_injury(&mut g, &mut ir);
        assert!(ir.is_already_reported());
        assert!(g.report_list.has_report(ReportId::INJURY));
    }

    /// A dead player carries no `serious_injury`: the casualty tier sets PS_RIP while
    /// `si_sub_type_*` returns None for 15-16. 8,700 coverage games reported 7,071 casualties and
    /// ZERO deaths — impossible on a d16 table whose 15-16 is Dead. Report it from the state.
    #[test]
    fn report_injury_reports_a_rip_player_as_dead() {
        use ffb_model::enums::{PlayerState, PS_RIP};
        let m = TestMechanic;
        let mut g = make_game();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("p1".into());
        ir.injury_context.injury_type_name = Some("REGULAR".into());
        ir.injury_context.injury = Some(PlayerState::new(PS_RIP));
        ir.injury_context.serious_injury = None;
        let ev = m.report_injury(&mut g, &mut ir).expect("an injury event");
        assert!(matches!(ev, GameEvent::Injury { serious_injury: Some(SeriousInjuryKind::Dead), .. }));
        // Read-only: the engine's own context must be left exactly as it was.
        assert_eq!(ir.injury_context.serious_injury, None);
    }

    /// ...but a kind the engine DID set is never overwritten.
    #[test]
    fn report_injury_keeps_an_existing_serious_injury_kind() {
        use ffb_model::enums::{PlayerState, PS_SERIOUS_INJURY};
        let m = TestMechanic;
        let mut g = make_game();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("p1".into());
        ir.injury_context.injury_type_name = Some("REGULAR".into());
        ir.injury_context.injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        ir.injury_context.serious_injury = Some(SeriousInjuryKind::HeadInjuryAv);
        let ev = m.report_injury(&mut g, &mut ir).expect("an injury event");
        assert!(matches!(ev, GameEvent::Injury { serious_injury: Some(SeriousInjuryKind::HeadInjuryAv), .. }));
    }

    /// Java StateMechanic.reportInjury: `if (playSound) step.getResult().setSound(injuryContext
    /// .getSound())` with the report; a second call (already reported) leaves it alone.
    #[test]
    fn report_injury_sets_the_steps_sound() {
        let m = TestMechanic;
        let mut g = make_game();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context.defender_id = Some("p1".into());
        ir.injury_context.sound = Some(ffb_model::model::SoundId::KO);
        m.report_injury(&mut g, &mut ir);
        assert_eq!(g.step_sound, Some(ffb_model::model::SoundId::KO));
        g.step_sound = None;
        m.report_injury(&mut g, &mut ir);
        assert_eq!(g.step_sound, None);
    }

    /// n391 (a23d4af39): after regeneration a declined ARMOUR modification reports only the cas
    /// part from DECLINED_MODIFICATION_REPORTED_ONCE on (bb2025 StateMechanic.java:132 at u14head;
    /// the call order of upstream StateMechanicReportInjuryTest); 3.2.0 reports the injury again.
    #[test]
    fn a_declined_modification_reports_only_cas_after_regeneration_from_the_switch_on() {
        use crate::injury::InjuryContext;
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, last) in [("base", "INJURY"), ("1121", "INJURY"), ("head", "EVERYTHING_BUT_CAS")] {
            let m = TestMechanic;
            let mut g = make_game();
            g.server_revision = ServerRevision::at(rev).unwrap();
            let mut ir = InjuryResult::new(ApothecaryMode::Defender);
            ir.injury_context.defender_id = Some("p1".into());
            let mut modified = InjuryContext::new(ApothecaryMode::Defender);
            modified.modification = InjuryModification::ARMOUR;
            ir.injury_context.modified_injury_context = Some(Box::new(modified));
            m.report_injury(&mut g, &mut ir);
            m.report_injury(&mut g, &mut ir);
            ir.set_already_reported(false);
            ir.passed_regeneration();
            m.report_injury(&mut g, &mut ir);
            let json = g.report_list.to_json_value();
            let skips: Vec<String> = json["reports"].as_array().unwrap().iter()
                .map(|r| r["skipInjuryParts"].as_str().unwrap_or("").to_string()).collect();
            assert_eq!(skips.len(), 3, "{rev} {skips:?}");
            assert_eq!(skips[2], last, "{rev} {skips:?}");
        }
    }

    #[test]
    fn report_injury_skips_second_call_when_already_reported() {
        let m = TestMechanic;
        let mut g = make_game();
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        m.report_injury(&mut g, &mut ir);
        assert_eq!(g.report_list.size(), 1);
        // second call must be a no-op
        m.report_injury(&mut g, &mut ir);
        assert_eq!(g.report_list.size(), 1);
    }

    #[test]
    fn reset_special_skill_does_not_panic() {
        let m = TestMechanic;
        let mut g = make_game();
        m.reset_special_skill_at_end_of_drive(&mut g);
    }

    #[test]
    fn add_apothecaries_sets_from_team() {
        let m = TestMechanic;
        let mut g = make_game();
        g.team_home.apothecaries = 2;
        m.add_apothecaries(&mut g, true);
        assert_eq!(g.turn_data_home.apothecaries, 2);
    }

    #[test]
    fn add_apothecaries_away_team() {
        let m = TestMechanic;
        let mut g = make_game();
        g.team_away.apothecaries = 1;
        m.add_apothecaries(&mut g, false);
        assert_eq!(g.turn_data_away.apothecaries, 1);
    }

    #[test]
    fn add_re_rolls_sets_from_team() {
        let m = TestMechanic;
        let mut g = make_game();
        g.team_home.rerolls = 3;
        m.add_re_rolls(&mut g, true);
        assert_eq!(g.turn_data_home.rerolls, 3);
    }

    #[test]
    fn add_apothecaries_adds_wandering_from_inducement_set() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.team_home.apothecaries = 1;
        // Add a wandering apothecary inducement
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("wanderingApothecary", 1, vec![Usage::APOTHECARY])
        );
        m.add_apothecaries(&mut g, true);
        assert_eq!(g.turn_data_home.apothecaries, 2);
        assert_eq!(g.turn_data_home.wandering_apothecaries, 1);
    }

    #[test]
    fn add_apothecaries_adds_plague_doctors() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("plagueDoctor", 2, vec![Usage::APOTHECARY_JOURNEYMEN])
        );
        m.add_apothecaries(&mut g, true);
        assert_eq!(g.turn_data_home.plague_doctors, 2);
    }

    #[test]
    fn add_re_rolls_adds_extra_training() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.team_home.rerolls = 2;
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("extraTraining", 1, vec![Usage::REROLL])
        );
        m.add_re_rolls(&mut g, true);
        assert_eq!(g.turn_data_home.rerolls, 3);
    }

    #[test]
    fn add_re_rolls_away_with_extra_training() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.team_away.rerolls = 1;
        g.turn_data_away.inducement_set.add_inducement(
            Inducement::new("extraTraining", 2, vec![Usage::REROLL])
        );
        m.add_re_rolls(&mut g, false);
        assert_eq!(g.turn_data_away.rerolls, 3);
    }

    #[test]
    fn team_has_leader_on_field_no_players() {
        let m = TestMechanic;
        let g = make_game();
        assert!(!m.team_has_leader_on_field(&g.team_home, &g.field_model));
    }

    #[test]
    fn team_has_leader_on_field_with_player_in_box() {
        let m = TestMechanic;
        let mut g = make_game();
        // Box coordinate → not on field
        g.field_model.set_player_coordinate("p1", FieldCoordinate::new(RSV_HOME_X, 1));
        assert!(!m.team_has_leader_on_field(&g.team_home, &g.field_model));
    }

    #[test]
    fn team_has_leader_on_field_no_leader_skill() {
        let m = TestMechanic;
        let mut g = make_game();
        // Player on pitch but no leader skill
        g.field_model.set_player_coordinate("p1", FieldCoordinate::new(8, 5));
        assert!(!m.team_has_leader_on_field(&g.team_home, &g.field_model));
    }

    // ── Event emission tests ──────────────────────────────────────────────────

    #[test]
    fn add_apothecaries_no_inducement_emits_no_events() {
        let m = TestMechanic;
        let mut g = make_game();
        let events = m.add_apothecaries(&mut g, true);
        assert!(events.is_empty());
    }

    #[test]
    fn add_apothecaries_wandering_emits_inducement_event() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("wanderingApothecary", 1, vec![Usage::APOTHECARY])
        );
        let events = m.add_apothecaries(&mut g, true);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], GameEvent::Inducement { inducement_type, value: 1, .. }
            if inducement_type == "wanderingApothecary"));
    }

    #[test]
    fn add_apothecaries_plague_doctor_emits_inducement_event() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("plagueDoctor", 2, vec![Usage::APOTHECARY_JOURNEYMEN])
        );
        let events = m.add_apothecaries(&mut g, true);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], GameEvent::Inducement { inducement_type, value: 2, .. }
            if inducement_type == "plagueDoctor"));
    }

    #[test]
    fn add_apothecaries_wandering_and_plague_emits_two_events() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("wanderingApothecary", 1, vec![Usage::APOTHECARY])
        );
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("plagueDoctor", 1, vec![Usage::APOTHECARY_JOURNEYMEN])
        );
        let events = m.add_apothecaries(&mut g, true);
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn add_apothecaries_away_team_event_carries_away_team_id() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_away.inducement_set.add_inducement(
            Inducement::new("wanderingApothecary", 1, vec![Usage::APOTHECARY])
        );
        let events = m.add_apothecaries(&mut g, false);
        assert_eq!(events.len(), 1);
        if let GameEvent::Inducement { team_id, .. } = &events[0] {
            assert_eq!(team_id, &g.team_away.id);
        } else {
            panic!("expected Inducement event");
        }
    }

    #[test]
    fn add_re_rolls_no_inducement_emits_no_events() {
        let m = TestMechanic;
        let mut g = make_game();
        let events = m.add_re_rolls(&mut g, true);
        assert!(events.is_empty());
    }

    #[test]
    fn add_re_rolls_extra_training_emits_inducement_event() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_home.inducement_set.add_inducement(
            Inducement::new("extraTraining", 1, vec![Usage::REROLL])
        );
        let events = m.add_re_rolls(&mut g, true);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], GameEvent::Inducement { inducement_type, value: 1, .. }
            if inducement_type == "extraTraining"));
    }

    #[test]
    fn add_re_rolls_away_team_event_carries_away_team_id() {
        use ffb_model::inducement::inducement::Inducement;
        let m = TestMechanic;
        let mut g = make_game();
        g.turn_data_away.inducement_set.add_inducement(
            Inducement::new("extraTraining", 2, vec![Usage::REROLL])
        );
        let events = m.add_re_rolls(&mut g, false);
        assert_eq!(events.len(), 1);
        if let GameEvent::Inducement { team_id, .. } = &events[0] {
            assert_eq!(team_id, &g.team_away.id);
        } else {
            panic!("expected Inducement event");
        }
    }
}
