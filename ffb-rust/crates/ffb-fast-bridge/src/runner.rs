//! The differential runner (F5.1, F5.3, F5.6): the existing engine plays a whole game; the fast
//! core enters at a decision, plays natively while every step it reaches is ported, and drops
//! out at an unported one. While it is in, its state is compared with the existing engine's at
//! every decision: position, step stack with the ported kinds' payloads, dice counters.

use crate::convert::{diff, SlotMap};
use crate::harness::AgentKind;
#[cfg(test)]
use crate::harness::new_oracle_game;
#[cfg(test)]
use ffb_engine::game_engine::GameEngine;
use crate::stack_convert::{label_of_java, oracle_stack, OracleStack, OracleStep};
use crate::reports::ReportSide;
use crate::view::{prompt_name, EngineSide, Live, Miss, StackView, View};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::action::PlayerActionChoice;
use ffb_engine::step::GameState;
use ffb_fast::dice::SeededDice;
use ffb_fast::enums::{Label, StepId};
use ffb_fast::geom::Path;
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::rules::{self, act, Action, Bb25, Ctx};
use ffb_fast::stack::{Entry, Stack};
use ffb_fast::steps::FieldKind;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Rules = Bb25<SeededDice>;

/// What ran where (the coverage ledger).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Ledger {
    pub games: u64,
    pub decisions: u64,
    /// Decisions at which the fast core went in.
    pub entered: u64,
    /// Decisions the fast core answered and reached the next decision equal to the engine.
    pub native: u64,
    /// Why the fast core was out: the step kind (or reason) → times.
    pub out: BTreeMap<String, u64>,
    /// The first difference of each game that had one.
    pub differences: Vec<String>,
    /// Games that ended otherwise than by finishing or by a difference, by reason: the engine
    /// refused an action, the engine stood still, the decision limit.
    pub stops: BTreeMap<String, u64>,
    /// The commands the fast core played to its next decision, by `act` kind (each is then
    /// checked by the comparison at that decision).
    pub played: BTreeMap<u8, u64>,
}

/// `FFB_FAST_OUT_DETAIL`: what the position says about the players of a step that was handed
/// back (the skills its unported branches name), so the reasons tell the branches apart.
fn unported_facts(f: &Fast, step: ffb_fast::enums::StepId) -> String {
    use ffb_fast::board::NO_SLOT;
    use ffb_fast::enums::{SkillId, StepId};
    let pos = &f.ctx.pos;
    let skills = |slot: u8, ids: &[SkillId]| -> String {
        if slot == NO_SLOT {
            return "none".into();
        }
        let p = &pos.players[slot as usize];
        let held: Vec<String> = ids.iter().filter(|id| p.has_skill(**id)).map(|id| format!("{id:?}")).collect();
        use ffb_fast::props::prop;
        let mut plain = String::new();
        if !ffb_fast::injury::plain_defender(p) {
            plain.push_str(" not-plain:");
            for (name, pr) in [
                ("proneInjury", prop::PLACED_PRONE_CAUSES_INJURY_ROLL),
                ("firstBreak", prop::IGNORE_FIRST_ARMOUR_BREAK),
                ("stunToKo", prop::CONVERT_STUN_TO_K_O),
                ("ironHardSkin", prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS),
                ("chainsaw", prop::BLOCKS_LIKE_CHAINSAW),
                ("noArmourMods", prop::PREVENT_ARMOUR_MODIFICATIONS),
                ("noInjuryMods", prop::PREVENT_DAMAGING_INJURY_MODIFICATIONS),
            ] {
                if p.has_prop(pr) {
                    plain.push_str(name);
                }
            }
        }
        format!("[{}{plain}]", held.join(" "))
    };
    match step {
        StepId::PlaceBall | StepId::Jump => format!(
            ", payload {:?}, home playing {}, acting slot {}, stack {:?}",
            f.m.current().map(|e| e.p),
            pos.g.home_playing,
            pos.acting.slot,
            f.m.current().map(|e| e.step)
        ),
        StepId::SpecialEffect => {
            use ffb_fast::props::prop;
            let e = f.m.current().map(|e| e.p);
            let hit = e.map_or(NO_SLOT, |p| if p[1] == 0 { NO_SLOT } else { (p[1] - 1) as u8 });
            let bomber = pos.g.original_bombardier;
            format!(
                ", payload {:?}, hit {} niggling {}, bombardier spp {} other team {}",
                e,
                skills(hit, &[SkillId::ThickSkull, SkillId::Stunty]),
                if hit == NO_SLOT { 0 } else { pos.players[hit as usize].niggling },
                bomber != NO_SLOT && pos.players[bomber as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS),
                bomber != NO_SLOT && hit != NO_SLOT && ffb_fast::board::is_home_slot(bomber) != ffb_fast::board::is_home_slot(hit),
            )
        }
        StepId::Prayer => format!(", payload {:?}", f.m.current().map(|e| e.p)),
        StepId::TrapDoor => {
            use ffb_fast::props::prop;
            let e = f.m.current().map(|e| e.p);
            let p = e.map_or(NO_SLOT, |p| match p[1] & 0x7f {
                0 => NO_SLOT,
                v => (v - 1) as u8,
            });
            format!(
                ", payload {:?}, player {} single-die {} active team {} acting {} mascot {:?}",
                e,
                skills(p, &[SkillId::Pro, SkillId::Stunty, SkillId::ThickSkull]),
                p != NO_SLOT && ffb_fast::reroll::has_unused_skill_with(pos, p, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD),
                p != NO_SLOT && pos.is_active_team(p),
                pos.acting.slot,
                [pos.turn[0].inducements & ffb_fast::state::ind::MASCOT, pos.turn[1].inducements & ffb_fast::state::ind::MASCOT],
            )
        }
        StepId::BlockChoice | StepId::BlockDodge | StepId::BlockRoll => {
            use ffb_fast::props::prop;
            let (d, a) = (pos.g.defender, pos.acting.slot);
            let has = |s: u8, pr| s != NO_SLOT && pos.players[s as usize].has_prop(pr);
            format!(
                ", payload {:?}, attacker {} pushAny {} same team {}, defender {} unused watch out {} on ball {}, target skills {}",
                f.m.current().map(|e| e.p),
                skills(a, &[SkillId::Tackle, SkillId::StripBall, SkillId::Grab, SkillId::BallAndChain, SkillId::Juggernaut]),
                has(a, prop::CAN_PUSH_BACK_TO_ANY_SQUARE),
                a != NO_SLOT && d != NO_SLOT && ffb_fast::board::is_home_slot(a) == ffb_fast::board::is_home_slot(d),
                skills(d, &[SkillId::Dodge, SkillId::WatchOut, SkillId::RightStuff, SkillId::BallAndChain]),
                d != NO_SLOT && pos.has_unused_prop(d, prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK),
                d != NO_SLOT && pos.board.coord(d) == pos.g.ball,
                pos.target.is_some_and(|t| !t.used_skills.is_empty()),
            )
        }
        StepId::Stab => {
            let (d, a) = (pos.g.defender, pos.acting.slot);
            format!(
                ", payload {:?}, attacker {}, defender {}, alternate held {}",
                f.m.current().map(|e| e.p),
                skills(a, &[SkillId::ASneakyPair, SkillId::MasterAssassin, SkillId::ToxinConnoisseur, SkillId::ViolentInnovator]),
                skills(d, &[SkillId::DwarfenGrit]),
                pos.g.modified[0] != 0,
            )
        }
        StepId::Pushback => {
            let word = f.m.current().map_or(0, |e| e.p[ffb_fast::steps::pushback::STARTING_SQUARE]);
            let (d, a) = (pos.g.defender, pos.acting.slot);
            format!(
                ", square {} flags {}, attacker {}, defender {} state {:?} on pitch {}",
                (word != 0) as u8,
                if word == 0 { 0 } else { (word - 1) >> 12 },
                skills(a, &[SkillId::Grab, SkillId::EyeGouge, SkillId::Juggernaut]),
                skills(d, &[SkillId::StandFirm, SkillId::Sidestep, SkillId::SideStep, SkillId::DwarfenGrit]),
                if d == NO_SLOT { None } else { pos.board.state(d).map(|s| s.0 & 0xff) },
                d != NO_SLOT && pos.board.coord(d).is_on_pitch(),
            )
        }
        StepId::DropFallingPlayers | StepId::Followup | StepId::EndBlocking | StepId::FallDown => {
            let (d, a) = (pos.g.defender, pos.acting.slot);
            let ids = [
                SkillId::MightyBlow,
                SkillId::Claw,
                SkillId::DwarfenGrit,
                SkillId::Saboteur,
                SkillId::Fend,
                SkillId::Taunt,
                SkillId::Frenzy,
                SkillId::Juggernaut,
                SkillId::Horns,
                SkillId::Dauntless,
                SkillId::HitAndRun,
                SkillId::PileDriver,
                SkillId::ThickSkull,
                SkillId::Stunty,
            ];
            let state = |s: u8| if s == NO_SLOT { None } else { pos.board.state(s).map(|s| s.0 & 0xff) };
            format!(
                ", payload {:?}, attacker {} state {:?}, defender {} state {:?}, modification {}, drive end unheld {}",
                f.m.current().map(|e| e.p),
                skills(a, &ids),
                state(a),
                skills(d, &ids),
                state(d),
                a != NO_SLOT && ffb_fast::injury::has_modification_skill(&pos.players[a as usize]),
                pos.g.drive_end_unheld,
            )
        }
        StepId::SteadyFooting | StepId::HandleDropPlayerContext => {
            use ffb_fast::props::prop;
            let (d, a) = (pos.g.defender, pos.acting.slot);
            let ids = [SkillId::SteadyFooting, SkillId::BallAndChain, SkillId::Pro];
            let state = |s: u8| if s == NO_SLOT { None } else { pos.board.state(s).map(|s| s.0 & 0xff) };
            let avoid = |s: u8| s != NO_SLOT && pos.players[s as usize].has_prop(prop::CAN_AVOID_FALLING_DOWN);
            format!(
                ", payload {:?}, mode {:?}, attacker {} state {:?} avoid {}, defender {} state {:?} avoid {}, offer {:?}",
                f.m.current().map(|e| e.p),
                pos.g.turn_mode,
                skills(a, &ids),
                state(a),
                avoid(a),
                skills(d, &ids),
                state(d),
                avoid(d),
                ffb_fast::reroll::offer(pos, ffb_fast::reroll::action::NONE, false),
            )
        }
        StepId::Wrestle => {
            let (d, a) = (pos.g.defender, pos.acting.slot);
            format!(
                ", payload {:?}, attacker {} defender {}",
                f.m.current().map(|e| e.p),
                skills(a, &[SkillId::Wrestle, SkillId::BallAndChain, SkillId::Juggernaut]),
                skills(d, &[SkillId::Wrestle, SkillId::BallAndChain]),
            )
        }
        StepId::GettingEven => {
            use ffb_fast::props::prop;
            let Some(e) = f.m.current() else { return String::new() };
            let player = if e.p[0] <= 0 { NO_SLOT } else { (e.p[0] - 1) as u8 };
            let has = |pr| player != NO_SLOT && pos.players[player as usize].has_prop(pr);
            format!(
                ", payload {:?}, mode {:?}, player {} active team {} pro {} single-die {} mascot {} hated {}",
                e.p,
                pos.g.turn_mode,
                skills(player, &[SkillId::Pro, SkillId::Loner]),
                player != NO_SLOT && pos.is_active_team(player),
                has(prop::CAN_REROLL_ONCE_PER_TURN),
                player != NO_SLOT && ffb_fast::reroll::has_unused_skill_with(pos, player, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD),
                pos.turn[!pos.g.home_playing as usize].inducements & ffb_fast::state::ind::MASCOT != 0,
                if player == NO_SLOT { 0 } else { pos.g.overlay.hated(player) },
            )
        }
        StepId::AnimalSavagery => {
            let (d, a) = (pos.g.defender, pos.acting.slot);
            format!(
                ", payload {:?}, savage {}, defender {}, lash-out ends activation {}",
                f.m.current().map(|e| e.p),
                skills(a, &[SkillId::PrimalSavagery, SkillId::Claw, SkillId::MightyBlow]),
                skills(d, &[]),
                pos.g.options & ffb_fast::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION != 0,
            )
        }
        StepId::Apothecary => {
            use ffb_fast::props::prop;
            let Some(e) = f.m.current() else { return String::new() };
            let injury = ffb_fast::injury::Injury::of_words(e.p[1], e.p[2]);
            let any = |pr| pos.players.iter().any(|p| p.has_prop(pr));
            let team = injury.map(|i| &pos.turn[!ffb_fast::board::is_home_slot(i.defender) as usize]);
            format!(
                ", state {} phase {}, injury {:?}, apos {:?}, leaders {:?}/{:?} leader on a team {}, partner {}, regeneration {}, attacker {}",
                e.p[3],
                e.phase,
                injury.map(|i| (i.base & 0xff, i.kind, i.mode, i.request, i.attacker != NO_SLOT)),
                team.map(|t| (t.apothecaries, t.wandering_apothecaries, t.plague_doctors, t.inducements)),
                pos.turn[0].leader_state,
                pos.turn[1].leader_state,
                any(prop::GRANTS_TEAM_RE_ROLL_WHEN_ON_PITCH),
                any(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT),
                injury.is_some_and(|i| pos.players[i.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)),
                injury.map_or(String::new(), |i| skills(i.attacker, &[SkillId::PumpUpTheCrowd])),
            )
        }
        StepId::EndTurn => {
            use ffb_fast::props::prop;
            let g = &pos.g;
            let td = ffb_fast::steps::end_turn::check_touchdown(pos, false);
            let scorer = if td { pos.board.player_at(g.ball) } else { NO_SLOT };
            format!(
                ", mode {:?} half {} turns {}/{} td {} star {} weapons {} drive-unheld {} end-unheld {} overtime {} tie {} conditional {} wisdom {} miss-turn {} partner {}",
                g.turn_mode,
                g.half,
                pos.turn[0].turn_nr,
                pos.turn[1].turn_nr,
                td,
                td && pos.has_unused_prop(scorer, prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN),
                g.secret_weapon_used != [0; 2],
                g.drive_end_unheld,
                g.end_unheld,
                g.options & ffb_fast::state::opt::OVERTIME != 0,
                g.score[0] == g.score[1],
                (pos.turn[0].inducements | pos.turn[1].inducements) & ffb_fast::state::ind::CONDITIONAL_REROLL != 0,
                pos.players.iter().any(|p| p.wisdom_granted),
                (0..ffb_fast::board::SLOTS as u8).any(|s| pos.has_to_miss_turn(s)),
                pos.players.iter().any(|p| p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT)),
            )
        }
        StepId::ThrowARock => {
            // The players the rock may hit: the other team's, on the pitch, not prone or stunned.
            let home_team = f.m.current().is_some_and(|e| e.p[0] != 0);
            let first = if home_team { ffb_fast::board::TEAM_SLOTS } else { 0 };
            let targets: Vec<String> = (first..first + ffb_fast::board::TEAM_SLOTS)
                .map(|s| s as u8)
                .filter(|s| pos.board.coord(*s).is_on_pitch() && pos.board.state(*s).is_some_and(|st| !st.is_prone_or_stunned()))
                .filter(|s| !ffb_fast::injury::plain_defender(&pos.players[*s as usize]) || pos.players[*s as usize].has_skill(SkillId::DwarfenGrit))
                .map(|s| format!("{s} {}", skills(s, &[SkillId::DwarfenGrit, SkillId::ThickSkull, SkillId::Stunty])))
                .collect();
            format!(", payload {:?}, unplain targets [{}]", f.m.current().map(|e| e.p), targets.join("; "))
        }
        StepId::Tentacles => {
            use ffb_fast::props::prop;
            // The terms of the holder's re-roll offer, for every Tentacles player.
            let holders: Vec<String> = (0..ffb_fast::board::SLOTS as u8)
                .filter(|s| pos.players[*s as usize].has_skill(SkillId::Tentacles))
                .map(|s| {
                    format!(
                        "{s}: single-die {} pro {:?} team {:?}",
                        ffb_fast::reroll::has_unused_skill_with(pos, s, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD),
                        ffb_fast::reroll::pro_available(pos, s),
                        ffb_fast::reroll::team_offer_any(pos, s),
                    )
                })
                .collect();
            format!(
                ", payload {:?}, mode {:?}, acting {}, holders [{}], mascot {:?}",
                f.m.current().map(|e| e.p),
                pos.g.turn_mode,
                pos.acting.slot,
                holders.join("; "),
                [pos.turn[0].inducements & ffb_fast::state::ind::MASCOT, pos.turn[1].inducements & ffb_fast::state::ind::MASCOT],
            )
        }
        StepId::StandUp
        | StepId::Shadowing
        | StepId::FoulAppearance
        | StepId::MoveDodge
        | StepId::KickoffReturn
        | StepId::ApplyKickoffResult
        | StepId::Animosity
        | StepId::PassBlock
        | StepId::Intercept => {
            let a = pos.acting.slot;
            format!(
                ", payload {:?}, mode {:?}, acting {}",
                f.m.current().map(|e| e.p),
                pos.g.turn_mode,
                skills(
                    a,
                    &[
                        SkillId::Timmmber,
                        SkillId::Dodge,
                        SkillId::Stunty,
                        SkillId::BreakTackle,
                        SkillId::Titchy,
                        SkillId::Pro,
                        SkillId::Animosity,
                        SkillId::FoulAppearance,
                    ]
                ),
            )
        }
        StepId::CatchScatterThrowIn => {
            use ffb_fast::props::prop;
            let Some(e) = f.m.current() else { return String::new() };
            let c = e.p[ffb_fast::steps::catch_scatter_throw_in::CATCHER];
            let catcher = if c == 0 { NO_SLOT } else { (c - 1) as u8 };
            let any = |pr| pos.players.iter().any(|p| p.has_prop(pr));
            format!(
                ", mode {} payload {:?}, turn mode {:?}, catcher {} divers {} quick bite {}",
                ffb_fast::steps::catch_scatter_throw_in::MODE_NAMES[e.p[0].clamp(0, 20) as usize],
                e.p,
                pos.g.turn_mode,
                skills(catcher, &[SkillId::Catch, SkillId::DivingCatch, SkillId::MonstrousMouth, SkillId::ConsummateProfessional, SkillId::Pro]),
                any(prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES),
                any(prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH),
            )
        }
        StepId::Foul => {
            let Some(e) = f.m.current() else { return String::new() };
            let (d, a) = (pos.g.defender, pos.acting.slot);
            let ids = [SkillId::DirtyPlayer, SkillId::SneakyGit, SkillId::ASneakyPair, SkillId::Stunty, SkillId::ThickSkull];
            format!(
                ", payload {:?}, unheld {}, iron hard skin {}, fouler {} modification {}, defender {} niggling {}, same team {}",
                e.p,
                pos.g.foul_unheld,
                d != NO_SLOT && pos.players[d as usize].has_prop(ffb_fast::props::prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS),
                skills(a, &ids),
                a != NO_SLOT && ffb_fast::injury::has_modification_skill(&pos.players[a as usize]),
                skills(d, &ids),
                d != NO_SLOT && pos.players[d as usize].niggling > 0,
                a != NO_SLOT && d != NO_SLOT && ffb_fast::board::is_home_slot(a) == ffb_fast::board::is_home_slot(d),
            )
        }
        StepId::PickUp => {
            use ffb_fast::props::prop;
            let Some(e) = f.m.current() else { return String::new() };
            let a = pos.acting.slot;
            let has = |pr| a != NO_SLOT && pos.players[a as usize].has_prop(pr);
            format!(
                ", payload {:?}, turn mode {:?}, tz {}, prevent {}/{}, rerolls {}/{}, picker {}",
                e.p,
                pos.g.turn_mode,
                a != NO_SLOT && pos.board.state(a).is_some_and(|s| s.has_tacklezones()),
                has(prop::PREVENT_HOLD_BALL),
                has(prop::PREVENT_PICKUP),
                pos.turn[0].rerolls,
                pos.turn[1].rerolls,
                skills(a, &[SkillId::SureHands, SkillId::Pro, SkillId::ConsummateProfessional, SkillId::Loner, SkillId::BigHand]),
            )
        }
        StepId::InitSelecting | StepId::EndSelecting | StepId::EndMoving => {
            let Some(e) = f.m.current() else { return String::new() };
            let a = pos.acting.slot;
            format!(
                ", payload {:?} phase {}, turn mode {:?}, target selection {}, acting state {:?} skills {}, defender {}, used {:?}",
                e.p,
                e.phase,
                pos.g.turn_mode,
                pos.target.is_some(),
                if a == NO_SLOT { None } else { pos.board.state(a).map(|s| s.0) },
                skills(a, &[SkillId::Chainsaw, SkillId::Leap, SkillId::Frenzy, SkillId::BoneHead, SkillId::ReallyStupid, SkillId::TakeRoot]),
                pos.g.defender != NO_SLOT,
                pos.acting.used_skills,
            )
        }
        StepId::InitScatterPlayer => {
            use ffb_fast::props::prop;
            let Some(e) = f.m.current() else { return String::new() };
            let t = e.p[ffb_fast::steps::init_scatter_player::THROWN] & ffb_fast::steps::init_scatter_player::THROWN_MASK;
            let thrown = if t == 0 { NO_SLOT } else { (t - 1) as u8 };
            let thrower = pos.acting.slot;
            let has = |s: u8, pr| s != NO_SLOT && pos.players[s as usize].has_prop(pr);
            // The players an injury of the landing could fall on whose injury is not plain.
            let odd: Vec<String> = (0..ffb_fast::board::SLOTS as u8)
                .filter(|s| pos.board.coord(*s).is_on_pitch())
                .filter(|s| !ffb_fast::injury::plain_defender(&pos.players[*s as usize]) || pos.players[*s as usize].niggling > 0)
                .map(|s| format!("{s}{}n{}", skills(s, &[SkillId::DwarfenGrit, SkillId::IronHardSkin]), pos.players[s as usize].niggling))
                .collect();
            format!(
                ", payload {:?}, bullseye {} lethal {} violent {}, thrown {} niggling {}, odd on pitch {:?}",
                e.p,
                has(thrower, prop::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW),
                has(thrown, prop::GRANTS_SPP_WHEN_HITTING_OPPONENT_ON_TTM),
                has(thrower, prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS),
                skills(thrown, &[SkillId::Stunty, SkillId::DwarfenGrit]),
                if thrown == NO_SLOT { 0 } else { pos.players[thrown as usize].niggling },
                odd,
            )
        }
        StepId::ApothecaryMultiple => {
            use ffb_fast::props::prop;
            use ffb_fast::steps::multi_block::apothecary_multiple as am;
            let Some(e) = f.m.current() else { return String::new() };
            let results: Vec<String> = (0..am::MAX)
                .filter_map(|i| am::result(e, i))
                .map(|r| {
                    format!(
                        "d{} a{} kind {} base {} request {} regen {} cas {}",
                        r.defender,
                        r.attacker,
                        r.kind,
                        r.base,
                        r.request,
                        pos.players[r.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY),
                        r.is_casualty()
                    )
                })
                .collect();
            format!(
                ", acting {}, results {:?}, apos {:?} plague {:?}, getting even {}",
                e.p[am::RESULTS + 1] & am::ACTING != 0,
                results,
                [pos.turn[0].apothecaries, pos.turn[1].apothecaries],
                [pos.turn[0].plague_doctors, pos.turn[1].plague_doctors],
                pos.g.options & ffb_fast::state::opt::ENABLE_GETTING_EVEN != 0,
            )
        }
        _ => String::new(),
    }
}

/// An engine `InjuryResult` (its JSON object) as the fast core holds one: `Injury::words` and
/// the status and regeneration bits of `apothecary::STATE`. Refused: an injury type, state or
/// apothecary status the fast core does not make, a modified injury context, a Decay result.
///
/// Not read, because the fast core keeps no such thing and no rule it plays reads it: the
/// dice (`armorRoll`, `injuryRoll`, `casualtyRoll`, `casualtyRollDecay`), the modifier lists,
/// `seriousInjury` / `seriousInjuryOld` (the lasting injury of the casualty table),
/// `defenderPosition`, `sendToBox*`, `sound`, `alreadyReported`.
fn injury_words(v: &Value, map: &SlotMap) -> Result<[i16; 3], String> {
    injury_words_with(v, map, false)
}

/// [`injury_words`]; with `modified_hidden` the result's `modifiedInjuryContext` (the
/// alternate of an injury modification the coach declined) is not read: the steps that take
/// the result past `StepHandleDropPlayerContext` (StepApothecary) read it only for the
/// reports (`StateMechanic::report_injury`), which the fast core does not make.
fn injury_words_with(v: &Value, map: &SlotMap, modified_hidden: bool) -> Result<[i16; 3], String> {
    use ffb_fast::injury::{kind, Injury};
    use ffb_fast::steps::apothecary::{status, ST_PASSED};
    let o = v.as_object().ok_or("injuryResult is not an object")?;
    let bad = |key: &str| format!("Apothecary.injuryResult.{key}: {}", o.get(key).unwrap_or(&Value::Null));
    let text = |key: &str| o.get(key).and_then(Value::as_str);
    for key in ["modifiedInjuryContext", "injuryDecay", "seriousInjuryDecay"] {
        if modified_hidden && key == "modifiedInjuryContext" {
            continue;
        }
        if o.get(key).is_some_and(|v| !v.is_null()) {
            return Err(bad(key));
        }
    }
    let k = match text("injuryType") {
        Some("dropGfi") => kind::GFI,
        Some("dropDodge") => kind::DODGE,
        Some("block") => kind::BLOCK,
        // Held only with their own apothecary mode (the round trip below refuses another).
        Some("ttmLanding") => kind::TTM_LANDING,
        // The plain type has no attacker, the "for SPP" type has one (the fast core tells the
        // two apart by that alone).
        Some("ttmHitPlayer") if o.get("attackerId").is_none_or(Value::is_null) => kind::TTM_HIT_PLAYER,
        Some("ttmHitPlayerForSpp") if o.get("attackerId").is_some_and(Value::is_string) => kind::TTM_HIT_PLAYER,
        // The failed landing of a fumbled kick, mode THROWN_PLAYER (the round trip refuses
        // another).
        Some("ktmFumbleApoKoInjury") => kind::KTM_FUMBLE,
        // The eaten team-mate, mode THROWN_PLAYER, without an attacker.
        Some("eatPlayer") if o.get("attackerId").is_none_or(Value::is_null) => kind::EAT_PLAYER,
        Some("foul") => kind::FOUL,
        // The chainsaw foul, mode DEFENDER (the round trip refuses another).
        Some("foulWithChainsaw") => kind::FOUL_CHAINSAW,
        // The foul under Fouling Frenzy (with or without the chainsaw), mode DEFENDER, with the
        // fouler as the attacker (the round trip refuses another).
        Some("foulForSpp") => kind::FOUL_FOR_SPP,
        // The chainsaw (the "for SPP" type below): on the defender (mode DEFENDER), on the
        // blocker himself (mode ATTACKER, his own attacker) or on the fouler (mode ATTACKER, no
        // attacker); checked below.
        Some("chainsaw") => match text("apothecaryMode") {
            Some("attacker") if o.get("attackerId").is_none_or(Value::is_null) => kind::CHAINSAW_FOUL_KICKBACK,
            Some("attacker") => kind::CHAINSAW_KICKBACK,
            _ => kind::CHAINSAW,
        },
        // The chainsaw of an attacker with `grantsSppFromSpecialActionsCas` on the defender: the
        // fast core holds it as the plain chainsaw, told apart by that property alone (checked
        // below: mode DEFENDER, an attacker other than the defender).
        Some("chainsawForSpp") if text("apothecaryMode") == Some("defender") => kind::CHAINSAW,
        // The dodge fall next to an arm bar player (the result's attacker), mode ATTACKER.
        Some("dropDodgeForSpp") => kind::DODGE_FOR_SPP,
        // The push into the crowd, mode CROWD_PUSH (or THROWN_PLAYER for a thrown player who
        // left the pitch, plain type only: the round trip refuses another): the plain type has no attacker, the
        // "for SPP" type has one (the fast core tells the two apart by that alone).
        Some("crowdpush") if o.get("attackerId").is_none_or(Value::is_null) => kind::CROWD_PUSH,
        Some("crowdpushForSpp") if o.get("attackerId").is_some_and(Value::is_string) => kind::CROWD_PUSH,
        // The fall through a trap door, mode TRAP_DOOR (the round trip refuses another), told
        // apart as the crowd push is: the plain type has no attacker, the "for SPP" one has one.
        Some("trapdoorFall") if o.get("attackerId").is_none_or(Value::is_null) => kind::TRAP_DOOR_FALL,
        Some("trapdoorFallForSpp") if o.get("attackerId").is_some_and(Value::is_string) => kind::TRAP_DOOR_FALL,
        // The stab, mode DEFENDER, or CATCHER without an attacker (the spiked ball; the round
        // trip below refuses another).
        Some("stab") => kind::STAB,
        Some("stabForSpp") => kind::STAB_FOR_SPP,
        // The Quick Bite, mode QUICK_BITE (the round trip refuses another).
        Some("quickBite") => kind::QUICK_BITE,
        // The bite of a feeding player (`StepInitFeeding`), mode FEEDING (the round trip refuses
        // another).
        Some("bitten") => kind::BITTEN,
        // The vomit, mode DEFENDER or ATTACKER (checked below).
        Some("projectileVomit") => kind::PROJECTILE_VOMIT,
        // The fire, mode DEFENDER or ATTACKER (checked below). The "for SPP" type (an attacker
        // with `grantsSppFromSpecialActionsCas`, mode DEFENDER) rolls alike: the fast core holds
        // it as the plain fire, told apart by that property alone (m37 round 8).
        Some("breatheFire") => kind::BREATHE_FIRE,
        Some("breatheFireForSpp") if text("apothecaryMode") == Some("defender") => kind::BREATHE_FIRE,
        // The bomb without SPP (no attacker), mode SPECIAL_EFFECT (the round trip refuses
        // another).
        Some("bomb") if o.get("attackerId").is_none_or(Value::is_null) => kind::BOMB,
        // The bomb that gives its bombardier SPP, with the bombardier as the attacker, mode
        // SPECIAL_EFFECT (the round trip refuses another).
        Some("bombForSpp") if o.get("attackerId").is_some_and(Value::is_string) => kind::BOMB_FOR_SPP,
        // The jumper's fall, mode ATTACKER, without an attacker (the round trip refuses
        // another).
        Some("dropLeap") if o.get("attackerId").is_none_or(Value::is_null) => kind::DROP_JUMP,
        // The Ball and Chain player's own injury (`drop_player_rng`), without an attacker (the
        // round trip refuses the mode THROWN_PLAYER). The one with an attacker (Wrestle's
        // `drop_both`), mode DEFENDER (the round trip refuses another).
        Some("ballAndChain") if o.get("attackerId").is_none_or(Value::is_null) => kind::BALL_AND_CHAIN,
        Some("ballAndChain") => kind::BALL_AND_CHAIN_HIT,
        // The rock at a staller (`InjuryTypeThrowARockStalling`; the kick-off's
        // `InjuryTypeThrowARock` has the same name), without an attacker, mode HIT_PLAYER (the
        // round trip refuses another).
        Some("throwARock") if o.get("attackerId").is_none_or(Value::is_null) => kind::THROW_A_ROCK,
        // The block of a defender who was prone or stunned, mode DEFENDER (the round trip
        // refuses another). The "for SPP" types (a Ball and Chain with
        // `grantsSppFromSpecialActionsCas` on an opponent) roll alike: the fast core holds them as
        // the plain kinds, told apart by that property alone (m37 round 11).
        Some("blockProne") | Some("blockProneForSpp") => kind::BLOCK_PRONE,
        Some("blockStunned") | Some("blockStunnedForSpp") => kind::BLOCK_STUNNED,
        // The Saboteur's own knock-out and the sabotaged player's fall, mode DEFENDER or ATTACKER,
        // with the other player of the block as the attacker (the round trip refuses another).
        Some("saboteur") => kind::SABOTEUR,
        Some("sabotaged") => kind::SABOTAGED,
        // The keg (`StepThrowKeg::hit_player`), without an attacker, mode DEFENDER (the round
        // trip refuses another).
        Some("kegHit") if o.get("attackerId").is_none_or(Value::is_null) => kind::KEG_HIT,
        // The blast (`StepThenIStartedBlastin::hit_player`), without an attacker, mode DEFENDER
        // (the round trip refuses another).
        Some("startedBlastin") if o.get("attackerId").is_none_or(Value::is_null) => kind::BLASTIN,
        // The wizard's fireball, without an attacker, mode SPECIAL_EFFECT (the round trip
        // refuses another).
        Some("fireball") if o.get("attackerId").is_none_or(Value::is_null) => kind::FIREBALL,
        _ => return Err(bad("injuryType")),
    };
    let defender = text("defenderId").and_then(|id| map.slot(id)).ok_or_else(|| bad("defenderId"))?;
    let attacker = match o.get("attackerId") {
        None | Some(Value::Null) => ffb_fast::board::NO_SLOT,
        Some(id) => id.as_str().and_then(|id| map.slot(id)).ok_or_else(|| bad("attackerId"))?,
    };
    let base = match o.get("injury") {
        // A stab or vomit the armour held has no injury (`saved_by_armour`); no other result is
        // without one.
        None | Some(Value::Null) if kind::may_have_no_injury(k) => ffb_fast::pstate::UNKNOWN as i64,
        v => v.and_then(Value::as_i64).ok_or_else(|| bad("injury"))?,
    };
    if base != ffb_fast::pstate::UNKNOWN as i64
        && (!(ffb_fast::pstate::PRONE as i64..=ffb_fast::pstate::RESERVE as i64).contains(&base)
            || base == ffb_fast::pstate::BANNED as i64)
    {
        return Err(bad("injury"));
    }
    let mode = text("apothecaryMode")
        // The list is by discriminant + 1 (its first entry is "none").
        .and_then(|m| ffb_fast::steps::steady_footing::APOTHECARY_MODE_NAMES.iter().position(|n| *n == m))
        .and_then(|i| i.checked_sub(1))
        .ok_or_else(|| bad("apothecaryMode"))?;
    let (request, held) = match text("apothecaryStatus") {
        Some("noApothecary") => (false, status::FRESH),
        Some("doRequest") => (true, status::FRESH),
        Some("waitForApothecaryUse") => (true, status::WAIT_FOR_APOTHECARY_USE),
        Some("useApothecary") => (true, status::USE_APOTHECARY),
        Some("doNotUseApothecary") => (true, status::DO_NOT_USE_APOTHECARY),
        Some("resultChoice") => (true, status::RESULT_CHOICE),
        Some("waitForGettingEven") => (true, status::WAIT_FOR_GETTING_EVEN),
        Some("waitForIgorUse") => (true, status::WAIT_FOR_IGOR_USE),
        // The Bretonnian Pastries (12-26; `apothecary::status::USE_PASTRIES`).
        Some("waitForPastriesUse") => (true, status::WAIT_FOR_PASTRIES_USE),
        Some("usePastries") => (false, status::USE_PASTRIES),
        Some("doNotUsePastries") => (false, status::DO_NOT_USE_PASTRIES),
        _ => return Err(bad("apothecaryStatus")),
    };
    let injury = Injury {
        defender,
        mode: ffb_fast::enums::ApothecaryMode::from_u8(mode as u8),
        base: base as u32,
        armor_broken: o.get("armorBroken").and_then(Value::as_bool).ok_or_else(|| bad("armorBroken"))?,
        attacker,
        request,
        kind: k,
    };
    // The packing must hold the value (a state outside its table would not come back).
    if Injury::unpack(injury.pack()) != Some(injury) {
        return Err(bad("injury"));
    }
    // A stab the fast core makes: mode DEFENDER; a vomit: DEFENDER, or ATTACKER on the vomiter
    // as his own attacker; either with an injury exactly when the armour broke.
    if kind::may_have_no_injury(k) {
        let mode_held = match injury.mode {
            ffb_fast::enums::ApothecaryMode::Defender => true,
            // The spiked ball's stab (`injury::handle_spiked_ball`): no attacker.
            ffb_fast::enums::ApothecaryMode::Catcher => k == kind::STAB && injury.attacker == ffb_fast::board::NO_SLOT,
            ffb_fast::enums::ApothecaryMode::Attacker => match k {
                kind::PROJECTILE_VOMIT | kind::CHAINSAW_KICKBACK => injury.attacker == injury.defender,
                kind::CHAINSAW_FOUL_KICKBACK => injury.attacker == ffb_fast::board::NO_SLOT,
                _ => false,
            },
            _ => false,
        };
        // The chainsaw on the defender has an attacker other than him.
        if k == kind::CHAINSAW && (injury.attacker == ffb_fast::board::NO_SLOT || injury.attacker == injury.defender) {
            return Err(bad("attackerId"));
        }
        if !mode_held || (injury.base == ffb_fast::pstate::UNKNOWN) == injury.armor_broken {
            return Err(bad("injury"));
        }
    }
    // A fire the fast core makes: mode DEFENDER, or ATTACKER on the breather as his own
    // attacker.
    if k == kind::BREATHE_FIRE {
        let mode_held = match injury.mode {
            ffb_fast::enums::ApothecaryMode::Defender => true,
            ffb_fast::enums::ApothecaryMode::Attacker => injury.attacker == injury.defender,
            _ => false,
        };
        if !mode_held {
            return Err(bad("injury"));
        }
    }
    let passed = !o.get("preRegeneration").and_then(Value::as_bool).unwrap_or(true);
    let w = injury.words();
    Ok([w[0], w[1], held | if passed { ST_PASSED } else { 0 }])
}

/// The Referee step's `injuryResultDefender` (an engine `InjuryResult`) as the fast step holds
/// it (`referee::F_*`): the result of a foul the fast core makes (as [`injury_words`] takes
/// it, in the mode DEFENDER; its apothecary status is not read), of which the step reads whether the
/// armour broke and whether the armour dice and the injury dice are doubles. Refused: any
/// other result, and one without an armour roll.
fn foul_facts(v: &Value, map: &SlotMap) -> Result<i16, String> {
    use ffb_fast::injury::{kind, Injury};
    use ffb_fast::steps::referee::{F_ARMOUR_BROKEN, F_ARMOUR_DOUBLE, F_HELD, F_INJURY_DOUBLE};
    let bad = |what: &str| format!("Referee.injuryResultDefender.{what}: {v}");
    // The alternate of a declined Lone Fouler or Savage Mauling is not read by the referee.
    let w = injury_words_with(v, map, true)?;
    let injury = Injury::of_words(w[0], w[1]).ok_or_else(|| bad("injury"))?;
    if !matches!(injury.kind, kind::FOUL | kind::FOUL_CHAINSAW | kind::FOUL_FOR_SPP) || injury.mode != ffb_fast::enums::ApothecaryMode::Defender {
        return Err(bad("injuryType"));
    }
    let pair = |key: &str| -> Result<Option<bool>, String> {
        match v.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(a)) if a.len() == 2 && a.iter().all(|d| d.as_i64().is_some()) => Ok(Some(a[0] == a[1])),
            _ => Err(bad(key)),
        }
    };
    // No armour roll only for an armour broken without one (a Ball & Chain defender).
    let armour = pair("armorRoll")?;
    if armour.is_none() && !injury.armor_broken {
        return Err(bad("armorRoll"));
    }
    let injury_double = pair("injuryRoll")?;
    // An injury roll exactly when the armour broke.
    if injury_double.is_some() != injury.armor_broken {
        return Err(bad("injuryRoll"));
    }
    let mut facts = F_HELD;
    if injury.armor_broken {
        facts |= F_ARMOUR_BROKEN;
    }
    match armour {
        Some(true) => facts |= F_ARMOUR_DOUBLE,
        None => facts |= ffb_fast::steps::referee::F_NO_ARMOUR_ROLL,
        Some(false) => {}
    }
    if injury_double == Some(true) {
        facts |= F_INJURY_DOUBLE;
    }
    Ok(facts)
}

/// An engine `SteadyFootingContext` (its JSON object) as `Sfc::pack`. Held: a drop-player
/// context with no deferred command or with the one DROP_PLAYER, and an injury type of a fall.
/// Refused: any other deferred command, a bare injury result, and a drop-player context with
/// a label, a victim state key, `modifiedInjuryEndsTurn`, a player or mode that is not its
/// result's, or a result the apothecary step has already worked on.
fn steady_footing_context(v: &Value, map: &SlotMap) -> Result<i32, String> {
    use ffb_fast::injury::{fall, Sfc};
    let o = v.as_object().ok_or("steadyFootingContext is not an object")?;
    let bad = |what: &str| format!("SteadyFooting.steadyFootingContext.{what}: {v}");
    let commands = o.get("deferredCommands").and_then(Value::as_array).ok_or_else(|| bad("deferredCommands"))?;
    let deferred = match commands.as_slice() {
        [] => false,
        [one] if one.as_str() == Some("DROP_PLAYER") => true,
        _ => return Err(bad("deferredCommands")),
    };
    if o.get("injuryResult").is_some_and(|r| !r.is_null()) {
        return Err(bad("injuryResult"));
    }
    let Some(d) = o.get("dropPlayerContext").filter(|d| !d.is_null()) else {
        // The two contexts the fast core makes, as the engine's JSON writes them
        // (`step_json::injury_type`): `StepGoForIt::fail_gfi` names "InjuryTypeDropGFI", which
        // the name table writes as "dropGfi"; `StepMoveDodge::fail_dodge` names
        // "InjuryTypeDropDodge#noArmBar" (the constructor argument travels in the name), which
        // has no entry in the table and is written as it is. Every other name is a context the
        // fast core does not make: a dodge with an arm bar or a diving tackler, a jump, and
        // "dropDodge" (the engine's "InjuryTypeDropDodge", the fall with the arm bar modifiers,
        // which no BB2025 step gives a context).
        let t = match o.get("injuryType").and_then(Value::as_str) {
            Some("dropGfi") if !deferred => fall::GFI,
            Some("InjuryTypeDropDodge#noArmBar") if !deferred => fall::DODGE,
            // `fail_dodge` with one arm bar player: his id travels in the name.
            Some(name) if !deferred && name.starts_with("InjuryTypeDropDodgeForSpp#") => {
                let id = &name["InjuryTypeDropDodgeForSpp#".len()..];
                fall::dodge_for_spp(map.slot(id).ok_or_else(|| bad("injuryType"))?)
            }
            // `StepJump::handle_failure`: "InjuryTypeDropJump" (written "dropLeap"), or with the
            // game's defender as the diving tackler in the name.
            Some("dropLeap") if !deferred => fall::DROP_JUMP,
            Some(name) if !deferred && name.starts_with("InjuryTypeDropJump#dt:") => {
                let id = &name["InjuryTypeDropJump#dt:".len()..];
                fall::drop_jump(map.slot(id).ok_or_else(|| bad("injuryType"))?)
            }
            _ => return Err(bad("injuryType")),
        };
        return Ok(Sfc::Type(t).pack());
    };
    let d = d.as_object().ok_or_else(|| bad("dropPlayerContext"))?;
    // The alternate result goes to `Scalars::modified` (`modified_alternates`).
    let (context, _alternate) = drop_player_context(d, map, &bad)?;
    Ok(if deferred { Sfc::DropDeferred(context) } else { Sfc::Drop(context) }.pack())
}

/// An engine `DropPlayerContext` (its JSON object) as `DropCtx`, with the alternate result of
/// its result's modified injury context (`modified_context`). Refused: a context with a label
/// other than its result's, a victim state key, `modifiedInjuryEndsTurn`, a player or mode that
/// is not its result's, or a result the apothecary step has already worked on.
fn drop_player_context(
    d: &serde_json::Map<String, Value>,
    map: &SlotMap,
    bad: &dyn Fn(&str) -> String,
) -> Result<(ffb_fast::injury::DropCtx, Option<ffb_fast::injury::Injury>), String> {
    use ffb_fast::injury::{DropCtx, Injury};
    let flag = |key: &str| d.get(key).and_then(Value::as_bool).ok_or_else(|| bad(key));
    let set = |key: &str| d.get(key).is_some_and(|x| !x.is_null() && x.as_str() != Some("") && x.as_array().map_or(true, |a| !a.is_empty()));
    if set("stepParameterKey") || set("stepParameterKeys") {
        return Err(bad("dropPlayerContext"));
    }
    let result = d.get("injuryResult").ok_or_else(|| bad("injuryResult"))?;
    let alternate = modified_context(result, map)?;
    let w = injury_words_with(result, map, true)?;
    let injury = Injury::of_words(w[0], w[1]).ok_or_else(|| bad("injuryResult"))?;
    // The label: none, or the one the result's kind and mode name (`kind::context_label`).
    let label = match d.get("label").and_then(Value::as_str) {
        None | Some("") => None,
        Some(l) => Some(label_of_java(l)?),
    };
    if (set("label") && label.is_none()) || label != ffb_fast::injury::kind::context_label(injury.kind, injury.mode) {
        return Err(bad("label"));
    }
    // The context's result is as `handle_injury` left it.
    if w[2] != 0 {
        return Err(bad("injuryResult status"));
    }
    let player = d.get("playerId").and_then(Value::as_str).and_then(|id| map.slot(id));
    let mode = d.get("apothecaryMode").and_then(Value::as_str);
    if player != Some(injury.defender)
        || mode != Some(ffb_fast::steps::steady_footing::APOTHECARY_MODE_NAMES[injury.mode as usize + 1])
    {
        return Err(bad("playerId / apothecaryMode"));
    }
    let context = DropCtx {
        injury,
        end_turn: flag("endTurn")?,
        eligible_for_safe_pair_of_hands: flag("eligibleForSafePairOfHands")?,
        requires_armour_break: flag("requiresArmourBreak")?,
        already_dropped: flag("alreadyDropped")?,
        end_turn_without_knockdown: flag("endTurnWithoutKnockdown")?,
    };
    // `modifiedInjuryEndsTurn` is not held: the fast core reads it back from the context
    // (`handle_drop_player_context::modified_injury_ends_turn`); anything else is refused.
    let derived = alternate.is_some_and(|alt| ffb_fast::steps::handle_drop_player_context::modified_injury_ends_turn(&context, &alt));
    if flag("modifiedInjuryEndsTurn")? != derived {
        return Err(bad("modifiedInjuryEndsTurn"));
    }
    Ok((context, alternate))
}

/// The alternate result of an engine `InjuryResult`'s `modifiedInjuryContext` (an
/// `InjuryContext` object, as [`injury_words`] reads one), as `Injury` holds it: the block
/// injury the fast core makes with an alternate (`injury::handle_block_modified`), whose
/// alternate has the result's defender, mode, attacker and kind and the status `handle_injury`
/// left (`None` without one). Anything else is refused.
fn modified_context(result: &Value, map: &SlotMap) -> Result<Option<ffb_fast::injury::Injury>, String> {
    use ffb_fast::injury::{kind, Injury};
    let Some(m) = result.get("modifiedInjuryContext").filter(|m| !m.is_null()) else { return Ok(None) };
    let bad = || format!("injuryResult.modifiedInjuryContext: {m}");
    let w = injury_words_with(result, map, true)?;
    let original = Injury::of_words(w[0], w[1]).ok_or_else(bad)?;
    // (A context in the alternate is refused by `injury_words`.)
    let a = injury_words(m, map).map_err(|e| format!("injuryResult.modifiedInjuryContext: {e}"))?;
    let alternate = Injury::of_words(a[0], a[1]).ok_or_else(bad)?;
    if a[2] != 0
        || !matches!(
            original.kind,
            kind::BLOCK | kind::FOUL | kind::FOUL_CHAINSAW | kind::FOUL_FOR_SPP | kind::STAB | kind::STAB_FOR_SPP | kind::CHAINSAW | kind::CHAINSAW_KICKBACK
        )
        || alternate.kind != original.kind
        || alternate.defender != original.defender
        || alternate.mode != original.mode
        || alternate.attacker != original.attacker
        || ffb_fast::injury::modified_index(alternate.mode).is_none()
    {
        return Err(bad());
    }
    Ok(Some(alternate))
}

/// The doubles the referee reads of an injury context (its JSON object): the armour dice
/// (`injury::FOUL_ARMOUR_DOUBLE`) and the injury dice (`injury::FOUL_INJURY_DOUBLE`) equal.
/// `None`: dice that are not two numbers.
fn foul_doubles(v: &Value) -> Option<i32> {
    let double = |key: &str| -> Option<bool> {
        match v.get(key) {
            None | Some(Value::Null) => Some(false),
            Some(d) => {
                let d = d.as_array().filter(|d| d.len() == 2)?;
                Some(d[0].as_i64()? == d[1].as_i64()?)
            }
        }
    };
    let mut doubles = 0;
    if double("armorRoll")? {
        doubles |= ffb_fast::injury::FOUL_ARMOUR_DOUBLE;
    }
    if double("injuryRoll")? {
        doubles |= ffb_fast::injury::FOUL_INJURY_DOUBLE;
    }
    Some(doubles)
}

/// `Scalars::modified` from the stack: the alternate results of the contexts the StepSteadyFooting
/// steps on it hold (`steadyFootingContext.dropPlayerContext.injuryResult.modifiedInjuryContext`),
/// by the index of their mode. Two of one mode are refused.
fn modified_alternates(os: &OracleStack, map: &SlotMap) -> Result<[i32; 2], String> {
    let mut out = [0i32; 2];
    for s in os.current.iter().chain(os.steps.iter()) {
        if s.entry.step != StepId::SteadyFooting {
            continue;
        }
        let Some(result) = s
            .json
            .get("steadyFootingContext")
            .and_then(|c| c.get("dropPlayerContext"))
            .and_then(|d| d.get("injuryResult"))
            .filter(|r| !r.is_null())
        else {
            continue;
        };
        let Some(alt) = modified_context(result, map)? else { continue };
        let i = ffb_fast::injury::modified_index(alt.mode).ok_or("a modified injury context of another mode")?;
        if out[i] != 0 {
            return Err("two modified injury contexts of one mode".into());
        }
        out[i] = alt.pack();
    }
    Ok(out)
}

/// The payload of a ported kind from the engine step's JSON. An unported kind keeps an empty
/// payload: the machine halts before it runs.
pub fn load_payload(s: &OracleStep, map: &SlotMap) -> Result<Entry, String> {
    let mut e = s.entry;
    let Some(def) = ffb_fast::steps::def(e.step) else { return Ok(e) };
    // The engine's InitFeeding holds `end_player_action` but does not write it to its JSON
    // (as in Java): the fast step keeps it in `Entry::phase`, which is not loaded here, and
    // `enter` refuses a stack with an InitFeeding.
    let obj = s.json.as_object().ok_or("step JSON is not an object")?;
    // The multiple block's steps whose JSON is not a list of fields (12-26).
    if let Some(r) = load_multi_block(&mut e, obj, map) {
        return r.map(|()| e);
    }
    // `null`, `false`, an empty list or string: the field is not set.
    let unset = |v: &Value| match v {
        Value::Null | Value::Bool(false) => true,
        Value::Array(a) => a.is_empty(),
        Value::String(t) => t.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(true) | Value::Number(_) => false,
    };
    for (key, v) in obj {
        // `stepResult` is the same for every step that waits on the stack.
        // What the engine step holds outside its JSON (m34) is loaded apart (`load_unsaved`).
        if key == "stepId" || key == "label" || key == "stepResult" || key == crate::stack_convert::UNSAVED || def.fields.iter().any(|f| f.json == key) {
            continue;
        }
        // A key the engine step writes and never reads.
        if e.step == StepId::MoveDodge && ffb_fast::steps::move_dodge::WRITTEN_ONLY.contains(&key.as_str()) {
            continue;
        }
        // Checked against the eligible players and the position (`kickoff_coordinates`).
        if matches!(e.step, StepId::ApplyKickoffResult | StepId::DwarfenWisdom) && key == "playersAtCoordinates" {
            continue;
        }
        // Loaded after the fields (`kickoff_selected`).
        if e.step == StepId::ApplyKickoffResult && key == "playerIdsSelected" {
            continue;
        }
        // Loaded after the fields into `Entry::phase` (`end_selecting_defender`).
        if e.step == StepId::EndSelecting && key == "blockDefenderId" {
            continue;
        }
        // A field the payload does not hold (listed in the step's `UNSET` or not known at all).
        if !unset(v) {
            return Err(format!("{:?}.{key} is set", e.step));
        }
    }
    for f in def.fields {
        let v = obj.get(f.json).unwrap_or(&Value::Null);
        let bad = || format!("{:?}.{}: {v}", e.step, f.json);
        if f.kind == FieldKind::PhaseWhenFalse {
            match v {
                Value::Bool(false) => e.phase |= f.phase,
                Value::Bool(true) | Value::Null => {}
                _ => return Err(bad()),
            }
            continue;
        }
        if !v.is_null() {
            e.phase |= f.phase;
        }
        if f.kind == FieldKind::Injury {
            if !v.is_null() {
                // (Only StepApothecary has a field of this kind.)
                let w = injury_words_with(v, map, true)?;
                e.p[f.at] = w[0];
                e.p[f.at + 1] = w[1];
                e.p[f.at + 2] |= w[2];
            }
            continue;
        }
        if f.kind == FieldKind::PlayerSet {
            if !v.is_null() {
                let mut bits = 0u32;
                let mut team = None;
                for id in v.as_array().ok_or_else(bad)? {
                    let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)?;
                    let home = ffb_fast::board::is_home_slot(s);
                    if team.is_some_and(|t| t != home) {
                        return Err(bad());
                    }
                    team = Some(home);
                    bits |= 1 << (s as usize % ffb_fast::board::TEAM_SLOTS);
                }
                e.p[f.at] = bits as u16 as i16;
                e.p[f.at + 1] = (bits >> 16) as u16 as i16;
            }
            continue;
        }
        if let FieldKind::TeamSet(argued) = f.kind {
            if !v.is_null() {
                use ffb_fast::steps::end_turn;
                let mut bits = [0u32; 2];
                for id in v.as_array().ok_or_else(bad)? {
                    let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)?;
                    bits[!ffb_fast::board::is_home_slot(s) as usize] |= 1 << (s as usize % ffb_fast::board::TEAM_SLOTS);
                }
                // A player in team slot 17 or up.
                if !end_turn::set_fits(bits) {
                    return Err(bad());
                }
                if argued {
                    end_turn::put_argued(&mut e, bits);
                } else {
                    end_turn::put_failed(&mut e, bits);
                }
            }
            continue;
        }
        if f.kind == FieldKind::KnockedSet {
            if !v.is_null() {
                use ffb_fast::steps::end_blocking;
                let mut bits = 0u64;
                for id in v.as_array().ok_or_else(bad)? {
                    let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)?;
                    bits |= 1u64.checked_shl(s as u32).ok_or_else(bad)?;
                }
                // More than seven players (`put_knocked_set` writes nothing then; a block knocks
                // down three at most).
                let mut held = e;
                if !end_blocking::put_knocked_set(&mut held, bits) {
                    return Err(bad());
                }
                e = held;
            }
            continue;
        }
        if f.kind == FieldKind::FoulFacts {
            if !v.is_null() {
                e.p[f.at] = foul_facts(v, map)?;
            }
            continue;
        }
        if let FieldKind::PlayerRun(words) = f.kind {
            if !v.is_null() {
                let ids = v.as_array().filter(|a| a.len() <= 2 * words as usize).ok_or_else(bad)?;
                for (i, id) in ids.iter().enumerate() {
                    let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16;
                    if s + 1 > 0x7f {
                        return Err(bad());
                    }
                    e.p[f.at + i / 2] |= (s + 1) << (1 + 7 * (i % 2));
                }
            }
            continue;
        }
        if f.kind == FieldKind::SquareSet {
            if !v.is_null() {
                let mut squares = Vec::new();
                for xy in v.as_array().ok_or_else(bad)? {
                    let xy = xy.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
                    if !(0..=25).contains(&x) || !(0..=14).contains(&y) {
                        return Err(bad());
                    }
                    squares.push(ffb_fast::geom::Coord::new(x as i8, y as i8));
                }
                let (corner, mask) = ffb_fast::steps::place_ball::square_words(&squares).ok_or_else(bad)?;
                e.p[f.at] = corner;
                e.p[f.at + 1] = mask;
            }
            continue;
        }
        if f.kind == FieldKind::SteadyFooting {
            if !v.is_null() {
                ffb_fast::steps::steady_footing::set_context(&mut e, steady_footing_context(v, map)?);
            }
            continue;
        }
        if f.kind == FieldKind::DropPlayerContext {
            if !v.is_null() {
                use ffb_fast::steps::handle_drop_player_context::{ALT_HIGH, ALT_LOW};
                let o = v.as_object().ok_or_else(bad)?;
                let b = |what: &str| format!("{:?}.{}.{what}: {v}", e.step, f.json);
                let (context, alternate) = drop_player_context(o, map, &b)?;
                // The step holds a context only while it asks (a modified injury context).
                let alternate = alternate.ok_or_else(|| b("modifiedInjuryContext"))?;
                let c = context.pack();
                let a = alternate.pack();
                e.p[f.at] = c as u16 as i16;
                e.p[f.at + 1] = (c >> 16) as i16;
                e.p[ALT_LOW] = a as u16 as i16;
                e.p[ALT_HIGH] = (a >> 16) as i16;
                // A foul's question keeps the doubles of both results for the referee.
                use ffb_fast::injury::kind;
                if matches!(context.injury.kind, kind::FOUL | kind::FOUL_CHAINSAW | kind::FOUL_FOR_SPP) {
                    let result = o.get("injuryResult").ok_or_else(|| b("injuryResult"))?;
                    let modified = result.get("modifiedInjuryContext").ok_or_else(|| b("modifiedInjuryContext"))?;
                    e.p[ALT_HIGH] = ffb_fast::steps::handle_drop_player_context::foul_doubles_word(
                        e.p[ALT_HIGH],
                        foul_doubles(modified).ok_or_else(|| b("modifiedInjuryContext dice"))?,
                        foul_doubles(result).ok_or_else(|| b("injuryResult dice"))?,
                    );
                }
            }
            continue;
        }
        let word = if f.kind == FieldKind::PlayerAnswer {
            match v {
                Value::Null => 0,
                // (m37 r14) A Pushback map of more than two players: its word is filled in when
                // the stack of pushes is known (`pushback_held`), from the whole map
                // (`pushback_raw`).
                Value::Object(m) if m.len() > 2 && e.step == StepId::Pushback => 0,
                _ => {
                    let m = v.as_object().filter(|m| m.len() <= 2).ok_or_else(bad)?;
                    let mut entries = [(0u8, false); 2];
                    for (i, (id, answer)) in m.iter().enumerate() {
                        entries[i] = (map.slot(id).ok_or_else(bad)?, answer.as_bool().ok_or_else(bad)?);
                    }
                    ffb_fast::steps::pushback::answer_map(&entries[..m.len()]).ok_or_else(bad)?
                }
            }
        } else if f.kind == FieldKind::NonEmpty {
            v.as_array().is_some_and(|a| !a.is_empty()) as i16
        } else if f.kind == FieldKind::Dice {
            let dice = match v {
                Value::Null => Vec::new(),
                _ => v.as_array().ok_or_else(bad)?.iter().map(|d| d.as_i64().map(|d| d as i32)).collect::<Option<Vec<_>>>().ok_or_else(bad)?,
            };
            if dice.len() > 5 || dice.iter().any(|d| !(1..=6).contains(d)) {
                return Err(bad());
            }
            ffb_fast::steps::pack_dice(&dice)
        } else if f.kind == FieldKind::PushbackSquare && !v.is_null() {
            let o = v.as_object().ok_or_else(bad)?;
            let xy = o.get("coordinate").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(bad)?;
            let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
            let c = ffb_fast::geom::Coord::new(x as i8, y as i8);
            if !(0..=25).contains(&x) || !(0..=14).contains(&y) || !c.is_on_pitch() {
                return Err(bad());
            }
            let name = o.get("direction").and_then(Value::as_str).ok_or_else(bad)?;
            let dir = ffb_fast::steps::pushback::DIR_NAMES.iter().position(|n| *n == name).ok_or_else(bad)?;
            let flag = |key: &str| o.get(key).and_then(Value::as_bool).ok_or_else(bad);
            let dir = ffb_fast::steps::pushback::DIRS[dir];
            ffb_fast::steps::pushback::square_word(c, dir, flag("homeChoice")?, flag("selected")?, flag("locked")?)
        } else if v.is_null() {
            f.absent
        } else {
            f.bias + match f.kind {
                FieldKind::NonEmpty
                | FieldKind::PlayerAnswer
                | FieldKind::PhaseWhenFalse
                | FieldKind::Dice
                | FieldKind::PushbackSquare
                | FieldKind::Injury
                | FieldKind::FoulFacts
                | FieldKind::SquareSet
                | FieldKind::PlayerRun(_)
                | FieldKind::PlayerSet
                | FieldKind::TeamSet(_)
                | FieldKind::KnockedSet
                | FieldKind::SteadyFooting
                | FieldKind::DropPlayerContext => 0,
                FieldKind::Skill => {
                    let name = v.as_str().ok_or_else(bad)?;
                    let s = ffb_model::factory::skill_factory::SkillFactory::for_name_in(ffb_model::enums::Rules::Bb2025, name)
                        .ok_or_else(bad)?;
                    ffb_fast::enums::SkillId::from_u8(s as u8) as i16
                }
                FieldKind::SkillList => {
                    let names = v.as_array().filter(|a| a.len() <= 1).ok_or_else(bad)?;
                    match names.first() {
                        None => f.absent - f.bias,
                        Some(name) => {
                            let s = ffb_model::factory::skill_factory::SkillFactory::for_name_in(
                                ffb_model::enums::Rules::Bb2025,
                                name.as_str().ok_or_else(bad)?,
                            )
                            .ok_or_else(bad)?;
                            ffb_fast::enums::SkillId::from_u8(s as u8) as i16
                        }
                    }
                }
                FieldKind::Bounds => {
                    let corner = |key: &str| -> Option<(i64, i64)> {
                        let xy = v.get(key)?.as_array().filter(|a| a.len() == 2)?;
                        Some((xy[0].as_i64()?, xy[1].as_i64()?))
                    };
                    match (corner("topLeft"), corner("bottomRight")) {
                        (Some((0, 0)), Some((12, 14))) => ffb_fast::steps::kickoff::BOUNDS_HALF_HOME as i16,
                        (Some((13, 0)), Some((25, 14))) => ffb_fast::steps::kickoff::BOUNDS_HALF_AWAY as i16,
                        _ => return Err(bad()),
                    }
                }
                FieldKind::FallType => {
                    use ffb_fast::injury::fall;
                    let t = match v.as_str().ok_or_else(bad)? {
                        "dropGfi" => fall::GFI,
                        "InjuryTypeDropDodge#noArmBar" => fall::DODGE,
                        name if name.starts_with("InjuryTypeDropDodgeForSpp#") => {
                            fall::dodge_for_spp(map.slot(&name["InjuryTypeDropDodgeForSpp#".len()..]).ok_or_else(bad)?)
                        }
                        "dropLeap" => fall::DROP_JUMP,
                        name if name.starts_with("InjuryTypeDropJump#dt:") => {
                            fall::drop_jump(map.slot(&name["InjuryTypeDropJump#dt:".len()..]).ok_or_else(bad)?)
                        }
                        // `StepMoveBallAndChain`'s crowd push.
                        "crowdpush" => fall::CROWD_PUSH,
                        _ => return Err(bad()),
                    };
                    t as i16
                }
                FieldKind::Bool => v.as_bool().ok_or_else(bad)? as i16,
                FieldKind::Int => i16::try_from(v.as_i64().ok_or_else(bad)?).map_err(|_| bad())?,
                FieldKind::State => i32::try_from(v.as_i64().ok_or_else(bad)?)
                    .ok()
                    .and_then(ffb_fast::pstate::PState::to_word)
                    .ok_or_else(bad)?,
                FieldKind::Label => match v.as_str().ok_or_else(bad)? {
                    "" => f.absent,
                    l => label_of_java(l)? as i16,
                },
                // "" for a player field whose being set is held in `Entry::phase` (`written`):
                // set, to nobody (EndPassing's ball snatcher after StepDropDivingTackler). Only a
                // word stored as slot + 1 can hold nobody (0); another refuses "".
                FieldKind::Player if f.phase != 0 && f.bias != 0 && v.as_str() == Some("") => -f.bias,
                FieldKind::Player => map.slot(v.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16,
                FieldKind::HomeTeam => map.home_team(v.as_str().ok_or_else(bad)?).ok_or_else(bad)?,
                FieldKind::Count => i16::try_from(v.as_array().ok_or_else(bad)?.len()).map_err(|_| bad())?,
                FieldKind::PlayerPair => {
                    let ids = v.as_array().filter(|a| a.len() <= 2).ok_or_else(bad)?;
                    let mut w = 0i16;
                    for (i, id) in ids.iter().enumerate() {
                        w |= (map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16 + 1) << (7 * i);
                    }
                    w
                }
                FieldKind::Coord => {
                    let xy = v.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
                    ffb_fast::geom::Coord::new(x as i8, y as i8).pack()
                }
                FieldKind::Square9 => {
                    let xy = v.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let (x, y) = (xy[0].as_i64().ok_or_else(bad)?, xy[1].as_i64().ok_or_else(bad)?);
                    if !(-1..=26).contains(&x) || !(-1..=15).contains(&y) {
                        return Err(bad());
                    }
                    ffb_fast::steps::sq9_word(ffb_fast::geom::Coord::new(x as i8, y as i8)).ok_or_else(bad)?
                }
                FieldKind::PlayerAction => {
                    ffb_model::enums::PlayerAction::for_name_loaded(v.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16
                }
                FieldKind::Keyword => map.keyword(v.as_str().ok_or_else(bad)?).ok_or_else(bad)? as i16,
                FieldKind::Thousands => {
                    let n = v.as_i64().ok_or_else(bad)?;
                    if n % 1000 != 0 {
                        return Err(bad());
                    }
                    i16::try_from(n / 1000).map_err(|_| bad())?
                }
                FieldKind::Names(names) => {
                    let name = v.as_str().ok_or_else(bad)?;
                    names.iter().position(|n| *n == name).ok_or_else(bad)? as i16
                }
                FieldKind::ScatterResult => {
                    let o = v.as_object().filter(|o| o.len() == 2).ok_or_else(bad)?;
                    let square = o.get("fieldCoordinate").filter(|c| !c.is_null()).ok_or_else(bad)?;
                    if obj.get("thrownPlayerCoordinate") != Some(square) {
                        return Err(bad());
                    }
                    1 | (o.get("outOfBounds").and_then(Value::as_bool).ok_or_else(bad)? as i16) << 1
                }
            }
        };
        if f.bits == 0 {
            e.p[f.at] = word;
        } else {
            // A packed field: `bits` wide, two's complement, OR-ed into the shared word.
            let mask = (1i32 << f.bits) - 1;
            let cut = word as i32 & mask;
            let signed = if cut >> (f.bits - 1) != 0 { cut - (mask + 1) } else { cut };
            if cut != word as i32 && signed != word as i32 {
                return Err(bad());
            }
            e.p[f.at] |= (cut << f.shift) as i16;
        }
    }
    if e.step == StepId::ApplyKickoffResult {
        e.p[ffb_fast::steps::kickoff::apply_kickoff_result::SELECTED] = kickoff_selected(obj, &e, map)?;
    }
    if e.step == StepId::EndSelecting {
        e.phase = end_selecting_defender(obj, map)?;
    }
    Ok(e)
}

/// `StepEndSelecting.blockDefenderId` as the fast step holds it: `Entry::phase`, slot + 1 (0 =
/// none; `end_selecting::set_param` with BLOCK_DEFENDER_ID). It is set while a step between
/// InitSelecting and EndSelecting waits after a block declared with its defender (the Animal
/// Savagery roll of a composite BLOCK declaration).
fn end_selecting_defender(obj: &serde_json::Map<String, Value>, map: &SlotMap) -> Result<u8, String> {
    match obj.get("blockDefenderId") {
        None | Some(Value::Null) => Ok(0),
        Some(Value::String(id)) if id.is_empty() => Ok(0),
        Some(v) => {
            let slot = v.as_str().and_then(|id| map.slot(id)).ok_or_else(|| format!("EndSelecting.blockDefenderId: {v}"))?;
            Ok(slot + 1)
        }
    }
}

/// The `stepParameterKeys` of a ConsumeParameter or a BlockRollMultiple: the eight block keys
/// (`multi_block::BLOCK_KEY_SET`), or none (0).
fn block_key_set(v: Option<&Value>, what: &str) -> Result<i32, String> {
    use ffb_fast::steps::consume_parameter::BLOCK_KEY_NAMES;
    let bad = || format!("{what}.stepParameterKeys: {v:?}");
    let names: Vec<&str> = match v {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => v.as_array().ok_or_else(bad)?.iter().map(Value::as_str).collect::<Option<_>>().ok_or_else(bad)?,
    };
    if names.is_empty() {
        return Ok(0);
    }
    let mut sorted = names.clone();
    sorted.sort_unstable();
    let mut want = BLOCK_KEY_NAMES.to_vec();
    want.sort_unstable();
    if sorted != want {
        return Err(bad());
    }
    Ok(ffb_fast::steps::multi_block::BLOCK_KEY_SET)
}

/// A list of player ids as a `multi_block` pair (at most two, distinct).
fn id_pair(v: Option<&Value>, map: &SlotMap, bad: &dyn Fn() -> String) -> Result<i16, String> {
    use ffb_fast::steps::multi_block::{pair_extend, pair_of};
    let mut w = 0i16;
    if let Some(v) = v.filter(|v| !v.is_null()) {
        for id in v.as_array().ok_or_else(bad)? {
            let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)?;
            w = pair_extend(w, pair_of(s, ffb_fast::board::NO_SLOT), false).ok_or_else(bad)?;
        }
    }
    Ok(w)
}

/// The payload of a multiple-block step whose JSON the field list does not describe;
/// `None` for another kind.
fn load_multi_block(e: &mut Entry, obj: &serde_json::Map<String, Value>, map: &SlotMap) -> Option<Result<(), String>> {
    use ffb_fast::steps::multi_block::*;
    let step = e.step;
    let only = |keys: &[&str]| -> Result<(), String> {
        for (k, v) in obj {
            if k == "stepId" || k == "label" || k == "stepResult" || k == crate::stack_convert::UNSAVED || keys.contains(&k.as_str()) {
                continue;
            }
            if !(v.is_null() || v == &Value::Bool(false) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(|o| o.is_empty())) {
                return Err(format!("{step:?}.{k} is set"));
            }
        }
        Ok(())
    };
    let state_word = |v: Option<&Value>, bad: &dyn Fn() -> String| -> Result<i16, String> {
        match v {
            None | Some(Value::Null) => Ok(0),
            Some(v) => i32::try_from(v.as_i64().ok_or_else(bad)?).ok().and_then(ffb_fast::pstate::PState::to_word).ok_or_else(bad),
        }
    };
    let r = match step {
        StepId::ConsumeParameter => (|| {
            only(&["stepParameterKeys"])?;
            e.p[ffb_fast::steps::consume_parameter::BLOCK_SET] = block_key_set(obj.get("stepParameterKeys"), "ConsumeParameter")? as i16;
            Ok(())
        })(),
        // The hook's state (`hook`): before the first run, or waiting in the re-roll dialog
        // (no target and no source chosen).
        StepId::FoulAppearanceMultiple | StepId::DauntlessMultiple => (|| {
            only(&["stepState"])?;
            let st = obj.get("stepState").and_then(Value::as_object).ok_or_else(|| format!("{step:?}.stepState"))?;
            let bad = |k: &str| format!("{step:?}.stepState.{k}: {:?}", st.get(k));
            for (k, v) in st {
                let ok = match k.as_str() {
                    "gotoLabelOnFailure" | "playerIds" | "firstRun" | "number" | "reRollAvailableFor" | "minimumRolls" => true,
                    _ => v.is_null() || v == &Value::Bool(false) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(|o| o.is_empty()),
                };
                if !ok {
                    return Err(bad(k));
                }
            }
            e.p[hook::TARGETS] = id_pair(st.get("playerIds"), map, &|| bad("playerIds"))?;
            e.p[hook::AGAINST] = id_pair(st.get("reRollAvailableFor"), map, &|| bad("reRollAvailableFor"))?;
            let first = st.get("firstRun").and_then(Value::as_bool).ok_or_else(|| bad("firstRun"))?;
            let number = st.get("number").and_then(Value::as_i64).filter(|n| (0..=2).contains(n)).ok_or_else(|| bad("number"))?;
            e.p[hook::STATE] = number as i16 | if first { 0 } else { hook::FIRST_DONE };
            if let Some(m) = st.get("minimumRolls").filter(|v| !v.is_null()) {
                let m = m.as_object().ok_or_else(|| bad("minimumRolls"))?;
                let mut rows: Vec<(u8, i32)> = Vec::new();
                for (id, n) in m {
                    let s = map.slot(id).ok_or_else(|| bad("minimumRolls"))?;
                    let n = n.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| bad("minimumRolls"))?;
                    rows.push((s, n));
                }
                rows.sort_unstable();
                for (s, n) in rows {
                    if !set_minimum(e, s, n) {
                        return Err(bad("minimumRolls"));
                    }
                }
            }
            let label = match st.get("gotoLabelOnFailure").and_then(Value::as_str) {
                None | Some("") => Label::None,
                Some(l) => label_of_java(l)?,
            };
            if step == StepId::FoulAppearanceMultiple {
                e.p[hook::LABEL] = label as i16;
            } else if label != Label::None {
                return Err(bad("gotoLabelOnFailure"));
            }
            Ok(())
        })(),
        StepId::MultipleBlockFork => (|| {
            only(&["selectedBlockTargets"])?;
            let bad = || format!("MultipleBlockFork.selectedBlockTargets: {:?}", obj.get("selectedBlockTargets"));
            let list = match obj.get("selectedBlockTargets") {
                None | Some(Value::Null) => &[][..],
                Some(v) => v.as_array().ok_or_else(bad)?.as_slice(),
            };
            let mut w = 0i16;
            for (i, t) in list.iter().enumerate() {
                let t = t.as_object().ok_or_else(bad)?;
                let s = map.slot(t.get("playerId").and_then(Value::as_str).ok_or_else(bad)?).ok_or_else(bad)?;
                let stab = match t.get("blockKind").and_then(Value::as_str) {
                    None | Some("BLOCK") => false,
                    Some("STAB") if i == 0 => true,
                    _ => return Err(bad()),
                };
                w = pair_extend(w, pair_of(s, ffb_fast::board::NO_SLOT) | if stab { STAB } else { 0 }, true).ok_or_else(bad)?;
                e.p[multiple_block_fork::STATE + i] = state_word(t.get("playerStateOld"), &bad)?;
            }
            e.p[multiple_block_fork::TARGETS] = w;
            Ok(())
        })(),
        StepId::BlockRollMultiple => (|| {
            use block_roll_multiple::*;
            only(&["stepState", "stepParameterKeys"])?;
            if block_key_set(obj.get("stepParameterKeys"), "BlockRollMultiple")? != 0 {
                e.phase |= PH_CONSUME;
            }
            let st = obj.get("stepState").and_then(Value::as_object).ok_or("BlockRollMultiple.stepState")?;
            let bad = |k: &str| format!("BlockRollMultiple.stepState.{k}: {:?}", st.get(k));
            for k in ["playerId", "reRollSource", "playerIdSingleUseReRoll"] {
                if st.get(k).is_some_and(|v| !v.is_null()) {
                    return Err(bad(k));
                }
            }
            let first = st.get("firstRun").and_then(Value::as_bool).ok_or_else(|| bad("firstRun"))?;
            let attacker = st.get("attackerSelects").and_then(Value::as_bool).ok_or_else(|| bad("attackerSelects"))?;
            let rolls = st.get("blockRolls").and_then(Value::as_array).filter(|r| r.len() <= 2).ok_or_else(|| bad("blockRolls"))?;
            for (r, roll) in rolls.iter().enumerate() {
                let o = roll.as_object().ok_or_else(|| bad("blockRolls"))?;
                let b = |k: &str| format!("BlockRollMultiple.blockRolls[{r}].{k}: {:?}", o.get(k));
                let s = map.slot(o.get("playerId").and_then(Value::as_str).ok_or_else(|| b("playerId"))?).ok_or_else(|| b("playerId"))?;
                let nr = o.get("nrOfDice").and_then(Value::as_i64).filter(|n| (0..=3).contains(n)).ok_or_else(|| b("nrOfDice"))?;
                let dice: Vec<i32> = match o.get("blockRoll") {
                    None | Some(Value::Null) => Vec::new(),
                    Some(v) => v.as_array().ok_or_else(|| b("blockRoll"))?.iter().map(|d| d.as_i64().filter(|d| (1..=6).contains(d)).map(|d| d as i32)).collect::<Option<_>>().ok_or_else(|| b("blockRoll"))?,
                };
                if dice.len() > 3 || (!dice.is_empty() && dice.len() as i64 != nr) {
                    return Err(b("blockRoll"));
                }
                let sel = o.get("selectedIndex").and_then(Value::as_i64).filter(|i| (-1..=2).contains(i)).ok_or_else(|| b("selectedIndex"))?;
                let pro = o.get("proIndex").and_then(Value::as_i64).filter(|i| (-1..=0).contains(i)).ok_or_else(|| b("proIndex"))?;
                let id = o.get("blockRollId").and_then(Value::as_i64).filter(|i| (0..=1).contains(i)).ok_or_else(|| b("blockRollId"))?;
                let flag = |k: &str| o.get(k).and_then(Value::as_bool).ok_or_else(|| b(k));
                if o.get("reRolledDice").is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty())) {
                    return Err(b("reRolledDice"));
                }
                let mut sources = 0i16;
                if let Some(m) = o.get("reRollActionToSourceMap").filter(|v| !v.is_null()) {
                    for (action, source) in m.as_object().ok_or_else(|| b("reRollActionToSourceMap"))? {
                        sources |= match (action.as_str(), source.as_str()) {
                            ("Single Die Per Activation", Some("Pro")) => src::PRO,
                            ("Single BothDown", Some("Brawler")) => src::BRAWLER,
                            ("Single Skull", Some("Hatred")) => src::HATRED,
                            ("Single Die", Some("Consummate Professional")) => src::CONSUMMATE,
                            ("Single Block Die", Some("Lord of Chaos")) => src::LORD_OF_CHAOS,
                            _ => return Err(b("reRollActionToSourceMap")),
                        };
                    }
                }
                if let Some(p) = o.get("reRollProperties").filter(|v| !v.is_null()) {
                    for name in p.as_array().ok_or_else(|| b("reRollProperties"))? {
                        match name.as_str() {
                            Some("TRR") => sources |= src::TRR,
                            _ => return Err(b("reRollProperties")),
                        }
                    }
                }
                e.p[OLD + r] = state_word(o.get("playerStateOld"), &|| b("playerStateOld"))?;
                e.p[TARGET + r] = (s as i16 + 1) | ffb_fast::steps::pack_dice(&dice) << 7;
                e.p[ROLL + r] = nr as i16
                    | if flag("isOwnChoice")? { OWN } else { 0 }
                    | ((sel + 1) as i16) << SEL_SHIFT
                    | if pro < 0 { PRO_NEG } else { 0 }
                    | if flag("successfulDauntless")? { DAUNTLESS } else { 0 }
                    | if flag("doubleTargetStrength")? { DOUBLE } else { 0 }
                    | sources
                    | if id == 1 { ID } else { 0 };
            }
            if !first {
                e.p[ROLL] |= FIRST_DONE;
            }
            if !attacker {
                e.p[ROLL + 1] |= DEFENDER_SELECTS;
            }
            Ok(())
        })(),
        StepId::ApothecaryMultiple => {
            let w = load_apothecary_multiple(e, obj, map, &only);
            match w {
                Ok(w) if w.cont_used() => Err("ApothecaryMultiple: more results than the entry holds (load_payload_cont)".into()),
                Ok(w) => {
                    *e = w.e;
                    Ok(())
                }
                Err(m) => Err(m),
            }
        }
        _ => return None,
    };
    Some(r)
}

/// (m37 r15) [`load_payload`] with the continuation entry of a step whose payload words do not
/// all fit its entry (ApothecaryMultiple's results past the third), flagged `F_CONT`.
pub fn load_payload_cont(s: &OracleStep, map: &SlotMap) -> Result<(Entry, Option<Entry>), String> {
    // (m37 r15) EndTurn's sets: the players in team slot 17 and up go to the continuation
    // entry (`end_turn::CONT_SETS`), the rest to the entry.
    if s.entry.step == StepId::EndTurn {
        let mut low = s.clone();
        let mut high = [[0u32; 2]; 2];
        for (key, k) in [("playerIdsArgued", 0), ("playerIdsFailedBribe", 1)] {
            if let Some(ids) = low.json.get_mut(key).and_then(Value::as_array_mut) {
                ids.retain(|id| match id.as_str().and_then(|i| map.slot(i)) {
                    Some(slot) if slot as usize % ffb_fast::board::TEAM_SLOTS >= ffb_fast::steps::end_turn::TEAM_BITS as usize => {
                        let t = !ffb_fast::board::is_home_slot(slot) as usize;
                        high[k][t] |= 1 << (slot as usize % ffb_fast::board::TEAM_SLOTS - ffb_fast::steps::end_turn::TEAM_BITS as usize);
                        false
                    }
                    _ => true,
                });
            }
        }
        return Ok((load_payload(&low, map)?, ffb_fast::steps::end_turn::sets_cont(high)));
    }
    // (m37 r16) TrapDoor before its player is resolved: the order of `entering_square_ids`
    // (the unsaved fields), so two players on the doors are ordered (`trap_door::order_cont`).
    if s.entry.step == StepId::TrapDoor {
        let e = load_payload(s, map)?;
        let mut cont = None;
        if e.p[ffb_fast::steps::trap_door::PLAYER] & ffb_fast::steps::trap_door::PLAYER_MASK == 0 {
            if let Some(ids) = unsaved_of(s).and_then(|u| u.get("enteringSquareIds")).and_then(Value::as_array) {
                let mut slots = Vec::with_capacity(ids.len());
                for id in ids {
                    slots.push(id.as_str().and_then(|i| map.slot(i)).ok_or("TrapDoor: enteringSquareIds")?);
                }
                cont = ffb_fast::steps::trap_door::order_cont(&slots);
            }
        }
        return Ok((e, cont));
    }
    if s.entry.step != StepId::ApothecaryMultiple {
        return Ok((load_payload(s, map)?, None));
    }
    let obj = s.json.as_object().ok_or("step JSON is not an object")?;
    let only = |keys: &[&str]| -> Result<(), String> {
        for (k, v) in obj {
            if k == "stepId" || k == "label" || k == "stepResult" || k == crate::stack_convert::UNSAVED || keys.contains(&k.as_str()) {
                continue;
            }
            // (As `load_multi_block`'s.)
            if !(v.is_null() || v == &Value::Bool(false) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(|o| o.is_empty())) {
                return Err(format!("ApothecaryMultiple.{k} is set"));
            }
        }
        Ok(())
    };
    let w = load_apothecary_multiple(&mut s.entry.clone(), obj, map, &only)?;
    let cont = w.cont_used().then(|| {
        let mut c = w.c;
        c.flags |= ffb_fast::stack::F_CONT;
        c
    });
    Ok((w.e, cont))
}

/// The ApothecaryMultiple entry (and its continuation) from the engine step's JSON.
fn load_apothecary_multiple(
    e: &mut Entry,
    obj: &serde_json::Map<String, Value>,
    map: &SlotMap,
    only: &dyn Fn(&[&str]) -> Result<(), String>,
) -> Result<ffb_fast::steps::multi_block::apothecary_multiple::W, String> {
    use ffb_fast::steps::multi_block::apothecary_multiple;
    let mut w = apothecary_multiple::W { e: *e, c: Entry::new(StepId::ApothecaryMultiple) };
    let r: Result<(), String> = (|| {
            use apothecary_multiple::*;
            let e = &mut w;
            // `regenerationFailedResults` is not null once the regeneration pass ran (it is then
            // empty: its results moved to `injuryResults`).
            let regen_done = obj.get("injuryResultsRegenerationFailed").is_some_and(|v| !v.is_null());
            // The keyword question of Getting Even: every result applied (`injuryResults`
            // empty), the keyword map set (under index -1; the getting-even list, written as
            // entries of the empty list, is empty). The JSON names no player: the entry loads
            // without results (the fast step's are not compared there), and an answer to it is
            // not ported. (The position question looks the same with or without the map.)
            let applied = obj.get("injuryResults").and_then(Value::as_array).is_some_and(Vec::is_empty);
            let keyword_map = obj.get("availableKeywordsMap").and_then(Value::as_object).is_some_and(|m| !m.is_empty());
            if regen_done && applied && keyword_map {
                only(&["injuryResults", "availableKeywordsMap"])?;
            } else {
                only(&["injuryResults"])?;
            }
            let bad = || format!("ApothecaryMultiple.injuryResults: {:?}", obj.get("injuryResults"));
            if regen_done {
                e.phase |= PH_REGEN_DONE;
            }
            if let Some(list) = obj.get("injuryResults").filter(|v| !v.is_null()) {
                let mut regenerated_seen = false;
                for (i, v) in list.as_array().ok_or_else(bad)?.iter().enumerate() {
                    // WAIT_FOR_APOTHECARY_CHOICE (no status of the single step) is read as
                    // DO_REQUEST and put back below.
                    let choice = v.get("apothecaryStatus").and_then(Value::as_str) == Some("waitForApothecaryChoice");
                    let w = if choice {
                        let mut v = v.clone();
                        v["apothecaryStatus"] = Value::from("doRequest");
                        injury_words_with(&v, map, true)?
                    } else {
                        injury_words_with(v, map, true)?
                    };
                    use ffb_fast::steps::apothecary::{status as single, ST_PASSED, ST_STATUS};
                    let injury = ffb_fast::injury::Injury::of_words(w[0], w[1]).ok_or_else(bad)?;
                    // (m37 r13) After the pass a result still before regeneration is a failed
                    // roll that a re-roll could be offered for (`apothecary_multiple::pre`); a
                    // regenerated one has passed.
                    let pre_regen = regen_done && w[2] & ST_PASSED == 0;
                    // A regenerated result (`regenerated_results`, written after the others):
                    // NO_APOTHECARY with the player a RESERVE; no other result is a RESERVE
                    // without an apothecary.
                    // (m37 r15, m37s_r15_scene) A crowd push whose injury roll stuns sends the
                    // player to the reserves too (`injury` 9, NO_APOTHECARY). The regeneration
                    // pass clears every result's `alreadyReported` and reports the others again
                    // before the step waits; a regenerated result is "not reported again"
                    // (engine :419-425), so it is the RESERVE result whose flag stays clear.
                    // (m37 r16, m37s_r16f_probe regen2) While the several-Regenerations question
                    // waits no result is reported yet, so the flag does not tell a crowd push's
                    // stun from a regenerated casualty: a regenerated result was a casualty (it
                    // has a casualty roll), a stun has none.
                    let reported = v.get("alreadyReported").and_then(Value::as_bool).unwrap_or(false);
                    // (m37 r18, m37s_r17g_debug_scenes regen2 92408) A Stunty player's 9 is Badly
                    // Hurt, a casualty without a casualty roll (`injury_of_total`): a crowd push
                    // (no modifier but Stunty) on 9 that regenerated is a regenerated result too;
                    // a stun is a total under 9 (Thick Skull only turns a knock-out into a stun).
                    let casualty = v.get("casualtyRoll").is_some_and(|c| !c.is_null());
                    let stunty_badly_hurt = v.get("injuryModifiers").and_then(Value::as_array).is_some_and(|m| m.len() == 1 && m[0].as_str() == Some("Stunty"))
                        && v.get("injuryRoll").and_then(Value::as_array).is_some_and(|d| d.iter().filter_map(Value::as_i64).sum::<i64>() == 9);
                    let regenerated = regen_done && !injury.request && injury.base == ffb_fast::pstate::RESERVE && !reported && (casualty || stunty_badly_hurt);
                    let st = match (w[2] & ST_STATUS, choice) {
                        // A step that has not started shares its result objects with the
                        // running step of the other team (`injuryResults` is one list of
                        // shared results until `retain` at the start): the running step's
                        // statuses show here on results of the running step's team, which
                        // this step drops when it starts (`read_view` drops them, so they
                        // are not compared). (m37 r15) And on its own team's results the
                        // statuses of a single Apothecary step that shares the result
                        // (`apothecary_multiple::status_of_single`), which the fast step
                        // follows.
                        (_, true) if !regen_done => status::WAIT_FOR_APOTHECARY_CHOICE,
                        (single, false) if !regen_done => apothecary_multiple::status_of_single(single, injury.request).ok_or_else(bad)?,
                        // (m37 r12) The pastries statuses (the single step holds USE_PASTRIES
                        // and DO_NOT_USE_PASTRIES as RESULT_CHOICE and DO_NOT_USE_APOTHECARY
                        // with the request bit clear; the multiple step's own are set).
                        (single::WAIT_FOR_PASTRIES_USE, false) if regen_done => status::WAIT_FOR_PASTRIES_USE,
                        (single::USE_PASTRIES, false) if regen_done && !injury.request => status::USE_PASTRIES,
                        (single::DO_NOT_USE_PASTRIES, false) if regen_done && !injury.request => status::DO_NOT_USE_PASTRIES,
                        (single::FRESH, true) if regen_done => status::WAIT_FOR_APOTHECARY_CHOICE,
                        (single::FRESH, false) if regenerated => status::REGENERATED,
                        (single::FRESH, false) => status::FRESH,
                        (single::WAIT_FOR_APOTHECARY_USE, false) if regen_done => status::WAIT_FOR_APOTHECARY_USE,
                        (single::USE_APOTHECARY, false) if regen_done => status::USE_APOTHECARY,
                        (single::DO_NOT_USE_APOTHECARY, false) if regen_done => status::DO_NOT_USE_APOTHECARY,
                        (single::RESULT_CHOICE, false) if regen_done => status::RESULT_CHOICE,
                        _ => return Err(bad()),
                    };
                    if regenerated_seen && st != status::REGENERATED {
                        return Err(bad());
                    }
                    regenerated_seen |= st == status::REGENERATED;
                    if (pre_regen && st == status::REGENERATED) || !add(e, injury) {
                        return Err(bad());
                    }
                    or_status(e, i, st);
                    set_pre(e, i, pre_regen);
                }
            }
            Ok(())
        })();
    r.map(|()| w)
}

/// `StepApplyKickoffResult.playerIdsSelected` as the fast step holds it (a bit per eligible
/// player); a player who is not eligible, or ranks 16th or later among them, refuses the step.
fn kickoff_selected(obj: &serde_json::Map<String, Value>, e: &Entry, map: &SlotMap) -> Result<i16, String> {
    use ffb_fast::steps::kickoff::apply_kickoff_result as k;
    let bad = || format!("ApplyKickoffResult.playerIdsSelected: {:?}", obj.get("playerIdsSelected"));
    let mut chosen = 0u32;
    let none = Vec::new();
    let ids = match obj.get("playerIdsSelected") {
        None | Some(Value::Null) => &none,
        Some(v) => v.as_array().ok_or_else(bad)?,
    };
    for id in ids {
        let s = map.slot(id.as_str().ok_or_else(bad)?).ok_or_else(bad)?;
        chosen |= 1 << (s as usize % ffb_fast::board::TEAM_SLOTS);
    }
    k::selected_word(k::eligible(e), chosen).ok_or_else(bad)
}

/// The `reroll::named` value of a re-roll source a command names (`UseNamedReRoll`,
/// `UseSkillReRoll`; the driver parks it on `Game::command_re_roll_source`), as bb2025
/// `use_reroll` reads it with EXPLICIT_TEAM_RE_ROLL_SOURCES on: a composed source
/// (`decompose`), else the skill whose Debug, class or display name it is (the skill branch of
/// `use_pro_or_skill_re_roll`), else no source. `None`: several skills carry the name (the
/// engine takes the first of the player's list), not held.
pub fn named_source(name: &str) -> Option<u16> {
    use ffb_fast::reroll::named;
    if let Some(v) = ffb_fast::reroll::composed_of(name) {
        return Some(v);
    }
    let mut found = None;
    for (engine, fast) in crate::enum_maps::SKILL_IDS {
        if format!("{engine:?}") == name
            || engine.class_name() == name
            || engine.category_and_name_for(ffb_model::enums::Rules::Bb2025).1 == name
        {
            if found.is_some() {
                return None;
            }
            found = Some(named::skill(fast));
        }
    }
    Some(found.unwrap_or(named::NO_SOURCE))
}

/// The fast core's action for an engine action; `None` while its kind is not ported.
/// An answer that names several players (`act::ARGUE_PLAYERS`, `act::BRIBE_PLAYERS`): the
/// players in the command's order in `Action::path`.
fn named_players(kind: u8, player_ids: &[String], map: &SlotMap) -> Option<Action> {
    let slots: Vec<u8> = player_ids.iter().map(|id| map.slot(id)).collect::<Option<_>>()?;
    Some(Action { path: ffb_fast::steps::pick_me_up::selection(&slots)?, ..Action::new(kind, 0, 0) })
}

pub fn action_of(a: &EngineAction, map: &SlotMap) -> Option<Action> {
    match a {
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Move as i16))
        }
        // A blitz declared with a folded defender is the same command as one without: the
        // engine step's blitz arm (no target selection: BLITZ_MOVE, dispatch BLITZ_SELECT)
        // returns before the fold is read, and the target is asked for by SelectBlitzTarget.
        // With a target selection the engine takes its general arm, which does read the
        // fold: there the fast step (`init_selecting::activate`) is unported, so the dropped
        // defender is never acted on.
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Blitz, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Blitz as i16))
        }
        // A gaze declared without its victim: the declaration and the deselect.
        // The keg: declared with its target (the declaration and CLIENT_THROW_KEG), or without
        // one (no declaration, the deselect).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::ThrowKeg, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::ThrowKeg as i16))
        }
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::ThrowKeg, block_defender_id: Some(target) } => {
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                ffb_fast::enums::PlayerAction::ThrowKeg as i16 | (map.slot(target)? as i16) << 8,
            ))
        }
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::HypnoticGaze, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Gaze as i16))
        }
        // A gaze declared with its victim (the declaration GAZE_MOVE and CLIENT_GAZE).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::HypnoticGaze, block_defender_id: Some(target) } => {
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                ffb_fast::enums::PlayerAction::Gaze as i16 | (map.slot(target)? as i16) << 8,
            ))
        }
        // A ball or team-mate throw declared without its target: the declaration alone.
        EngineAction::ActivatePlayer {
            player_id,
            player_action:
                choice @ (PlayerActionChoice::Pass
                | PlayerActionChoice::HailMaryPass
                | PlayerActionChoice::HandOff
                | PlayerActionChoice::ThrowTeamMate
                | PlayerActionChoice::KickTeamMate),
            block_defender_id: None,
        } => {
            let declared = match choice {
                PlayerActionChoice::Pass => ffb_fast::enums::PlayerAction::Pass,
                PlayerActionChoice::HailMaryPass => ffb_fast::enums::PlayerAction::HailMaryPass,
                PlayerActionChoice::HandOff => ffb_fast::enums::PlayerAction::HandOver,
                PlayerActionChoice::ThrowTeamMate => ffb_fast::enums::PlayerAction::ThrowTeamMate,
                _ => ffb_fast::enums::PlayerAction::KickTeamMate,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        // A bomb declared with the player whose square it is thrown at, or without one (the
        // declaration alone, given up at once).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::ThrowBomb, block_defender_id: Some(target) } => {
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                ffb_fast::enums::PlayerAction::ThrowBomb as i16 | (map.slot(target)? as i16) << 8,
            ))
        }
        // All You Can Eat declared with the player whose square the first bomb is thrown at (it
        // dispatches its delegate, THROW_BOMB).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::AllYouCanEat, block_defender_id: Some(target) } => {
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                ffb_fast::enums::PlayerAction::AllYouCanEat as i16 | (map.slot(target)? as i16) << 8,
            ))
        }
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::ThrowBomb, block_defender_id: None } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::ThrowBomb as i16))
        }
        // A team-mate throw or kick declared with the team-mate to throw.
        EngineAction::ActivatePlayer {
            player_id,
            player_action: choice @ (PlayerActionChoice::ThrowTeamMate | PlayerActionChoice::KickTeamMate),
            block_defender_id: Some(target),
        } => {
            let declared = match choice {
                PlayerActionChoice::ThrowTeamMate => ffb_fast::enums::PlayerAction::ThrowTeamMate,
                _ => ffb_fast::enums::PlayerAction::KickTeamMate,
            };
            Some(Action::new(act::ACTIVATE_WITH_TARGET, map.slot(player_id)? as i16, declared as i16 | (map.slot(target)? as i16) << 8))
        }
        // A pass, a Hail Mary pass or a hand-over declared with the receiver (the general arm:
        // the declaration, then the dispatch with the receiver's square).
        EngineAction::ActivatePlayer {
            player_id,
            player_action: choice @ (PlayerActionChoice::Pass | PlayerActionChoice::HailMaryPass | PlayerActionChoice::HandOff),
            block_defender_id: Some(target),
        } => {
            let declared = match choice {
                PlayerActionChoice::Pass => ffb_fast::enums::PlayerAction::Pass,
                PlayerActionChoice::HailMaryPass => ffb_fast::enums::PlayerAction::HailMaryPass,
                _ => ffb_fast::enums::PlayerAction::HandOver,
            };
            Some(Action::new(act::ACTIVATE_WITH_TARGET, map.slot(player_id)? as i16, declared as i16 | (map.slot(target)? as i16) << 8))
        }
        // The MOVE form of a pass or a hand-over. The receiver the agents fold into the
        // declaration is dropped: `StepInitSelecting` hands a folded target on only for the
        // dispatches its `execute_step` lists (PASS and HAND_OVER among them, not the MOVE
        // forms), and reads it nowhere else for these two declarations.
        // The declarations with their skill command. A folded defender is read by nothing for
        // IncorporealMove (the plain MOVE parks) and ShotToNothing (PASS_MOVE: `execute_step`
        // gives a target to PASS and HAND_OVER only); the fired form carries its receiver.
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::IncorporealMove, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE_SKILL_MOVE, map.slot(player_id)? as i16, act::SKILL_MOVE_INCORPOREAL))
        }
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::ShotToNothing, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE_SKILL_MOVE, map.slot(player_id)? as i16, act::SKILL_MOVE_SHOT_TO_NOTHING))
        }
        EngineAction::ActivatePlayer {
            player_id,
            player_action: PlayerActionChoice::ShotToNothingFired,
            block_defender_id: Some(target),
        } => Some(Action::new(
            act::ACTIVATE_SKILL_MOVE,
            map.slot(player_id)? as i16,
            act::SKILL_MOVE_SHOT_TO_NOTHING_FIRED | (map.slot(target)? as i16) << 8,
        )),
        EngineAction::ActivatePlayer {
            player_id,
            player_action: choice @ (PlayerActionChoice::PassMove | PlayerActionChoice::HandOffMove),
            block_defender_id: _,
        } => {
            let declared = match choice {
                PlayerActionChoice::PassMove => ffb_fast::enums::PlayerAction::PassMove,
                _ => ffb_fast::enums::PlayerAction::HandOverMove,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        // The fired MOVE form with its receiver: the MOVE form is declared, then the PASS or
        // HAND_OVER with the receiver (`act::FIRED`).
        EngineAction::ActivatePlayer {
            player_id,
            player_action: choice @ (PlayerActionChoice::PassMoveFired | PlayerActionChoice::HandOffMoveFired),
            block_defender_id: Some(target),
        } => {
            let declared = match choice {
                PlayerActionChoice::PassMoveFired => ffb_fast::enums::PlayerAction::Pass,
                _ => ffb_fast::enums::PlayerAction::HandOver,
            };
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                declared as i16 | (map.slot(target)? as i16) << 8 | act::FIRED,
            ))
        }
        // A punt: the declaration dispatches itself. A folded target is read by nothing
        // (`StepInitSelecting::execute_step` hands one on only for the dispatches it lists).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Punt, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::Punt as i16))
        }
        // Furious Outburst: the general arm, the declaration dispatches itself; a folded target
        // is read by nothing (the target is asked for by StepInitFuriousOutburst).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::FuriousOutburst, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::FuriousOutburst as i16))
        }
        // Secure the Ball: the general arm, the declaration dispatches itself; a folded target
        // is read by nothing (`execute_step` publishes no target for SECURE_THE_BALL).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::SecureTheBall, block_defender_id: _ } => {
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, ffb_fast::enums::PlayerAction::SecureTheBall as i16))
        }
        // STAND_UP, STAND_UP_BLITZ (the GUI's declarations for a prone player) and KICK_EM_BLITZ
        // (the GUI's Kick 'em blitz): the general arm. Each is its own dispatch (KICK_EM_BLITZ
        // forced, `forceDispatch`), and a folded target is read by nothing: `execute_step`
        // publishes a target for none of the three, and the blitz's folded channel is taken
        // for a BLITZ dispatch only.
        EngineAction::ActivatePlayer {
            player_id,
            player_action: choice @ (PlayerActionChoice::StandUp | PlayerActionChoice::StandUpBlitz | PlayerActionChoice::KickEmBlitz),
            block_defender_id: _,
        } => {
            let declared = match choice {
                PlayerActionChoice::StandUp => ffb_fast::enums::PlayerAction::StandUp,
                PlayerActionChoice::StandUpBlitz => ffb_fast::enums::PlayerAction::StandUpBlitz,
                _ => ffb_fast::enums::PlayerAction::KickEmBlitz,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        // Wisdom of the White Dwarf, Raiding Party and the Zoat's gaze: the MOVE declaration and
        // the skill's dispatch. The engine's arms return before a folded target is read.
        EngineAction::ActivatePlayer {
            player_id,
            player_action:
                choice @ (PlayerActionChoice::WisdomOfTheWhiteDwarf
                | PlayerActionChoice::RaidingParty
                | PlayerActionChoice::AutoGazeZoat
                | PlayerActionChoice::BlackInk
                | PlayerActionChoice::BalefulHex
                | PlayerActionChoice::CatchOfTheDay
                | PlayerActionChoice::LookIntoMyEyes
                | PlayerActionChoice::ThenIStartedBlastin
                | PlayerActionChoice::Treacherous
                | PlayerActionChoice::MultipleBlock),
            block_defender_id: _,
        } => {
            let declared = match choice {
                PlayerActionChoice::LookIntoMyEyes => ffb_fast::enums::PlayerAction::LookIntoMyEyes,
                PlayerActionChoice::MultipleBlock => ffb_fast::enums::PlayerAction::MultipleBlock,
                PlayerActionChoice::Treacherous => ffb_fast::enums::PlayerAction::Treacherous,
                PlayerActionChoice::WisdomOfTheWhiteDwarf => ffb_fast::enums::PlayerAction::WisdomOfTheWhiteDwarf,
                PlayerActionChoice::RaidingParty => ffb_fast::enums::PlayerAction::RaidingParty,
                PlayerActionChoice::BalefulHex => ffb_fast::enums::PlayerAction::BalefulHex,
                PlayerActionChoice::CatchOfTheDay => ffb_fast::enums::PlayerAction::CatchOfTheDay,
                PlayerActionChoice::ThenIStartedBlastin => ffb_fast::enums::PlayerAction::ThenIStartedBlastin,
                PlayerActionChoice::BlackInk => ffb_fast::enums::PlayerAction::BlackInk,
                _ => ffb_fast::enums::PlayerAction::AutoGazeZoat,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        // The skill Wisdom of the White Dwarf grants (the SkillIds of the two crates agree).
        EngineAction::SelectSkill { skill_id } => Some(Action::new(act::SELECT_SKILL, *skill_id as i16, 0)),
        // The Raiding Party square (real board coordinates).
        EngineAction::RaidingPartyTarget { coord } => {
            Some(Action::new(act::RAIDING_PARTY_TARGET, crate::convert::coord(*coord).ok()?.pack(), 0))
        }
        // The punt square, as the command carries it (`StepInitPunt` transforms it for the away
        // team), and the punt-to-crowd answer.
        EngineAction::Punt { coord } => Some(Action::new(act::PUNT, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::PuntToCrowd { punt_to_crowd } => Some(Action::new(act::PUNT_TO_CROWD, *punt_to_crowd as i16, 0)),
        // The Safe Pair of Hands square (real board coordinates).
        EngineAction::PlaceBallSquare { coord } => Some(Action::new(act::PLACE_BALL_SQUARE, crate::convert::coord(*coord).ok()?.pack(), 0)),
        // The Hit and Run square. (Without one the engine step waits again; not mapped.)
        EngineAction::HitAndRun { coord: Some(c) } => Some(Action::new(act::HIT_AND_RUN, crate::convert::coord(*c).ok()?.pack(), 0)),
        // The Trickster square and the pick-up answer of a defender put on the moving ball.
        EngineAction::TricksterMove { coord } => Some(Action::new(act::TRICKSTER_MOVE, crate::convert::coord(*coord).ok()?.pack(), 0)),
        // The Furious Outburst square (both moves).
        EngineAction::FuriousOutburstSquare { coord } => {
            Some(Action::new(act::FURIOUS_OUTBURST_SQUARE, crate::convert::coord(*coord).ok()?.pack(), 0))
        }
        EngineAction::PickUpChoice { pick_up } => Some(Action::new(act::PICK_UP_CHOICE, *pick_up as i16, 0)),
        // The swoop square, as the command carries it (`StepSwoop` transforms it for the away
        // team).
        EngineAction::Swoop { coord } => Some(Action::new(act::SWOOP, crate::convert::coord(*coord).ok()?.pack(), 0)),
        // The throw and the hand-over of a player that declared the MOVE form.
        EngineAction::Pass { coord } => Some(Action::new(act::PASS, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::HandOff { receiver_id } => Some(Action::new(act::HAND_OFF, map.slot(receiver_id)? as i16, 0)),
        // A stab, a vomit, a fire, a chainsaw or a chomp declared with its defender (the
        // declaration and CLIENT_BLOCK with the block kind).
        EngineAction::ActivatePlayer {
            player_id,
            player_action:
                choice @ (PlayerActionChoice::Stab
                | PlayerActionChoice::ProjectileVomit
                | PlayerActionChoice::BreatheFire
                | PlayerActionChoice::Chainsaw
                | PlayerActionChoice::Chomp
                | PlayerActionChoice::TheFlashingBlade
                | PlayerActionChoice::KickEmBlock
                | PlayerActionChoice::ViciousVines),
            block_defender_id: Some(target),
        } => {
            let declared = match choice {
                PlayerActionChoice::KickEmBlock => ffb_fast::enums::PlayerAction::KickEmBlock,
                PlayerActionChoice::ViciousVines => ffb_fast::enums::PlayerAction::ViciousVines,
                PlayerActionChoice::Stab => ffb_fast::enums::PlayerAction::Stab,
                PlayerActionChoice::TheFlashingBlade => ffb_fast::enums::PlayerAction::TheFlashingBlade,
                PlayerActionChoice::BreatheFire => ffb_fast::enums::PlayerAction::BreatheFire,
                PlayerActionChoice::Chainsaw => ffb_fast::enums::PlayerAction::Chainsaw,
                PlayerActionChoice::Chomp => ffb_fast::enums::PlayerAction::Chomp,
                _ => ffb_fast::enums::PlayerAction::ProjectileVomit,
            };
            Some(Action::new(act::ACTIVATE_WITH_TARGET, map.slot(player_id)? as i16, declared as i16 | (map.slot(target)? as i16) << 8))
        }
        // A block alternative declared without a defender (the special block's arm with none).
        EngineAction::ActivatePlayer {
            player_id,
            player_action:
                choice @ (PlayerActionChoice::Stab
                | PlayerActionChoice::ProjectileVomit
                | PlayerActionChoice::BreatheFire
                | PlayerActionChoice::Chainsaw
                | PlayerActionChoice::Chomp
                | PlayerActionChoice::TheFlashingBlade
                | PlayerActionChoice::KickEmBlock
                | PlayerActionChoice::ViciousVines),
            block_defender_id: None,
        } => {
            let declared = match choice {
                PlayerActionChoice::KickEmBlock => ffb_fast::enums::PlayerAction::KickEmBlock,
                PlayerActionChoice::ViciousVines => ffb_fast::enums::PlayerAction::ViciousVines,
                PlayerActionChoice::Stab => ffb_fast::enums::PlayerAction::Stab,
                PlayerActionChoice::TheFlashingBlade => ffb_fast::enums::PlayerAction::TheFlashingBlade,
                PlayerActionChoice::BreatheFire => ffb_fast::enums::PlayerAction::BreatheFire,
                PlayerActionChoice::Chainsaw => ffb_fast::enums::PlayerAction::Chainsaw,
                PlayerActionChoice::Chomp => ffb_fast::enums::PlayerAction::Chomp,
                _ => ffb_fast::enums::PlayerAction::ProjectileVomit,
            };
            Some(Action::new(act::ACTIVATE, map.slot(player_id)? as i16, declared as i16))
        }
        // A foul declared with the player to foul.
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Foul, block_defender_id: Some(target) } => {
            Some(Action::new(
                act::ACTIVATE_WITH_TARGET,
                map.slot(player_id)? as i16,
                ffb_fast::enums::PlayerAction::Foul as i16 | (map.slot(target)? as i16) << 8,
            ))
        }
        // The foul of a player that declared FOUL_MOVE (the chainsaw foul is not mapped).
        EngineAction::Foul { target_id } => Some(Action::new(act::FOUL, map.slot(target_id)? as i16, 0)),
        EngineAction::ThrowTeamMate { player_id, coord } => {
            Some(Action::new(act::THROW_TEAM_MATE, map.slot(player_id)? as i16, crate::convert::coord(*coord).ok()?.pack()))
        }
        // The empty id (the agents' empty answer): nobody. Another id no player has is not
        // mapped: `StepDivingTackle::handle_command` takes any id that is not empty as a
        // diving tackler.
        EngineAction::SelectPlayer { player_id } => match map.slot(player_id) {
            Some(s) => Some(Action::new(act::SELECT_PLAYER, s as i16, 0)),
            None if player_id.is_empty() => Some(Action::new(act::SELECT_NONE, 0, 0)),
            None => None,
        },
        // `StepDivingTackle::handle_command` reads the DIVING_TACKLE choice as it reads
        // `SelectPlayer`: a player dives, or nobody does.
        EngineAction::PlayerChoice { player_id, mode, .. } if mode == "DIVING_TACKLE" => match player_id {
            Some(id) => Some(Action::new(act::SELECT_PLAYER, map.slot(id)? as i16, 0)),
            None => Some(Action::new(act::SELECT_NONE, 0, 0)),
        },
        // `StepInitFuriousOutburst::handle_command` reads the FURIOUS_OUTBURST choice as it
        // reads `SelectPlayer`, apart from the empty id (not mapped).
        EngineAction::PlayerChoice { player_id, mode, .. } if mode == "FURIOUS_OUTBURST" => match player_id {
            Some(id) if !id.is_empty() => Some(Action::new(act::SELECT_PLAYER, map.slot(id)? as i16, 0)),
            Some(_) => None,
            None => Some(Action::new(act::SELECT_NONE, 0, 0)),
        },
        // `StepQuickBite::handle_command` reads the first of `player_ids` as it reads
        // `SelectPlayer`: that player bites (when he is a candidate), or nobody does.
        EngineAction::PlayerChoice { player_ids, mode, .. } if mode == "QUICK_BITE" => match player_ids.first() {
            Some(id) => Some(Action::new(act::SELECT_PLAYER, map.slot(id)? as i16, 0)),
            None => Some(Action::new(act::SELECT_NONE, 0, 0)),
        },
        // `StepBribes::handle_command` asks only whether the list holds the acting player: a
        // list of at most one player says it with that player.
        EngineAction::ArgueTheCall { player_ids } if player_ids.len() <= 1 => {
            let named = match player_ids.first() {
                Some(id) => map.slot(id)? as i16 + 1,
                None => 0,
            };
            Some(Action::new(act::ARGUE_THE_CALL, named, 0))
        }
        EngineAction::UseInducement { inducement_type: Some(t), card_id: None, player_ids } if t == "bribes" && player_ids.len() <= 1 => {
            let named = match player_ids.first() {
                Some(id) => map.slot(id)? as i16 + 1,
                None => 0,
            };
            Some(Action::new(act::USE_BRIBE, named, 0))
        }
        // `StepEndTurn::handle_command` reads the whole list, in its order.
        EngineAction::ArgueTheCall { player_ids } => named_players(act::ARGUE_PLAYERS, player_ids, map),
        EngineAction::UseInducement { inducement_type: Some(t), card_id: None, player_ids } if t == "bribes" => {
            named_players(act::BRIBE_PLAYERS, player_ids, map)
        }
        EngineAction::Block { defender_id } => Some(Action::new(act::BLOCK, map.slot(defender_id)? as i16, 0)),
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Block, block_defender_id } => {
            let defender = match block_defender_id {
                Some(id) => map.slot(id)? as i16,
                None => ffb_fast::steps::NO_PLAYER,
            };
            Some(Action::new(act::ACTIVATE_BLOCK, map.slot(player_id)? as i16, defender))
        }
        // In a multiple block the choice names its target; that sequence is not ported.
        EngineAction::BlockChoice { die_index, target_id: None } => {
            Some(Action::new(act::BLOCK_CHOICE, i16::try_from(*die_index).ok()?, 0))
        }
        // CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET (a multiple block's die for a target).
        EngineAction::BlockChoice { die_index, target_id: Some(t) } => {
            Some(Action::new(act::BLOCK_CHOICE_FOR_TARGET, i16::try_from(*die_index).ok()?, map.slot(t)? as i16))
        }
        // The multiple block's targets: one or two, the first a BLOCK or a STAB, the second a
        // BLOCK (`steps::multi_block` pair); the kind may be absent (a BLOCK).
        EngineAction::MultiBlock { targets } => {
            use ffb_fast::steps::multi_block::{pair_extend, pair_of, STAB};
            use ffb_model::model::block_kind::BlockKind;
            if targets.is_empty() || targets.len() > 2 {
                return None;
            }
            let mut w = 0i16;
            for (i, t) in targets.iter().enumerate() {
                let s = map.slot(t.player_id.as_ref()?.as_str())?;
                let stab = match t.kind {
                    None | Some(BlockKind::BLOCK) => false,
                    Some(BlockKind::STAB) if i == 0 => true,
                    _ => return None,
                };
                w = pair_extend(w, pair_of(s, ffb_fast::board::NO_SLOT) | if stab { STAB } else { 0 }, true)?;
            }
            Some(Action::new(act::MULTI_BLOCK, w, 0))
        }
        // The multiple block's re-roll dialog declined (no source, no target); a re-roll used is
        // not mapped. Another re-rolled action: the code past the two (the steps go on).
        EngineAction::UseReRollForTarget { re_rolled_action, re_roll_source: None, target_id: None } => {
            use ffb_fast::steps::multi_block::re_rolled;
            let a = match re_rolled_action.as_deref() {
                Some("DAUNTLESS") => re_rolled::DAUNTLESS,
                Some("FOUL_APPEARANCE") => re_rolled::FOUL_APPEARANCE,
                _ => re_rolled::FOUL_APPEARANCE + 1,
            };
            Some(Action::new(act::RE_ROLL_FOR_TARGET, a, 0))
        }
        EngineAction::BloodlustAction { change } => Some(Action::new(act::BLOODLUST_ACTION, *change as i16, 0)),
        // The bare answer to the interception question (`StepIntercept::handle_command`: an
        // accepted attempt is the first of `find_interceptors`).
        EngineAction::Intercept { attempt } => Some(Action::new(act::INTERCEPT, *attempt as i16, 0)),
        // The answer that names the interceptor and his skill (the SkillIds of the two crates
        // agree).
        EngineAction::InterceptWithSkill { player_id, skill_id } => {
            Some(Action::new(act::INTERCEPT_WITH_SKILL, map.slot(player_id)? as i16, *skill_id as i16))
        }
        // (m37 r11) The re-roll modifier choice of one skill (the jump's Swift as the Breeze
        // option; StepJump checks the player, the action and the option).
        EngineAction::ReRollModifierChoice { skills, .. } if skills.len() == 1 => {
            Some(Action::new(act::RE_ROLL_MODIFIER_CHOICE, skills[0] as i16, 0))
        }
        EngineAction::UseReRoll { use_reroll: false } => Some(Action::new(act::DECLINE_RE_ROLL, 0, 0)),
        // The bare accept: the source the step recorded.
        EngineAction::UseReRoll { use_reroll: true } => Some(Action::new(act::USE_RE_ROLL, 0, 0)),
        // An accept that names its source (`reroll::named`): the driver parks the name on the
        // game, `UseSkillReRoll` as the skill's Debug name.
        EngineAction::UseNamedReRoll { source } => {
            Some(Action::new(act::USE_RE_ROLL, named_source(source)? as i16, 0))
        }
        EngineAction::UseSkillReRoll { skill_id } => {
            Some(Action::new(act::USE_RE_ROLL, named_source(&format!("{skill_id:?}"))? as i16, 0))
        }
        EngineAction::UseSkill { skill_id, use_skill } => Some(Action::new(act::USE_SKILL, *use_skill as i16, *skill_id as i16)),
        // The block-die skill re-rolls (`StepBlockRoll::handle_command`; the bb2025 step does
        // not read Brawler's target).
        EngineAction::UseBrawler { .. } => Some(Action::new(act::USE_BRAWLER, 0, 0)),
        EngineAction::UseHatred => Some(Action::new(act::USE_HATRED, 0, 0)),
        EngineAction::UseProReRollForBlock { die_index } => {
            Some(Action::new(act::USE_PRO_BLOCK, i16::try_from(*die_index).ok()?, 0))
        }
        // The single-die skill re-roll by one of the four source names the step holds (another
        // name is not mapped), and the multi-dice re-roll with up to five indexes below eight.
        EngineAction::UseSingleBlockDieReRoll { re_roll_source, die_index } => {
            use ffb_fast::steps::block_roll::{src, SOURCE_NAMES};
            let s = SOURCE_NAMES.iter().position(|n| n == re_roll_source)? as i16 + 1;
            if !(src::LORD_OF_CHAOS..=src::WORKING_IN_TANDEM).contains(&s) {
                return None;
            }
            Some(Action::new(act::USE_SINGLE_BLOCK_DIE, i16::try_from(*die_index).ok()?, s))
        }
        EngineAction::UseMultiBlockDiceReRoll { dice_indexes } => {
            let (n, packed) = ffb_fast::steps::block_roll::pack_indexes(dice_indexes)?;
            Some(Action::new(act::USE_MULTI_BLOCK_DICE, n, packed))
        }
        EngineAction::DeclareJump => Some(Action::new(act::DECLARE_JUMP, 0, 0)),
        EngineAction::PushTo { coord } => Some(Action::new(act::PUSH_TO, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::FollowUp { follow_up } => Some(Action::new(act::FOLLOWUP, *follow_up as i16, 0)),
        EngineAction::Move { path } => {
            let squares: Vec<_> = path.iter().map(|c| crate::convert::coord(*c).ok()).collect::<Option<_>>()?;
            Some(Action { path: Path::from_slice(&squares)?, ..Action::new(act::MOVE, 0, 0) })
        }
        EngineAction::BlitzMove { path } => {
            let squares: Vec<_> = path.iter().map(|c| crate::convert::coord(*c).ok()).collect::<Option<_>>()?;
            Some(Action { path: Path::from_slice(&squares)?, ..Action::new(act::BLITZ_MOVE, 0, 0) })
        }
        EngineAction::EndPlayerAction => Some(Action::new(act::END_PLAYER_ACTION, 0, 0)),
        EngineAction::EndTurn => Some(Action::new(act::END_TURN, 0, 0)),
        EngineAction::PlacePlayer { player_id, coord } => {
            Some(Action::new(act::PLACE_PLAYER, map.slot(player_id)? as i16, crate::convert::coord(*coord).ok()?.pack()))
        }
        EngineAction::ConfirmSetup => Some(Action::new(act::CONFIRM_SETUP, 0, 0)),
        EngineAction::CoinChoice { heads } => Some(Action::new(act::COIN_CHOICE, *heads as i16, 0)),
        EngineAction::ReceiveChoice { receive } => Some(Action::new(act::RECEIVE_CHOICE, *receive as i16, 0)),
        // `StepKickoffResultRoll::handle_command`: the overtime result, as the bb2025 table's 2d6
        // total (`steps::kickoff::result`); the other editions' results are not mapped.
        EngineAction::KickOffResultChoice { result } => {
            use ffb_fast::steps::kickoff::result as r;
            use ffb_model::enums::KickoffResult as K;
            let v = match result {
                K::GetTheRef => r::GET_THE_REF,
                K::TimeOut => r::TIME_OUT,
                K::SolidDefence => r::SOLID_DEFENCE,
                K::HighKick => r::HIGH_KICK,
                K::CheeringFans => r::CHEERING_FANS,
                K::BrilliantCoaching => r::BRILLIANT_COACHING,
                K::WeatherChange => r::WEATHER_CHANGE,
                K::QuickSnap => r::QUICK_SNAP,
                K::Charge => r::CHARGE,
                K::DodgySnack => r::DODGY_SNACK,
                K::PitchInvasion => r::PITCH_INVASION,
                _ => return None,
            };
            Some(Action::new(act::KICKOFF_RESULT_CHOICE, v as i16, 0))
        }
        // `StepMvp::handle_command`: the whole list, else the single player, in the path.
        EngineAction::PlayerChoice { player_id, player_ids, mode } if mode == "MVP" => {
            let ids: Vec<&String> = if player_ids.is_empty() { player_id.iter().collect() } else { player_ids.iter().collect() };
            if ids.is_empty() {
                return None;
            }
            let slots: Vec<u8> = ids.iter().map(|id| map.slot(id)).collect::<Option<_>>()?;
            Some(Action { path: ffb_fast::steps::pick_me_up::selection(&slots)?, ..Action::new(act::MVP_NOMINATION, 0, 0) })
        }
        // `StepPickMeUp::handle_command` reads only the list, in its order.
        EngineAction::PlayerChoice { player_ids, mode, .. } if mode == "PICK_ME_UP" => {
            let slots: Vec<u8> = player_ids.iter().map(|id| map.slot(id)).collect::<Option<_>>()?;
            Some(Action { path: ffb_fast::steps::pick_me_up::selection(&slots)?, ..Action::new(act::PICK_ME_UP, 0, 0) })
        }
        // `StepApplyKickoffResult::handle_command` reads only the list (the Solid Defence /
        // Charge choice).
        EngineAction::PlayerChoice { player_ids, mode, .. } if mode == "SOLID_DEFENCE" || mode == "CHARGE" => {
            let slots: Vec<u8> = player_ids.iter().map(|id| map.slot(id)).collect::<Option<_>>()?;
            let path = ffb_fast::steps::pick_me_up::selection(&slots)?;
            Some(Action { path, ..Action::new(act::KICKOFF_CHOICE, 0, (mode == "CHARGE") as i16) })
        }
        // `StepDwarfenWisdom::handle_command` reads only the list.
        EngineAction::PlayerChoice { player_ids, mode, .. } if mode == "DWARFEN_WISDOM" => {
            let slots: Vec<u8> = player_ids.iter().map(|id| map.slot(id)).collect::<Option<_>>()?;
            let path = ffb_fast::steps::pick_me_up::selection(&slots)?;
            Some(Action { path, ..Action::new(act::DWARFEN_WISDOM_CHOICE, 0, 0) })
        }
        // `StepShadowing::handle_command` and `StepTentacles::handle_command` read only
        // `player_id`.
        EngineAction::PlayerChoice { player_id, mode, .. } if mode == "SHADOWING" || mode == "TENTACLES" => {
            let a = match player_id {
                Some(id) => map.slot(id)? as i16,
                None => ffb_fast::steps::NO_PLAYER,
            };
            Some(Action::new(act::SHADOW_CHOICE, a, (mode == "TENTACLES") as i16))
        }
        // `StepAnimalSavagery::handle_command` reads only `player_id`.
        EngineAction::PlayerChoice { player_id: Some(id), mode, .. } if mode == "ANIMAL_SAVAGERY" => {
            Some(Action::new(act::SAVAGERY_TARGET, map.slot(id)? as i16, 0))
        }
        // `StepPrayer::handle_command` reads only `player_id` (the mode rides along for the
        // step to check it is its dialog's).
        EngineAction::PlayerChoice { player_id, mode, .. }
            if mode == "IRON_MAN" || mode == "KNUCKLE_DUSTERS" || mode == "BLESSED_STATUE_OF_NUFFLE" =>
        {
            use ffb_fast::steps::prayer::mode as m;
            let a = match player_id {
                Some(id) => map.slot(id)? as i16,
                None => ffb_fast::steps::NO_PLAYER,
            };
            let b = match mode.as_str() {
                "IRON_MAN" => m::IRON_MAN,
                "KNUCKLE_DUSTERS" => m::KNUCKLE_DUSTERS,
                _ => m::BLESSED_STATUE_OF_NUFFLE,
            };
            Some(Action::new(act::PRAYER_CHOICE, a, b))
        }
        // A purchase of nothing: every list empty (a purchase of a count of 0 still adds the
        // inducement to the set, and is not mapped). `home` is not read: with nothing bought
        // `apply_purchase` changes nothing for either team.
        EngineAction::BuyInducements {
            home: _,
            purchases,
            star_player_position_ids,
            mercenary_position_ids,
            mercenary_skills,
            staff_position_ids,
        } if purchases.is_empty()
            && star_player_position_ids.is_empty()
            && mercenary_position_ids.is_empty()
            && mercenary_skills.is_empty()
            && staff_position_ids.is_empty() =>
        {
            Some(Action::new(act::BUY_NOTHING, 0, 0))
        }
        // A purchase: the purchases in order, each as (type, count). A name that is no type of the
        // BB2025 collection (`ity::NAMES`, the newest revision's; an older revision's collection
        // is a part of it) is skipped, as `apply_purchase` skips it; a type the game's collection
        // lacks has an unheld cost, which the fast step does not play. Then the hires
        // (`buy_inducements::HIRE_X`): the stars, the staff, and the mercenaries when both of
        // their lists are given (`add_mercenaries` hires nobody otherwise), each mercenary with
        // the skill of his place in the skill list. A count out of range or more squares than a
        // path holds are not mapped.
        EngineAction::BuyInducements {
            home,
            purchases,
            star_player_position_ids,
            mercenary_position_ids,
            mercenary_skills,
            staff_position_ids,
        } => {
            use ffb_fast::geom::Coord;
            use ffb_fast::state::ity;
            use ffb_fast::steps::buy_inducements::{hcode, HIRE_X};
            let mut squares = Vec::new();
            for p in purchases {
                let Some(k) = ity::of_name(&p.id) else { continue };
                let n = i8::try_from(p.count).ok()?;
                squares.push(Coord::new(k as i8, n));
            }
            let mut hire = |code: i8, skill: i8, id: &str| {
                let key = ffb_fast::players::hire_key(id.as_bytes());
                squares.push(Coord::new(HIRE_X + code, skill));
                squares.push(Coord::new(key as u8 as i8, (key >> 8) as u8 as i8));
            };
            for id in star_player_position_ids {
                hire(hcode::STAR, 0, id);
            }
            for id in staff_position_ids {
                hire(hcode::STAFF, 0, id);
            }
            if !mercenary_skills.is_empty() {
                for (i, id) in mercenary_position_ids.iter().enumerate() {
                    match mercenary_skills.get(i).copied().flatten() {
                        Some(s) => hire(hcode::MERCENARY_SKILL, s as u8 as i8, id),
                        None => hire(hcode::MERCENARY, 0, id),
                    }
                }
            }
            let path = ffb_fast::geom::Path::from_slice(&squares)?;
            Some(Action { kind: act::BUY_INDUCEMENTS, a: 0, b: *home as i16, path })
        }
        // `StepInitInducement::handle_command` reads only the type (none: the decline); the
        // bribes are mapped above.
        EngineAction::UseInducement { inducement_type, card_id: None, player_ids } if player_ids.is_empty() => {
            use ffb_fast::steps::init_inducement::ty;
            let t = inducement_type.as_deref().map_or(ty::NONE, ty::of_name);
            Some(Action::new(act::USE_INDUCEMENT, t, 0))
        }
        // With one player (the pastries for a knock-out, `knockout_reserve_service::is_answer`
        // reads the first id): `b` = his slot + 1. The other steps that take the command do not
        // read the players.
        EngineAction::UseInducement { inducement_type, card_id: None, player_ids } if player_ids.len() == 1 => {
            use ffb_fast::steps::init_inducement::ty;
            let t = inducement_type.as_deref().map_or(ty::NONE, ty::of_name);
            Some(Action::new(act::USE_INDUCEMENT, t, map.slot(&player_ids[0])? as i16 + 1))
        }
        EngineAction::Acknowledge => Some(Action::new(act::ACKNOWLEDGE, 0, 0)),
        EngineAction::SelectWeather { weather } => Some(Action::new(act::SELECT_WEATHER, *weather as u8 as i16, 0)),
        // The square as the command carries it; `StepWizard` mirrors it for the away team.
        EngineAction::WizardSpell { spell, coord } => {
            use ffb_engine::action::WizardSpellChoice as W;
            use ffb_fast::seqs::special_effect_key as k;
            let s = match spell {
                W::Lightning => k::LIGHTNING,
                W::Fireball => k::FIREBALL,
                W::Zap => k::ZAP,
            };
            Some(Action::new(act::WIZARD_SPELL, s as i16, crate::convert::coord(*coord).ok()?.pack()))
        }
        EngineAction::KickBall { coord } => Some(Action::new(act::KICK_BALL, crate::convert::coord(*coord).ok()?.pack(), 0)),
        EngineAction::Touchback { player_id } => Some(Action::new(act::TOUCHBACK, map.slot(player_id)? as i16, 0)),
        EngineAction::UseApothecary { player_id, use_apothecary, apothecary_type } => {
            use ffb_fast::steps::apothecary::apo;
            use ffb_model::enums::ApothecaryType;
            let named = match apothecary_type {
                None => 0,
                Some(ApothecaryType::Team) => apo::TEAM,
                Some(ApothecaryType::Wandering) => apo::WANDERING,
                Some(ApothecaryType::Plague) => apo::PLAGUE,
            };
            Some(Action::new(act::USE_APOTHECARY, map.slot(player_id)? as i16, *use_apothecary as i16 | named << 1))
        }
        // One official keyword (the dialog asks for exactly one). The engine pushes a step for
        // each keyword of the command; none, several or a custom one are handed back.
        EngineAction::KeywordSelection { player_id, keywords } if keywords.len() == 1 => {
            Some(Action::new(act::KEYWORD_SELECTION, map.slot(player_id)? as i16, map.keyword(&keywords[0])? as i16))
        }
        // One position (the RAISE_DEAD dialog asks for exactly one), by its place among the
        // team's raise positions. A position that is not one of them (the engine then raises
        // nobody) is handed back.
        EngineAction::PositionSelection { team_id, positions } if positions.len() == 1 => {
            let home = map.home_team(team_id)?;
            let i = map.raise[(home == 0) as usize].iter().position(|p| *p == positions[0])?;
            Some(Action::new(act::POSITION_SELECTION, i as i16, home))
        }
        _ => None,
    }
}

/// The variant name of an engine action (its `Debug` form up to the fields), with what keeps a
/// partly mapped variant out: the OUT reason of an action `action_of` does not map.
pub fn action_name(a: &EngineAction) -> String {
    let d = format!("{a:?}");
    let name = d.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string();
    match a {
        EngineAction::ActivatePlayer { player_action, block_defender_id, .. } => {
            format!("{name} {player_action:?}{}", if block_defender_id.is_some() { " with a defender" } else { "" })
        }
        EngineAction::UseReRoll { use_reroll } => format!("{name} {use_reroll}"),
        EngineAction::BlockChoice { target_id: Some(_), .. } => format!("{name} for a target"),
        EngineAction::UseSkill { skill_id, use_skill } => format!("{name} {skill_id:?} {use_skill}"),
        EngineAction::UseSkillReRoll { skill_id } => format!("{name} {skill_id:?}"),
        _ => name,
    }
}

pub(crate) struct Fast {
    pub(crate) m: Machine<Action>,
    pub(crate) ctx: Ctx<SeededDice>,
}

/// The one path the stack steps hold (`moveStack`), for `Ctx::path`. Steps with different
/// paths cannot be held.
fn stack_path(os: &OracleStack) -> Result<Path, String> {
    let mut found: Option<Vec<ffb_fast::geom::Coord>> = None;
    for s in os.current.iter().chain(os.steps.iter()) {
        let Some(list) = s.json.get("moveStack").and_then(|v| v.as_array()) else { continue };
        if list.is_empty() {
            continue;
        }
        let mut squares = Vec::new();
        for c in list {
            // Java `FieldCoordinate.toJsonValue`: `[x, y]`.
            let xy = c.as_array().filter(|a| a.len() == 2).ok_or("moveStack square")?;
            let (x, y) = (xy[0].as_i64().ok_or("moveStack x")?, xy[1].as_i64().ok_or("moveStack y")?);
            squares.push(ffb_fast::geom::Coord::new(x as i8, y as i8));
        }
        match &found {
            Some(have) if *have != squares => return Err("two move stacks".into()),
            _ => found = Some(squares),
        }
    }
    match found {
        Some(squares) => Path::from_slice(&squares).ok_or_else(|| "a long move stack".to_string()),
        None => Ok(Path::EMPTY),
    }
}

/// The step stack of a view (`view::StackView`) from the engine's stack JSON: the path, the
/// loaded entries. `kickoff` is `view::kickoff_coordinates` over the stack, `pushback_locked`
/// whether a pushback square on the field is locked.
pub(crate) fn stack_view(
    os: Result<OracleStack, String>,
    map: &SlotMap,
    kickoff: &Result<(), String>,
    pushback_locked: bool,
) -> Result<StackView, String> {
    let os = os?;
    let loaded = match kickoff {
        Err(e) => Err(e.clone()),
        Ok(()) => loaded(&os, map, pushback_locked),
    };
    Ok(StackView {
        self_on_stack: os.self_on_stack,
        path: stack_path(&os),
        loaded,
        pass_block: pass_block_states(&os),
        modified: modified_alternates(&os, map),
        getting_even: getting_even_of(&os, map),
    })
}

/// The saved states of the StepPassBlock on the stack whose window runs (`oldPlayerStates`:
/// one `PlayerState` id per player of the blocking team, in roster order, 0 where none was
/// saved), by team slot as `PassBlockSave::states` holds them; `None` without one.
fn pass_block_states(os: &OracleStack) -> Result<Option<([i16; ffb_fast::board::TEAM_SLOTS], usize)>, String> {
    let mut found = None;
    for s in os.current.iter().chain(os.steps.iter()) {
        if s.entry.step != StepId::PassBlock {
            continue;
        }
        let Some(list) = s.json.get("oldPlayerStates").and_then(Value::as_array) else { continue };
        if found.is_some() {
            return Err("two pass-block windows".into());
        }
        if list.len() > ffb_fast::board::TEAM_SLOTS {
            return Err("pass block: more saved states than team slots".into());
        }
        let mut states = [0i16; ffb_fast::board::TEAM_SLOTS];
        for (i, v) in list.iter().enumerate() {
            let id = v.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("pass block: a saved state")?;
            states[i] = ffb_fast::pstate::PState::to_word(id).ok_or("pass block: a saved state")?;
        }
        found = Some((states, list.len()));
    }
    Ok(found)
}

/// What the engine step holds outside its JSON (`stack_convert::UNSAVED`, m34), as the step's
/// JSON carries it; `None` for a step that holds nothing there.
fn unsaved_of(s: &OracleStep) -> Option<&serde_json::Map<String, Value>> {
    s.json.get(crate::stack_convert::UNSAVED).and_then(Value::as_object)
}

/// m34: the fields the engine steps hold outside their JSON, loaded from the step's
/// `UNSAVED` object (`GameState::step_stack_unsaved_json`), so nothing of them is skipped or
/// inferred: EndSelecting `moveStart` (above bit 0 of the MOVE word), TakeRoot
/// `oldPlayerState`, EndBomb `bombExploded`, BuyInducements' used gold, prayers bought and the
/// Josef Bugman bought (from the teams' inducement sets), TrapDoor `enteringSquareIds`,
/// LookIntoMyEyes `pushSelect`, ApothecaryMultiple `actingTeam`. (The getting-even players are
/// read by [`getting_even_of`].) A step of these kinds without the object is refused. (m37 r9)
/// EndTurn `isHomeTurnEnding` (null: not captured yet; no object: nothing).
fn load_unsaved(s: &OracleStep, e: &mut Entry, map: &SlotMap) -> Result<(), String> {
    if e.step == StepId::EndTurn {
        use ffb_fast::steps::end_turn::{PH_ENDING_HOME, PH_ENDING_SET};
        e.phase &= !(PH_ENDING_SET | PH_ENDING_HOME);
        match unsaved_of(s).and_then(|u| u.get("isHomeTurnEnding")) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(home)) => e.phase |= PH_ENDING_SET | if *home { PH_ENDING_HOME } else { 0 },
            Some(v) => return Err(format!("EndTurn.isHomeTurnEnding: {v:?}")),
        }
        return Ok(());
    }
    let kinds = [
        StepId::EndSelecting,
        StepId::TakeRoot,
        StepId::EndBomb,
        StepId::BuyInducements,
        StepId::TrapDoor,
        StepId::LookIntoMyEyes,
        StepId::ApothecaryMultiple,
    ];
    if !kinds.contains(&e.step) {
        return Ok(());
    }
    let step = e.step;
    let u = unsaved_of(s).ok_or_else(|| format!("{step:?}: no unsaved fields in the recording"))?;
    let bad = |k: &str| format!("{step:?}.{}: {:?}", k, u.get(k));
    let int = |k: &str| u.get(k).and_then(Value::as_i64).ok_or_else(|| bad(k));
    let flag = |k: &str| u.get(k).and_then(Value::as_bool).ok_or_else(|| bad(k));
    match step {
        StepId::EndSelecting => {
            use ffb_fast::steps::end_selecting::MOVE;
            match u.get("moveStart") {
                Some(Value::Null) => {}
                Some(Value::Array(xy)) if xy.len() == 2 => {
                    let (x, y) = (xy[0].as_i64().ok_or_else(|| bad("moveStart"))?, xy[1].as_i64().ok_or_else(|| bad("moveStart"))?);
                    let c = ffb_fast::geom::Coord::new(x as i8, y as i8);
                    if !c.is_on_pitch() || e.p[MOVE] >> 1 != 0 {
                        return Err(bad("moveStart"));
                    }
                    e.p[MOVE] = (e.p[MOVE] & 1) | ((c.index() as i16 + 1) << 1);
                }
                _ => return Err(bad("moveStart")),
            }
        }
        StepId::TakeRoot => {
            if let Some(v) = u.get("oldPlayerState").filter(|v| !v.is_null()) {
                let id = v.as_i64().ok_or_else(|| bad("oldPlayerState"))?;
                e.p[ffb_fast::steps::take_root::OLD_BASE] = (id & 0xff) as i16 + 1;
            }
        }
        StepId::EndBomb => {
            use ffb_fast::steps::bomb_steps::end_bomb::{F_EXPLODED, FLAGS};
            if flag("bombExploded")? {
                e.p[FLAGS] |= F_EXPLODED;
            }
        }
        StepId::BuyInducements => {
            use ffb_fast::steps::buy_inducements::*;
            let thousands = |k: &str| -> Result<i16, String> {
                let g = int(k)?;
                if g % 1000 != 0 {
                    return Err(bad(k));
                }
                i16::try_from(g / 1000).map_err(|_| bad(k))
            };
            e.p[USED_HOME] = thousands("usedInducementGoldHome")?;
            e.p[USED_AWAY] = thousands("usedInducementGoldAway")?;
            let prayers = |k: &str| -> Result<i16, String> { int(k).ok().filter(|n| (0..=PRAYERS_MASK as i64).contains(n)).map(|n| n as i16).ok_or_else(|| bad(k)) };
            e.p[PARALLEL] = (e.p[PARALLEL] & 1)
                | prayers("prayersBoughtHome")? << PRAYERS_HOME_SHIFT
                | prayers("prayersBoughtAway")? << PRAYERS_AWAY_SHIFT
                | if flag("josefBugmanHome")? { JOSEF_HOME } else { 0 }
                | if flag("josefBugmanAway")? { JOSEF_AWAY } else { 0 };
        }
        StepId::TrapDoor => {
            use ffb_fast::steps::trap_door::{ENTERED, LAST, LAST_SHIFT, PLAYER};
            let ids = u.get("enteringSquareIds").and_then(Value::as_array).ok_or_else(|| bad("enteringSquareIds"))?;
            for id in ids {
                let s = id.as_str().and_then(|i| map.slot(i)).ok_or_else(|| bad("enteringSquareIds"))? as usize;
                e.p[ENTERED + s / 16] |= (1u16 << (s % 16)) as i16;
                e.p[PLAYER] = (e.p[PLAYER] & !LAST) | ((s as i16 + 1) << LAST_SHIFT);
            }
        }
        StepId::LookIntoMyEyes => {
            use ffb_fast::steps::look_into_my_eyes::look_into_my_eyes::{F_PUSH_SELECT, FLAGS};
            if flag("pushSelect")? {
                e.p[FLAGS] |= F_PUSH_SELECT;
            }
        }
        StepId::ApothecaryMultiple => {
            use ffb_fast::steps::multi_block::apothecary_multiple::{ACTING, RESULTS};
            match u.get("actingTeam") {
                Some(Value::Bool(true)) => e.p[RESULTS + 1] |= ACTING,
                Some(Value::Bool(false)) | Some(Value::Null) => e.p[RESULTS + 1] &= !ACTING,
                _ => return Err(bad("actingTeam")),
            }
        }
        _ => {}
    }
    Ok(())
}

/// m34: the players of a waiting ApothecaryMultiple's keyword question, in the engine's order
/// (`gettingEvenResults`), each with the keywords offered to him (`availableKeywordsByPlayer`):
/// the dialog names the first, the others wait behind him. Empty for any other step.
fn getting_even_of(os: &OracleStack, map: &SlotMap) -> Result<Vec<(ffb_fast::board::Slot, u64)>, String> {
    let Some(s) = os.current.as_ref().filter(|s| s.entry.step == StepId::ApothecaryMultiple) else { return Ok(Vec::new()) };
    let u = unsaved_of(s).ok_or("ApothecaryMultiple: no unsaved fields in the recording")?;
    let bad = || format!("ApothecaryMultiple: the getting-even players {:?}", u.get("gettingEvenResults"));
    let by_player = u.get("availableKeywordsByPlayer").and_then(Value::as_object).ok_or_else(bad)?;
    let mut out = Vec::new();
    for id in u.get("gettingEvenResults").and_then(Value::as_array).ok_or_else(bad)? {
        let id = id.as_str().ok_or_else(bad)?;
        let slot = map.slot(id).ok_or_else(bad)?;
        let mut keywords = 0u64;
        for k in by_player.get(id).and_then(Value::as_array).ok_or_else(bad)? {
            keywords |= 1u64 << k.as_str().and_then(|n| map.keyword(n)).ok_or_else(bad)?;
        }
        out.push((slot, keywords));
    }
    Ok(out)
}

/// `Entry::phase` of a bridge-only entry on top of a loaded stack: a whole Pushback answer map
/// of more than two players (word 0: the map's payload index, word 1: the number of players in
/// this entry, then two players a word: slot + 1 in bits 0-6, the answer in bit 7). Never in a
/// machine: `pushback_held` takes them off.
const PUSHBACK_RAW: u8 = 0x40;

/// The raw entries of one map ([`PUSHBACK_RAW`]).
fn pushback_raw(map_at: usize, entries: &[(ffb_fast::board::Slot, bool)]) -> Vec<Entry> {
    let mut out = Vec::new();
    for chunk in entries.chunks(8) {
        let mut e = Entry::new(StepId::Pushback);
        e.flags = ffb_fast::stack::F_CONT;
        e.phase = PUSHBACK_RAW;
        e.p[0] = map_at as i16;
        e.p[1] = chunk.len() as i16;
        for (i, (s, yes)) in chunk.iter().enumerate() {
            e.p[2 + i / 2] |= ((*s as i16 + 1) | (*yes as i16) << 7) << (8 * (i % 2));
        }
        out.push(e);
    }
    out
}

/// (m37 r14) The loaded waiting Pushback step made whole: the raw maps ([`PUSHBACK_RAW`]) taken
/// off the stack top, the stack of pushes found from the position when a pushback square is
/// locked (`PH_LOCKED`: the one chain that fits, or `prefer` when it is among those that fit),
/// and every answer filed as the step files it (`pushback::load_answers`). The step's
/// continuation entries are returned.
fn take_pushback_raw(stack: &mut Stack) -> Vec<Entry> {
    let mut out = Vec::new();
    while let Some(t) = stack.peek().filter(|t| t.flags & ffb_fast::stack::F_CONT != 0 && t.phase == PUSHBACK_RAW).copied() {
        stack.pop();
        out.push(t);
    }
    out
}

fn pushback_held(
    pos: &ffb_fast::state::Position,
    current: &mut Entry,
    raws: &[Entry],
    prefer: Option<ffb_fast::steps::pushback::Chain>,
) -> Result<ffb_fast::steps::pushback::Held, String> {
    use ffb_fast::steps::pushback::{load_answers, load_chain, loaded_chains_full, Chain, Held, PH_LOCKED, SIDE_STEP, STAND_FIRM};
    let mut raw: [Vec<(ffb_fast::board::Slot, bool)>; 2] = [Vec::new(), Vec::new()];
    for t in raws {
        let which = (t.p[0] as usize == SIDE_STEP) as usize;
        for i in 0..t.p[1] as usize {
            let b = (t.p[2 + i / 2] as u16 >> (8 * (i % 2))) & 0xff;
            raw[which].push(((b & 0x7f) as ffb_fast::board::Slot - 1, b & 0x80 != 0));
        }
    }
    let mut h = Held::NONE;
    if current.step != StepId::Pushback {
        return Ok(h);
    }
    // The whole maps: from the raw entries, or from the words.
    let whole = |at: usize, r: &Vec<(ffb_fast::board::Slot, bool)>| -> Vec<(ffb_fast::board::Slot, bool)> {
        if !r.is_empty() {
            return r.clone();
        }
        let w = current.p[at] as u16;
        [w & 0xff, w >> 8].into_iter().filter(|b| *b != 0).map(|b| ((b & 0x7f) as ffb_fast::board::Slot - 1, b & 0x80 != 0)).collect()
    };
    let firm = whole(STAND_FIRM, &raw[0]);
    let side = whole(SIDE_STEP, &raw[1]);
    let mut chain = Chain::EMPTY;
    if current.phase & PH_LOCKED != 0 {
        let yes: Vec<ffb_fast::board::Slot> = side.iter().filter(|(_, y)| *y).map(|(s, _)| *s).collect();
        let mut found = [Chain::EMPTY; 4];
        let n = loaded_chains_full(pos, current, &yes, &mut found);
        chain = match prefer {
            Some(p) if found[..n.min(4)].contains(&p) => p,
            _ if n == 1 => found[0],
            _ => return Err("Pushback: the stack of pushes is not in the stack JSON (no single chain fits the position)".into()),
        };
        current.phase &= !PH_LOCKED;
    }
    if !load_chain(current, &mut h, &chain) {
        return Err("Pushback: a chain past CHAIN_CAP".into());
    }
    if raw[0].is_empty() && raw[1].is_empty() {
        return Ok(h);
    }
    // The chain positions: the defender's square, then each square the pushes chose.
    let d = pos.g.defender;
    let mut at = if d == ffb_fast::board::NO_SLOT { ffb_fast::geom::Coord::NONE } else { pos.board.coord(d) };
    let mut players = vec![pos.board.player_at(at)];
    for i in 0..chain.n as usize {
        at = at.step(ffb_fast::steps::pushback::DIRS[chain.dirs[i] as usize], 1);
        players.push(pos.board.player_at(at));
    }
    for (map_at, entries) in [(STAND_FIRM, &firm), (SIDE_STEP, &side)] {
        if entries.len() <= 2 {
            continue;
        }
        let mut positions = Vec::new();
        for (s, _) in entries.iter() {
            positions.push(players.iter().position(|p| p == s).ok_or_else(|| format!("Pushback: an answer of a player outside the chain ({s})"))?);
        }
        if !load_answers(current, &mut h, map_at, entries, &positions) {
            return Err("Pushback: an answer map the step cannot hold".into());
        }
    }
    Ok(h)
}

/// (m37 r16) A TrapDoor order entry on the stack that left players out
/// (`trap_door::CONT_ORDER_CUT`): the entry gate of `enter_view`.
fn trap_door_order_cut(stack: &Stack) -> bool {
    use ffb_fast::steps::trap_door::{CONT_ORDER, CONT_ORDER_CUT};
    stack.entries().iter().any(|c| {
        c.flags & ffb_fast::stack::F_CONT != 0 && c.step == StepId::TrapDoor && c.phase & (CONT_ORDER | CONT_ORDER_CUT) == CONT_ORDER | CONT_ORDER_CUT
    })
}

/// (m37 r15) Takes the ApothecaryMultiple continuation entry of the waiting step `step` off the
/// stack top (`loaded` put it there); `None` for another step or none.
fn take_cont_of(stack: &mut Stack, step: StepId) -> Option<Entry> {
    if step != StepId::ApothecaryMultiple && step != StepId::EndTurn {
        return None;
    }
    let top = stack.peek().filter(|t| t.flags & ffb_fast::stack::F_CONT != 0 && t.step == step).copied()?;
    stack.pop();
    Some(top)
}

fn loaded(os: &OracleStack, map: &SlotMap, pushback_locked: bool) -> Result<(Stack, Option<Entry>), String> {
    let mut stack = Stack::new();
    for s in os.steps.iter().rev() {
        // (m37 r15) A continuation entry right below its step (one not yet started).
        let (mut e, cont) = load_payload_cont(s, map)?;
        load_unsaved(s, &mut e, map)?;
        if cont.is_some_and(|c| !stack.push(c)) || !stack.push(e) {
            return Err("stack overflow".into());
        }
    }
    let mut current_cont = None;
    let mut current = match os.current.as_ref() {
        Some(s) => {
            let (e, c) = load_payload_cont(s, map)?;
            current_cont = c;
            Some(e)
        }
        None => None,
    };
    if let (Some(s), Some(c)) = (os.current.as_ref(), current.as_mut()) {
        load_unsaved(s, c, map)?;
    }
    let n = stack.len();
    // `StepGoForIt::ball_and_chain_gfi` has no JSON key: the steps that follow say which of the
    // generators' GoForIt steps an entry is.
    for i in 0..n {
        if stack.entries()[i].step == StepId::GoForIt {
            let es = stack.entries();
            let which = go_for_it_kind(i.checked_sub(1).map(|j| &es[j]), i.checked_sub(2).map(|j| &es[j]));
            stack.entries_mut()[i].phase |= which;
        }
    }
    if let Some(c) = current.as_mut() {
        // `StepPushback::pushback_stack` has no JSON key. It is empty when no pushback square on
        // the field is locked: a push onto an occupied square, the only push that stays on the
        // stack, locks the square it chose until all pushes are made. With a locked square
        // `PH_LOCKED` says so, and the stack is found from the position (`enter_view`,
        // `compare_view`: `pushback::chains`). A waiting step without a starting square (after
        // a side step or a Grab) waits for the pushed player's square (`PH_OPEN`).
        if c.step == StepId::Pushback {
            use ffb_fast::steps::pushback::{PH_LOCKED, PH_OPEN, STARTING_SQUARE};
            if c.p[STARTING_SQUARE] == 0 {
                c.phase |= PH_OPEN;
            }
            if pushback_locked {
                c.phase |= PH_LOCKED;
            }
            // (m37 r14) The maps of more than two players, whole, on top of the stack
            // (`pushback_raw`), for `pushback_held`.
            if let Some(s) = os.current.as_ref() {
                use ffb_fast::steps::pushback::{SIDE_STEP, STAND_FIRM};
                for (key, map_at) in [("usingStandFirm", STAND_FIRM), ("usingSideStep", SIDE_STEP)] {
                    let Some(m) = s.json.get(key).and_then(Value::as_object).filter(|m| m.len() > 2) else { continue };
                    let mut entries = Vec::new();
                    for (id, answer) in m {
                        let bad = || format!("Pushback.{key}: {m:?}");
                        entries.push((map.slot(id).ok_or_else(bad)?, answer.as_bool().ok_or_else(bad)?));
                    }
                    for raw in pushback_raw(map_at, &entries) {
                        if !stack.push(raw) {
                            return Err("stack overflow".into());
                        }
                    }
                }
            }
        }
        if c.step == StepId::GoForIt && !os.self_on_stack {
            let es = stack.entries();
            c.phase |= go_for_it_kind(n.checked_sub(1).map(|j| &es[j]), n.checked_sub(2).map(|j| &es[j]));
        }
    }
    // (m37 r15) The waiting step's continuation entry, on top of the stack (where the machine
    // keeps it while the step waits).
    if let Some(c) = current_cont {
        if !stack.push(c) {
            return Err("stack overflow".into());
        }
    }
    Ok((stack, current))
}

/// The waiting step's facts that only the engine's open dialog shows (`View::dialog`, m32): the
/// MoveDodge Arm Bar wait (`move_dodge::ARM_BAR_WAIT`: the ARM_BAR player choice, no choice
/// made), the BlockRoll defender's die (`block_roll::PH_DEFENDER_DIE`: the block dialog with a
/// negative count names the other team), the LookIntoMyEyes information dialog
/// (`look_into_my_eyes::PH_ACK`: the "Look Into My Eyes" information dialog), the
/// ApothecaryMultiple keyword question (`apothecary_multiple::load_keyword_question`: the
/// SELECT_KEYWORD dialog's player and keywords). The engine keeps a dialog until another
/// replaces it or a step hides it; each of these waits shows its own dialog when it starts
/// waiting, and the steps' other waits show another one, so the open dialog is the wait's.
/// `compare_view` compares the loaded bits with the fast core's.
///
/// m33: the engine's prompt (`View::prompt`, the decision's own) gives the BlockRoll prompt
/// half (`block_roll::PH_PROMPT`: the team re-roll half `reRollOffer`, the skill half
/// `blockSkillReRoll`, the die `blockChoice` by its `own_choice`), and the open dialog gives
/// StepWeatherMage's sum (`weather_mage::SUM`: the weather dialog's `weatherOptions`, or the
/// "Weather Mage" information dialog of a one-option sum, kept as 7).
#[cfg(test)]
pub(crate) fn dialog_loads(
    dialog: &Result<Option<Value>, String>,
    prompt: &Result<Option<Value>, String>,
    pos: &ffb_fast::state::Position,
    e: &mut Entry,
    map: &SlotMap,
) -> Result<(), String> {
    dialog_loads_cont(dialog, prompt, pos, e, &mut None, map)
}

/// (m37 r15) [`dialog_loads`] with the waiting step's continuation entry (ApothecaryMultiple's
/// results past the third), which it may fill.
pub(crate) fn dialog_loads_cont(
    dialog: &Result<Option<Value>, String>,
    prompt: &Result<Option<Value>, String>,
    pos: &ffb_fast::state::Position,
    e: &mut Entry,
    cont: &mut Option<Entry>,
    map: &SlotMap,
) -> Result<(), String> {
    if !matches!(
        e.step,
        StepId::MoveDodge
            | StepId::BlockRoll
            | StepId::ApothecaryMultiple
            | StepId::LookIntoMyEyes
            | StepId::WeatherMage
            | StepId::Apothecary
            | StepId::AllYouCanEat
            | StepId::UnchannelledFury
            | StepId::AnimalSavagery
    ) {
        return Ok(());
    }
    // (m37 r10) StepUnchannelledFury and StepAnimalSavagery: whether the step waits at its skill
    // question (Fury of the Blood God, Primal Savagery) rather than at the re-roll offer; after
    // an accepted re-roll that failed again the JSON reads the same either way. The engine's
    // prompt says which (a skill-use prompt at the question).
    if matches!(e.step, StepId::UnchannelledFury | StepId::AnimalSavagery) {
        let bit = if e.step == StepId::UnchannelledFury {
            ffb_fast::steps::unchannelled_fury::PH_FURY
        } else {
            ffb_fast::steps::animal_savagery::PH_PRIMAL
        };
        e.phase &= !bit;
        match prompt {
            Ok(Some(p)) if p.get("type").and_then(Value::as_str) == Some("skillUse") => e.phase |= bit,
            Ok(_) => {}
            Err(m) => return Err(format!("{:?}: the engine's prompt: {m}", e.step)),
        }
        return Ok(());
    }
    // `StepAllYouCanEat` writes no JSON. Its one wait is the re-roll offer after a failed first
    // roll (`all_you_can_eat::waiting`: the team re-roll as source); the engine's prompt says
    // the step waits there (m33: before, the wait was assumed).
    if e.step == StepId::AllYouCanEat {
        match prompt {
            Ok(Some(p)) if p.get("type").and_then(Value::as_str) == Some("reRollOffer") => {
                ffb_fast::steps::bomb_steps::all_you_can_eat::waiting(e);
                return Ok(());
            }
            Ok(p) => return Err(format!("AllYouCanEat waits with another prompt ({:?})", p.as_ref().and_then(|p| p.get("type")))),
            Err(m) => return Err(format!("AllYouCanEat: the engine's prompt: {m}")),
        }
    }
    let d = match dialog {
        Ok(d) => d.as_ref(),
        Err(m) => return Err(format!("{:?}: the engine's dialog: {m}", e.step)),
    };
    if e.step == StepId::BlockRoll {
        use ffb_fast::steps::block_roll::{set_half, Half};
        let p = match prompt {
            Ok(Some(p)) => p,
            Ok(None) => return Err("BlockRoll waits with no prompt".into()),
            Err(m) => return Err(format!("BlockRoll: the engine's prompt: {m}")),
        };
        let half = match p.get("type").and_then(Value::as_str) {
            Some("reRollOffer") if p.get("action").and_then(Value::as_str) == Some("BLOCK") => Half::Team,
            Some("blockSkillReRoll") => Half::Skill,
            Some("blockChoice") => {
                // `own_choice` is `nr_of_dice >= 0` in every prompt of the step: the die's bit
                // follows the count, which the JSON carries; a prompt saying otherwise is refused.
                let own = p.get("own_choice").and_then(Value::as_bool).ok_or("BlockRoll: the die prompt has no own_choice")?;
                if own != (e.p[ffb_fast::steps::block_roll::NR_OF_DICE] >= 0) {
                    return Err("BlockRoll: the die prompt's chooser is not the dice count's".into());
                }
                Half::Die
            }
            other => return Err(format!("BlockRoll waits with another prompt ({other:?})")),
        };
        set_half(e, half);
        return Ok(());
    }
    if e.step == StepId::WeatherMage {
        use ffb_fast::steps::weather_mage::{kept_sum, sum_of_options, NOT_OFFERED, SUM};
        let id = d.and_then(|v| v.get("dialogId")).and_then(Value::as_str);
        match id {
            Some("selectWeather") => {
                let m = d.and_then(|v| v.get("weatherOptions")).and_then(Value::as_object).ok_or("WeatherMage: the weather dialog has no options")?;
                let mut shown = [NOT_OFFERED; ffb_fast::enums::Weather::COUNT];
                for (name, modifier) in m {
                    let w = match name.as_str() {
                        "SWELTERING_HEAT" => ffb_fast::enums::Weather::SwelteringHeat,
                        "VERY_SUNNY" => ffb_fast::enums::Weather::VerySunny,
                        "NICE" => ffb_fast::enums::Weather::Nice,
                        "POURING_RAIN" => ffb_fast::enums::Weather::PouringRain,
                        "BLIZZARD" => ffb_fast::enums::Weather::Blizzard,
                        _ => return Err(format!("WeatherMage: weather {name}")),
                    };
                    shown[w as usize] = modifier.as_i64().filter(|m| (-2..=2).contains(m)).ok_or("WeatherMage: a modifier")? as i8;
                }
                e.p[SUM] = sum_of_options(&shown).ok_or("WeatherMage: no sum shows the weather dialog's options")?;
            }
            Some("informationOkay") if d.and_then(|v| v.get("text")).and_then(Value::as_str) == Some("Weather Mage") => {
                e.p[SUM] = kept_sum(7);
            }
            other => return Err(format!("WeatherMage waits with another dialog open ({other:?})")),
        }
        return Ok(());
    }
    let key = |k: &str| d.and_then(|v| v.get(k));
    let text = |k: &str| key(k).and_then(Value::as_str);
    let id = text("dialogId");
    match e.step {
        StepId::MoveDodge => {
            use ffb_fast::steps::move_dodge::{ARM_BAR_CHOICE, ARM_BAR_MASK, ARM_BAR_WAIT, ROLL};
            if id == Some("playerChoice") && text("playerChoiceMode") == Some("armBar") && e.p[ROLL] & (ARM_BAR_CHOICE | ARM_BAR_MASK) == 0 {
                e.p[ROLL] |= ARM_BAR_WAIT;
            }
        }
        // The apothecary's choice between two casualty results (a WAIT_FOR_APOTHECARY_USE with
        // the apothecary type chosen): the engine keeps the second result outside its JSON
        // (`apothecary_choice_pending`), its dialog shows it as `playerStateNew` (m33: before,
        // `enter_view` refused the wait and `compare_view` skipped `ST_NEW`).
        StepId::Apothecary => {
            use ffb_fast::steps::apothecary::{new_code, status, STATE, ST_NEW, ST_NEW_SHIFT, ST_STATUS, ST_TYPE};
            if e.p[STATE] & ST_STATUS == status::WAIT_FOR_APOTHECARY_USE && e.p[STATE] & ST_TYPE != 0 {
                if id != Some("apothecaryChoice") {
                    return Err(format!("Apothecary: the result choice waits with another dialog open ({id:?})"));
                }
                let new = key("playerStateNew").and_then(Value::as_i64).ok_or("Apothecary: the choice dialog has no new state")?;
                let code = new_code((new & 0xff) as u32);
                if code == 0 {
                    return Err(format!("Apothecary: the choice dialog's new state {new}"));
                }
                e.p[STATE] = (e.p[STATE] & !ST_NEW) | code << ST_NEW_SHIFT;
            }
        }
        StepId::LookIntoMyEyes => {
            use ffb_fast::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK;
            if id == Some("informationOkay") && text("text") == Some("Look Into My Eyes") {
                e.phase |= PH_ACK;
            }
        }
        StepId::ApothecaryMultiple => {
            use ffb_fast::steps::multi_block::apothecary_multiple::{load_keyword_question, W, ACTING, RESULTS};
            let mut w = W { e: *e, c: cont.unwrap_or(Entry::new(StepId::ApothecaryMultiple)) };
            let r = (|| -> Result<(), String> {
            let e = &mut w;
            // `acting_team` is loaded from the step's unsaved fields (m34, `load_unsaved`); at
            // the apothecaries question the engine's prompt names the step's team, which must
            // agree.
            if let Ok(Some(p)) = prompt {
                if p.get("type").and_then(Value::as_str) == Some("useApothecaries") {
                    let team = p.get("team_id").and_then(Value::as_str).ok_or("ApothecaryMultiple: the prompt has no team")?;
                    let home = map.home_team(team).ok_or("ApothecaryMultiple: the prompt's team is not in the match")? != 0;
                    if (home == pos.g.home_playing) != (e.p[RESULTS + 1] & ACTING != 0) {
                        return Err("ApothecaryMultiple: the apothecaries prompt's team is not the step's acting team".into());
                    }
                }
            }
            // (m37 r12) The pastries the apothecaries dialog offers (`inducementType` of a
            // description): the result each was offered for.
            if id == Some("useApothecaries") {
                use ffb_fast::steps::multi_block::apothecary_multiple::load_pastries_offer;
                for desc in key("injuryDescriptions").and_then(Value::as_array).ok_or("ApothecaryMultiple: the dialog has no descriptions")? {
                    if desc.get("inducementType").is_some_and(|t| !t.is_null()) {
                        let player = desc.get("playerId").and_then(Value::as_str).and_then(|p| map.slot(p)).ok_or("ApothecaryMultiple: a description's player")?;
                        if !load_pastries_offer(e, player) {
                            return Err("ApothecaryMultiple: the dialog offers the pastries for no waiting knock-out".into());
                        }
                    }
                }
            }
            // (m37 r12) The RAISE_DEAD position question of the raising team (the step team's
            // opponents): the step's results are applied and its JSON shows none.
            if id == Some("selectPosition") {
                use ffb_fast::steps::multi_block::apothecary_multiple::load_raise_question;
                let team = text("teamId").ok_or("ApothecaryMultiple: the position question has no team")?;
                let home = map.home_team(team).ok_or("ApothecaryMultiple: the position question's team is not in the match")? != 0;
                if !load_raise_question(pos, e, home) {
                    return Err("ApothecaryMultiple: the position question does not load (results held, or not the raising team)".into());
                }
            }
            if id == Some("selectKeyword") {
                let player = text("playerId").and_then(|p| map.slot(p)).ok_or("ApothecaryMultiple: the keyword question's player")?;
                let mut keywords = 0u64;
                for k in key("keywords").and_then(Value::as_array).ok_or("ApothecaryMultiple: the keyword question's keywords")? {
                    let i = k.as_str().and_then(|n| map.keyword(n)).ok_or("ApothecaryMultiple: a keyword of the question is not held")?;
                    keywords |= 1 << i;
                }
                if !load_keyword_question(pos, e, player, keywords) {
                    return Err("ApothecaryMultiple: no attacker offers the keyword question's keywords".into());
                }
            }
            Ok(())
            })();
            r?;
            *e = w.e;
            if w.cont_used() {
                let mut c = w.c;
                c.flags |= ffb_fast::stack::F_CONT;
                *cont = Some(c);
            }
        }
        _ => {}
    }
    Ok(())
}

/// m34: the keyword question's players (`StackView::getting_even`, the engine's whole
/// `gettingEvenResults`): the first is the one the dialog names, which `dialog_loads` loaded;
/// the others wait behind him (`apothecary_multiple::load_waiting_behind`). A waiting
/// ApothecaryMultiple outside the question holds none. (m37 r15) With the waiting step's
/// continuation entry, which it may fill (more than three players waiting).
pub(crate) fn getting_even_loads_cont(
    getting_even: &Result<Vec<(ffb_fast::board::Slot, u64)>, String>,
    pos: &ffb_fast::state::Position,
    entry: &mut Entry,
    cont: &mut Option<Entry>,
) -> Result<(), String> {
    use ffb_fast::steps::multi_block::apothecary_multiple::W;
    if entry.step != StepId::ApothecaryMultiple {
        return Ok(());
    }
    let mut w = W { e: *entry, c: cont.unwrap_or(Entry::new(StepId::ApothecaryMultiple)) };
    getting_even_loads_w(getting_even, pos, &mut w)?;
    *entry = w.e;
    if w.cont_used() {
        let mut c = w.c;
        c.flags |= ffb_fast::stack::F_CONT;
        *cont = Some(c);
    }
    Ok(())
}

fn getting_even_loads_w(
    getting_even: &Result<Vec<(ffb_fast::board::Slot, u64)>, String>,
    pos: &ffb_fast::state::Position,
    e: &mut ffb_fast::steps::multi_block::apothecary_multiple::W,
) -> Result<(), String> {
    use ffb_fast::steps::multi_block::apothecary_multiple::{keyword_question, load_waiting_behind, PH_KEYWORD_ASKED};
    let list = getting_even.as_ref().map_err(Clone::clone)?;
    // (m37 r12) Behind the position question: every getting-even player waits.
    {
        use ffb_fast::steps::multi_block::apothecary_multiple::{load_waiting_behind_raise, PH_RAISE_ASKED};
        if e.phase & PH_RAISE_ASKED != 0 {
            return if load_waiting_behind_raise(pos, e, list) {
                Ok(())
            } else {
                Err("ApothecaryMultiple: the players waiting behind the position question do not load".into())
            };
        }
    }
    if e.phase & PH_KEYWORD_ASKED == 0 {
        return if list.is_empty() { Ok(()) } else { Err("ApothecaryMultiple: getting-even players outside the keyword question".into()) };
    }
    let Some((&first, behind)) = list.split_first() else { return Err("ApothecaryMultiple: the keyword question with no getting-even player".into()) };
    if keyword_question(pos, e) != Some(first) {
        return Err("ApothecaryMultiple: the dialog's player is not the first getting-even player".into());
    }
    if !load_waiting_behind(pos, e, behind) {
        return Err("ApothecaryMultiple: the players waiting behind the keyword question do not load".into());
    }
    Ok(())
}

/// The `Entry::phase` bits of a GoForIt entry loaded from JSON (`go_for_it::BUILT`, with
/// `BALL_AND_CHAIN` for the step given BALL_AND_CHAIN_GFI), from the two steps that run after
/// it; 0 when they do not say. A sequence's steps lie together on the stack in their order
/// (later pushes go on top), and the BB2025 generators that add a GoForIt are four
/// (`ffb-engine/src/step/generator/bb2025/`):
///
/// - `move_.rs` and `blitz_move.rs`: GO_FOR_IT, GO_FOR_IT (ball and chain),
///   STEADY_FOOTING [label STEADY_FOOTING], TENTACLES;
/// - `blitz_block.rs`: GO_FOR_IT, STEADY_FOOTING [STEADY_FOOTING], FOUL_APPEARANCE;
/// - `block.rs`: GO_FOR_IT (ball and chain), STEADY_FOOTING [STEADY_FOOTING],
///   BLOCK_BALL_AND_CHAIN.
fn go_for_it_kind(next: Option<&Entry>, after: Option<&Entry>) -> u8 {
    use ffb_fast::enums::Label;
    use ffb_fast::steps::go_for_it::{BALL_AND_CHAIN, BUILT};
    let (Some(next), Some(after)) = (next, after) else { return 0 };
    if next.step == StepId::GoForIt {
        // The first of the two of a move sequence, if the second is one.
        return if after.step == StepId::SteadyFooting && after.label == Label::STEADY_FOOTING { BUILT } else { 0 };
    }
    if next.step != StepId::SteadyFooting || next.label != Label::STEADY_FOOTING {
        return 0;
    }
    match after.step {
        StepId::Tentacles | StepId::BlockBallAndChain => BUILT | BALL_AND_CHAIN,
        StepId::FoulAppearance => BUILT,
        _ => 0,
    }
}

pub(crate) fn enter(g: &GameState, seed: u64, map: &SlotMap) -> Result<Fast, String> {
    enter_view(&View::live(g, map), seed, map)
}

/// [`enter_view`]'s ResolvePass refusal: a ResolvePass waits or is on the stack while the
/// thrower (no bomb) is not on the team the turn mode expects (the playing team, the other one
/// in DUMP_OFF; an interception keeps the old mode in `pass_old_turn_mode`).
fn resolve_pass_unloadable(pos: &ffb_fast::state::Position, current: &Entry, stack: &Stack) -> bool {
    use ffb_fast::enums::{PlayerAction, TurnMode};
    let held = current.step == StepId::ResolvePass || stack.entries().iter().any(|e| e.step == StepId::ResolvePass);
    let mode = match (pos.g.turn_mode, pos.g.pass_old_turn_mode) {
        (TurnMode::Interception, Some(old)) => old,
        (m, _) => m,
    };
    let bomb = matches!(pos.g.thrower_action, Some(PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb));
    let thrower = pos.g.thrower;
    held && !bomb
        && thrower != ffb_fast::board::NO_SLOT
        && ffb_fast::board::is_home_slot(thrower) != (pos.g.home_playing != (mode == TurnMode::DumpOff))
}

/// (m37 r12) The reconversion check of a native decision: at a decision where the conversion
/// works something out that the engine's JSON does not carry (the action of a ResetToMove below
/// it after an Animal Savagery lash out, [`lash_out_reset_action`]), the engine's view is
/// converted again and must give the fast core's own position and machine; `Some`: how it
/// differs (or why it was refused). Elsewhere nothing is done.
fn reconversion_differs(view: &View, f: &Fast, seed: u64, map: &SlotMap) -> Option<String> {
    let pos = &f.ctx.pos;
    let due = pos.acting.used_skills.has(ffb_fast::enums::SkillId::AnimalSavagery)
        && f.m.stack.entries().iter().any(|e| e.step == StepId::ResetToMove);
    if !due {
        return None;
    }
    let again = match enter_view(view, seed, map) {
        Ok(g) => g,
        Err(why) => return Some(format!("refused: {why}")),
    };
    if !ffb_fast::fastpath::same_position(pos, &again.ctx.pos) {
        return Some("the position".into());
    }
    // The ResetToMove entries (their phase holds the action). Other phases the JSON does not show
    // (a CatchScatterThrowIn's, a ResolvePass's interception below the lash out) are the
    // conversion's own business at an entry, not this check's.
    let resets = |m: &ffb_fast::machine::Machine<ffb_fast::rules::Action>| {
        let mut out = [0u8; 4];
        let mut n = 0;
        for e in m.stack.entries().iter().filter(|e| e.step == StepId::ResetToMove) {
            if n < out.len() {
                out[n] = e.phase;
            }
            n += 1;
        }
        (n, out)
    };
    if resets(&f.m) != resets(&again.m) {
        return Some(format!("the ResetToMove action: native {:?}, converted {:?}", resets(&f.m), resets(&again.m)));
    }
    None
}

/// (m37 round 11) The action `StepResetToMove` holds below a decision (no JSON key), with the
/// option `animalSavageryLashOutEndsActivation` off and Animal Savagery used in this
/// activation; `None`: it holds none.
///
/// The one publisher of RESET_PLAYER_ACTION is the lash out's `fallback_action` arm
/// (`AnimalSavageryBehaviour::lash_out`, last branch) for a lash out at the team-mate to throw
/// or to hand to (`hit_target_team_mate`), not at a team-mate holding the ball (`end_turn`), with
/// an action; it publishes USE_ALTERNATE_LABEL with it, which the activation's GotoLabel stores
/// (`useAlternateLabel`, in its JSON) and which no step between the lash out and that GotoLabel
/// takes. Every wait of the lashed-out player's injury (SteadyFooting, HandleDropPlayerContext,
/// Apothecary, CatchScatterThrowIn) lies above that GotoLabel. The other publishers of
/// USE_ALTERNATE_LABEL there: the lash out at an opponent (the game's defender, which the lash
/// out sets to the victim, is an opponent then) and `AnimalSavageryControlCommand` for a lash out
/// at a team-mate holding the ball, which also ends the turn (the drop context's `end_turn`,
/// which the sequence's EndPassing / EndThrowTeamMate stores as `endTurn`). So the action is held
/// exactly when the GotoLabel below the decision holds `useAlternateLabel`, the game's defender
/// is a team-mate of the acting player, and the sequence's end step holds no `endTurn`; it is
/// `fallback_action` of the acting player's action, which nothing changes before the
/// ResetToMove runs.
fn lash_out_reset_action(pos: &ffb_fast::state::Position, entries: &[ffb_fast::stack::Entry]) -> Option<ffb_fast::enums::PlayerAction> {
    use ffb_fast::board::{is_home_slot, NO_SLOT};
    use ffb_fast::enums::PlayerAction as A;
    let alt = entries
        .iter()
        .rev()
        .find(|e| e.step == StepId::GotoLabel)
        .is_some_and(|e| e.p[ffb_fast::rules::goto_label::USE_ALTERNATE] != 0);
    let (slot, victim) = (pos.acting.slot, pos.g.defender);
    if !alt || slot == NO_SLOT || victim == NO_SLOT || is_home_slot(slot) != is_home_slot(victim) {
        return None;
    }
    let end_turn = entries.iter().any(|e| match e.step {
        StepId::EndPassing => e.p[ffb_fast::steps::end_passing::FLAGS] & ffb_fast::steps::end_passing::F_END_TURN != 0,
        StepId::EndThrowTeamMate => {
            e.p[ffb_fast::steps::end_throw_team_mate::FLAGS] & ffb_fast::steps::end_throw_team_mate::F_END_TURN != 0
        }
        _ => false,
    });
    if end_turn {
        return None;
    }
    match pos.acting.action {
        Some(A::KickTeamMate | A::KickTeamMateMove) => Some(A::KickTeamMateMove),
        Some(A::HandOver | A::HandOverMove) => Some(A::HandOverMove),
        Some(A::Pass | A::PassMove) => Some(A::Pass),
        Some(A::ThrowTeamMate | A::ThrowTeamMateMove) => Some(A::ThrowTeamMateMove),
        _ => None,
    }
}

/// [`enter`] at a view of the engine.
pub(crate) fn enter_view(view: &View, seed: u64, map: &SlotMap) -> Result<Fast, String> {
    let sv = view.stack.as_ref().as_ref().map_err(Clone::clone)?;
    let (mut stack, current) = sv.loaded.clone()?;
    let pushback_raws = take_pushback_raw(&mut stack);
    let mut current = current.ok_or("no waiting step")?;
    if !rules::ported(current.step) {
        return Err(format!("{:?}", current.step));
    }
    // The waiting step is also the stack top: only Swarming's wait does that
    // (`F_SELF_ON_STACK`).
    if sv.self_on_stack {
        if current.step != StepId::Swarming {
            return Err("self on stack".into());
        }
        current.flags |= ffb_fast::machine::F_SELF_ON_STACK;
    }
    // `StepBuyInducements`: the gold the teams spent, the prayers they bought and a bought
    // Josef Bugman are loaded (`load_unsaved`, m34). The fast step's leave relies on empty
    // inducement sets (it grants Bribery and Corruption into nothing and holds the bought
    // Josef Bugman in its own bits only), so a waiting step with an inducement in a team's set
    // is not entered: a limit of the fast step, not a field the recording lacks.
    if current.step == StepId::BuyInducements && view.inducements {
        return Err("BuyInducements with an inducement in a team's set".into());
    }
    // `StepTrapDoor::entering_square_ids` is loaded (`load_unsaved`, m34), and its order
    // (`trap_door::order_cont`, m37 r16) up to ORDER_MAX players: a TrapDoor with more distinct
    // entering players than that is refused at entry (class c), as its order does not fit.
    if trap_door_order_cut(&stack) {
        return Err("TrapDoor: more entering players than the order holds (refused at entry)".into());
    }
    // `StepInitFeeding::end_player_action` has no JSON key. The EndPlayerAction generator gives
    // it to the step, whose pusher has left the stack; `StepEndPassing` passes its own flag
    // (false for a hungry thrower), every other pusher `true`, so the stack does not say
    // which. An InitFeeding that waits, or that lies below a waiting step of its sequence,
    // cannot be loaded.
    if current.step == StepId::InitFeeding || stack.entries().iter().any(|e| e.step == StepId::InitFeeding) {
        return Err("InitFeeding.endPlayerAction is not in the stack JSON".into());
    }
    // `StepEndBomb::bomb_exploded` is loaded (`load_unsaved`, m34).
    // The two results of the apothecary's choice prompt are outside the step's JSON; the second
    // is loaded from the engine's dialog (`dialog_loads`, m33).
    // `StepPassBlock`'s window keeps the thrower's old player state (and, during a dump-off,
    // the interrupted acting player, defender and target selection) with no JSON key: a
    // PassBlock whose window runs (it holds the old turn mode) cannot be loaded.
    {
        use ffb_fast::steps::pass_steps::pass_block::OLD_TURN_MODE;
        if current.step == StepId::PassBlock && current.p[OLD_TURN_MODE] != 0
            || stack.entries().iter().any(|e| e.step == StepId::PassBlock && e.p[OLD_TURN_MODE] != 0)
        {
            return Err("PassBlock: the thrower's old player state is not in the stack JSON".into());
        }
    }
    // `StepResolvePass::interception_successful` / `interceptor_id` have no JSON key: its own
    // StepIntercept publishes them in the same run of steps. But the Intercept of a pass a pass
    // blocker throws inside the window reaches the ResolvePass of the interrupted pass below it
    // too (no step consumes them); once the window has closed, that pass goes on with the
    // blocker as its thrower, who is then not on the team the mode expects (the playing team,
    // the other one in DUMP_OFF; amazon v undead 62010 d61). A ResolvePass then cannot be loaded.
    if view.pos.as_ref().is_ok_and(|pos| resolve_pass_unloadable(pos, &current, &stack)) {
        return Err("ResolvePass: an interception a pass blocker's pass published is not in the stack JSON".into());
    }
    // `StepEndSelecting::move_start` is loaded (`load_unsaved`, m34).
    // `StepResetToMove::action` has no JSON key (the engine step writes no fields). Only the
    // Animal Savagery of its own sequence's activation sets it, and that runs after the first
    // step of the sequence has stopped waiting: below a waiting InitThrowTeamMate the one
    // ResetToMove holds none.
    //
    // And in a game with the option `animalSavageryLashOutEndsActivation` on, no ResetToMove
    // ever holds one. The argument:
    // 1. `StepResetToMove::action` starts `None` (`new`), no sequence generator gives the step
    //    a parameter, and the step's only writer is `set_parameter(ResetPlayerAction)`.
    // 2. The engine publishes `StepParameter::ResetPlayerAction` at one place only:
    //    `AnimalSavageryBehaviour::lash_out` (`skill_behaviour/bb2025/animal_savagery_behaviour.rs`),
    //    in the last arm of `if end_turn {..} else if is_bb2025 && is_option_enabled(game,
    //    ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION) {..} else {..}`. In a BB2025 game with the
    //    option on that arm is never reached.
    // 3. The engine writes that option only when the game is built (`driver.rs`, the options
    //    the constructor is given); no step and no command changes it. So the option read at
    //    this decision is the option of every earlier lash-out of the game.
    //
    // (m37 round 11) With the option off, a ResetToMove below the decision may hold the action
    // a lash out of this activation reset (the waits of the lashed-out player's injury come
    // before it runs). It is worked out from the stack JSON and the position
    // (`lash_out_reset_action`), so the stack is entered with it.
    if let Ok(pos) = view.pos.as_ref() {
        let off = pos.g.options & ffb_fast::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION == 0;
        if off && pos.acting.used_skills.has(ffb_fast::enums::SkillId::AnimalSavagery) {
            if let Some(a) = lash_out_reset_action(pos, stack.entries()) {
                if let Some(e) = stack.entries_mut().iter_mut().rev().find(|e| e.step == StepId::ResetToMove) {
                    e.phase = a as u8 + 1;
                }
            }
        }
    }
    // The coach setting `setting.dodgeBlock` (read by StepBlockDodge) is not in the position:
    // the fast core plays the game without one.
    if view.dodge_block {
        return Err("a coach has the setting dodgeBlock".into());
    }
    let mut pos = view.pos.clone()?;
    // (m37) The single refusal at entry for class (c) (`ffb_fast::entry`).
    if let Some(why) = ffb_fast::entry::class_c(&pos) {
        return Err(format!("refused at entry (class c): {why}"));
    }
    // The alternate results the StepSteadyFooting contexts carry (`Scalars::modified`).
    pos.g.modified = sv.modified.clone()?;
    // `StepPushback::pushback_stack` (no JSON key) while a pushback square is locked: the one
    // stack of pushes the position admits (`pushback::loaded_chains_full`), else the step is
    // not entered. (m37 r14) What the entry does not hold (a chain past CHAIN_MAX, the answers
    // of maps of more than two players) goes into its continuation entries, on top of the
    // stack (`stack::F_CONT`).
    if current.step == StepId::Pushback {
        let held = pushback_held(&pos, &mut current, &pushback_raws, None)?;
        let (es, n) = held.entries();
        for c in &es[..n] {
            if !stack.push(*c) {
                return Err("stack overflow".into());
            }
        }
    }
    // The RAISE_DEAD position prompt (`handle_rip_raise` with several raise positions): the
    // engine keeps no field for it, and the step's JSON shows its result as it was applied. An
    // Apothecary step waits with a RIP result past the regeneration mark, with none of the
    // statuses of its other waits (WAIT_FOR_APOTHECARY_USE, WAIT_FOR_GETTING_EVEN, the pastries
    // and the Igor offer, which do not load), only there; the fast step waits there with
    // `PH_RAISE_ASKED`, when the raising team's candidates are held.
    {
        use ffb_fast::steps::apothecary::{status, PH_RAISE_ASKED, RESULT, STATE, ST_PASSED, ST_STATUS};
        if current.step == StepId::Apothecary
            && current.p[STATE] & ST_PASSED != 0
            && matches!(current.p[STATE] & ST_STATUS, status::FRESH | status::DO_NOT_USE_APOTHECARY | status::RESULT_CHOICE)
        {
            if let Some(i) = ffb_fast::injury::Injury::of_words(current.p[RESULT], current.p[RESULT + 1]) {
                let t = ffb_fast::board::is_home_slot(i.defender) as usize;
                let r = pos.players.raise();
                if i.base == ffb_fast::pstate::RIP && r.held[t] && r.n[t] > 1 && !pos.g.raised[t] {
                    current.phase |= PH_RAISE_ASKED;
                }
            }
        }
    }
    // `StepBribes` holds the argue choice, the argue result and FOULER_HAS_BALL outside its
    // JSON (`unsaved_json` only): a waiting Bribes step is loaded when the position tells
    // them (`bribes::load_waiting`). (Below a waiting step it has not run yet and holds none.)
    if current.step == StepId::Bribes && !ffb_fast::steps::bribes::load_waiting(&pos, &mut current) {
        return Err("Bribes: the argue state is not in the stack JSON".into());
    }
    // What only the engine's open dialog shows (`dialog_loads`): the Arm Bar wait, the
    // defender's die, `StepLookIntoMyEyes::awaiting_ack`, the keyword question.
    // And from the engine's prompt: the BlockRoll prompt half, the AllYouCanEat offer.
    // (m37 r15) With the waiting step's continuation entry from the stack top.
    let mut cont = take_cont_of(&mut stack, current.step);
    dialog_loads_cont(&view.dialog, &view.prompt, &pos, &mut current, &mut cont, map)?;
    getting_even_loads_cont(&sv.getting_even, &pos, &mut current, &mut cont)?;
    if cont.is_some_and(|c| !stack.push(c)) {
        return Err("stack overflow".into());
    }
    // `StepInitPunt::punt_to_crowd` has no JSON key. It is decided without a question for a
    // punter off the boundary; on it, a waiting step may wait for the answer or hold it (`false`,
    // at the square). A waiting InitPunt whose punter stands on the boundary is not entered.
    if current.step == StepId::InitPunt {
        let slot = pos.acting.slot;
        let at = if slot == ffb_fast::board::NO_SLOT { ffb_fast::geom::Coord::NONE } else { pos.board.coord(slot) };
        if at.is_some() && (at.y == 0 || at.y == 14 || at.x == 0 || at.x == 25) {
            return Err("InitPunt: the punt-to-crowd answer is not in the stack JSON".into());
        }
    }
    let dice = SeededDice::resume(seed, view.calls, view.collections.clone()?);
    Ok(Fast { m: Machine::at_decision(stack, current), ctx: Ctx { pos, dice, path: sv.path.clone()? } })
}

/// The fast core against the engine at a decision both reached.
pub(crate) fn compare(g: &GameState, f: &Fast, map: &SlotMap) -> Result<(), String> {
    compare_view(&View::live(g, map), f, map)
}

/// [`compare`] at a view of the engine.
pub(crate) fn compare_view(view: &View, f: &Fast, map: &SlotMap) -> Result<(), String> {
    let mut want = view.pos.clone()?;
    // StepPassBlock's saved states, from its JSON; the team is the one that did not throw when
    // the window opened (the engine keys the saved states by player id). Inside the window that
    // is the playing team (PASS_BLOCK swaps the turn to it; in DUMP_OFF_PASS_BLOCK it already
    // plays), also after a pass blocker declares a pass of his own and becomes the thrower.
    {
        let sv = view.stack.as_ref().as_ref().map_err(Clone::clone)?;
        if let Some((states, saved)) = sv.pass_block.clone()? {
            want.pass_block.states = states;
            // The engine saves one state per player of the opposing team's roster (in roster
            // order): where the rosters differ in size, that count names the team. Otherwise the
            // turn mode does; an interception inside the window keeps the window's mode in the
            // pass state (`pass_old_turn_mode`).
            let mode = match (want.g.turn_mode, want.g.pass_old_turn_mode) {
                (ffb_fast::enums::TurnMode::Interception, Some(old)) => old,
                (m, _) => m,
            };
            let [home_n, away_n] = want.g.team_players;
            want.pass_block.home = if home_n != away_n && (saved == usize::from(home_n) || saved == usize::from(away_n)) {
                saved == usize::from(home_n)
            } else if ffb_fast::moves::is_pass_block(mode) {
                want.g.home_playing
            } else {
                want.g.thrower != ffb_fast::board::NO_SLOT && !ffb_fast::board::is_home_slot(want.g.thrower)
            };
        }
        want.g.modified = sv.modified.clone()?;
    }
    let d = diff(&want, &f.ctx.pos, map);
    if !d.is_empty() {
        return Err(d.join("; "));
    }
    if f.ctx.dice.calls != view.calls {
        return Err(format!("dice calls: engine {} fast {}", view.calls, f.ctx.dice.calls));
    }
    if f.ctx.dice.java_seed() != view.collections.clone()? {
        return Err("collections stream differs".into());
    }
    let sv = view.stack.as_ref().as_ref().map_err(Clone::clone)?;
    // `StepPushback::pushback_stack` (no JSON key): with a locked pushback square the engine's
    // stack is one the position admits (`pushback::loaded_chains`); the fast step's must be
    // among them (it is the only one when one fits). Without a locked square it is empty, and
    // the fast step's must be too (the loaded word is 0).
    // (m37 r14) The step's continuation entries (`stack::F_CONT`, on top of the fast stack) are
    // compared as the engine's step loads into them (`pushback_held`), and left out of the
    // stack comparison.
    let (stack, current) = sv.loaded.as_ref().map_err(Clone::clone)?;
    let mut stack = stack.clone();
    let pushback_raws = take_pushback_raw(&mut stack);
    let mut engine_current = match current.as_ref() {
        None => None,
        Some(a) => {
            use ffb_fast::steps::pushback::{chain_of, Held, C_ROOT};
            let mut a = *a;
            if a.step == StepId::Pushback {
                let fast = f.m.current().filter(|b| b.step == StepId::Pushback);
                let fh = Held::of_stack(&f.m.stack);
                let prefer = fast.map(|b| chain_of(b, &fh));
                let mut held = pushback_held(&want, &mut a, &pushback_raws, prefer)?;
                // The root of a multiple block's chain whose first pushed player is not the
                // game's defender is not in the engine's JSON: the fast step's is taken when a
                // player stands there.
                if let Some(root) = fh.chain.map(|c| c.p[C_ROOT]).filter(|r| *r != 0) {
                    if want.board.player_at(ffb_fast::geom::Coord::from_index((root - 1) as usize)) != ffb_fast::board::NO_SLOT {
                        let c = held.chain.get_or_insert(fh.chain.unwrap_or(Entry::new(StepId::Pushback)));
                        c.p[C_ROOT] = root;
                    }
                }
                if fast.is_some() && held != fh {
                    return Err(format!("Pushback continuation: engine {held:?} fast {fh:?}"));
                }
                // (m37 r15) `FFB_FAST_REACH`: one line on stderr per compared decision at which
                // the fast step holds a continuation (for counting what a run reached:
                // `docs/fast/tools/probe_count.py <output> FFB_FAST_REACH`).
                if reach() && fast.is_some() {
                    if let Some(c) = fh.chain {
                        if c.p[ffb_fast::steps::pushback::C_MORE] > 0 {
                            eprintln!("FFB_FAST_REACH pushback chain past the entry ({} more)", c.p[ffb_fast::steps::pushback::C_MORE]);
                        }
                        if c.p[C_ROOT] != 0 {
                            eprintln!("FFB_FAST_REACH pushback root held");
                        }
                    }
                    if fh.answers.is_some() {
                        eprintln!("FFB_FAST_REACH pushback answers past the entry");
                    }
                }
            }
            Some(a)
        }
    };
    // What only the engine's open dialog shows, as `enter_view` loads it.
    if let Some(a) = engine_current.as_mut() {
        // (m37 r15) With the waiting step's continuation entry from the stack top.
        let mut cont = take_cont_of(&mut stack, a.step);
        dialog_loads_cont(&view.dialog, &view.prompt, &want, a, &mut cont, map)?;
        getting_even_loads_cont(&sv.getting_even, &want, a, &mut cont)?;
        if cont.is_some_and(|c| !stack.push(c)) {
            return Err("stack overflow".into());
        }
    }
    // The squares matter only while a step holds a path (the payloads say which do).
    let want = sv.path.clone()?;
    if !want.is_empty() && want != f.ctx.path {
        return Err(format!("move stack: engine {:?} fast {:?}", want.as_slice(), f.ctx.path.as_slice()));
    }
    // Every payload word is compared: what the engine steps hold outside their JSON is loaded
    // from the recording (`load_unsaved`, m34), so no field is skipped.
    // (m37 r15) An entry with its continuation entry (ApothecaryMultiple's results past the
    // third; `None`: it has none, read as empty).
    let seen = |e: &Entry, c: Option<&Entry>| {
        let mut p = (e.p, [0i16; ffb_fast::stack::PAYLOAD]);
        // `StepApothecaryMultiple` before its start: the results it reads (`read_view`).
        if e.step == StepId::ApothecaryMultiple {
            use ffb_fast::steps::multi_block::apothecary_multiple as am;
            let w = am::W { e: *e, c: c.copied().unwrap_or(Entry::new(StepId::ApothecaryMultiple)) };
            let v = am::read_view(&f.ctx.pos, &w);
            p = (v.e.p, v.c.p);
        }
        // EndTurn's sets past team slot 16 (`end_turn::CONT_SETS`).
        if e.step == StepId::EndTurn {
            p.1 = c.map_or([0; ffb_fast::stack::PAYLOAD], |c| c.p);
        }
        // (m37 r16) TrapDoor: the door bits where they decide, from the step's bits or the
        // engine's order (`trap_door::canonical`); the order entry itself is not compared.
        if e.step == StepId::TrapDoor {
            p.0 = ffb_fast::steps::trap_door::canonical(&f.ctx.pos, e, c.map(std::slice::from_ref).unwrap_or(&[]));
        }
        p
    };
    // The `Entry::phase` bits the JSON does carry: whether `usingDivingTackle` holds a value
    // (the engine writes the key only then).
    let decided = |e: &Entry| match e.step {
        StepId::DivingTackle => e.phase & ffb_fast::steps::diving_tackle::DECIDED,
        StepId::MoveDodge => e.phase & ffb_fast::steps::move_dodge::DT_SET,
        // Which of the step's six optional booleans hold a value, and `isHomeTurnEnding` (from
        // the unsaved fields, m37 r9).
        StepId::EndTurn => {
            use ffb_fast::steps::end_turn::{PH_ENDING_HOME, PH_ENDING_SET, PH_LOADED};
            e.phase & (PH_LOADED | PH_ENDING_SET | PH_ENDING_HOME)
        }
        // Whether the block keys are consumed after each evaluation.
        StepId::BlockRollMultiple => e.phase & ffb_fast::steps::multi_block::block_roll_multiple::PH_CONSUME,
        // The block defender (`blockDefenderId`, slot + 1).
        StepId::EndSelecting => e.phase,
        // The high bits of the knocked-down set (`end_blocking::knocked_set`).
        StepId::EndBlocking => e.phase,
        // From the engine's open dialog (`dialog_loads`): the defender's die, the information
        // dialog, the keyword question (with the regeneration mark of the JSON).
        StepId::BlockRoll => e.phase & ffb_fast::steps::block_roll::PH_PROMPT,
        StepId::LookIntoMyEyes => e.phase & ffb_fast::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK,
        // (m37 r10) The skill question of the two negative-trait steps (`dialog_loads`).
        StepId::UnchannelledFury => e.phase & ffb_fast::steps::unchannelled_fury::PH_FURY,
        StepId::AnimalSavagery => e.phase & ffb_fast::steps::animal_savagery::PH_PRIMAL,
        StepId::ApothecaryMultiple => {
            use ffb_fast::steps::multi_block::apothecary_multiple::{PH_KEYWORD_ASKED, PH_OFFER, PH_PRE0, PH_RAISE_ASKED, PH_REGEN_DONE};
            e.phase & (PH_KEYWORD_ASKED | PH_RAISE_ASKED | PH_REGEN_DONE | 7 * PH_OFFER | PH_PRE0)
        }
        _ => 0,
    };
    // The offer marks of the continuation (its phase holds nothing else).
    // (m37 r16) Only ApothecaryMultiple's: TrapDoor's order entry is read through `seen`.
    let decided_c = |c: Option<&Entry>| {
        c.filter(|c| c.step == StepId::ApothecaryMultiple).map_or(0, |c| c.phase & 7 * ffb_fast::steps::multi_block::apothecary_multiple::PH_OFFER)
    };
    let same = |a: &Entry, ac: Option<&Entry>, b: &Entry, bc: Option<&Entry>| {
        a.step == b.step
            && a.label == b.label
            && (!rules::ported(a.step) || (seen(a, ac) == seen(b, bc) && decided(a) == decided(b) && decided_c(ac) == decided_c(bc)))
    };
    // (m37 r15) The continuation entries are left out of the stacks and compared with their
    // step: the one right below a step's entry is its (a step not yet started); the ones on top
    // are the waiting step's.
    let top_cont = |es: &[Entry], step: Option<StepId>| -> Option<Entry> {
        es.last()
            .filter(|t| t.flags & ffb_fast::stack::F_CONT != 0 && Some(t.step) == step && matches!(t.step, StepId::ApothecaryMultiple | StepId::EndTurn))
            .copied()
    };
    let fold = |es: &[Entry]| -> Vec<(Entry, Option<Entry>)> {
        let mut out = Vec::new();
        for (i, t) in es.iter().enumerate() {
            if t.flags & ffb_fast::stack::F_CONT != 0 {
                continue;
            }
            let c = i.checked_sub(1).map(|j| es[j]).filter(|c| c.flags & ffb_fast::stack::F_CONT != 0 && c.step == t.step);
            out.push((*t, c));
        }
        out
    };
    let engine_cont = top_cont(stack.entries(), engine_current.as_ref().map(|a| a.step));
    let fast_cont = top_cont(f.m.stack.entries(), f.m.current().map(|b| b.step));
    if reach() {
        // (m37 r18) The grant list's entries the fast position holds.
        let players = &f.ctx.pos.players;
        match (players.grant(), players.wisdom()) {
            (Some(g), Some(_)) => eprintln!("FFB_FAST_REACH grant list: {:?} and a Wisdom grant", g.skill),
            (Some(g), None) => eprintln!("FFB_FAST_REACH grant list: {:?}", g.skill),
            (None, Some(_)) => eprintln!("FFB_FAST_REACH grant list: a Wisdom grant"),
            (None, None) => {}
        }
        let below = f.m.stack.entries().iter().filter(|e| e.flags & ffb_fast::stack::F_CONT != 0 && e.step == StepId::ApothecaryMultiple).count();
        if fast_cont.is_some() {
            eprintln!("FFB_FAST_REACH apothecary multiple waiting with a fourth result");
        } else if below > 0 {
            eprintln!("FFB_FAST_REACH apothecary multiple on the stack with a fourth result");
        }
        if let Some(b) = f.m.current().filter(|b| b.step == StepId::ApothecaryMultiple) {
            use ffb_fast::steps::multi_block::apothecary_multiple as am;
            let w = am::W::of_stack(b, &f.m.stack);
            let held = (0..am::MAX).filter(|i| am::result(&w, *i).is_some()).count();
            eprintln!("FFB_FAST_REACH apothecary multiple current with {held} results");
            match am::regen_question(&f.ctx.pos, &w) {
                Some(am::RegenAsk::Several(..)) => eprintln!("FFB_FAST_REACH apothecary multiple: several failed Regenerations"),
                Some(am::RegenAsk::Offer(_)) => eprintln!("FFB_FAST_REACH apothecary multiple: the re-roll offer of a failed Regeneration"),
                Some(am::RegenAsk::Inducement(..)) => eprintln!("FFB_FAST_REACH apothecary multiple: a failed Regeneration's inducement"),
                None => {}
            }
            if b.phase & am::PH_RAISE_ASKED != 0 {
                eprintln!("FFB_FAST_REACH apothecary multiple: the RAISE_DEAD position question");
            }
            if b.phase & am::PH_KEYWORD_ASKED != 0 {
                eprintln!("FFB_FAST_REACH apothecary multiple: the Getting Even keyword question");
            }
        }
    }
    match (engine_current.as_ref(), f.m.current()) {
        (Some(a), Some(b)) if same(a, engine_cont.as_ref(), b, fast_cont.as_ref()) => {}
        // The end of the game: no step waits on either side.
        (None, None) => {}
        (a, b) => return Err(format!("waiting step: engine {a:?} {engine_cont:?} fast {b:?} {fast_cont:?}")),
    }
    let fast_self_on_stack = f.m.current().is_some_and(|e| e.flags & ffb_fast::machine::F_SELF_ON_STACK != 0);
    if sv.self_on_stack != fast_self_on_stack {
        return Err(format!("self on stack: engine {} fast {fast_self_on_stack}", sv.self_on_stack));
    }
    let (engine_stack, fast_stack) = (fold(stack.entries()), fold(f.m.stack.entries()));
    if engine_stack.len() != fast_stack.len() {
        return Err(format!("stack depth: engine {} fast {}", engine_stack.len(), fast_stack.len()));
    }
    for (i, ((a, ac), (b, bc))) in engine_stack.iter().zip(&fast_stack).enumerate() {
        if !same(a, ac.as_ref(), b, bc.as_ref()) {
            return Err(format!("stack entry {i}: engine {a:?} {ac:?} fast {b:?} {bc:?}"));
        }
    }
    Ok(())
}

/// (m37 r15) Whether `FFB_FAST_REACH` is set (read once).
fn reach() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FFB_FAST_REACH").is_some())
}

/// The most decisions a game is played for.
pub const DECISION_LIMIT: usize = 100_000;
/// A game is stopped after this many decisions in a row on one engine state.
pub const NO_PROGRESS: u32 = 1_000;
/// Decisions in a row without a die before the engine state is looked at (the look is not
/// free; ordinary play rolls long before).
const QUIET: u32 = 64;

/// The watch for a game that does not advance: the engine answers every action with the same
/// prompt on the same state (state hash, step stack, prompt, dice count).
#[derive(Default)]
struct Still {
    calls: u64,
    quiet: u32,
    key: Option<(String, String, String)>,
    same: u32,
}

impl Still {
    /// At a decision, before the agent answers: whether the engine has now stood on one state
    /// for [`NO_PROGRESS`] decisions.
    fn stuck(&mut self, s: &mut impl EngineSide) -> Result<bool, Miss> {
        let calls = s.calls()?;
        if calls != self.calls {
            *self = Still { calls, ..Still::default() };
            return Ok(false);
        }
        self.quiet += 1;
        if self.quiet < QUIET {
            return Ok(false);
        }
        let key = s.still_key()?;
        if self.key.as_ref() == Some(&key) {
            self.same += 1;
        } else {
            self.key = Some(key);
            self.same = 0;
        }
        Ok(self.same >= NO_PROGRESS)
    }
}

pub fn diff_game(seed: u64, home: &str, away: &str, agent: AgentKind, ledger: &mut Ledger) {
    diff_game_with(seed, home, away, agent, ledger, |_, _, a| a)
}

/// [`diff_game`] with the agent's action passed through `tweak` (the engine's game at the
/// decision, the decision's index and the action) before both engines get it: for answers the
/// agents never give.
pub fn diff_game_with(
    seed: u64,
    home: &str,
    away: &str,
    agent: AgentKind,
    ledger: &mut Ledger,
    tweak: impl Fn(&GameState, usize, EngineAction) -> EngineAction,
) {
    let mut live = Live::new(seed, home, away, agent, &tweak);
    if let Err(m) = diff_game_on(seed, &mut live, ledger) {
        unreachable!("the live engine answers every question: {m:?}");
    }
}

/// The differential game against an engine side (the live engine, or a recording of it:
/// `cache.rs`). `Err`: the side could not answer a question (a recording that lacks it); the
/// ledger then holds a part of the game.
pub(crate) fn diff_game_on(seed: u64, s: &mut (impl EngineSide + ReportSide), ledger: &mut Ledger) -> Result<(), Miss> {
    diff_game_from(seed, s, ledger, None, None)
}

/// [`diff_game_on`] with the fast game given from its start (F12.27, the standalone start):
/// `first` is compared with the engine from decision 0 on and is never entered from the engine
/// again (a decision the fast game cannot answer ends the game, as an out reason). `sink`
/// collects the fast actions applied.
pub(crate) fn diff_game_from(
    seed: u64,
    s: &mut (impl EngineSide + ReportSide),
    ledger: &mut Ledger,
    first: Option<Fast>,
    sink: Option<&mut Vec<Action>>,
) -> Result<(), Miss> {
    diff_game_core(seed, s, ledger, first, sink, &mut |_| false)
}

/// (m37 r15) [`diff_game_from`] with `rebuild`, asked at each decision before anything else is
/// read: `true` when it changed the engine's game (`constructed.rs`: a position built through
/// the engine's public API). The fast game is then dropped and entered again from the engine's
/// changed state (the slot map too, read again).
pub(crate) fn diff_game_core<S: EngineSide + ReportSide>(
    seed: u64,
    s: &mut S,
    ledger: &mut Ledger,
    first: Option<Fast>,
    mut sink: Option<&mut Vec<Action>>,
    rebuild: &mut dyn FnMut(&mut S) -> bool,
) -> Result<(), Miss> {
    let mut fx = Box::new(Fx::new());
    // (F17.1) The report comparison (`reports.rs`): the recording copy's buffer, and what one
    // natively played apply recorded.
    let reports_on = crate::reports::on();
    let mut rec_fx = if reports_on { Some(Box::new(Fx::new())) } else { None };
    // The recorder's carry from one recorded apply to the next (`reports::RecCarry`); a new fast
    // game starts a new one.
    let mut rec_carry = crate::reports::RecCarry::default();
    let standalone = first.is_some();
    if standalone {
        ledger.entered += 1;
    }
    let mut fast: Option<Fast> = first;
    let mut map: Option<SlotMap> = None;
    ledger.games += 1;
    let out = |ledger: &mut Ledger, why: String| *ledger.out.entry(why).or_default() += 1;
    let stop = |ledger: &mut Ledger, why: String| *ledger.stops.entry(why).or_default() += 1;
    // `FFB_FAST_TRACE=A-B`: one line per decision A..=B on stderr (for looking at one game).
    let trace: Option<(usize, usize)> = std::env::var("FFB_FAST_TRACE").ok().and_then(|v| {
        let (a, b) = v.split_once('-')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
    let detail = std::env::var_os("FFB_FAST_OUT_DETAIL").is_some();
    // `FFB_FAST_TRACE_BRIEF`: the trace without the step JSON and the fast stack.
    let brief = std::env::var_os("FFB_FAST_TRACE_BRIEF").is_some();
    let mut still = Still::default();
    let mut last_action = String::new();
    for d in 0..=DECISION_LIMIT {
        let (finished, waits) = s.over()?;
        if finished || !waits {
            // The engine waits for nothing and the game is not over: its stack ran empty.
            if !finished {
                stop(ledger, "the engine has no prompt and the game is not finished".into());
            }
            break;
        }
        if d == DECISION_LIMIT {
            stop(ledger, format!("decision limit {DECISION_LIMIT}"));
            break;
        }
        if rebuild(s) {
            fast = None;
            map = None;
            rec_carry = crate::reports::RecCarry::default();
        }
        if still.stuck(s)? {
            stop(ledger, format!("no progress: {NO_PROGRESS} decisions on one state, prompt {} action {last_action}", s.prompt_name()?));
            break;
        }
        if let (true, Some(g)) = (trace.is_some_and(|(a, b)| (a..=b).contains(&d)), s.game()) {
            eprintln!(
                "TRACE {d} dice={} fast={} prompt={:?}\n  STACK {}",
                g.rng_call_count(),
                fast.is_some(),
                g.current_prompt(),
                if brief { String::new() } else { g.step_stack_digest() }
            );
            if brief {
            } else if let Ok(os) = oracle_stack(g) {
                for s in os.current.iter().chain(os.steps.iter()) {
                    eprintln!("  STEP {}", s.json);
                }
            }
            if let Some(f) = fast.as_ref().filter(|_| !brief) {
                eprintln!("  FAST current {:?}", f.m.current());
                for e in f.m.stack.entries().iter().rev() {
                    eprintln!("  FAST {e:?}");
                }
            }
        }
        ledger.decisions += 1;
        // A player added in the game (a raised one) gets his slot here; the slots of the others
        // stay (`SlotMap::covers`).
        let covered = match map.as_ref() {
            Some(m) => s.covers(m)?,
            None => false,
        };
        if !covered {
            map = s.slot_map()?;
        }
        let Some(mp) = map.as_ref() else {
            out(ledger, "no slot map".into());
            break;
        };
        let view = s.view(mp)?;
        if let Some(f) = &fast {
            match compare_view(&view, f, mp) {
                Ok(()) => {
                    ledger.native += 1;
                    crate::ledger::note_native(d);
                    if let Some(e) = reconversion_differs(&view, f, seed, mp) {
                        ledger.differences.push(format!("seed {seed} decision {d}: the reconversion differs: {e}"));
                        return Ok(());
                    }
                }
                Err(e) => {
                    ledger.differences.push(format!("seed {seed} decision {d}: {e}"));
                    return Ok(());
                }
            }
        } else if standalone {
            out(ledger, "standalone: the fast game cannot go on".into());
            break;
        } else {
            match enter_view(&view, seed, mp) {
                Ok(f) => {
                    ledger.entered += 1;
                    fast = Some(f);
                    rec_carry = crate::reports::RecCarry::default();
                    // (F17.2 W2) The host carry starts from the engine's game result: with it
                    // `stalledTeams`, the engine's `stalled` marks from before the entry (as the
                    // position comes from the engine there); from the entry on only the fast
                    // game's own rock throws set it (`Res::Stalled`; m39 t_bncrush).
                    if let Some(g) = s.game() {
                        rec_carry.host = crate::host::carry::HostCarry::from_game(&g.game, mp);
                    }
                }
                Err(why) => {
                    // `FFB_FAST_OUT_DETAIL`: where the refused FallDown step lies and what it holds.
                    let g = s.game().filter(|_| detail);
                    let more = match g.map(oracle_stack) {
                        Some(Ok(os)) if why.starts_with("FallDown.injuryType") => {
                            let g = g.expect("a game");
                            let all: Vec<&OracleStep> = os.current.iter().chain(os.steps.iter()).collect();
                            let id = |s: &OracleStep| s.json.get("stepId").and_then(Value::as_str).unwrap_or("?").to_string();
                            let at = all.iter().position(|s| s.json.get("injuryType").is_some_and(|v| !v.is_null()));
                            format!(
                                ", prompt {}, current {}, at {:?} of {}, type {}, above {:?}",
                                prompt_name(g),
                                all.first().map(|s| id(s)).unwrap_or_default(),
                                at,
                                all.len(),
                                at.map(|i| all[i].json["injuryType"].to_string().chars().take(28).collect::<String>()).unwrap_or_default(),
                                at.map(|i| all[..i].iter().map(|s| id(s)).collect::<Vec<_>>()),
                            )
                        }
                        // Where the refused step lies and which of its fields are set.
                        Some(Ok(os)) if why.contains(" is set") => {
                            let g = g.expect("a game");
                            let kind = why.split('.').next().unwrap_or("").to_string();
                            let all: Vec<&OracleStep> = os.current.iter().chain(os.steps.iter()).collect();
                            let at = all.iter().position(|s| format!("{:?}", s.entry.step) == kind);
                            let set: Vec<String> = at
                                .and_then(|i| all[i].json.as_object())
                                .map(|o| {
                                    o.iter()
                                        .filter(|(k, v)| {
                                            *k != "stepId"
                                                && !(v.is_null()
                                                    || *v == &Value::Bool(false)
                                                    || v.as_array().is_some_and(|a| a.is_empty())
                                                    || v.as_str().is_some_and(|t| t.is_empty()))
                                        })
                                        .map(|(k, v)| if v.is_boolean() || v.is_number() { format!("{k}={v}") } else { k.clone() })
                                        .collect()
                                })
                                .unwrap_or_default();
                            format!(", prompt {}, at {:?} of {}, set {:?}", prompt_name(g), at, all.len(), set)
                        }
                        _ => String::new(),
                    };
                    out(ledger, why + &more)
                }
            }
        }
        let (side, action) = s.act(d)?;
        last_action = action_name(&action);
        if trace.is_some_and(|(a, b)| (a..=b).contains(&d)) {
            eprintln!("  ACTION {action:?}");
        }
        // The fast core played this action to the end of its stack: the game is over, and the
        // engine's game must be too, on the same position.
        let mut ended: Option<Fast> = None;
        // (F17.1) The records of this apply, when the fast core played it natively.
        let mut recorded: Option<Vec<ffb_fast::report::Rep>> = None;
        // (m39d) `reports::strip_state_fast` on the fast position before this apply.
        let mut fast_strip_state = crate::reports::StripState::default();
        if let Some(f) = fast.as_mut() {
            let mapped = action_of(&action, mp);
            // F13: the legal-action differential (`legal_probe.rs`), when a run turned it on.
            if crate::legal_probe::on() {
                crate::legal_probe::set_where(seed, d);
                crate::legal_probe::observe(&f.m, &f.ctx, mapped.as_ref(), s.game());
            }
            let played = mapped.is_some();
            let kind = mapped.map_or(0, |a| a.kind);
            if let (Some(p), Some(a)) = (sink.as_deref_mut(), mapped) {
                p.push(a);
            }
            let halt = match mapped {
                Some(a) => {
                    let copy = rec_fx.as_deref_mut().map(|rfx| crate::reports::play(f, a, rfx, &rec_carry));
                    if copy.is_some() {
                        fast_strip_state = crate::reports::strip_state_fast(&f.ctx.pos);
                    }
                    let h = f.m.apply::<Rules>(&mut f.ctx, a, &mut fx);
                    if let Some((ch, cm, cctx)) = copy {
                        rec_carry = cctx.dice.carry.clone();
                        if matches!(h, Halt::Decision | Halt::Empty | Halt::Finished) {
                            match crate::reports::copy_differs(f, ch, &cm, &cctx, h) {
                                None => recorded = Some(cctx.dice.recs),
                                Some(what) => crate::reports::note_copy_difference(seed, d, &what),
                            }
                        }
                    }
                    h
                }
                None => {
                    let at = f.m.current().map(|e| e.step);
                    let named = match &action {
                        EngineAction::UseNamedReRoll { source } => format!(" {source:?}"),
                        _ => String::new(),
                    };
                    let whence = if detail { format!(" (seed {seed} decision {d})") } else { String::new() };
                    out(ledger, format!("action kind: {}{named} at {at:?}{whence}", action_name(&action)));
                    Halt::Empty
                }
            };
            match halt {
                Halt::Decision => *ledger.played.entry(kind).or_default() += 1,
                Halt::Unported(step) => {
                    // `FFB_FAST_OUT_DETAIL`: the reason also says what the fast core was
                    // answering (for finding the unported branch; the reasons no longer group).
                    if detail {
                        let phase = f.m.current().map(|e| (e.step, e.phase));
                        let a = &f.ctx.pos.acting;
                        out(
                            ledger,
                            format!(
                                "{step:?} on {last_action}, waiting {phase:?}, acting {:?} jumping {}{} (seed {seed} decision {d})",
                                a.action,
                                a.flag(ffb_fast::state::ap::JUMPING),
                                unported_facts(f, step)
                            ) + &if step == StepId::BuyInducements {
                                // The purchase the step did not play, and the costs it read.
                                format!(", action {action:?}, costs {:?}", f.ctx.pos.g.pregame.costs)
                            } else {
                                String::new()
                            },
                        );
                    } else {
                        out(ledger, format!("{step:?}"));
                    }
                    fast = None;
                }
                Halt::Overflow => {
                    ledger.differences.push(format!("seed {seed} decision {d}: buffer overflow"));
                    return Ok(());
                }
                Halt::Empty | Halt::Finished => {
                    let f = fast.take();
                    if played {
                        ended = f;
                    }
                }
            }
        }
        let mark = if reports_on { s.report_mark() } else { 0 };
        // (m39d) The hash-order tolerance's state condition on the engine's game before the
        // apply, when it is live.
        let engine_strip_state = if recorded.is_some() { s.game().map(crate::reports::strip_state_engine) } else { None };
        let applied = s.apply(side, action)?;
        if reports_on && applied.is_ok() {
            let engine = s.reports_since(mark)?;
            if let Some(recs) = recorded.as_ref() {
                // A difference is the report comparison's own (`reports.txt`); the state
                // comparison goes on. A player the apply added (a mercenary bought in the
                // pre-game, whom Intensive Training reports at once) is named by the map of the
                // game after it.
                let after = if s.covers(mp)? { None } else { s.slot_map()? };
                // (m39d) The state condition of the one hash-order tolerance
                // (`reports::HASH_ORDER_PAIR`), as the hooks saw it: BEFORE the apply, on the
                // engine's game when it is live, else on the fast position (equal to the engine's
                // at the last compared decision). Not after it: the apply goes on past the hook (a
                // second block, a knock-down, a bounce), and the fk_strip run with Take Root first
                // had 73 of 154 pairs whose carrier no longer held a still ball, rooted and
                // chomped, at the end of the apply.
                let mut strip_state = || engine_strip_state.unwrap_or(fast_strip_state);
                let _ = crate::reports::compare_with_state(seed, d, recs, &engine, after.as_ref().unwrap_or(mp), &mut strip_state);
                // (F17.2 W2) The host carry against the engine's game after the apply (a live
                // engine only; counted, not a failure yet).
                if let Some(g) = s.game() {
                    crate::host::carry::compare(seed, d, &rec_carry.host, &g.game, after.as_ref().unwrap_or(mp));
                }
            }
        }
        if let Err((e, prompt)) = applied {
            // The engine refused the agent's action: the game ends here, as its own category
            // (the numbers of the message are dropped so the reasons group).
            let e: String = e.chars().filter(|c| !c.is_ascii_digit()).take(120).collect();
            stop(ledger, format!("engine apply error at {prompt} action {last_action}: {e}"));
            break;
        }
        if let Some(f) = &ended {
            let (finished, waits) = s.over()?;
            if !(finished || !waits) {
                ledger.differences.push(format!("seed {seed} decision {d}: the fast game ended, the engine's did not"));
                return Ok(());
            }
            match compare_view(&s.view(mp)?, f, mp) {
                Ok(()) => {
                    ledger.native += 1;
                    crate::ledger::note_native(d + 1);
                }
                Err(e) => {
                    ledger.differences.push(format!("seed {seed} decision {d}: at the end of the game: {e}"));
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

impl Ledger {
    pub fn print(&self) {
        self.print_set("")
    }

    /// [`Ledger::print`] with a word after FASTDIFF that names the set of games (`"set=wide "`).
    pub fn print_set(&self, set: &str) {
        println!(
            "FASTDIFF {set}games={} decisions={} entered={} native={} native_pct={:.2} differences={}",
            self.games,
            self.decisions,
            self.entered,
            self.native,
            100.0 * self.native as f64 / self.decisions.max(1) as f64,
            self.differences.len()
        );
        let mut out: Vec<_> = self.out.iter().collect();
        out.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (why, n) in out {
            println!("OUT {n:>8} {why}");
        }
        for d in &self.differences {
            println!("DIFF {d}");
        }
    }
}

/// `dialog_loads`, one loader at a time (m32).
#[cfg(test)]
mod dialog_load_tests {
    use super::*;
    use ffb_fast::state::Position;
    use serde_json::json;

    fn map() -> SlotMap {
        let mut ids = vec![String::new(); ffb_fast::board::SLOTS];
        ids[1] = "h1".into();
        ids[40] = "a0".into();
        SlotMap { ids, teams: ["home".into(), "away".into()], customs: Vec::new(), raise: Default::default() }
    }

    fn home_playing() -> Position {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos
    }

    /// The Arm Bar wait: set from the ARM_BAR player choice with no choice made; not from
    /// another dialog, nor with a choice made.
    #[test]
    fn the_arm_bar_wait_loads_from_the_player_choice() {
        use ffb_fast::steps::move_dodge::{ARM_BAR_CHOICE, ARM_BAR_WAIT, ROLL};
        let (m, pos) = (map(), home_playing());
        let arm_bar = Ok(Some(json!({"dialogId": "playerChoice", "teamId": "away", "playerChoiceMode": "armBar", "playerIds": ["a0"]})));
        let mut e = Entry::new(StepId::MoveDodge);
        dialog_loads(&arm_bar, &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, ARM_BAR_WAIT);
        let mut e = Entry::new(StepId::MoveDodge);
        e.p[ROLL] |= ARM_BAR_CHOICE;
        dialog_loads(&arm_bar, &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, 0);
        let mut e = Entry::new(StepId::MoveDodge);
        dialog_loads(&Ok(Some(json!({"dialogId": "reRollProperties"}))), &Ok(None), &pos, &mut e, &m).unwrap();
        dialog_loads(&Ok(None), &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, 0);
        assert!(dialog_loads(&Err("bad".into()), &Ok(None), &pos, &mut e, &m).is_err());
    }

    /// The BlockRoll prompt half (m33), from the engine's prompt as the recording keeps it (the
    /// serde JSON of `AgentPrompt`): the team re-roll offer, the skill half, the die by the
    /// attacker or the defender; the open dialog does not matter (after a decline the engine's
    /// dialog is still the attacker's). No prompt, another prompt, or a die prompt whose chooser
    /// is not the count's refuse.
    #[test]
    fn the_block_roll_prompt_half_loads_from_the_prompt() {
        use ffb_fast::steps::block_roll::{NR_OF_DICE, PH_DEFENDER_DIE, PH_OWN_DIE, PH_PROMPT, PH_SKILL_HALF};
        use ffb_model::prompts::AgentPrompt;
        let (m, pos) = (map(), home_playing());
        let attacker_dialog = Ok(Some(json!({"dialogId": "blockRollProperties", "choosingTeamId": "home", "nrOfDice": -2})));
        let to = |p: AgentPrompt| Ok(Some(serde_json::to_value(p).unwrap()));
        let choice = |own: bool, nr: i32| AgentPrompt::BlockChoice {
            attacker_id: "h1".into(),
            defender_id: "a0".into(),
            dice: vec![1, 2],
            own_choice: own,
            nr_of_dice: nr,
        };
        let offer = AgentPrompt::ReRollOffer {
            source: ffb_model::enums::ReRollSource::new("TRR"),
            action: "BLOCK".into(),
            team_id: "home".into(),
            re_roll_skill: None,
            team_re_roll_option: true,
        };
        let skill = AgentPrompt::BlockSkillReRoll {
            attacker_id: "h1".into(),
            dice: vec![1, 2],
            own_choice: false,
            brawler: false,
            pro: true,
            single_block_die: None,
            multi_block_dice: false,
        };
        let load = |nr: i16, p: Result<Option<Value>, String>| {
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, nr);
            e.phase |= PH_PROMPT;
            dialog_loads(&attacker_dialog, &p, &pos, &mut e, &m).map(|_| e.phase & PH_PROMPT)
        };
        assert_eq!(load(-2, to(offer)), Ok(0));
        assert_eq!(load(-2, to(skill)), Ok(PH_SKILL_HALF));
        assert_eq!(load(-2, to(choice(false, -2))), Ok(PH_DEFENDER_DIE));
        assert_eq!(load(2, to(choice(true, 2))), Ok(PH_OWN_DIE));
        assert!(load(2, to(choice(false, 2))).is_err());
        assert!(load(-2, Ok(None)).is_err());
        assert!(load(-2, to(AgentPrompt::KickBall)).is_err());
        assert!(load(-2, Err("bad".into())).is_err());
    }

    /// StepWeatherMage's sum (m33): the weather dialog's options name it; the "Weather Mage"
    /// information dialog is a one-option sum, kept as 7; another dialog refuses.
    #[test]
    fn the_weather_mage_sum_loads_from_the_dialog() {
        use ffb_fast::steps::weather_mage::SUM;
        let (m, pos) = (map(), home_playing());
        let load = |d: Value| {
            let mut e = Entry::new(StepId::WeatherMage);
            dialog_loads(&Ok(Some(d)), &Ok(None), &pos, &mut e, &m).map(|_| e.p[SUM])
        };
        assert_eq!(load(json!({"dialogId": "selectWeather", "weatherOptions": {"NICE": 1, "SWELTERING_HEAT": -1, "VERY_SUNNY": 0}})), Ok(3));
        assert_eq!(load(json!({"dialogId": "selectWeather", "weatherOptions": {"NICE": 0, "POURING_RAIN": 1, "BLIZZARD": 2}})), Ok(10));
        assert_eq!(load(json!({"dialogId": "informationOkay", "text": "Weather Mage", "messageArray": ["The weather did not change."], "confirm": true})), Ok(7));
        assert!(load(json!({"dialogId": "selectWeather", "weatherOptions": {"NICE": 1}})).is_err());
        assert!(load(json!({"dialogId": "informationOkay", "text": "Look Into My Eyes"})).is_err());
    }

    /// The apothecary's result choice: the dialog's `playerStateNew` is the second result
    /// (SERIOUS INJURY or RIP); a step not waiting for that choice is left as loaded; another
    /// dialog or a third state refuses. AllYouCanEat waits only with the re-roll offer.
    #[test]
    fn the_apothecary_choice_and_the_all_you_can_eat_offer_load() {
        use ffb_fast::steps::apothecary::{apo, status, STATE, ST_NEW, ST_NEW_SHIFT, ST_TYPE_SHIFT};
        let (m, pos) = (map(), home_playing());
        let waiting = || {
            let mut e = Entry::new(StepId::Apothecary);
            e.p[STATE] = status::WAIT_FOR_APOTHECARY_USE | apo::TEAM << ST_TYPE_SHIFT;
            e
        };
        let choice = |new: u32| Ok(Some(json!({"dialogId": "apothecaryChoice", "playerId": "a0", "playerStateOld": 0x07, "seriousInjuryOld": null, "playerStateNew": new, "seriousInjuryNew": null})));
        for (state, code) in [(ffb_fast::pstate::SERIOUS_INJURY, 1), (ffb_fast::pstate::RIP, 2)] {
            let mut e = waiting();
            dialog_loads(&choice(state), &Ok(None), &pos, &mut e, &m).unwrap();
            assert_eq!((e.p[STATE] & ST_NEW) >> ST_NEW_SHIFT, code);
        }
        assert!(dialog_loads(&choice(ffb_fast::pstate::RESERVE), &Ok(None), &pos, &mut waiting(), &m).is_err());
        assert!(dialog_loads(&Ok(Some(json!({"dialogId": "useApothecary"}))), &Ok(None), &pos, &mut waiting(), &m).is_err());
        let mut fresh = Entry::new(StepId::Apothecary);
        dialog_loads(&Ok(None), &Ok(None), &pos, &mut fresh, &m).unwrap();
        assert_eq!(fresh, Entry::new(StepId::Apothecary));
        use ffb_fast::steps::bomb_steps::all_you_can_eat::RR;
        let mut e = Entry::new(StepId::AllYouCanEat);
        dialog_loads(&Ok(None), &Ok(Some(json!({"type": "reRollOffer"}))), &pos, &mut e, &m).unwrap();
        assert_ne!(e.p[RR], 0);
        assert!(dialog_loads(&Ok(None), &Ok(None), &pos, &mut Entry::new(StepId::AllYouCanEat), &m).is_err());
        // ApothecaryMultiple's acting team (loaded from the unsaved fields, m34) must be the
        // apothecaries prompt's team.
        use ffb_fast::steps::multi_block::apothecary_multiple::{ACTING, RESULTS};
        for (team, acting) in [("home", true), ("away", false)] {
            let p = Ok(Some(json!({"type": "useApothecaries", "team_id": team, "player_ids": []})));
            let mut e = Entry::new(StepId::ApothecaryMultiple);
            if acting {
                e.p[RESULTS + 1] |= ACTING;
            }
            dialog_loads(&Ok(None), &p, &pos, &mut e, &m).unwrap();
            e.p[RESULTS + 1] ^= ACTING;
            assert!(dialog_loads(&Ok(None), &p, &pos, &mut e, &m).is_err(), "{team}");
        }
    }

    /// m34: the fields the engine steps hold outside their JSON load from the step's unsaved
    /// object; a step of those kinds without it is refused.
    #[test]
    fn the_unsaved_fields_load() {
        use crate::stack_convert::UNSAVED;
        let m = map();
        let ld = |step: StepId, u: Value| -> Result<Entry, String> {
            let mut j = serde_json::Map::new();
            j.insert(UNSAVED.into(), u);
            let s = OracleStep { entry: Entry::new(step), json: Value::Object(j) };
            let mut e = s.entry;
            load_unsaved(&s, &mut e, &m).map(|()| e)
        };
        use ffb_fast::steps::end_selecting::MOVE;
        let e = ld(StepId::EndSelecting, json!({"moveStart": [5, 7]})).unwrap();
        assert_eq!(e.p[MOVE] >> 1, ffb_fast::geom::Coord::new(5, 7).index() as i16 + 1);
        assert_eq!(ld(StepId::EndSelecting, json!({"moveStart": null})).unwrap().p[MOVE], 0);
        let e = ld(StepId::TakeRoot, json!({"oldPlayerState": ffb_fast::pstate::PRONE | 0x100})).unwrap();
        assert_eq!(e.p[ffb_fast::steps::take_root::OLD_BASE], ffb_fast::pstate::PRONE as i16 + 1);
        use ffb_fast::steps::bomb_steps::end_bomb::{F_EXPLODED, FLAGS};
        assert_eq!(ld(StepId::EndBomb, json!({"bombExploded": true})).unwrap().p[FLAGS], F_EXPLODED);
        use ffb_fast::steps::buy_inducements::*;
        let e = ld(
            StepId::BuyInducements,
            json!({"usedInducementGoldHome": 130000, "usedInducementGoldAway": 0, "prayersBoughtHome": 2, "prayersBoughtAway": 1,
                   "josefBugmanHome": false, "josefBugmanAway": true}),
        )
        .unwrap();
        assert_eq!((e.p[USED_HOME], e.p[USED_AWAY]), (130, 0));
        assert_eq!(e.p[PARALLEL], 2 << PRAYERS_HOME_SHIFT | 1 << PRAYERS_AWAY_SHIFT | JOSEF_AWAY);
        assert!(ld(StepId::BuyInducements, json!({"usedInducementGoldHome": 130500})).is_err());
        use ffb_fast::steps::trap_door::{ENTERED, LAST, LAST_SHIFT, PLAYER};
        let e = ld(StepId::TrapDoor, json!({"enteringSquareIds": ["a0", "h1"]})).unwrap();
        assert_eq!((e.p[ENTERED], e.p[ENTERED + 2]), (1 << 1, 1 << 8));
        assert_eq!((e.p[PLAYER] & LAST) >> LAST_SHIFT, 2);
        // (m37 r16) The order entry: each player at his last publish; the cut one refused.
        {
            use ffb_fast::steps::trap_door as td;
            let mut j = serde_json::Map::new();
            j.insert(UNSAVED.into(), json!({"enteringSquareIds": ["a0", "h1", "a0"]}));
            let s = OracleStep { entry: Entry::new(StepId::TrapDoor), json: Value::Object(j) };
            let (_, c) = load_payload_cont(&s, &m).unwrap();
            // (a0 is slot 40, h1 slot 1: LAST above.)
            assert_eq!(c, td::order_cont(&[40, 1, 40]));
            let c = c.unwrap();
            assert_eq!((c.flags & ffb_fast::stack::F_CONT != 0, c.phase, c.p[0]), (true, td::CONT_ORDER, 2 | 41 << 8));
            let mut st = Stack::new();
            assert!(st.push(c));
            assert!(!trap_door_order_cut(&st));
            let many: Vec<u8> = (0..20).collect();
            assert!(st.push(td::order_cont(&many).unwrap()));
            assert!(trap_door_order_cut(&st));
        }
        use ffb_fast::steps::look_into_my_eyes::look_into_my_eyes::F_PUSH_SELECT;
        assert_eq!(ld(StepId::LookIntoMyEyes, json!({"pushSelect": true})).unwrap().p[0], F_PUSH_SELECT);
        use ffb_fast::steps::multi_block::apothecary_multiple::{ACTING, RESULTS};
        assert_eq!(ld(StepId::ApothecaryMultiple, json!({"actingTeam": true})).unwrap().p[RESULTS + 1], ACTING);
        assert_eq!(ld(StepId::ApothecaryMultiple, json!({"actingTeam": null})).unwrap().p[RESULTS + 1], 0);
        // (m37 r9) EndTurn `isHomeTurnEnding`: set and its value; null and no object, nothing.
        use ffb_fast::steps::end_turn::{ending_home, PH_ENDING_HOME, PH_ENDING_SET};
        let e = ld(StepId::EndTurn, json!({"isHomeTurnEnding": true})).unwrap();
        assert_eq!((e.phase, ending_home(&e)), (PH_ENDING_SET | PH_ENDING_HOME, Some(true)));
        assert_eq!(ending_home(&ld(StepId::EndTurn, json!({"isHomeTurnEnding": false})).unwrap()), Some(false));
        assert_eq!(ld(StepId::EndTurn, json!({"isHomeTurnEnding": null})).unwrap().phase, 0);
        assert!(ld(StepId::EndTurn, json!({"isHomeTurnEnding": 1})).is_err());
        let bare_end = OracleStep { entry: Entry::new(StepId::EndTurn), json: json!({}) };
        assert!(load_unsaved(&bare_end, &mut bare_end.entry.clone(), &m).is_ok());
        // No unsaved object: refused for these kinds, nothing for the others.
        let bare = OracleStep { entry: Entry::new(StepId::TakeRoot), json: json!({}) };
        assert!(load_unsaved(&bare, &mut bare.entry.clone(), &m).is_err());
        let other = OracleStep { entry: Entry::new(StepId::GoForIt), json: json!({}) };
        assert!(load_unsaved(&other, &mut other.entry.clone(), &m).is_ok());
    }

    /// Look Into My Eyes: the information dialog of the step sets PH_ACK; a re-roll dialog not.
    #[test]
    fn the_look_into_my_eyes_dialog_loads() {
        use ffb_fast::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK;
        let (m, pos) = (map(), home_playing());
        let mut e = Entry::new(StepId::LookIntoMyEyes);
        let info = json!({"dialogId": "informationOkay", "text": "Look Into My Eyes", "confirm": false, "messageArray": ["Look Into My Eyes failed, you may continue your action"]});
        dialog_loads(&Ok(Some(info)), &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.phase & PH_ACK, PH_ACK);
        let mut e = Entry::new(StepId::LookIntoMyEyes);
        dialog_loads(&Ok(Some(json!({"dialogId": "reRollProperties"}))), &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.phase & PH_ACK, 0);
    }

    /// The keyword question: the dialog's player and keywords go to
    /// `apothecary_multiple::load_keyword_question` (its own test loads one on a position with
    /// the attacker); no attacker that offers the keywords, or a player not in the match,
    /// refuses; another dialog leaves the step as loaded.
    #[test]
    fn the_keyword_question_loads_from_the_select_keyword_dialog() {
        use ffb_fast::steps::multi_block::apothecary_multiple::{PH_KEYWORD_ASKED, PH_REGEN_DONE};
        let (m, pos) = (map(), home_playing());
        let question = |player: &str| Ok(Some(json!({"dialogId": "selectKeyword", "keywordChoiceMode": "GETTING_EVEN", "keywords": ["Undead", "Human"], "playerId": player})));
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        e.phase |= PH_REGEN_DONE;
        let err = dialog_loads(&question("a0"), &Ok(None), &pos, &mut e, &m).unwrap_err();
        assert!(err.contains("no attacker offers"), "{err}");
        let err = dialog_loads(&question("nobody"), &Ok(None), &pos, &mut e, &m).unwrap_err();
        assert!(err.contains("player"), "{err}");
        dialog_loads(&Ok(Some(json!({"dialogId": "apothecaryChoice"}))), &Ok(None), &pos, &mut e, &m).unwrap();
        assert_eq!(e.phase & PH_KEYWORD_ASKED, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (m37 r14) What is left of an unheld raise after RAISE_CANDIDATES 5
    /// (`convert::tests::every_roster_raise_is_held`): `convert::raise_of` also leaves a raise
    /// unheld when a candidate has a custom keyword no player of the match carries (the slot map
    /// holds only the match's custom keywords), or with a full team (32 players). Raise
    /// candidates with custom keywords exist (e.g. a Dark Elf lineman), so the steps' unheld-raise
    /// refusals stay b: a raise of a team none of whose players carries its lineman's keyword.
    #[test]
    fn some_raise_candidates_have_custom_keywords() {
        use ffb_mechanics::injury_mechanic::InjuryMechanic as _;
        use ffb_model::enums::{Keyword, Rules};
        use ffb_model::model::server_revision::ServerRevision;
        let mechanic = ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new();
        let (mut candidates, mut custom) = (0, 0);
        for rj in ffb_model::data::loader::bb2025_rosters() {
            let roster = ffb_model::data::loader::roster_json_to_roster(&rj, Rules::Bb2025);
            let mut team = ffb_model::model::team::Team::default();
            team.roster = Some(Box::new(roster).into());
            for pos in mechanic.raise_positions(&team, Rules::Bb2025) {
                let p = ffb_model::model::player::Player::from_position("raise candidate", "raise candidate", 0, &pos);
                custom += p.keywords.iter().any(|k| matches!(Keyword::for_name_at(k, ServerRevision::newest()), Keyword::CUSTOM(_))) as u32;
                candidates += 1;
            }
        }
        println!("RAISE candidates={candidates} with a custom keyword={custom}");
        assert!(candidates > 20 && custom > 0, "{candidates} {custom}");
    }

    /// m37 round 11: the ResetToMove's action is worked out from the activation's GotoLabel
    /// (`useAlternateLabel`), the victim (the game's defender) and the end step's `endTurn`
    /// (engine `AnimalSavageryBehaviour::lash_out`, `fallback_action`).
    #[test]
    fn the_reset_action_of_a_lash_out_is_worked_out() {
        use ffb_fast::enums::PlayerAction as A;
        use ffb_fast::stack::Entry;
        let mut pos = ffb_fast::state::Position::blank();
        pos.acting.slot = 1;
        pos.acting.action = Some(A::PassMove);
        pos.g.defender = 2;
        let mut goto = Entry::new(StepId::GotoLabel);
        goto.p[ffb_fast::rules::goto_label::USE_ALTERNATE] = 1;
        let reset = Entry::new(StepId::ResetToMove);
        let end = Entry::new(StepId::EndPassing);
        let entries = [end, reset, goto, Entry::new(StepId::Apothecary)];
        assert_eq!(lash_out_reset_action(&pos, &entries), Some(A::Pass));
        pos.acting.action = Some(A::HandOver);
        assert_eq!(lash_out_reset_action(&pos, &entries), Some(A::HandOverMove));
        pos.acting.action = Some(A::ThrowTeamMate);
        assert_eq!(lash_out_reset_action(&pos, &entries), Some(A::ThrowTeamMateMove));
        pos.acting.action = Some(A::KickTeamMate);
        assert_eq!(lash_out_reset_action(&pos, &entries), Some(A::KickTeamMateMove));
        // An opponent lashed out at, no alternate label, a turn the lash out ends: none.
        pos.g.defender = 40;
        assert_eq!(lash_out_reset_action(&pos, &entries), None);
        pos.g.defender = 2;
        let mut plain = entries;
        plain[2].p[ffb_fast::rules::goto_label::USE_ALTERNATE] = 0;
        assert_eq!(lash_out_reset_action(&pos, &plain), None);
        let mut ended = entries;
        ended[0].p[ffb_fast::steps::end_passing::FLAGS] |= ffb_fast::steps::end_passing::F_END_TURN;
        assert_eq!(lash_out_reset_action(&pos, &ended), None);
    }

    /// The plumbing on one game: no difference, every decision accounted for (in, or out with a
    /// reason).
    #[test]
    fn a_game_runs_through_the_runner_without_a_difference() {
        let mut l = Ledger::default();
        diff_game(5, "lineman", "lineman", AgentKind::Random, &mut l);
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(l.decisions > 100);
        let outs: u64 = l.out.values().sum();
        assert!(l.native + outs >= l.decisions, "native {} out {} decisions {}", l.native, outs, l.decisions);
    }

    /// A game the engine does not advance is stopped with its reason, not played to the
    /// decision limit: the random agent answers the Juggernaut question with the placeholder
    /// skill `Block`, `StepJuggernaut::handle_command` hands the answer to the behaviour of the
    /// skill sent, so the step asks again, for ever. A game that ends has no stop reason.
    #[test]
    fn a_game_that_stands_still_is_stopped_with_its_reason() {
        let mut l = Ledger::default();
        diff_game(20095, "lizardman", "lizardman", AgentKind::Random, &mut l);
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        let stops: Vec<_> = l.stops.iter().collect();
        assert_eq!(stops.len(), 1, "{stops:?}");
        assert_eq!(
            stops[0],
            (&format!("no progress: {NO_PROGRESS} decisions on one state, prompt SkillUse Juggernaut action UseSkill Block true"), &1)
        );
        assert!(l.decisions < 3_000, "decisions {}", l.decisions);
        let mut l = Ledger::default();
        diff_game(5, "lineman", "lineman", AgentKind::Random, &mut l);
        assert!(l.stops.is_empty(), "{:?}", l.stops);
    }

    /// The first native decisions: a plain MOVE declaration answered by the fast core reaches
    /// the next decision equal to the engine (position with move squares, stack, dice), on
    /// lineman and skilled games.
    #[test]
    fn move_declarations_run_natively_without_a_difference() {
        let mut l = Ledger::default();
        for (home, away) in [("lineman", "lineman"), ("skaven", "dwarf"), ("ogre", "wood_elf")] {
            for seed in [5, 6] {
                diff_game(seed, home, away, AgentKind::Random, &mut l);
            }
        }
        l.print();
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(l.native > 1_000, "native {}", l.native);
    }

    /// The wide set: one game each of ten further matchups, across rosters with other skills
    /// than the standard set's. Its lines carry `set=wide`.
    #[test]
    fn a_wide_set_of_rosters_runs_without_a_difference() {
        let mut l = Ledger::default();
        for (home, away) in [
            ("human", "orc"),
            ("amazon", "dark_elf"),
            ("high_elf", "chaos_chosen"),
            ("khemri", "goblin"),
            ("vampire", "gnome"),
            ("nurgle", "lizardman"),
            ("norse", "halfling"),
            ("undead", "underworld"),
            ("chaos_dwarf", "elf"),
            ("necromantic", "snotling"),
        ] {
            // The name is a roster the harness knows (an unknown one becomes a lineman team).
            // A roster has more than one position; the lineman team has one.
            for name in [home, away] {
                let team = crate::jobs::make_team(name, "home");
                let positions: std::collections::BTreeSet<&str> =
                    team.players.iter().map(|p| p.name.trim_end_matches(|c: char| c.is_ascii_digit())).collect();
                assert!(positions.len() > 1, "{name}: {positions:?}");
            }
            diff_game(7, home, away, AgentKind::Random, &mut l);
        }
        l.print_set("set=wide ");
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert_eq!(l.games, 10);
    }

    /// The agents always decline the apothecary. Here two of three answers accept (which is
    /// also "take the second result" at the choice between two casualties): the healed
    /// knock-out and BADLY HURT, the second casualty roll and the choice run next to the engine.
    #[test]
    fn a_used_apothecary_runs_natively_without_a_difference() {
        let mut l = Ledger::default();
        let answers = std::cell::Cell::new(0u32);
        for (home, away) in [("lineman", "lineman"), ("skaven", "dwarf"), ("ogre", "wood_elf")] {
            for seed in [5, 6] {
                diff_game_with(seed, home, away, AgentKind::Random, &mut l, |_, d, a| match a {
                    EngineAction::UseApothecary { player_id, apothecary_type, .. } => {
                        answers.set(answers.get() + 1);
                        EngineAction::UseApothecary { player_id, use_apothecary: d % 3 != 0, apothecary_type }
                    }
                    a => a,
                });
            }
        }
        l.print();
        println!("APOTHECARY answers={}", answers.get());
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(answers.get() > 5, "answers {}", answers.get());
    }

    /// The agents argue for one secret weapon an answer and never bribe. Here every weapon
    /// offered is argued for in one answer, and the bribe question is answered with as many
    /// players as it allows: the answers that name several players (`act::ARGUE_PLAYERS`,
    /// `act::BRIBE_PLAYERS`) and the bribe rolls of `StepEndTurn` run next to the engine.
    #[test]
    fn secret_weapons_argued_and_bribed_for_together_run_natively_without_a_difference() {
        use ffb_model::prompts::AgentPrompt;
        let mut l = Ledger::default();
        let (several, bribed) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0u32));
        for (home, away) in [("goblin", "snotling"), ("dwarf", "goblin"), ("snotling", "chaos_dwarf")] {
            for seed in [3, 4, 5, 6] {
                diff_game_with(seed, home, away, AgentKind::Random, &mut l, |g, _, a| match (g.current_prompt(), a) {
                    (Some(AgentPrompt::ArgueTheCall { player_ids, .. }), EngineAction::ArgueTheCall { .. }) => {
                        several.set(several.get() + (player_ids.len() > 1) as u32);
                        EngineAction::ArgueTheCall { player_ids: player_ids.clone() }
                    }
                    (
                        Some(AgentPrompt::Bribes { player_ids, max_nr_of_bribes, .. }),
                        EngineAction::UseInducement { inducement_type, card_id: None, .. },
                    ) => {
                        let ids: Vec<String> = player_ids.iter().take((*max_nr_of_bribes).max(0) as usize).cloned().collect();
                        bribed.set(bribed.get() + ids.len() as u32);
                        EngineAction::UseInducement { inducement_type, card_id: None, player_ids: ids }
                    }
                    (_, a) => a,
                });
            }
        }
        l.print();
        println!("WEAPONS answers naming several players={} players bribed for={}", several.get(), bribed.get());
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(several.get() > 0, "no answer named several players");
    }

    /// The agents buy nothing, so no team has a bribe. Here every team that has gold buys as
    /// many bribes as it can afford (up to three), and every bribe question is answered with
    /// as many players as it allows: the bribe rolls of `StepEndTurn` (the secret weapons) and
    /// of `StepBribes` (a sent-off fouler) run next to the engine. The purchase itself is
    /// played natively since the 12-25 purchase round (`act::BUY_INDUCEMENTS`).
    #[test]
    fn bought_bribes_used_natively_run_without_a_difference() {
        use ffb_engine::action::InducementPurchase;
        use ffb_model::prompts::AgentPrompt;
        let mut l = Ledger::default();
        let (bought, asked) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0u32));
        for (home, away) in [("goblin", "chaos_chosen"), ("snotling", "human"), ("dwarf", "ogre"), ("halfling", "dwarf"), ("goblin", "orc")] {
            for seed in [3, 4, 5, 6] {
                diff_game_with(seed, home, away, AgentKind::Random, &mut l, |g, _, a| match (g.current_prompt(), a) {
                    (Some(AgentPrompt::BuyPrayersAndInducements { available, budget, .. }), EngineAction::BuyInducements { home, .. }) => {
                        let price = available.iter().find(|(id, _)| id == "bribes").map_or(0, |(_, c)| *c);
                        let count = if price > 0 { (*budget / price).clamp(0, 3) as u32 } else { 0 };
                        bought.set(bought.get() + count);
                        let purchases = if count > 0 { vec![InducementPurchase { id: "bribes".into(), count }] } else { Vec::new() };
                        EngineAction::BuyInducements {
                            home,
                            purchases,
                            star_player_position_ids: Vec::new(),
                            mercenary_position_ids: Vec::new(),
                            mercenary_skills: Vec::new(),
                            staff_position_ids: Vec::new(),
                        }
                    }
                    (
                        Some(AgentPrompt::Bribes { player_ids, max_nr_of_bribes, .. }),
                        EngineAction::UseInducement { inducement_type, card_id: None, .. },
                    ) => {
                        let ids: Vec<String> = player_ids.iter().take((*max_nr_of_bribes).max(0) as usize).cloned().collect();
                        asked.set(asked.get() + !ids.is_empty() as u32);
                        EngineAction::UseInducement { inducement_type, card_id: None, player_ids: ids }
                    }
                    (_, a) => a,
                });
            }
        }
        l.print();
        let used = l.played.get(&act::USE_BRIBE).copied().unwrap_or(0) + l.played.get(&act::BRIBE_PLAYERS).copied().unwrap_or(0);
        println!("BRIBES bought={} answers with a bribe={} played natively={used} (all bribe answers)", bought.get(), asked.get());
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(bought.get() > 0, "no team bought a bribe");
        assert!(used > 0, "no bribe answer was played natively");
    }

    /// Raising a dead player (`StepApothecary::handle_rip_raise`, `raise_dead_player`,
    /// `UtilServerInjury::raise_player`; engine tests `handle_raise_dead_creates_zombie_for_
    /// necromancer_team`, `handle_raise_dead_raises_thrall_for_vampire_lord_team`) runs next to
    /// the engine in the matrix games of the raising rosters: the raised player, his slot, state
    /// and box, the team's count and `raisedDead` show no difference, and the RAISE_DEAD answer
    /// is played natively.
    #[test]
    fn raised_dead_players_run_without_a_difference() {
        let mut l = Ledger::default();
        let (raised, asked) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0u32));
        for (home, away, seeds) in [
            ("necromantic", "necromantic", 20205..=20210),
            ("undead", "undead", 20439..=20444),
            ("nurgle", "nurgle", 20535..=20540),
            ("vampire", "vampire", 20109..=20114),
        ] {
            for seed in seeds {
                for agent in [AgentKind::Heuristic { temp_scale: 1.0 }, AgentKind::Random] {
                    let seen = std::cell::Cell::new(false);
                    diff_game_with(seed, home, away, agent, &mut l, |g, _, a| {
                        let r = &g.game().game_result;
                        if !seen.get() && (r.home.raised_dead != 0 || r.away.raised_dead != 0) {
                            seen.set(true);
                            raised.set(raised.get() + 1);
                        }
                        if matches!(a, EngineAction::PositionSelection { .. }) {
                            asked.set(asked.get() + 1);
                        }
                        a
                    });
                }
            }
        }
        l.print();
        let played = l.played.get(&act::POSITION_SELECTION).copied().unwrap_or(0);
        println!("RAISE games with a raise={} position answers={} played natively={played}", raised.get(), asked.get());
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(raised.get() > 0, "no player was raised");
        assert!(!l.out.keys().any(|k| k.contains("PositionSelection")), "{:?}", l.out);
    }

    fn a_map() -> SlotMap {
        SlotMap::of(new_oracle_game(1, "lineman", "lineman").game()).unwrap()
    }

    /// `InjuryTypeTrapDoorFall` / `InjuryTypeTrapDoorFallForSpp` ("trapdoorFall" without an
    /// attacker, "trapdoorFallForSpp" with the pusher) in the mode TRAP_DOOR are the kind
    /// `TRAP_DOOR_FALL`; another mode, or the attacker the other way round, refuses.
    #[test]
    fn the_trap_door_fall_is_read() {
        use ffb_fast::injury::{kind, Injury};
        use serde_json::json;
        let g = new_oracle_game(1, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let h = g.game().team_home.players[0].id.clone();
        let a = g.game().team_away.players[0].id.clone();
        let fall = |t: &str, attacker: Option<&str>, mode: &str| {
            json!({
                "injuryType": t, "defenderId": a, "attackerId": attacker, "armorBroken": true,
                "injury": ffb_fast::pstate::KNOCKED_OUT as i64, "apothecaryStatus": "doRequest",
                "apothecaryMode": mode, "injuryDecay": null, "seriousInjuryDecay": null
            })
        };
        for (t, attacker) in [("trapdoorFall", None), ("trapdoorFallForSpp", Some(h.as_str()))] {
            let w = injury_words(&fall(t, attacker, "trapDoor"), &map).unwrap();
            let i = Injury::of_words(w[0], w[1]).unwrap();
            assert_eq!((i.kind, i.mode, i.attacker), (kind::TRAP_DOOR_FALL, ffb_fast::enums::ApothecaryMode::TrapDoor, attacker.map_or(ffb_fast::board::NO_SLOT, |id| map.slot(id).unwrap())));
            assert!(injury_words(&fall(t, attacker, "crowdPush"), &map).is_err(), "{t}");
        }
        assert!(injury_words(&fall("trapdoorFall", Some(h.as_str()), "trapDoor"), &map).is_err());
        assert!(injury_words(&fall("trapdoorFallForSpp", None, "trapDoor"), &map).is_err());
        // The spiked ball's stab (`InjuryTypeStab(true)` without an attacker, mode CATCHER).
        let w = injury_words(&fall("stab", None, "catcher"), &map).unwrap();
        let i = Injury::of_words(w[0], w[1]).unwrap();
        assert_eq!((i.kind, i.mode, i.attacker), (kind::STAB, ffb_fast::enums::ApothecaryMode::Catcher, ffb_fast::board::NO_SLOT));
        assert!(injury_words(&fall("stab", Some(h.as_str()), "catcher"), &map).is_err());
    }

    /// The engine's `modifiedInjuryContext` (`InjuryContext::write_json`, nested in the result's
    /// object): read as the alternate of a block result with the result's players and mode
    /// (`modified_context`); an alternate of another defender, or of a result that is no
    /// block, refuses. StepApothecary's loader passes over it (its reports alone read it);
    /// every other reader of a result refuses it (`injury_words`).
    #[test]
    fn a_modified_injury_context_is_read_as_the_alternate() {
        use ffb_fast::injury::{kind, Injury};
        use serde_json::json;
        let g = new_oracle_game(1, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let h = g.game().team_home.players[0].id.clone();
        let a = g.game().team_away.players[0].id.clone();
        let b = g.game().team_away.players[1].id.clone();
        let ctx = |t: &str, injury: u32, broken: bool, defender: &str| {
            json!({
                "injuryType": t, "defenderId": defender, "attackerId": h, "armorBroken": broken,
                "injury": injury as i64, "apothecaryStatus": "noApothecary", "apothecaryMode": "defender",
                "injuryDecay": null, "seriousInjuryDecay": null
            })
        };
        let with = |t: &str, defender: &str| {
            let mut r = ctx(t, ffb_fast::pstate::PRONE, false, &a);
            r["modifiedInjuryContext"] = ctx(t, ffb_fast::pstate::STUNNED, true, defender);
            r
        };
        let r = with("block", &a);
        let want = Injury {
            defender: map.slot(&a).unwrap(),
            mode: ffb_fast::enums::ApothecaryMode::Defender,
            base: ffb_fast::pstate::STUNNED,
            armor_broken: true,
            attacker: map.slot(&h).unwrap(),
            request: false,
            kind: kind::BLOCK,
        };
        assert_eq!(modified_context(&r, &map), Ok(Some(want)));
        assert!(injury_words(&r, &map).is_err());
        assert!(injury_words_with(&r, &map, true).is_ok());
        assert!(modified_context(&with("block", &b), &map).is_err());
        // A foul's alternate (Lone Fouler, Savage Mauling) is read since 12-26, a stab's (Toxin
        // Connoisseur, Master Assassin) too.
        assert_eq!(modified_context(&with("foul", &a), &map).map(|i| i.map(|i| i.kind)), Ok(Some(kind::FOUL)));
        // (A stab's armour that held leaves no injury.)
        let mut stab = with("stab", &a);
        stab["injury"] = serde_json::Value::Null;
        assert_eq!(modified_context(&stab, &map).map(|i| i.map(|i| i.kind)), Ok(Some(kind::STAB)));
        assert_eq!(modified_context(&ctx("block", ffb_fast::pstate::PRONE, false, &a), &map), Ok(None));
    }

    /// A blitz declared with a folded defender maps to the plain blitz declaration (the engine
    /// step's blitz arm never reads the fold), also when the id names no player; a block keeps
    /// its defender.
    #[test]
    fn a_blitz_declared_with_a_defender_is_the_plain_blitz_declaration() {
        let g = new_oracle_game(1, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let ids: Vec<String> = g.game().team_home.players.iter().map(|p| p.id.clone()).collect();
        let away: Vec<String> = g.game().team_away.players.iter().map(|p| p.id.clone()).collect();
        let blitz = |d: Option<String>| {
            action_of(
                &EngineAction::ActivatePlayer { player_id: ids[0].clone(), player_action: PlayerActionChoice::Blitz, block_defender_id: d },
                &map,
            )
        };
        let plain = blitz(None).expect("mapped");
        assert_eq!((plain.kind, plain.b), (act::ACTIVATE, ffb_fast::enums::PlayerAction::Blitz as i16));
        for d in [Some(away[0].clone()), Some("nobody".to_string())] {
            let with = blitz(d).expect("mapped");
            assert_eq!((with.kind, with.a, with.b), (plain.kind, plain.a, plain.b));
        }
        let block = action_of(
            &EngineAction::ActivatePlayer {
                player_id: ids[0].clone(),
                player_action: PlayerActionChoice::Block,
                block_defender_id: Some(away[0].clone()),
            },
            &map,
        )
        .expect("mapped");
        assert_eq!((block.kind, block.b), (act::ACTIVATE_BLOCK, map.slot(&away[0]).unwrap() as i16));
    }

    /// Which GoForIt a loaded entry is, from the steps after it: checked on the sequences the
    /// fast core builds (their GoForIt entries carry the answer in `phase`), at every depth a
    /// stack can have them (two steps must follow), and unknown for any other neighbours.
    #[test]
    fn a_loaded_go_for_it_is_told_apart_by_the_steps_after_it() {
        use ffb_fast::enums::Label;
        use ffb_fast::steps::go_for_it::{BALL_AND_CHAIN, BUILT};
        let mut seen = [0u32; 2];
        let mut check = |seq: &[Entry]| {
            for (i, e) in seq.iter().enumerate() {
                if e.step == StepId::GoForIt {
                    assert_eq!(go_for_it_kind(seq.get(i + 1), seq.get(i + 2)), e.phase & (BUILT | BALL_AND_CHAIN), "step {i}");
                    seen[(e.phase & BALL_AND_CHAIN != 0) as usize] += 1;
                }
            }
        };
        use ffb_fast::geom::Coord;
        use ffb_fast::seqs;
        let builders: [&dyn Fn(&mut Fx); 6] = [
            &|fx| {
                seqs::move_(fx, &seqs::MoveParams { move_stack_len: 1, gaze_victim: ffb_fast::board::NO_SLOT, move_start: Coord::new(5, 5), bloodlust_action: None })
            },
            &|fx| seqs::blitz_move(fx, &seqs::BlitzMoveParams { move_stack_len: 1, gaze_victim: ffb_fast::board::NO_SLOT, move_start: Coord::new(5, 5) }),
            &|fx| seqs::blitz_block(fx, &seqs::BlitzBlockParams { block_defender: 40, publish_defender: false }),
            &|fx| seqs::blitz_block(fx, &seqs::BlitzBlockParams { block_defender: ffb_fast::board::NO_SLOT, publish_defender: true }),
            &|fx| seqs::block(fx, &seqs::BlockParams { block_defender: 40 }),
            &|fx| seqs::block(fx, &seqs::BlockParams { block_defender: ffb_fast::board::NO_SLOT }),
        ];
        for build in builders {
            let mut fx = Box::new(Fx::new());
            build(&mut fx);
            check(fx.pushed());
        }
        // Move and blitz move have both steps, a blitz block the plain one, a block the ball
        // and chain's (the last two built twice here).
        assert_eq!(seen, [4, 4]);
        let step = |id, label| {
            let mut e = Entry::new(id);
            e.label = label;
            e
        };
        let gfi = step(StepId::GoForIt, Label::None);
        let steady = step(StepId::SteadyFooting, Label::STEADY_FOOTING);
        let tentacles = step(StepId::Tentacles, Label::None);
        assert_eq!(go_for_it_kind(Some(&steady), Some(&tentacles)), BUILT | BALL_AND_CHAIN);
        assert_eq!(go_for_it_kind(Some(&gfi), Some(&steady)), BUILT);
        assert_eq!(go_for_it_kind(Some(&gfi), Some(&tentacles)), 0);
        assert_eq!(go_for_it_kind(Some(&step(StepId::SteadyFooting, Label::None)), Some(&tentacles)), 0);
        assert_eq!(go_for_it_kind(Some(&steady), Some(&step(StepId::DumpOff, Label::None))), 0);
        assert_eq!(go_for_it_kind(Some(&steady), None), 0);
        assert_eq!(go_for_it_kind(None, None), 0);
    }

    fn load(s: &OracleStep) -> Result<Entry, String> {
        load_payload(s, &a_map())
    }

    /// (m37 r15) EndTurn's sets: players in team slot 17 and up load into the continuation entry
    /// (`end_turn::CONT_SETS`), the rest into the entry; the step reads them back whole
    /// (`end_turn::state_with`). `load_payload` alone still refuses them.
    #[test]
    fn end_turn_sets_past_slot_16_load_into_the_continuation() {
        use ffb_fast::steps::end_turn;
        use serde_json::json;
        let mut g = new_oracle_game(1, "lineman", "lineman");
        let game = &mut g.game;
        let first = game.team_home.players[0].clone();
        let mut k = 0;
        while game.team_home.players.len() < 24 {
            let mut p = first.clone();
            p.id = format!("m37t-extra-{k}");
            k += 1;
            game.team_home.players.push(p);
        }
        let map = SlotMap::of(g.game()).unwrap();
        let id = |s: u8| map.id(s).unwrap().to_string();
        let away = |s: u8| map.id(ffb_fast::board::TEAM_SLOTS as u8 + s).unwrap().to_string();
        let step = OracleStep {
            entry: Entry::new(StepId::EndTurn),
            json: json!({"playerIdsArgued": [id(2), id(17), id(23)], "playerIdsFailedBribe": [id(20), away(1)]}),
        };
        assert!(load_payload(&step, &map).is_err());
        let (e, c) = load_payload_cont(&step, &map).unwrap();
        let c = c.expect("a continuation entry");
        assert!(c.flags & ffb_fast::stack::F_CONT != 0 && c.phase == end_turn::CONT_SETS);
        let s = end_turn::state_with(&e, &[c]);
        assert_eq!((s.argued, s.failed), ([1 << 2 | 1 << 17 | 1 << 23, 0], [1 << 20, 1 << 1]));
        // Without such a player: no continuation entry.
        let low = OracleStep { entry: Entry::new(StepId::EndTurn), json: json!({"playerIdsArgued": [id(2)]}) };
        assert_eq!(load_payload_cont(&low, &map).unwrap(), (load_payload(&low, &map).unwrap(), None));
    }

    /// StepApplyKickoffResult's `playerIdsSelected` loads as a bit per eligible player (slot
    /// order); a chosen player who is not eligible refuses the step. The Solid Defence / Charge
    /// choice maps to `act::KICKOFF_CHOICE` with the listed players.
    #[test]
    fn the_kickoff_choice_loads_and_maps() {
        use ffb_fast::steps::kickoff::apply_kickoff_result as k;
        use serde_json::json;
        let map = a_map();
        let id = |s: u8| map.id(s).unwrap().to_string();
        let ld = |json| load_payload(&OracleStep { entry: Entry::new(StepId::ApplyKickoffResult), json }, &map);
        let e = ld(json!({"eligiblePlayerIds": [id(1), id(4), id(6)], "playerIdsSelected": [id(6), id(1), id(6)]})).unwrap();
        assert_eq!((k::eligible(&e), e.p[k::SELECTED], k::selected(&e)), (1 << 1 | 1 << 4 | 1 << 6, 0b101, 1 << 1 | 1 << 6));
        let e = ld(json!({"eligiblePlayerIds": [id(1)], "playerIdsSelected": []})).unwrap();
        assert_eq!(e.p[k::SELECTED], 0);
        assert!(ld(json!({"eligiblePlayerIds": [id(1)], "playerIdsSelected": [id(4)]})).is_err());
        let a = EngineAction::PlayerChoice { player_id: None, player_ids: vec![id(4), id(1)], mode: "CHARGE".into() };
        let m = action_of(&a, &map).unwrap();
        assert_eq!((m.kind, m.b, m.path.as_slice().iter().map(|c| c.x).collect::<Vec<_>>()), (act::KICKOFF_CHOICE, 1, vec![4, 1]));
    }

    /// The throw team-mate steps: the thrown player, the states, the coordinates (with their
    /// phase bits), the re-roll state and the pass result load into their words.
    #[test]
    fn the_throw_team_mate_steps_load() {
        use ffb_fast::geom::Coord;
        use ffb_fast::steps::{end_selecting as es, end_throw_team_mate as et, init_throw_team_mate as it, throw_team_mate as tt};
        use serde_json::json;
        let map = a_map();
        let id = map.id(2).unwrap().to_string();
        let ld = |step, json| load_payload(&OracleStep { entry: Entry::new(step), json }, &map).unwrap();
        let e = ld(StepId::EndSelecting, json!({"checkForgo": true, "thrownPlayerId": id}));
        assert_eq!(e.p[es::CHECK_FORGO], 1 | 3 << 1);
        // The block defender of a composite BLOCK declaration, held while the Animal Savagery
        // roll waits (engine self-play lizardman v skaven seed 61157 decision 51): `Entry::phase`,
        // slot + 1, as `end_selecting::set_param` keeps it; none is 0; an unknown id refuses.
        let e = ld(StepId::EndSelecting, json!({"blockDefenderId": id, "dispatchPlayerAction": "block"}));
        assert_eq!((e.phase, e.p[es::DISPATCH]), (3, es::dispatch_word(Some(ffb_fast::enums::PlayerAction::Block))));
        let mut set = Entry::new(StepId::EndSelecting);
        let p = ffb_fast::machine::Param { key: ffb_fast::enums::ParamKey::BlockDefenderId, v: 2 };
        assert_eq!(es::set_param(&mut set, &p), ffb_fast::machine::Recv::Consumed);
        assert_eq!(set.phase, e.phase);
        assert_eq!(ld(StepId::EndSelecting, json!({"blockDefenderId": null})).phase, 0);
        let unknown = OracleStep { entry: Entry::new(StepId::EndSelecting), json: json!({"blockDefenderId": "nobody"}) };
        assert!(load_payload(&unknown, &map).is_err());
        let e = ld(
            StepId::InitThrowTeamMate,
            json!({"thrownPlayerId": id, "targetCoordinate": [3, 4], "endTurn": false, "endPlayerAction": true, "isKickedPlayer": false}),
        );
        assert_eq!(
            (e.p[it::THROWN], e.p[it::TARGET], e.p[it::FLAGS], e.phase),
            (3, Coord::new(3, 4).pack(), it::F_END_PLAYER_ACTION, it::PH_TARGET)
        );
        let e = ld(StepId::InitThrowTeamMate, json!({"thrownPlayerId": null, "targetCoordinate": null}));
        assert_eq!((e.p, e.phase), ([0; 6], 0));
        let e = ld(
            StepId::ThrowTeamMate,
            json!({"reRolledAction": "Throw Team-Mate", "reRollSource": "Team ReRoll", "thrownPlayerId": id,
                "thrownPlayerState": 272, "thrownPlayerHasBall": true, "passResult": "INACCURATE", "isKickedPlayer": false}),
        );
        assert_eq!(e.p[tt::RR], 12 | 1 << 5 | tt::F_HAS_BALL | 2 << 10);
        let word = |v| ffb_fast::pstate::PState::to_word(v).unwrap();
        assert_eq!((e.p[tt::THROWN_STATE], e.p[tt::THROWN]), (word(272), 3));
        let bullseye = OracleStep { entry: Entry::new(StepId::ThrowTeamMate), json: json!({"usingBullseye": true}) };
        assert!(load_payload(&bullseye, &map).is_err());
        let e = ld(
            StepId::EndThrowTeamMate,
            json!({"endTurn": true, "thrownPlayerId": id, "thrownPlayerState": 3, "oldDefenderState": 257,
                "thrownPlayerHasBall": true, "thrownPlayerCoordinate": [14, 9], "playerAction": null, "checkForgo": true}),
        );
        assert_eq!(e.p[et::FLAGS], et::F_END_TURN | et::F_HAS_BALL | et::F_CHECK_FORGO | 3 << 4);
        assert_eq!(
            (e.p[et::THROWN_STATE], e.p[et::OLD_STATE], e.p[et::COORDINATE], e.phase),
            (3, word(257), Coord::new(14, 9).pack(), et::PH_COORDINATE)
        );
    }

    /// The scatter steps and the landing: the optional states and the coordinate with their
    /// phase bits, the tri-state ball flag, the pass results, the kept roll and re-roll state.
    #[test]
    fn the_scatter_player_steps_load() {
        use ffb_fast::geom::Coord;
        use ffb_fast::steps::{dispatch_scatter_player as ds, end_scatter_player as en, init_scatter_player as is, right_stuff as rs, trap_door as td};
        use serde_json::json;
        let map = a_map();
        let id = map.id(2).unwrap().to_string();
        let ld = |step, json| load_payload(&OracleStep { entry: Entry::new(step), json }, &map).unwrap();
        let e = ld(
            StepId::DispatchScatterPlayer,
            json!({"thrownPlayerId": id, "thrownPlayerState": 272, "thrownPlayerHasBall": true, "passResult": "INACCURATE",
                "isKickedPlayer": false, "oldDefenderState": 257}),
        );
        let word = |v| ffb_fast::pstate::PState::to_word(v).unwrap();
        assert_eq!((e.p[ds::THROWN_STATE], e.p[ds::OLD_STATE], e.p[ds::THROWN]), (word(272), word(257), 3));
        assert_eq!((e.p[ds::FLAGS], e.phase), (ds::F_HAS_BALL | ds::R_INACCURATE << 2, ds::PH_STATE));
        let e = ld(StepId::DispatchScatterPlayer, json!({"thrownPlayerId": null, "passResult": "FUMBLE", "thrownPlayerState": null}));
        assert_eq!((e.p, e.phase), ([0; 6], 0));
        let e = ld(
            StepId::InitScatterPlayer,
            json!({"reRolledAction": null, "reRollSource": null, "thrownPlayerId": id, "thrownPlayerState": 21,
                "thrownPlayerHasBall": false, "thrownPlayerCoordinate": [4, 6], "throwScatter": true, "isKickedPlayer": false,
                "scatterDirection": null, "usingBullseye": null, "usingSwoop": false, "oldDefenderState": 257,
                "isCarriedPlayer": false, "passResult": "ACCURATE", "scatterCount": 0, "coordinateFrom": null,
                "coordinateTo": null, "reRolling": false}),
        );
        assert_eq!((e.p[is::THROWN_STATE], e.p[is::OLD_STATE], e.p[is::COORDINATE]), (21, word(257), Coord::new(4, 6).pack()));
        assert_eq!((e.p[is::FLAGS], e.p[is::THROWN], e.p[is::SCATTER_COUNT]), (is::F_THROW_SCATTER | 1 << 7, 3, 0));
        assert_eq!(e.phase, is::PH_COORDINATE | is::PH_STATE | is::PH_OLD);
        let e = ld(StepId::InitScatterPlayer, json!({"usingBullseye": false, "passResult": "FUMBLE"}));
        assert_eq!(e.p[is::FLAGS], 1 << 5 | 3 << 7);
        // The swoop's direction is held (bits 9-12, the direction + 1). The scatter squares of
        // an open Bullseye choice are held in nine bits each (one step off the pitch at most);
        // a square further off is refused.
        let e = ld(StepId::InitScatterPlayer, json!({"scatterDirection": "North"}));
        assert_ne!(e.p[is::FLAGS] >> 9 & 15, 0);
        let e = ld(
            StepId::InitScatterPlayer,
            json!({"thrownPlayerId": id, "coordinateFrom": [1, 1], "coordinateTo": [26, -1], "reRolling": true, "scatterCount": 2}),
        );
        assert_eq!(e.p[is::THROWN] & 0x7f, 3);
        assert_eq!(ffb_fast::steps::word_sq9(e.p[is::THROWN] >> 7 & 0x1ff), Coord::new(1, 1));
        assert_eq!(e.p[is::SCATTER_COUNT] & 7, 2 | 4);
        assert_eq!(ffb_fast::steps::word_sq9(e.p[is::SCATTER_COUNT] >> 3 & 0x1ff), Coord::new(26, -1));
        let far = OracleStep { entry: Entry::new(StepId::InitScatterPlayer), json: json!({"coordinateFrom": [28, 1]}) };
        assert!(load_payload(&far, &map).is_err());
        let e = ld(
            StepId::EndScatterPlayer,
            json!({"thrownPlayerId": id, "thrownPlayerState": 21, "thrownPlayerHasBall": true, "thrownPlayerCoordinate": [9, 2],
                "isKickedPlayer": false, "oldDefenderState": null, "isCarriedPlayer": false}),
        );
        assert_eq!((e.p[en::THROWN_STATE], e.p[en::COORDINATE], e.p[en::FLAGS], e.p[en::THROWN]), (21, Coord::new(9, 2).pack(), en::F_HAS_BALL, 3));
        assert_eq!(e.phase, en::PH_COORDINATE | en::PH_STATE);
        let e = ld(
            StepId::RightStuff,
            json!({"reRolledAction": "Right Stuff", "reRollSource": "Team ReRoll", "thrownPlayerHasBall": false,
                "thrownPlayerId": id, "dropThrownPlayer": false, "passResult": "INACCURATE", "isKickedPlayer": false,
                "oldDefenderState": 257, "usingSwoop": false, "rightStuffRoll": 2, "reRollUsed": false,
                "awaitingRescue": true, "selectedAgilityModifierSkills": []}),
        );
        assert_eq!((e.p[rs::OLD_STATE], e.p[rs::THROWN], e.p[rs::FLAGS], e.phase), (word(257), 3, 1 | 2 << 5, rs::PH_OLD));
        assert_eq!(e.p[rs::STATE], 2 | 1 << 4 | 13 << rs::RR_SHIFT | 1 << (rs::RR_SHIFT + 5));
        let e = ld(StepId::RightStuff, json!({"thrownPlayerHasBall": true, "passResult": null}));
        assert_eq!(e.p[rs::FLAGS], 2);
        let e = ld(StepId::TrapDoor, json!({"thrownPlayerHasBall": false}));
        assert_eq!(e.p[td::FLAGS], 1 << td::HAS_BALL_SHIFT);
        let e = ld(
            StepId::TrapDoor,
            json!({"reRolledAction": "Trapdoor", "reRollSource": "Team ReRoll", "playerId": id, "playerWasPushed": true}),
        );
        assert_eq!((e.p[td::FLAGS], e.p[td::PLAYER]), (1 | 1 << td::RR_SHIFT | 1 << (td::RR_SHIFT + 5), 3));
        // StepTreacherous `json_round_trip_matches_java_keys`: endTurn, endPlayerAction,
        // gotoLabelOnFailure.
        let e = ld(StepId::Treacherous, json!({"endTurn": true, "endPlayerAction": true, "gotoLabelOnFailure": "endSelecting"}));
        assert_eq!(e.p[..2], [3, Label::END_SELECTING as i16]);
        // EndPassing's ball snatcher set to nobody (DropDivingTackler's PLAYER_ID ""): no
        // player, the set bit; null leaves both clear.
        use ffb_fast::steps::end_passing as ep;
        let e = ld(StepId::EndPassing, json!({"playerId": ""}));
        assert_eq!((e.p[ep::SNATCHER], e.phase & ep::PH_SNATCHER_SET), (0, ep::PH_SNATCHER_SET));
        let e = ld(StepId::EndPassing, json!({"playerId": null}));
        assert_eq!((e.p[ep::SNATCHER], e.phase & ep::PH_SNATCHER_SET), (0, 0));
        // PlaceBall's carrier is slot + 1 (0 = none).
        let mid = map.id(0).unwrap().to_string();
        let e = ld(StepId::PlaceBall, json!({"playerId": mid}));
        assert_eq!(e.p[ffb_fast::steps::place_ball::PLAYER], 1);
        let e = ld(StepId::PlaceBall, json!({"playerId": null}));
        assert_eq!(e.p[ffb_fast::steps::place_ball::PLAYER], 0);
    }

    /// A field the step's table does not name stops the entry when it is set, and only then.
    #[test]
    fn an_unknown_set_field_refuses_the_step() {
        let step = |json| OracleStep { entry: Entry::new(StepId::GotoLabel), json };
        assert!(load(&step(serde_json::json!({"stepId": "gotoLabel", "gotoLabel": "next", "other": null, "list": []}))).is_ok());
        assert!(load(&step(serde_json::json!({"gotoLabel": "next", "other": 0}))).is_err());
        assert!(load(&step(serde_json::json!({"gotoLabel": "next", "other": true}))).is_err());
        // An unported kind is taken as it is.
        let unported = OracleStep { entry: Entry::new(StepId::KickTeamMate), json: serde_json::json!({"other": 3}) };
        assert!(load(&unported).is_ok());
    }

    /// A ResolvePass held under a thrower of the team the turn mode does not expect (a pass
    /// blocker's pass, whose interception the engine keeps outside the JSON) is not entered;
    /// the playing team's thrower, a DUMP_OFF's, a bomb, or no ResolvePass is.
    #[test]
    fn a_resolve_pass_under_a_thrower_of_the_other_team_is_not_entered() {
        use ffb_fast::enums::{PlayerAction, TurnMode};
        let (home, away) = (0u8, ffb_fast::board::TEAM_SLOTS as u8);
        assert!(ffb_fast::board::is_home_slot(home) && !ffb_fast::board::is_home_slot(away));
        let mut pos = ffb_fast::state::Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.thrower_action = Some(PlayerAction::Pass);
        let resolve = Entry::new(StepId::ResolvePass);
        let other = Entry::new(StepId::EndPassing);
        let mut below = Stack::new();
        assert!(below.push(resolve));
        let empty = Stack::new();
        pos.g.thrower = away;
        assert!(resolve_pass_unloadable(&pos, &resolve, &empty));
        assert!(resolve_pass_unloadable(&pos, &other, &below));
        assert!(!resolve_pass_unloadable(&pos, &other, &empty));
        // An interception inside the window: the old mode counts.
        pos.g.turn_mode = TurnMode::Interception;
        pos.g.pass_old_turn_mode = Some(TurnMode::DumpOff);
        assert!(!resolve_pass_unloadable(&pos, &resolve, &empty));
        pos.g.pass_old_turn_mode = Some(TurnMode::Regular);
        assert!(resolve_pass_unloadable(&pos, &resolve, &empty));
        pos.g.turn_mode = TurnMode::DumpOff;
        assert!(!resolve_pass_unloadable(&pos, &resolve, &empty));
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.thrower_action = Some(PlayerAction::ThrowBomb);
        assert!(!resolve_pass_unloadable(&pos, &resolve, &empty));
        pos.g.thrower_action = Some(PlayerAction::Pass);
        pos.g.thrower = home;
        assert!(!resolve_pass_unloadable(&pos, &resolve, &empty));
        pos.g.thrower = ffb_fast::board::NO_SLOT;
        assert!(!resolve_pass_unloadable(&pos, &resolve, &empty));
    }

    /// (F17.2 W2) The engine's double-attacker branch of StepApothecaryMultiple
    /// (step_apothecary_multiple.rs:623-657) needs `regenerationFailedResults` not empty, which
    /// the live step never holds after its first call (it swaps the list into its results) and
    /// writes as an empty list; only a step read from a JSON that holds one could take the
    /// branch. The entry refuses such a step (an OUT, never a silent difference):
    /// `docs/fast/F17_2_MODEL_VIEW.md` 8.1.
    #[test]
    fn a_multiple_apothecary_holding_failed_regenerations_is_refused() {
        let g = new_oracle_game(1, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let ld = |json| load_payload(&OracleStep { entry: Entry::new(StepId::ApothecaryMultiple), json }, &map);
        let done = ld(serde_json::json!({"injuryResultsRegenerationFailed": [], "injuryResults": []})).unwrap();
        assert_ne!(done.phase & ffb_fast::steps::multi_block::apothecary_multiple::PH_REGEN_DONE, 0);
        let held = serde_json::json!({"injuryResultsRegenerationFailed": [{"defenderId": "home_01"}], "injuryResults": []});
        let why = ld(held).unwrap_err();
        assert!(why.contains("ApothecaryMultiple.injuryResultsRegenerationFailed is set"), "{why}");
    }

    /// The Apothecary step's `injuryResult` and the Steady Footing step's context load into
    /// the packed forms of the fast core; what the fast core does not make is refused.
    #[test]
    fn an_injury_result_and_a_steady_footing_context_load_from_the_engine_json() {
        use ffb_fast::enums::ApothecaryMode;
        use ffb_fast::injury::{kind, DropCtx, Injury, Sfc};
        use ffb_fast::pstate::{KNOCKED_OUT, STUNNED};
        use ffb_fast::steps::apothecary as s;
        let g = new_oracle_game(1, "lineman", "lineman");
        let map = SlotMap::of(g.game()).unwrap();
        let (home, away) = (g.game().team_home.players[0].id.clone(), g.game().team_away.players[1].id.clone());
        // The engine's own sample (`ffb-engine/src/injury.rs`, the round-trip test).
        let result = |status: &str, injury: u32, kind: &str| {
            serde_json::json!({
                "alreadyReported": true, "preRegeneration": true, "injuryType": kind,
                "defenderId": home, "defenderPosition": [11, 10], "attackerId": away, "armorRoll": [6, 3],
                "armorBroken": true, "injuryRoll": [4, 5], "injury": injury, "injuryDecay": null, "casualtyRoll": null,
                "seriousInjury": null, "seriousInjuryDecay": null, "apothecaryStatus": status,
                "apothecaryMode": "defender", "armorModifiers": [], "injuryModifiers": []
            })
        };
        let apothecary = |result: Value, ty: Value| {
            let json = serde_json::json!({"apothecaryMode": "defender", "injuryResult": result, "showReport": true, "apothecaryType": ty});
            load_payload(&OracleStep { entry: Entry::new(StepId::Apothecary), json }, &map)
        };
        let want = |base, request| Injury {
            defender: map.slot(&home).unwrap(),
            mode: ApothecaryMode::Defender,
            base,
            armor_broken: true,
            attacker: map.slot(&away).unwrap(),
            request,
            kind: kind::BLOCK,
        };
        let e = apothecary(result("waitForApothecaryUse", KNOCKED_OUT, "block"), Value::Null).unwrap();
        assert_eq!(Injury::of_words(e.p[s::RESULT], e.p[s::RESULT + 1]), Some(want(KNOCKED_OUT, true)));
        assert_eq!(e.p[s::STATE], s::status::WAIT_FOR_APOTHECARY_USE);
        assert_eq!(e.p[s::APOTHECARY_MODE], ApothecaryMode::Defender as i16 + 1);
        let e = apothecary(result("noApothecary", STUNNED, "block"), Value::Null).unwrap();
        assert_eq!(Injury::of_words(e.p[s::RESULT], e.p[s::RESULT + 1]), Some(want(STUNNED, false)));
        assert_eq!(e.p[s::STATE], 0);
        let e = apothecary(result("waitForApothecaryUse", KNOCKED_OUT, "block"), "WANDERING".into()).unwrap();
        assert_eq!((e.p[s::STATE] & s::ST_TYPE) >> s::ST_TYPE_SHIFT, s::apo::WANDERING);
        assert_eq!(e.p[s::STATE] & s::ST_STATUS, s::status::WAIT_FOR_APOTHECARY_USE);
        // No result: the fresh entry with its mode.
        let e = apothecary(Value::Null, Value::Null).unwrap();
        assert_eq!(e.p, [ApothecaryMode::Defender as i16 + 1, 0, 0, 0, 0, 0]);
        // Refused: another injury type, a status of a prompt that is not ported, a state with
        // flag bits.
        assert!(apothecary(result("doRequest", KNOCKED_OUT, "ttmLanding"), Value::Null).is_err());
        assert!(apothecary(result("noSuchStatus", KNOCKED_OUT, "block"), Value::Null).is_err());
        let e = apothecary(result("waitForGettingEven", KNOCKED_OUT, "block"), Value::Null).unwrap();
        assert_eq!(e.p[s::STATE] & s::ST_STATUS, s::status::WAIT_FOR_GETTING_EVEN);
        assert!(apothecary(result("doRequest", KNOCKED_OUT | 0x100, "block"), Value::Null).is_err());
        // The keg (`StepThrowKeg::hit_player`): no attacker, mode DEFENDER; with an attacker it
        // is refused.
        let mut keg = result("doRequest", KNOCKED_OUT, "kegHit");
        assert!(apothecary(keg.clone(), Value::Null).is_err());
        keg["attackerId"] = Value::Null;
        let e = apothecary(keg, Value::Null).unwrap();
        assert_eq!(
            Injury::of_words(e.p[s::RESULT], e.p[s::RESULT + 1]),
            Some(Injury { attacker: ffb_fast::board::NO_SLOT, kind: kind::KEG_HIT, ..want(KNOCKED_OUT, true) })
        );
        // The blast (`StepThenIStartedBlastin::hit_player`): no attacker, mode DEFENDER; with an
        // attacker it is refused.
        let mut blast = result("doRequest", KNOCKED_OUT, "startedBlastin");
        assert!(apothecary(blast.clone(), Value::Null).is_err());
        blast["attackerId"] = Value::Null;
        let e = apothecary(blast, Value::Null).unwrap();
        assert_eq!(
            Injury::of_words(e.p[s::RESULT], e.p[s::RESULT + 1]),
            Some(Injury { attacker: ffb_fast::board::NO_SLOT, kind: kind::BLASTIN, ..want(KNOCKED_OUT, true) })
        );
        // The bomb that gives its bombardier SPP: the bombardier the attacker, mode
        // SPECIAL_EFFECT; without an attacker it is refused (the plain bomb has none).
        let mut bomb = result("doRequest", KNOCKED_OUT, "bombForSpp");
        bomb["apothecaryMode"] = "specialEffect".into();
        let e = apothecary(bomb.clone(), Value::Null).unwrap();
        assert_eq!(
            Injury::of_words(e.p[s::RESULT], e.p[s::RESULT + 1]),
            Some(Injury { mode: ApothecaryMode::SpecialEffect, kind: kind::BOMB_FOR_SPP, ..want(KNOCKED_OUT, true) })
        );
        bomb["attackerId"] = Value::Null;
        assert!(apothecary(bomb, Value::Null).is_err());

        let steady = |context: Value| {
            let json = serde_json::json!({"apothecaryMode": "defender", "skip": true, "steadyFootingContext": context});
            load_payload(&OracleStep { entry: Entry::new(StepId::SteadyFooting), json }, &map)
        };
        let drop = |label: Value| {
            serde_json::json!({"playerId": home, "injuryResult": result("doRequest", KNOCKED_OUT, "block"), "endTurn": true,
                "apothecaryMode": "defender", "label": label, "eligibleForSafePairOfHands": false,
                "requiresArmourBreak": false, "alreadyDropped": true, "modifiedInjuryEndsTurn": false,
                "endTurnWithoutKnockdown": false})
        };
        let context = DropCtx {
            injury: want(KNOCKED_OUT, true),
            end_turn: true,
            eligible_for_safe_pair_of_hands: false,
            requires_armour_break: false,
            already_dropped: true,
            end_turn_without_knockdown: false,
        };
        let held = |e: &Entry| {
            use ffb_fast::steps::steady_footing::{CONTEXT, SKIP};
            (e.p[CONTEXT] as u16 as i32 | ((e.p[SKIP] as u16 >> 1) as i32) << 16, e.p[SKIP] & 1)
        };
        let e = steady(serde_json::json!({"deferredCommands": ["DROP_PLAYER"], "dropPlayerContext": drop(Value::Null)})).unwrap();
        assert_eq!(held(&e), (Sfc::DropDeferred(context).pack(), 1));
        let e = steady(serde_json::json!({"deferredCommands": [], "dropPlayerContext": drop(Value::Null)})).unwrap();
        assert_eq!(held(&e), (Sfc::Drop(context).pack(), 1));
        // A fall by its injury type: the engine's own JSON of the two contexts the fast core
        // makes (`StepMoveDodge::fail_dodge`, `StepGoForIt::fail_gfi`); another name is refused.
        let typed = |name: &str| {
            let c = ffb_engine::drop_player_context::SteadyFootingContext::from_injury_type_name(name.into());
            steady(c.to_json_value(ffb_model::enums::Rules::Bb2025))
        };
        let e = typed("InjuryTypeDropDodge#noArmBar").unwrap();
        assert_eq!(held(&e), (Sfc::Type(ffb_fast::injury::fall::DODGE).pack(), 1));
        let e = typed("InjuryTypeDropGFI").unwrap();
        assert_eq!(held(&e), (Sfc::Type(ffb_fast::injury::fall::GFI).pack(), 1));
        assert!(typed("InjuryTypeDropDodge").is_err());
        assert!(steady(serde_json::json!({"deferredCommands": [], "injuryType": "dropDodge"})).is_err());
        // The dodge fall next to an arm bar player names him; an id that is no player is refused.
        assert!(typed("InjuryTypeDropDodgeForSpp#no such player").is_err());
        // The jumper's fall (`StepJump::handle_failure`), with and without the diving tackler;
        // one that is no player is refused.
        let e = typed("InjuryTypeDropJump").unwrap();
        assert_eq!(held(&e), (Sfc::Type(ffb_fast::injury::fall::DROP_JUMP).pack(), 1));
        assert!(typed("InjuryTypeDropJump#dt:no such player").is_err());
        assert_eq!(held(&steady(Value::Null).unwrap()), (0, 1));
        // Refused: another deferred command, a label, a bare injury result.
        assert!(steady(serde_json::json!({"deferredCommands": ["STAND_UP"], "dropPlayerContext": drop(Value::Null)})).is_err());
        assert!(steady(serde_json::json!({"deferredCommands": [], "dropPlayerContext": drop("fallDown".into())})).is_err());
        assert!(steady(serde_json::json!({"deferredCommands": [], "injuryResult": result("doRequest", KNOCKED_OUT, "block")})).is_err());
    }

    #[test]
    fn an_init_selecting_payload_loads_from_the_engine_json() {
        use ffb_fast::init_selecting as s;
        use ffb_fast::rules::goto_label;
        let load_payload = |s: &OracleStep| load(s);
        let step = OracleStep {
            entry: Entry::new(StepId::InitSelecting),
            json: serde_json::json!({"gotoLabelOnEnd": "endSelecting", "dispatchPlayerAction": null, "endTurn": false,
                "endPlayerAction": true, "forceGotoOnDispatch": false}),
        };
        let e = load_payload(&step).unwrap();
        assert_eq!(e.p[s::GOTO_ON_END], Label::END_SELECTING as i16);
        assert_eq!(e.p[s::DISPATCH], s::NO_ACTION);
        assert_eq!((e.p[s::END_TURN], e.p[s::END_PLAYER_ACTION], e.p[s::FORCE_GOTO]), (0, 1, 0));
        let step = OracleStep {
            entry: Entry::new(StepId::InitSelecting),
            json: serde_json::json!({"gotoLabelOnEnd": "endSelecting",
                "dispatchPlayerAction": ffb_model::enums::PlayerAction::BlitzSelect.name()}),
        };
        assert_eq!(load_payload(&step).unwrap().p[s::DISPATCH], s::dispatch_word(ffb_fast::enums::PlayerAction::BlitzSelect));
    }

    #[test]
    fn a_goto_label_payload_loads_from_the_engine_json() {
        use ffb_fast::rules::goto_label;
        let load_payload = |s: &OracleStep| load(s);
        let s = OracleStep {
            entry: Entry::new(StepId::GotoLabel),
            json: serde_json::json!({"gotoLabel": "next", "gotoLabelOnBlock": "endSelecting", "useAlternateLabel": true}),
        };
        let e = load_payload(&s).unwrap();
        assert_eq!(e.p[goto_label::GOTO], Label::NEXT as i16);
        assert_eq!(e.p[goto_label::ALTERNATE], Label::END_SELECTING as i16);
        assert_eq!(e.p[goto_label::USE_ALTERNATE], 1);
        let s = OracleStep { entry: Entry::new(StepId::GotoLabel), json: serde_json::json!({"gotoLabel": "dodgeAgain", "gotoLabelOnBlock": null}) };
        let e = load_payload(&s).unwrap();
        assert_eq!(e.p[goto_label::GOTO], Label::RETRY_DODGE as i16);
        assert_eq!(e.p[goto_label::ALTERNATE], Label::None as i16);
    }
}
