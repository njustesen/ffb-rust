//! Harness-forced actions: rules no agent ever plays (`docs/fast/COVERAGE_STATUS.md`, "the
//! never-reached rules"), played by rewriting the agent's action at the right prompt. Both
//! engines get the rewritten action (the runner hands the live engine's action to the fast core),
//! so parity holds; no engine is edited.
//!
//! A matchup line asks for them with the option `harnessForce` (`opts=harnessForce=zap+bugman@2`,
//! names joined by `+`, then the [`VERSION`]). The option goes into the game's options like any
//! other; no rule reads it. It makes the job not plain, so its recordings lie apart.
//!
//! - `zap`: the wizard's Fireball (the Random agent casts one under `--coverage-bias`) becomes a
//!   Zap on the same square.
//! - `bugman`, `pastries`: the purchase adds one Josef Bugman / one Bretonnian Pastries when the
//!   dialog offers it and the gold left (after the inducements the agent bought) pays for it.
//!   With `bugman`, Dwarfen Wisdom's player choice (which the agents cannot answer) picks the
//!   first eligible player, and the re-setup puts him back on his square before the agent ends
//!   it. With `pastries`, the pastries offered for a knock-out are used. (The pastries' maximum
//!   is 0 unless the game sets
//!   `inducementBretonnianPastriesMax`.)
//! - `rookies2`: the purchase buys two Riotous Rookies (one more when the agent bought one) when
//!   offered and paid for.
//! - `bloodlust` (m37): the answer to the Blood Lust action-change dialog is "change" (the
//!   agents keep the declared action), so the alternate action reaches StepEndSelecting /
//!   StepEndBlocking. A new name: the lines without it are unchanged, so [`VERSION`] stays.
//! - `standup` (m37): a prone player with Blood Lust activated to move or blitz declares
//!   STAND_UP / STAND_UP_BLITZ instead (the agents never pick them), so his Blood Lust dialog
//!   is the Select sequence's and a "change" reaches StepEndSelecting.
//! - `takerootpass` (m37): a Take Root player activated to move declares PASS_MOVE instead, so
//!   a failed Take Root makes it his pass (the action then ends with END_PLAYER_ACTION true:
//!   StepEndFeeding's pass continuation is not reached this way, m37 probe).
//! - `kickemblitz` (m37): a Kick 'em while they're down! player activated to blitz declares
//!   KICK_EM_BLITZ (the GUI's declaration), whose block StepEndBlocking ends.
//! - `targetbnc` (m37): a player activated to move, block or blitz next to an opposing Ball &
//!   Chain player who is a legal block target declares, on that player, the first of Breathe
//!   Fire, Projectile Vomit, Stab and Block the prompt offers him (the agents seldom pick the
//!   Fanatic), so the Ball & Chain defender's injury branches are reached.
//! - `feed` (m37): a Blood Lust player offered the FEED choice (the agents decline it) names the
//!   first victim offered, so StepInitFeeding's bite is reached (and, after a pass that leaves
//!   the action open, StepEndFeeding's pass continuation).
//! - `leapdt` (m37 r9): a Leap player at his move prompt next to a standing opposing Diving
//!   Tackle player declares a jump and lands two squares away (the agents seldom leap there), so
//!   StepJump's Diving Tackle question to the opposing coach is reached.
//! - `pinnedgazer` (m37 r9): a rooted or chomped player with an unused Hypnotic Gaze offered a
//!   MOVE at the activation prompt is activated to move, so StepInitSelecting's pinned-gazer end
//!   of the action is reached.
//! - `divingcatch` (m37 r9): at StepCatchScatterThrowIn's Diving Catch choice the last diver
//!   offered is chosen, so a diving catcher catches.
//! - `foendturn` (m37 round 9): Furious Outburst's target dialog is answered with END_TURN, so
//!   EndFuriousOutburst runs without a target selection state (JD-006: the engine and the fast
//!   core wait there without a prompt, Java throws).
//! - `multiblock` (m37 r12): a player activated to block or blitz who is offered MULTIPLE_BLOCK
//!   declares it instead (the agent then picks the two targets), so the multiple block's
//!   apothecary step (ApothecaryMultiple) gets its injuries.
//! - `lashout` (m37 r12): an Animal Savagery player with a standing team-mate next to him, offered
//!   a hand-off or a pass at the activation prompt, declares HAND_OVER_MOVE (odd turn numbers) or
//!   PASS_MOVE (even), whichever is offered first in that order, and at its move prompt (holding
//!   the ball) hands off or passes to a standing team-mate next to him, so a failed Animal Savagery roll
//!   lashes out at the team-mate inside a hand-off or a pass (with
//!   animalSavageryLashOutEndsActivation off the action goes on, ResetToMove).
//! - `zapwisdom` (m37 r12): Wisdom of the White Dwarf is declared whenever it is offered in the
//!   last turn of a half (turn number 8 or 16); the wizard (USE_INDUCEMENT "wizard") is used only
//!   while a Wisdom grant is held and declined otherwise; the spell is a Zap on the grant's holder
//!   (first half) or on its granter (second half), so the frog keeps or leaves the grant, and the
//!   drive end that follows unzaps him.
//! - `mercvi` (m37 r13): the first mercenary the agent hires is replaced by the first mercenary
//!   row (position-id order) whose position has a special action's skill (Stab, Chainsaw, Ball
//!   & Chain, Bombardier, Projectile Vomit, Breathe Fire) and Devious among its normal
//!   categories, hired with the extra skill Violent Innovator, when the gold pays for it; so a
//!   special action's casualty gives Violent Innovator's SPP (`grantsSppFromSpecialActionsCas`).
//! - `mercvll` (m37 r13): as `mercvi`, the first row with Agility among its normal categories
//!   and neither Leap nor Very Long Legs, hired with Very Long Legs (Intensive Training's Leap
//!   next to it is `itpick`'s).
//! - `itpick` (m37 r13): the purchase takes three prayers (when the gold pays), and Intensive
//!   Training's skill choice is Violent Innovator when offered, else Leap for a player with Very
//!   Long Legs, else the agent's.
//! - `lashball` (m37 r13): a standing ball carrier without Animal Savagery, next to a standing
//!   Animal Savagery team-mate, is activated to hand off (HAND_OVER_MOVE) and hands the ball to
//!   him; with `lashout` that player's own hand-off or pass then rolls Animal Savagery with the
//!   action open.
//! - `pushchain` (m37 r14): at a pushback choice the first occupied square offered is taken (a
//!   chain push), and Stand Firm / Side Step are answered "no", so chains grow and the answer
//!   maps fill. A new name: the lines without it are unchanged, so [`VERSION`] stays.
//! - `formation` (m37 r15): every setup of both teams is a column nine deep in the middle row
//!   (home view: (12..=4, 7) from the front, then (12, 6) and (12, 8) on the line of
//!   scrimmage), filled with the Stand Firm / Side Step / Grab players first, then by jersey
//!   number (the canonical setup's order); when the reserves left are no more than the line of
//!   scrimmage still needs, they go there. A block on the
//!   column's front pushes into it, so (with `pushchain`) chains run five to nine deep and
//!   their answer maps hold several players: the position is built by the setup instead of
//!   hoped for from play. A new name, so [`VERSION`] stays.
//! - `skillecho` (m37 r16): the random agent answers every skill question it has no arm for
//!   with `UseSkill` naming Block as a placeholder; a step that gates the answer by the skill's
//!   property (Juggernaut's, Kaboom's, Safe Pass's) does not take it and asks again forever
//!   (the "no progress" STOPs of the star oracle). The answer names the skill asked about,
//!   with the agent's use / decline kept. A new name, so [`VERSION`] stays.
//! - `lashany` (m37 lane T r15): an Animal Savagery player with a standing team-mate next to
//!   him declares, at the activation prompt, the action of the rotation Move, Block (on the
//!   first standing opponent next to him), Blitz, Foul, Hand-off, Pass that the turn number
//!   picks (or the next he is offered), so a lash out (with
//!   animalSavageryLashOutEndsActivation off: ResetToMove) comes with each action on the
//!   stack. A new name, so [`VERSION`] stays.
//! - `zap2` (m37 lane T r15): the wizard is used whenever it is offered, and the spell is a Zap
//!   on the first opposing frog on the pitch (a second zap of a zapped player), else on the
//!   first standing opposing player on the pitch; with `inducementWizardsMax` 2 or more the
//!   purchase takes two wizards (when the gold pays), so one team can zap its frog again. A new
//!   name, so [`VERSION`] stays.
//! - `lashmate` (m37 lane T r16): an Animal Savagery player who holds the ball, with a standing
//!   team-mate next to him, declares a hand-off (odd turn numbers) or a pass (even) with that
//!   team-mate as its receiver (the composite declaration), so his Animal Savagery is rolled in
//!   the pass sequence, which knows the catcher; the lash-out choice during a hand-off or a pass
//!   is that team-mate when he is offered. With `lashball` (the ball to the Animal Savagery
//!   player) and animalSavageryLashOutEndsActivation off, each such lash out resets the action
//!   to its move (HAND_OVER_MOVE, PASS: ResetToMove). A new name, so [`VERSION`] stays.
//! - `puntcrowd` (12-29): a ball carrier offered PUNT at the activation prompt declares it,
//!   and the punt-to-crowd question is answered "yes", so StepPuntDirection's touchback
//!   throw-in from the punter's (interior) square reaches StepCatchScatterThrowIn, where Java's
//!   ThrowInMechanic throws ("Unable to determine throwInDirection"). Both engines must stall
//!   there alike. A new name, so [`VERSION`] stays.
//! - `mascot` (F17.1): the purchase adds one Team Mascot when the dialog offers it and the gold
//!   left pays for it, and every bb2025 re-roll dialog that lists the mascot (the
//!   re-roll-properties and the modifier-choice dialogs) is answered "Team Mascot", so the
//!   mascot roll (`ReportMascotUsed`) is reached without the coverage bias too (the agents buy
//!   the mascot only under the bias with gold to spend, `COVERAGE_INDUCEMENTS`, and name it
//!   only under the bias, `bias_re_roll_source`). A new name, so [`VERSION`] stays.
//! - `stall` (12-31): the stalling rule on purpose. At the activation prompt, when the agent
//!   activates a player or ends the turn and a player of the acting team holds the ball, the
//!   turn number (of the acting team) picks: 5k ends the turn with the carrier not activated
//!   (CHECK_FORGO: StepForgoneStalling), 5k+1 and 5k+2 activate him to move (no PASS_MOVE: see `stall`),
//!   5k+3 to hand off (HAND_OVER_MOVE), each the first of them offered, else to move; 5k+4 keeps
//!   the agent's choice. At the carrier's move prompt, while he holds the ball and the stalling
//!   flag is up (`StepInitSelecting::check_for_staller` found him unmarked with an open path),
//!   he steps to the first square offered outside the end zones (an action ended before the
//!   first step is a deselection, and the carrier is offered again) and the action ends (except
//!   in 5k+4), so StepStallingPlayer throws its rock (turns 1 to 6), at a Steady Footing staller
//!   too (at head the rock bypasses Steady Footing). A new name, so
//!   [`VERSION`] stays.
//! - `doublehire` (F17.1 pregame window): each team's purchase hires the cheapest star player
//!   and the cheapest infamous staff it is offered (cost, then id) in place of the agent's hires
//!   (bought inducements given back, last first, while the gold is short; the STAR / STAFF count
//!   one), so two teams of one roster hire the same ones (`ReportDoubleHiredStarPlayer` /
//!   `ReportDoubleHiredStaff`). A new name, so [`VERSION`] stays.
//! - `nospend` (F17.1 pregame window): both purchases are empty (nothing bought or hired), so
//!   the team values still differ at StepPrayers. A new name, so [`VERSION`] stays.
//!
//! This file is not part of the cache keys: the games it changes are named by their option,
//! whose [`VERSION`] moves when a rewrite changes.

use crate::harness::AgentKind;
use crate::jobs::{live_for, GameSpec};
use crate::runner::{diff_game_on, Ledger};
use ffb_engine::action::{Action as EngineAction, InducementPurchase, PlayerActionChoice, WizardSpellChoice};
use ffb_engine::step::GameState;
use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::prompts::AgentPrompt;

/// (m37 r15) Constructed positions: scenes built through the engine's public API.
#[path = "constructed.rs"]
pub mod constructed;

/// The option that names the forced actions.
pub const KEY: &str = "harnessForce";

pub mod force {
    pub const ZAP: u64 = 1;
    pub const BUGMAN: u64 = 2;
    pub const PASTRIES: u64 = 4;
    pub const ROOKIES2: u64 = 8;
    pub const BLOODLUST: u64 = 16;
    pub const STANDUP: u64 = 32;
    pub const TAKEROOT_PASS: u64 = 64;
    pub const KICKEM_BLITZ: u64 = 128;
    pub const TARGET_BNC: u64 = 256;
    pub const FEED: u64 = 512;
    pub const LEAP_DT: u64 = 1024;
    pub const PINNED_GAZER: u64 = 2048;
    pub const DIVING_CATCH: u64 = 4096;
    pub const FO_END_TURN: u64 = 8192;
    pub const SWIFT: u64 = 16384;
    pub const MULTI_BLOCK: u64 = 32768;
    pub const REGEN_REROLL: u64 = 65536;
    pub const LASH_OUT: u64 = 131072;
    pub const ZAP_WISDOM: u64 = 262144;
    pub const MERC_VI: u64 = 524288;
    pub const MERC_VLL: u64 = 1048576;
    pub const IT_PICK: u64 = 2097152;
    pub const LASH_BALL: u64 = 4194304;
    // (merge of the two lanes' r13/r14 forces: both took 524288; the bits are internal, the
    // option names the forces.)
    pub const PUSH_CHAIN: u64 = 8388608;
    // (merge: the start lane's 1 << 20 is MERC_VLL's bit here.)
    pub const FORMATION: u64 = 1 << 24;
    // (merge: the start lane's 1 << 21 is IT_PICK's bit here.)
    pub const SKILL_ECHO: u64 = 1 << 25;
    /// (m37 lane T r15) `lashany`.
    pub const LASH_ANY: u64 = 1 << 26;
    /// (m37 lane T r15) `zap2`.
    pub const ZAP2: u64 = 1 << 27;
    /// (m37 r18) `wisdomgrant`.
    pub const WISDOM_GRANT: u64 = 1 << 28;
    /// (m37 lane T r16) `lashmate`. (merge: the start lane's 1 << 28 is WISDOM_GRANT's.)
    pub const LASH_MATE: u64 = 1 << 29;
    /// (12-29) `puntcrowd`.
    pub const PUNT_CROWD: u64 = 1 << 30;
    /// (F17.1) `leaparmbar`: `leapdt` next to an Arm Bar player (the Arm Bar on a failed leap).
    pub const LEAP_ARM_BAR: u64 = 1 << 31;
    /// (F17.1) `mascot`: the Team Mascot bought and used whenever a re-roll dialog lists it.
    pub const MASCOT: u64 = 1 << 32;
    /// (12-31) `stall`: the ball carrier activated and stopped at once (see the module doc).
    pub const STALL: u64 = 1 << 33;
    /// (F17.1 pregame window) `doublehire`: each team hires the cheapest star player and the
    /// cheapest infamous staff it is offered (lowest cost, then id) in place of the agent's
    /// hires, so two teams of one roster hire the same ones (the double hire reports).
    pub const DOUBLE_HIRE: u64 = 1 << 34;
    /// (F17.1 pregame window) `nospend`: both teams buy and hire nothing, so the underdog's
    /// petty cash is left and the team values still differ at the prayers (the underdog's
    /// prayer amount).
    pub const NO_SPEND: u64 = 1 << 35;
}

/// The version of the rewrites, written after the names (`harnessForce=zap+bugman@2`). This
/// file is not part of the cache keys; the option value is part of a recording's identity, so a
/// change to what a forced action does bumps this and the matchup lines
/// (`gen_forced_matchups.py` `FORCE_VERSION`), and the old recordings are not read.
pub const VERSION: u32 = 3;

/// The forced actions of a job (0: none). Panics on a name it does not know or on a version
/// other than [`VERSION`], so a mistyped or stale line stops the run.
pub fn forces(spec: &GameSpec) -> u64 {
    let mut f = 0;
    for (k, v) in &spec.opts {
        if k != KEY {
            continue;
        }
        let (names, version) = v.split_once('@').unwrap_or((v, ""));
        if version.parse::<u32>().ok() != Some(VERSION) {
            panic!("{KEY}={v}: the version must be @{VERSION} (regenerate the matchups)");
        }
        for name in names.split('+').filter(|n| !n.is_empty()) {
            f |= match name {
                "zap" => force::ZAP,
                "bugman" => force::BUGMAN,
                "pastries" => force::PASTRIES,
                "rookies2" => force::ROOKIES2,
                "bloodlust" => force::BLOODLUST,
                "standup" => force::STANDUP,
                "takerootpass" => force::TAKEROOT_PASS,
                "kickemblitz" => force::KICKEM_BLITZ,
                "targetbnc" => force::TARGET_BNC,
                "feed" => force::FEED,
                "leapdt" => force::LEAP_DT,
                "pinnedgazer" => force::PINNED_GAZER,
                "divingcatch" => force::DIVING_CATCH,
                "foendturn" => force::FO_END_TURN,
                "swift" => force::SWIFT,
                "multiblock" => force::MULTI_BLOCK,
                "regenreroll" => force::REGEN_REROLL,
                "lashout" => force::LASH_OUT,
                "zapwisdom" => force::ZAP_WISDOM,
                "mercvi" => force::MERC_VI,
                "mercvll" => force::MERC_VLL,
                "itpick" => force::IT_PICK,
                "lashball" => force::LASH_BALL,
                "pushchain" => force::PUSH_CHAIN,
                "formation" => force::FORMATION,
                "skillecho" => force::SKILL_ECHO,
                "lashany" => force::LASH_ANY,
                "zap2" => force::ZAP2,
                "lashmate" => force::LASH_MATE,
                "wisdomgrant" => force::WISDOM_GRANT,
                "puntcrowd" => force::PUNT_CROWD,
                "leaparmbar" => force::LEAP_ARM_BAR,
                "mascot" => force::MASCOT,
                "stall" => force::STALL,
                "doublehire" => force::DOUBLE_HIRE,
                "nospend" => force::NO_SPEND,
                other => panic!("{KEY}: unknown forced action {other:?}"),
            };
        }
    }
    f
}

/// `skillecho`: the random agent's placeholder answer to a skill question (`UseSkill` naming
/// Block, `random_agent.rs` "skill_id=Block is a placeholder") with the skill the question is
/// about. `None`: no skill question, an answer that is not the placeholder, or a question about
/// Block itself.
fn skill_echo(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    use ffb_model::enums::SkillId;
    let Some(AgentPrompt::SkillUse { skill_name, .. }) = gs.current_prompt() else { return None };
    let EngineAction::UseSkill { skill_id: SkillId::Block, use_skill } = *a else { return None };
    let asked = SkillId::from_class_name(skill_name)?;
    (asked != SkillId::Block).then_some(EngineAction::UseSkill { skill_id: asked, use_skill })
}

/// `mascot`: at a bb2025 re-roll dialog (`ReRollProperties`, `ReRollModifierChoice`) that lists
/// the Team Mascot, the answer names it ("Team Mascot", as the coverage bias's
/// `bias_re_roll_source` sends it), whatever the agent answered. `None` elsewhere.
fn mascot_answer(gs: &GameState) -> Option<EngineAction> {
    use ffb_model::enums::ReRollProperty;
    let Some(AgentPrompt::ReRollOffer { .. }) = gs.current_prompt() else { return None };
    let properties = match gs.game.dialog_parameter.as_ref()? {
        DialogParameter::ReRollProperties(p) => &p.re_roll_properties,
        DialogParameter::ReRollModifierChoice(p) => &p.re_roll_properties,
        _ => return None,
    };
    properties.contains(&Some(ReRollProperty::Mascot)).then(|| EngineAction::UseNamedReRoll { source: "Team Mascot".to_string() })
}

/// `stall`: the rewrite at the activation prompt and at the carrier's move prompt (see the
/// module doc). `None`: the agent's action stands.
fn stall(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    let fm = &g.field_model;
    // `UtilPlayer::has_ball`.
    let carries = |id: &str| fm.ball_in_play && !fm.ball_moving && fm.ball_coordinate.is_some() && fm.ball_coordinate == fm.player_coordinate(id);
    let turn = g.turn_data().turn_nr;
    match gs.current_prompt()? {
        AgentPrompt::ActivatePlayer { eligible_players } if matches!(a, EngineAction::ActivatePlayer { .. } | EngineAction::EndTurn) => {
            // Not the player whose action is open (a carrier after Secure the Ball is offered
            // again; naming him again changes nothing, and the rewrite would loop).
            let (id, offered) = eligible_players.iter().find(|(id, _)| {
                carries(id) && g.acting_player.player_id.as_deref() != Some(id.as_str()) && fm.player_state(id).is_some_and(|s| s.is_active() && !s.is_rooted())
            })?;
            let wanted = match turn % 5 {
                0 => return Some(EngineAction::EndTurn),
                1 => PlayerActionChoice::Move,
                // (12-31) No PassMove: a pass-move ended at once parks StepInitPassing with a
                // BombRethrow prompt the heuristic agent answers with a pass the step ignores
                // (seeds 9905137 / 9905158 stopped on "no progress"); the action kind is covered
                // by `stalling_tests.rs`.
                3 if offered.contains(&PA::HandOver) || offered.contains(&PA::HandOverMove) => PlayerActionChoice::HandOffMove,
                4 => return None,
                _ => PlayerActionChoice::Move,
            };
            if matches!(wanted, PlayerActionChoice::Move) && !offered.contains(&PA::Move) {
                return None;
            }
            Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: wanted, block_defender_id: None })
        }
        AgentPrompt::Move { player_id, squares }
            if turn % 5 != 4 && g.acting_player.player_id.as_deref() == Some(player_id.as_str()) && carries(player_id) =>
        {
            // An action ended before the first step is a deselection: the player is offered
            // again (the activation rewrite would pick him forever) and nothing is checked. So
            // one step first, to a square outside the end zones, then (stalling flag up) the end
            // of the action; without the flag the agent goes on.
            if !g.acting_player.has_moved {
                let at = fm.player_coordinate(player_id)?;
                let step = squares.iter().find(|c| c.x != 0 && c.x != 25 && (c.x - at.x).abs() <= 1 && (c.y - at.y).abs() <= 1)?;
                return Some(EngineAction::Move { path: vec![*step] });
            }
            (g.stalling && !matches!(a, EngineAction::EndPlayerAction)).then_some(EngineAction::EndPlayerAction)
        }
        _ => None,
    }
}

/// The agent's action `a` at the game's current prompt, with the forced actions `f` applied.
pub fn apply(f: u64, gs: &GameState, a: EngineAction) -> EngineAction {
    if f == 0 {
        return a;
    }
    // (m37 r16) The skill question answered with the skill asked about (see the module doc).
    if f & force::SKILL_ECHO != 0 {
        if let Some(echo) = skill_echo(gs, &a) {
            return apply(f & !force::SKILL_ECHO, gs, echo);
        }
    }
    // (12-31) The ball carrier activated and stopped at once, or left standing at the turn's
    // end (see the module doc).
    if f & force::STALL != 0 {
        if let Some(forced) = stall(gs, &a) {
            return forced;
        }
    }
    // (12-29) The ball carrier punts, into the crowd (see the module doc).
    if f & force::PUNT_CROWD != 0 {
        match gs.current_prompt() {
            Some(AgentPrompt::ActivatePlayer { eligible_players }) if matches!(a, EngineAction::ActivatePlayer { .. }) => {
                let g = &gs.game;
                let carrier = eligible_players.iter().find(|(id, acts)| {
                    acts.contains(&ffb_model::enums::PlayerAction::Punt)
                        && g.field_model.ball_coordinate.is_some()
                        && g.field_model.ball_coordinate == g.field_model.player_coordinate(id)
                });
                if let Some((id, _)) = carrier {
                    return EngineAction::ActivatePlayer { player_id: id.clone(), player_action: PlayerActionChoice::Punt, block_defender_id: None };
                }
            }
            Some(AgentPrompt::PuntToCrowd { .. }) => return EngineAction::PuntToCrowd { punt_to_crowd: true },
            _ => {}
        }
    }
    // (m37 r15) The column setup (see the module doc).
    if f & force::FORMATION != 0 {
        if let Some(AgentPrompt::TeamSetup { team_id, .. }) = gs.current_prompt() {
            return formation_setup(&gs.game, team_id);
        }
    }
    // Josef Bugman's Dwarfen Wisdom: the agents answer its player choice with an empty
    // SelectPlayer, which `StepDwarfenWisdom::handle_command` does not take (the game stalls);
    // the first eligible player is chosen.
    // (m37 round 9) Furious Outburst's target dialog answered with CLIENT_END_TURN (a real
    // client can; the agents pick a target or decline): StepInitFuriousOutburst goes to the end
    // label without a target selection state, so EndFuriousOutburst reads none (JD-006).
    if f & force::FO_END_TURN != 0 {
        if let Some(AgentPrompt::PlayerChoice { reason, .. }) = gs.current_prompt() {
            if reason == "FURIOUS_OUTBURST" {
                return EngineAction::EndTurn;
            }
        }
    }
    // (m37 r11) The re-roll modifier choice with an option (the jump's Swift as the Breeze; the
    // agents only answer the re-roll): the first one-skill option is chosen.
    if f & force::SWIFT != 0 {
        if let (Some(AgentPrompt::ReRollOffer { .. }), Some(DialogParameter::ReRollModifierChoice(d))) =
            (gs.current_prompt(), gs.game.dialog_parameter.as_ref())
        {
            let jump = d.re_rolled_action.as_deref() == Some("Jump");
            if let Some(o) = d.modifier_options.iter().find(|o| jump && o.skills.len() == 1) {
                return EngineAction::ReRollModifierChoice {
                    player_id: d.player_id.clone(),
                    skills: o.skills.clone(),
                    re_rolled_action: d.re_rolled_action.clone(),
                };
            }
        }
    }
    // (F17.1) The Team Mascot, whenever a re-roll dialog lists it (see the module doc).
    if f & force::MASCOT != 0 {
        if let Some(forced) = mascot_answer(gs) {
            return forced;
        }
    }
    // (m37 lane T r15) Every wizard use a Zap, on a frog first (see the module doc).
    if f & force::ZAP2 != 0 {
        if let Some(forced) = zap_frog_first(gs, &a) {
            return forced;
        }
    }
    // (m37 lane T r15) Every action of an Animal Savagery player in turn (see the module doc).
    if f & force::LASH_ANY != 0 {
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), &a) {
            if let Some(forced) = lash_any_declaration(gs, eligible_players) {
                return forced;
            }
        }
    }
    // (m37 lane T r16) The lash out aimed at the team-mate the ball goes to (see the module doc).
    if f & force::LASH_MATE != 0 {
        if let Some(forced) = lash_at_mate(gs) {
            return forced;
        }
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), &a) {
            if let Some(forced) = lash_mate_declaration(gs, eligible_players) {
                return forced;
            }
        }
    }
    if f & force::LASH_OUT != 0 {
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), &a) {
            if let Some(forced) = lash_out_declaration(gs, eligible_players, f & force::LASH_BALL != 0) {
                return forced;
            }
        }
        if let Some(AgentPrompt::Move { player_id, .. }) = gs.current_prompt() {
            if let Some(forced) = lash_out_give(gs, player_id) {
                return forced;
            }
        }
    }
    if f & force::WISDOM_GRANT != 0 {
        if let Some(forced) = wisdom_grant(gs, &a) {
            return forced;
        }
    }
    if f & force::ZAP_WISDOM != 0 {
        if let Some(forced) = zap_wisdom(gs, &a) {
            return forced;
        }
    }
    if f & force::LASH_BALL != 0 {
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), &a) {
            if let Some(id) = ball_to_savage(gs, eligible_players.iter().map(|(id, acts)| (id.as_str(), acts.as_slice()))) {
                return EngineAction::ActivatePlayer { player_id: id, player_action: PlayerActionChoice::HandOffMove, block_defender_id: None };
            }
        }
        if let Some(AgentPrompt::Move { player_id, .. }) = gs.current_prompt() {
            let g = &gs.game;
            let handing = matches!(g.acting_player.player_action, Some(ffb_model::enums::PlayerAction::HandOver | ffb_model::enums::PlayerAction::HandOverMove));
            if handing && g.acting_player.player_id.as_deref() == Some(player_id.as_str()) {
                if let Some(to) = savage_mate(gs, player_id) {
                    return EngineAction::HandOff { receiver_id: to };
                }
            }
        }
    }
    if f & force::IT_PICK != 0 {
        if let Some(AgentPrompt::SelectSkill { player_id, skill_ids, reason }) = gs.current_prompt() {
            use ffb_model::enums::SkillId;
            if reason == "INTENSIVE_TRAINING" {
                let offered = |k: SkillId| skill_ids.contains(&(k as u16));
                let vll = gs.game.player(player_id).is_some_and(|p| p.has_skill(SkillId::VeryLongLegs));
                if offered(SkillId::ViolentInnovator) {
                    return EngineAction::SelectSkill { skill_id: SkillId::ViolentInnovator };
                }
                if vll && offered(SkillId::Leap) {
                    return EngineAction::SelectSkill { skill_id: SkillId::Leap };
                }
            }
        }
    }
    if f & force::BUGMAN != 0 {
        if let Some(AgentPrompt::PlayerChoice { eligible_players, reason, .. }) = gs.current_prompt() {
            if reason == "DWARFEN_WISDOM" && !eligible_players.is_empty() {
                let first = eligible_players[0].clone();
                return EngineAction::PlayerChoice { player_id: Some(first.clone()), player_ids: vec![first], mode: reason.clone() };
            }
        }
        // The re-setup: the agents only end it, and a setup short of the chosen player is not
        // valid; the chosen players go back to their squares (the step's `playersAtCoordinates`),
        // one per action, before the agent's EndTurn.
        if let Some(AgentPrompt::KickoffEventPlacement { mode, .. }) = gs.current_prompt() {
            if mode == "DwarfenWisdom" {
                if let Some(place) = wisdom_back_to_square(gs) {
                    return place;
                }
            }
        }
    }
    // The pastries offered for a knock-out (alone, or in the apothecary dialog: the dialog names
    // them, the prompt does not): the agents answer with UseApothecary, which accepts nothing
    // when the pastries are offered alone (the dialog stays up); they are used.
    if f & force::PASTRIES != 0 {
        if let (Some(AgentPrompt::UseApothecary { player_id, .. }), Some(DialogParameter::UseApothecary(d))) =
            (gs.current_prompt(), gs.game.dialog_parameter.as_ref())
        {
            if let Some(t) = &d.knockout_reserve_inducement {
                return EngineAction::UseInducement { inducement_type: Some(t.clone()), card_id: None, player_ids: vec![player_id.clone()] };
            }
        }
    }
    // (m37 r14) The chain push: at the push dialog an occupied square, when one is offered
    // (the chain goes on), and at the pushed player's Stand Firm or Side Step question "no",
    // so chains grow long and their players' answers pile up.
    if f & force::PUSH_CHAIN != 0 {
        match gs.current_prompt() {
            Some(AgentPrompt::Pushback { squares, .. }) => {
                if let Some(c) = squares.iter().find(|c| gs.game.field_model.player_at(**c).is_some()) {
                    return EngineAction::PushTo { coord: *c };
                }
            }
            Some(AgentPrompt::SkillUse { skill_id, .. }) => {
                use ffb_model::enums::SkillId;
                let s = *skill_id;
                if [SkillId::StandFirm, SkillId::SideStep, SkillId::Sidestep].iter().any(|k| *k as u16 == s) {
                    if let EngineAction::UseSkill { skill_id, .. } = a {
                        return EngineAction::UseSkill { skill_id, use_skill: false };
                    }
                }
            }
            _ => {}
        }
    }
    // (m37 r13) A failed Regeneration's inducement dialog (the agents decline the multiple
    // block's): the first player asked about is re-rolled.
    if f & force::REGEN_REROLL != 0 {
        if let Some(AgentPrompt::RegenerationReRolls { inducement_type, player_ids, .. }) = gs.current_prompt() {
            if let Some(first) = player_ids.first() {
                return EngineAction::UseInducement { inducement_type: inducement_type.clone(), card_id: None, player_ids: vec![first.clone()] };
            }
        }
    }
    // The FEED choice of a Blood Lust player (the agents decline it): the first victim offered.
    if f & force::FEED != 0 {
        if let Some(AgentPrompt::PlayerChoice { eligible_players, reason, .. }) = gs.current_prompt() {
            // (`StepInitFeeding::handle_command` reads `SelectPlayer` only.)
            if reason == "FEED" && !eligible_players.is_empty() {
                return EngineAction::SelectPlayer { player_id: eligible_players[0].clone() };
            }
        }
    }
    // The Diving Catch choice (the agents seldom dive): the last diver offered (the direct
    // catcher, when of the asked team, comes first with his own description).
    if f & force::DIVING_CATCH != 0 {
        if let Some(AgentPrompt::PlayerChoice { eligible_players, reason, descriptions }) = gs.current_prompt() {
            if reason == "catch" {
                let diver = eligible_players.iter().zip(descriptions.iter()).rev().find(|(_, d)| d.as_str() == " ");
                if let Some((id, _)) = diver {
                    return EngineAction::SelectPlayer { player_id: id.clone() };
                }
            }
        }
    }
    // A pinned (rooted or chomped) player with an unused Hypnotic Gaze offered a MOVE: he is
    // activated to move, whatever the agent picked.
    if f & force::PINNED_GAZER != 0 {
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), &a) {
            let g = &gs.game;
            let pinned_gazer = eligible_players.iter().find(|(id, actions)| {
                actions.contains(&ffb_model::enums::PlayerAction::Move)
                    && g.field_model.player_state(id).is_some_and(|s| s.is_pinned())
                    && g.player(id).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::HypnoticGaze) && !p.used_skills.contains(&ffb_model::enums::SkillId::HypnoticGaze))
            });
            if let Some((id, _)) = pinned_gazer {
                return EngineAction::ActivatePlayer { player_id: id.clone(), player_action: PlayerActionChoice::Move, block_defender_id: None };
            }
        }
    }
    if f & (force::LEAP_DT | force::LEAP_ARM_BAR) != 0 {
        // Before the jump the agent's move is rewritten; once jumping (the Random agent then
        // often ends the action) whatever it answers.
        let moving = matches!(a, EngineAction::Move { .. }) || gs.game.acting_player.jumping;
        let skill = if f & force::LEAP_DT != 0 { ffb_model::enums::SkillId::DivingTackle } else { ffb_model::enums::SkillId::ArmBar };
        if let (Some(AgentPrompt::Move { player_id, squares }), true) = (gs.current_prompt(), moving) {
            if let Some(forced) = leap_away_from_a_tackler(gs, player_id, squares, skill) {
                return forced;
            }
        }
    }
    if f & force::MULTI_BLOCK != 0 {
        if let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Block | PlayerActionChoice::Blitz, .. }) =
            (gs.current_prompt(), &a)
        {
            let offered = eligible_players.iter().find(|(id, _)| id == player_id).map(|(_, acts)| acts);
            if offered.is_some_and(|acts| acts.contains(&ffb_model::enums::PlayerAction::MultipleBlock)) {
                return EngineAction::ActivatePlayer { player_id: player_id.clone(), player_action: PlayerActionChoice::MultipleBlock, block_defender_id: None };
            }
        }
    }
    if f & force::TARGET_BNC != 0 {
        if let EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move | PlayerActionChoice::Block | PlayerActionChoice::Blitz, .. } = &a {
            if let Some(forced) = target_ball_and_chain(gs, player_id) {
                return forced;
            }
        }
    }
    match a {
        EngineAction::WizardSpell { spell: WizardSpellChoice::Fireball, coord } if f & force::ZAP != 0 => {
            EngineAction::WizardSpell { spell: WizardSpellChoice::Zap, coord }
        }
        EngineAction::BloodlustAction { change: false } if f & force::BLOODLUST != 0 => EngineAction::BloodlustAction { change: true },
        // A prone Blood Lust player activated to move or blitz declares the stand-up form
        // (STAND_UP / STAND_UP_BLITZ), whose Blood Lust dialog is in the Select sequence.
        EngineAction::ActivatePlayer { player_id, player_action, block_defender_id }
            if f & force::STANDUP != 0
                && matches!(player_action, PlayerActionChoice::Move | PlayerActionChoice::Blitz)
                && block_defender_id.is_none()
                && gs.game.field_model.player_state(&player_id).is_some_and(|s| s.base() == ffb_model::enums::PS_PRONE)
                && gs.game.player(&player_id).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::BloodLust)) =>
        {
            let player_action = if matches!(player_action, PlayerActionChoice::Move) { PlayerActionChoice::StandUp } else { PlayerActionChoice::StandUpBlitz };
            EngineAction::ActivatePlayer { player_id, player_action, block_defender_id }
        }
        // A Kick 'em while they're down! player activated to blitz declares KICK_EM_BLITZ (the
        // GUI's declaration; the agents never offer it): no target selection, the BlitzMove
        // sequence, and its block ends in StepEndBlocking as KICK_EM_BLITZ.
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Blitz, .. }
            if f & force::KICKEM_BLITZ != 0
                && gs.game.player(&player_id).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::KickEmWhileTheyReDown)) =>
        {
            EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::KickEmBlitz, block_defender_id: None }
        }
        // A Take Root player activated to move declares a pass (PASS_MOVE) instead, so a failed
        // Take Root turns it into its pass (StepTakeRoot).
        EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::Move, block_defender_id: None }
            if f & force::TAKEROOT_PASS != 0
                && gs.game.player(&player_id).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::TakeRoot)) =>
        {
            EngineAction::ActivatePlayer { player_id, player_action: PlayerActionChoice::PassMove, block_defender_id: None }
        }
        EngineAction::BuyInducements { home, .. } if f & force::NO_SPEND != 0 => EngineAction::BuyInducements {
            home,
            purchases: Vec::new(),
            star_player_position_ids: Vec::new(),
            mercenary_position_ids: Vec::new(),
            mercenary_skills: Vec::new(),
            staff_position_ids: Vec::new(),
        },
        EngineAction::BuyInducements {
            home,
            mut purchases,
            mut star_player_position_ids,
            mut mercenary_position_ids,
            mut mercenary_skills,
            mut staff_position_ids,
        } => {
            let offer = match gs.current_prompt() {
                Some(AgentPrompt::BuyInducements { available, budget, star_players, mercenaries, staff, mercenary_skill_cost, .. }) => {
                    Some((available.clone(), *budget, star_players, mercenaries, staff, *mercenary_skill_cost))
                }
                Some(AgentPrompt::BuyPrayersAndInducements {
                    available, prayers, budget, star_players, mercenaries, staff, mercenary_skill_cost, ..
                }) => {
                    let mut all = available.clone();
                    all.extend(prayers.iter().cloned());
                    Some((all, *budget, star_players, mercenaries, staff, *mercenary_skill_cost))
                }
                _ => None,
            };
            if let Some((available, budget, stars, mercs, staff, skill_cost)) = offer {
                let cost = |id: &str| available.iter().find(|(n, _)| n == id).map(|(_, c)| *c);
                let hired = |list: &Vec<(String, i32)>, ids: &Vec<String>| -> i32 {
                    ids.iter().filter_map(|id| list.iter().find(|(n, _)| n == id).map(|(_, c)| *c)).sum()
                };
                // The gold spent: the inducements, the hires and their extra skills.
                let mut left = budget
                    - purchases.iter().map(|p| cost(&p.id).unwrap_or(0) * p.count as i32).sum::<i32>()
                    - hired(stars, &star_player_position_ids)
                    - hired(mercs, &mercenary_position_ids)
                    - mercenary_skills.iter().filter(|s| s.is_some()).count() as i32 * skill_cost
                    - hired(staff, &staff_position_ids);
                // (F17.1) `doublehire`: the cheapest star and staff (then by id) replace the
                // agent's hires when the gold pays for them.
                // Bought inducements are given back, last first, while the hire is short of gold;
                // the purchase's STAR / STAFF count (the client's `getSelectedInducements`) is one.
                if f & force::DOUBLE_HIRE != 0 {
                    for (list, ids, usage) in [(stars, &mut star_player_position_ids, "starPlayers"), (staff, &mut staff_position_ids, "infamousStaff")] {
                        let Some((id, c)) = list.iter().min_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0))) else { continue };
                        let freed = hired(list, &*ids);
                        let mut k = purchases.len();
                        while *c > left + freed && k > 0 {
                            k -= 1;
                            let Some(each) = cost(&purchases[k].id) else { continue };
                            while purchases[k].count > 0 && *c > left + freed {
                                purchases[k].count -= 1;
                                left += each;
                            }
                        }
                        purchases.retain(|p| p.count > 0);
                        if *c <= left + freed {
                            left += freed - *c;
                            *ids = vec![id.clone()];
                            match purchases.iter_mut().find(|p| p.id == usage) {
                                Some(p) => p.count = 1,
                                None => purchases.push(InducementPurchase { id: usage.to_string(), count: 1 }),
                            }
                        }
                    }
                }
                // (m37 r13) `regenreroll`: the home team only buys a Mortuary Assistant (the away
                // team's failed Regenerations are offered the team re-roll).
                for (bit, id, want) in [
                    (force::BUGMAN, "josefBugman", 1),
                    (force::PASTRIES, "bretonnianPastries", 1),
                    (force::ROOKIES2, "riotousRookies", 2),
                    (force::REGEN_REROLL, "mortuaryAssistant", 1),
                    // (m37 lane T r15) `zap2`: two wizards, so one team can zap its frog again.
                    (force::ZAP2, "wizard", 2),
                    // (F17.1) `mascot`: one Team Mascot.
                    (force::MASCOT, "teamMascot", 1),
                ] {
                    if f & bit == 0 || (bit == force::REGEN_REROLL && !home) {
                        continue;
                    }
                    let Some(c) = cost(id) else { continue };
                    let have = purchases.iter().find(|p| p.id == id).map_or(0, |p| p.count);
                    if have >= want {
                        continue;
                    }
                    let extra = (want - have) as i32 * c;
                    if extra > left {
                        continue;
                    }
                    left -= extra;
                    match purchases.iter_mut().find(|p| p.id == id) {
                        Some(p) => p.count = want,
                        None => purchases.push(InducementPurchase { id: id.to_string(), count: want }),
                    }
                }
                // (m37 r13) `mercvi` / `mercvll`: the agent's first mercenary is replaced (the
                // purchase's mercenary count stays), when the gold pays for the difference.
                if f & (force::MERC_VI | force::MERC_VLL) != 0 && !mercenary_position_ids.is_empty() {
                    if let Some((id, gold, skill)) = forced_mercenary(gs, home, mercs, f) {
                        let old = mercs.iter().find(|(n, _)| *n == mercenary_position_ids[0]).map_or(0, |(_, c)| *c)
                            + if mercenary_skills.first().copied().flatten().is_some() { skill_cost } else { 0 };
                        let new = gold + skill_cost;
                        if new - old <= left {
                            left -= new - old;
                            mercenary_position_ids[0] = id;
                            if mercenary_skills.is_empty() {
                                mercenary_skills.push(Some(skill));
                            } else {
                                mercenary_skills[0] = Some(skill);
                            }
                        }
                    }
                }
                // (m37 r13) `itpick`: three prayers.
                if f & force::IT_PICK != 0 {
                    if let Some(c) = cost("prayers") {
                        let have = purchases.iter().find(|p| p.id == "prayers").map_or(0, |p| p.count);
                        let extra = (3 - have.min(3)) as i32 * c;
                        if have < 3 && extra <= left {
                            left -= extra;
                            match purchases.iter_mut().find(|p| p.id == "prayers") {
                                Some(p) => p.count = 3,
                                None => purchases.push(InducementPurchase { id: "prayers".to_string(), count: 3 }),
                            }
                        }
                    }
                }
                let _ = left;
            }
            EngineAction::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids, mercenary_skills, staff_position_ids }
        }
        other => other,
    }
}

/// `formation`: the squares of the column setup (home view), in the order they are filled: the
/// column from its front, then the line of scrimmage's other two.
pub const FORMATION_SQUARES: [(i32, i32); 11] = [(12, 7), (11, 7), (10, 7), (9, 7), (8, 7), (7, 7), (6, 7), (5, 7), (4, 7), (12, 6), (12, 8)];
/// `formation`: the line of scrimmage's squares of [`FORMATION_SQUARES`].
const FORMATION_LOS: [(i32, i32); 3] = [(12, 7), (12, 6), (12, 8)];

/// `formation`: the next action of a team's setup, as `legal_actions::canonical_setup_action`
/// gives it (one PlacePlayer per prompt, a reserve on the first free square, ConfirmSetup at
/// eleven on the pitch or no reserve left; the home-view square, which the engine mirrors for
/// the away team), with the column's squares and the players with Stand Firm, Side Step or Grab
/// first. A square of the line of scrimmage is taken while the reserves left are no more than
/// the line still needs (three, or fewer with fewer players), so the setup stays legal.
fn formation_setup(game: &ffb_model::model::game::Game, team_id: &str) -> EngineAction {
    use ffb_model::enums::{SkillId, PS_RESERVE};
    use ffb_model::types::FieldCoordinate;
    let home = team_id == game.team_home.id;
    let team = if home { &game.team_home } else { &game.team_away };
    let stored = |(x, y): (i32, i32)| {
        let c = FieldCoordinate::new(x, y);
        if home { c } else { c.transform() }
    };
    let on_pitch = team.players.iter().filter(|p| game.field_model.player_coordinate(&p.id).is_some_and(|c| c.is_on_pitch())).count();
    if on_pitch >= 11 {
        return EngineAction::ConfirmSetup;
    }
    let pusher = |p: &ffb_model::model::player::Player| [SkillId::StandFirm, SkillId::SideStep, SkillId::Sidestep, SkillId::Grab].iter().any(|s| p.has_skill(*s));
    let mut reserves: Vec<&ffb_model::model::player::Player> = team
        .players
        .iter()
        .filter(|p| game.field_model.player_state(&p.id).map_or(true, |s| s.base() == PS_RESERVE))
        .collect();
    reserves.sort_by_key(|p| (!pusher(p), p.nr));
    let Some(next) = reserves.first() else { return EngineAction::ConfirmSetup };
    let ours = |sq: (i32, i32)| game.field_model.player_at(stored(sq)).is_some_and(|id| team.has_player(id));
    let free = |sq: (i32, i32)| game.field_model.player_at(stored(sq)).is_none();
    let los_held = FORMATION_LOS.iter().filter(|s| ours(**s)).count();
    let los_need = (los_held + reserves.len()).min(3) - los_held;
    let list: &[(i32, i32)] = if los_need > 0 && reserves.len() <= los_need { &FORMATION_LOS } else { &FORMATION_SQUARES };
    match list.iter().find(|s| free(**s)) {
        Some(&(x, y)) => EngineAction::PlacePlayer { player_id: next.id.clone(), coord: FieldCoordinate::new(x, y) },
        None => EngineAction::ConfirmSetup,
    }
}

/// `lashout`: the first eligible Animal Savagery player with a standing team-mate next to him
/// who is offered a hand-off or a pass declares it (HAND_OVER_MOVE first on odd turn numbers,
/// PASS_MOVE first on even ones).
fn lash_out_declaration(gs: &GameState, eligible: &[(String, Vec<ffb_model::enums::PlayerAction>)], holding: bool) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    let odd = g.turn_data().turn_nr % 2 == 1;
    for (id, offered) in eligible {
        let Some(p) = g.player(id) else { continue };
        if !p.has_skill(ffb_model::enums::SkillId::AnimalSavagery) {
            continue;
        }
        // (m37 r13) With `lashball`, only the Animal Savagery player who holds the ball.
        if holding && g.field_model.ball_coordinate != g.field_model.player_coordinate(id) {
            continue;
        }
        let Some(here) = g.field_model.player_coordinate(id) else { continue };
        let home = g.team_home.has_player(id);
        let mate_next = here.neighbours().into_iter().any(|c| {
            g.field_model.player_at(c).is_some_and(|o| {
                g.team_home.has_player(o) == home && g.field_model.player_state(o).is_some_and(|s| s.is_standing())
            })
        });
        if !mate_next {
            continue;
        }
        let hand = offered.iter().any(|a| matches!(a, PA::HandOver | PA::HandOverMove));
        let pass = offered.iter().any(|a| matches!(a, PA::Pass | PA::PassMove));
        let choice = match (odd, hand, pass) {
            (true, true, _) | (false, true, false) => PlayerActionChoice::HandOffMove,
            (_, _, true) => PlayerActionChoice::PassMove,
            _ => continue,
        };
        return Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: choice, block_defender_id: None });
    }
    None
}

/// `zap2`: the wizard used whenever offered; the spell a Zap on the first opposing frog on the
/// pitch, else on the first standing opposing player on the pitch (roster order).
fn zap_frog_first(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    let g = &gs.game;
    match gs.current_prompt() {
        Some(AgentPrompt::UseInducement { inducement_types, .. }) => {
            let offered = inducement_types.iter().any(|t| t == "wizard");
            let wizard = matches!(a, EngineAction::UseInducement { inducement_type: Some(t), .. } if t == "wizard");
            (offered && !wizard).then(|| EngineAction::UseInducement { inducement_type: Some("wizard".into()), card_id: None, player_ids: vec![] })
        }
        Some(AgentPrompt::WizardSpell { team_id, .. }) => {
            let home = *team_id == g.team_home.id;
            let other = if home { &g.team_away } else { &g.team_home };
            let on_pitch = |id: &str| g.field_model.player_coordinate(id).filter(|c| c.is_on_pitch());
            let frog = other.players.iter().find(|p| p.is_zapped() && on_pitch(&p.id).is_some());
            let standing = || other.players.iter().find(|p| on_pitch(&p.id).is_some() && g.field_model.player_state(&p.id).is_some_and(|s| s.is_standing()));
            let target = frog.or_else(standing)?;
            let c = on_pitch(&target.id)?;
            Some(EngineAction::WizardSpell { spell: WizardSpellChoice::Zap, coord: if home { c } else { c.transform() } })
        }
        _ => None,
    }
}

/// `lashany`: the first eligible Animal Savagery player with a standing team-mate next to him
/// declares the action of the rotation (Move, Block, Blitz, Foul, Hand-off, Pass) the turn
/// number picks, or the next one he is offered; a Block names the first standing opponent next
/// to him (none: the rotation goes on).
fn lash_any_declaration(gs: &GameState, eligible: &[(String, Vec<ffb_model::enums::PlayerAction>)]) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    let start = g.turn_data().turn_nr.max(0) as usize;
    for (id, offered) in eligible {
        let Some(p) = g.player(id) else { continue };
        if !p.has_skill(ffb_model::enums::SkillId::AnimalSavagery) {
            continue;
        }
        let Some(here) = g.field_model.player_coordinate(id) else { continue };
        let home = g.team_home.has_player(id);
        let standing_next = |own: bool| {
            here.neighbours().into_iter().find_map(|c| {
                let o = g.field_model.player_at(c)?;
                let ok = (g.team_home.has_player(o) == home) == own && g.field_model.player_state(o).is_some_and(|s| s.is_standing());
                ok.then(|| o.to_string())
            })
        };
        if standing_next(true).is_none() {
            continue;
        }
        let down_next = || {
            here.neighbours().into_iter().find_map(|c| {
                let o = g.field_model.player_at(c)?;
                let ok = g.team_home.has_player(o) != home
                    && g.field_model.player_state(o).is_some_and(|s| s.is_prone_or_stunned());
                ok.then(|| o.to_string())
            })
        };
        let has = |acts: &[PA]| offered.iter().any(|a| acts.contains(a));
        for i in 0..6 {
            let choice = match (start + i) % 6 {
                0 if has(&[PA::Move]) => (PlayerActionChoice::Move, None),
                1 if has(&[PA::Block]) => match standing_next(false) {
                    Some(d) => (PlayerActionChoice::Block, Some(d)),
                    None => continue,
                },
                2 if has(&[PA::Blitz, PA::BlitzMove]) => (PlayerActionChoice::Blitz, None),
                // A foul is declared with the player to foul (the agents' form; FOUL_MOVE is not
                // mapped by `runner::action_of`): a prone or stunned opponent next to him.
                3 if has(&[PA::Foul, PA::FoulMove]) => match down_next() {
                    Some(d) => (PlayerActionChoice::Foul, Some(d)),
                    None => continue,
                },
                4 if has(&[PA::HandOver, PA::HandOverMove]) => (PlayerActionChoice::HandOffMove, None),
                5 if has(&[PA::Pass, PA::PassMove]) => (PlayerActionChoice::PassMove, None),
                _ => continue,
            };
            return Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: choice.0, block_defender_id: choice.1 });
        }
    }
    None
}

/// `lashout`, the second half: the Animal Savagery player of a hand-off or a pass gives the ball
/// to a standing team-mate next to him (the fewest such team-mates make the lash out hit the
/// receiver most often).
fn lash_out_give(gs: &GameState, player_id: &str) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    if g.acting_player.player_id.as_deref() != Some(player_id) {
        return None;
    }
    let pass = match g.acting_player.player_action {
        Some(PA::HandOver | PA::HandOverMove) => false,
        Some(PA::Pass | PA::PassMove) => true,
        _ => return None,
    };
    let p = g.player(player_id)?;
    if !p.has_skill(ffb_model::enums::SkillId::AnimalSavagery) || g.field_model.ball_coordinate != g.field_model.player_coordinate(player_id) {
        return None;
    }
    let here = g.field_model.player_coordinate(player_id)?;
    let home = g.team_home.has_player(player_id);
    let mate = here.neighbours().into_iter().find_map(|c| {
        let o = g.field_model.player_at(c)?;
        let ok = g.team_home.has_player(o) == home && g.field_model.player_state(o).is_some_and(|s| s.is_standing());
        ok.then(|| (o.to_string(), c))
    })?;
    Some(if pass { EngineAction::Pass { coord: mate.1 } } else { EngineAction::HandOff { receiver_id: mate.0 } })
}

/// `lashmate`: Animal Savagery's lash-out choice (PlayerChoice ANIMAL_SAVAGERY) during a hand-off
/// or a pass is the team-mate `lash_out_give` gives the ball to (the first standing team-mate
/// next to the acting player), when he is offered: the lash out hits the catcher, and with
/// animalSavageryLashOutEndsActivation off the action is reset (ResetToMove).
fn lash_at_mate(gs: &GameState) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let Some(AgentPrompt::PlayerChoice { eligible_players, reason, .. }) = gs.current_prompt() else { return None };
    if reason != "ANIMAL_SAVAGERY" {
        return None;
    }
    let g = &gs.game;
    if !matches!(g.acting_player.player_action, Some(PA::HandOver | PA::HandOverMove | PA::Pass | PA::PassMove)) {
        return None;
    }
    let id = g.acting_player.player_id.as_deref()?;
    let here = g.field_model.player_coordinate(id)?;
    let home = g.team_home.has_player(id);
    let mate = here.neighbours().into_iter().find_map(|c| {
        let o = g.field_model.player_at(c)?;
        let ok = g.team_home.has_player(o) == home && g.field_model.player_state(o).is_some_and(|s| s.is_standing());
        ok.then(|| o.to_string())
    })?;
    eligible_players.contains(&mate).then(|| EngineAction::PlayerChoice { player_id: Some(mate.clone()), player_ids: vec![mate], mode: reason.clone() })
}

/// `lashmate`: the eligible Animal Savagery player who holds the ball, with a standing team-mate
/// next to him, offered a hand-off or a pass, declares it with that team-mate as its receiver
/// (the composite HAND_OVER / PASS declaration: HAND_OVER on odd turn numbers, PASS on even
/// ones, whichever is offered first in that order), so his Animal Savagery is rolled inside the
/// pass sequence, which knows the catcher.
fn lash_mate_declaration(gs: &GameState, eligible: &[(String, Vec<ffb_model::enums::PlayerAction>)]) -> Option<EngineAction> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    let odd = g.turn_data().turn_nr % 2 == 1;
    for (id, offered) in eligible {
        let Some(p) = g.player(id) else { continue };
        if !p.has_skill(ffb_model::enums::SkillId::AnimalSavagery) {
            continue;
        }
        let Some(here) = g.field_model.player_coordinate(id) else { continue };
        if g.field_model.ball_coordinate != Some(here) || g.field_model.ball_moving {
            continue;
        }
        let home = g.team_home.has_player(id);
        let Some(mate) = here.neighbours().into_iter().find_map(|c| {
            let o = g.field_model.player_at(c)?;
            let ok = g.team_home.has_player(o) == home && g.field_model.player_state(o).is_some_and(|s| s.is_standing());
            ok.then(|| o.to_string())
        }) else {
            continue;
        };
        let hand = offered.iter().any(|a| matches!(a, PA::HandOver | PA::HandOverMove));
        let pass = offered.iter().any(|a| matches!(a, PA::Pass | PA::PassMove));
        let choice = match (odd, hand, pass) {
            (true, true, _) | (false, true, false) => PlayerActionChoice::HandOff,
            (_, _, true) => PlayerActionChoice::Pass,
            _ => continue,
        };
        return Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: choice, block_defender_id: Some(mate) });
    }
    None
}

/// `lashball`: a standing team-mate of `player_id` with Animal Savagery next to him (the first in
/// the neighbours' order).
fn savage_mate(gs: &GameState, player_id: &str) -> Option<String> {
    let g = &gs.game;
    let here = g.field_model.player_coordinate(player_id)?;
    let home = g.team_home.has_player(player_id);
    here.neighbours().into_iter().find_map(|c| {
        let o = g.field_model.player_at(c)?;
        let ok = g.team_home.has_player(o) == home
            && g.field_model.player_state(o).is_some_and(|s| s.is_standing())
            && g.player(o).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::AnimalSavagery));
        ok.then(|| o.to_string())
    })
}

/// `lashball`: the eligible standing ball carrier without Animal Savagery, offered a hand-off,
/// with a standing Animal Savagery team-mate next to him.
fn ball_to_savage<'a>(gs: &GameState, eligible: impl Iterator<Item = (&'a str, &'a [ffb_model::enums::PlayerAction])>) -> Option<String> {
    use ffb_model::enums::PlayerAction as PA;
    let g = &gs.game;
    for (id, offered) in eligible {
        if g.field_model.ball_coordinate.is_none() || g.field_model.ball_coordinate != g.field_model.player_coordinate(id) {
            continue;
        }
        if !offered.iter().any(|a| matches!(a, PA::HandOver | PA::HandOverMove)) {
            continue;
        }
        let savage = g.player(id).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::AnimalSavagery));
        if savage || !g.field_model.player_state(id).is_some_and(|s| s.is_standing()) {
            continue;
        }
        if savage_mate(gs, id).is_some() {
            return Some(id.to_string());
        }
    }
    None
}

/// `mercvi` / `mercvll`: the mercenary row (position-id order) the force hires instead of the
/// agent's first, with its extra skill.
fn forced_mercenary(gs: &GameState, home: bool, rows: &[(String, i32)], f: u64) -> Option<(String, i32, ffb_model::enums::SkillId)> {
    use ffb_model::enums::{SkillCategory, SkillId};
    let g = &gs.game;
    let team = if home { &g.team_home } else { &g.team_away };
    let roster = ffb_engine::step::game::start::util_inducement_catalog::roster_of(g, team)?;
    let mut sorted: Vec<&(String, i32)> = rows.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (id, gold) in sorted {
        let Some(p) = roster.position(id) else { continue };
        let has = |k: SkillId| p.skills.iter().any(|s| s.skill_id == k);
        if f & force::MERC_VI != 0 {
            let special = [SkillId::Stab, SkillId::Chainsaw, SkillId::BallAndChain, SkillId::Bombardier, SkillId::ProjectileVomit, SkillId::BreatheFire]
                .into_iter()
                .any(has);
            if special && p.skill_categories_normal.contains(&SkillCategory::Devious) && !has(SkillId::ViolentInnovator) {
                return Some((id.clone(), *gold, SkillId::ViolentInnovator));
            }
        }
        if f & force::MERC_VLL != 0 && p.skill_categories_normal.contains(&SkillCategory::Agility) && !has(SkillId::Leap) && !has(SkillId::VeryLongLegs) {
            return Some((id.clone(), *gold, SkillId::VeryLongLegs));
        }
    }
    None
}

/// (m37 r18) `wisdomgrant`: a Wisdom grant and a tracked grant held together. At the activation
/// prompt the Wisdom of the White Dwarf declaration first (when offered); with a Wisdom grant on
/// the pitch, a Blitz by a player holding a tracked skill (Frenzied Rush, Slashing Nails, the
/// Zoat's), so his grant is made while the Wisdom grant is held.
fn wisdom_grant(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    use ffb_model::enums::SkillId;
    let g = &gs.game;
    // The Zoat's skill at the blitz target selection (the agents offer only the Frenzy and Claws
    // gains, `unused_blitz_gain_skill`): used before the target is picked.
    // Once per selection: the step keeps the skill as its usedSkill (not yet in used_skills) and
    // asks for the target again, so the second ask is the agent's. The mark goes at any other
    // prompt (this runs at every decision of a played game, a search's replays included, in
    // order), so it is a function of the game's actions.
    thread_local! {
        static ZOAT_ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let Some(AgentPrompt::BlitzTarget { attacker_id, .. }) = gs.current_prompt() else {
        ZOAT_ASKED.with(|z| z.set(false));
        return wisdom_activation(gs, a);
    };
    let zoat = SkillId::ExcuseMeAreYouAZoat;
    let unused = g.player(attacker_id).is_some_and(|p| p.has_skill(zoat) && !p.used_skills.contains(&zoat));
    if !unused || matches!(a, EngineAction::UseSkill { .. }) || ZOAT_ASKED.with(|z| z.replace(true)) {
        return None;
    }
    Some(EngineAction::UseSkill { skill_id: zoat, use_skill: true })
}

/// The activation part of [`wisdom_grant`].
fn wisdom_activation(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    use ffb_model::enums::{PlayerAction as PA, SkillId};
    const SOURCE: &str = "Granted by Wisdom of the White Dwarf";
    let g = &gs.game;
    let (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) = (gs.current_prompt(), a) else {
        return None;
    };
    if let Some((id, _)) = eligible_players.iter().find(|(_, acts)| acts.contains(&PA::WisdomOfTheWhiteDwarf)) {
        return Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: PlayerActionChoice::WisdomOfTheWhiteDwarf, block_defender_id: None });
    }
    let on_pitch = |id: &str| g.field_model.player_coordinate(id).is_some_and(|c| c.is_on_pitch());
    let held = g.team_home.players.iter().chain(g.team_away.players.iter()).any(|p| p.has_active_enhancement(SOURCE) && on_pitch(&p.id));
    if !held {
        return None;
    }
    let tracked = [SkillId::FrenziedRush, SkillId::SlashingNails, SkillId::ExcuseMeAreYouAZoat];
    let (id, _) = eligible_players.iter().find(|(id, acts)| {
        (acts.contains(&PA::Blitz) || acts.contains(&PA::BlitzMove)) && g.player(id).is_some_and(|p| tracked.iter().any(|s| p.has_skill(*s)))
    })?;
    Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: PlayerActionChoice::Blitz, block_defender_id: None })
}

/// `zapwisdom`: the Wisdom declaration, the wizard's use and the Zap (see the module doc).
fn zap_wisdom(gs: &GameState, a: &EngineAction) -> Option<EngineAction> {
    use ffb_model::enums::{PlayerAction as PA, SkillId};
    const SOURCE: &str = "Granted by Wisdom of the White Dwarf";
    let g = &gs.game;
    let players = || g.team_home.players.iter().chain(g.team_away.players.iter());
    let on_pitch = |id: &str| g.field_model.player_coordinate(id).filter(|c| c.is_on_pitch());
    let holder = players().find(|p| p.has_active_enhancement(SOURCE) && on_pitch(&p.id).is_some()).map(|p| p.id.clone());
    match (gs.current_prompt(), a) {
        (Some(AgentPrompt::ActivatePlayer { eligible_players }), EngineAction::ActivatePlayer { .. }) => {
            // Only in the last turn of a half: the zap at its end is followed by the drive end
            // (the unzap of a frog who held the grant).
            if g.turn_data().turn_nr % 8 != 0 {
                return None;
            }
            let (id, _) = eligible_players.iter().find(|(_, acts)| acts.contains(&PA::WisdomOfTheWhiteDwarf))?;
            Some(EngineAction::ActivatePlayer { player_id: id.clone(), player_action: PlayerActionChoice::WisdomOfTheWhiteDwarf, block_defender_id: None })
        }
        (Some(AgentPrompt::UseInducement { inducement_types, .. }), _) => {
            let offered = inducement_types.iter().any(|t| t == "wizard");
            match (holder.is_some() && offered, a) {
                (true, _) => Some(EngineAction::UseInducement { inducement_type: Some("wizard".into()), card_id: None, player_ids: vec![] }),
                (false, EngineAction::UseInducement { inducement_type: Some(t), .. }) if t == "wizard" => Some(EngineAction::Acknowledge),
                _ => None,
            }
        }
        (Some(AgentPrompt::WizardSpell { team_id, .. }), _) => {
            let holder = holder?;
            let granter = players()
                .find(|p| p.has_skill(SkillId::WisdomOfTheWhiteDwarf) && p.used_skills.contains(&SkillId::WisdomOfTheWhiteDwarf) && on_pitch(&p.id).is_some())
                .map(|p| p.id.clone());
            let target = if g.half <= 1 { Some(holder) } else { granter }?;
            let c = on_pitch(&target)?;
            let home = *team_id == g.team_home.id;
            Some(EngineAction::WizardSpell { spell: WizardSpellChoice::Zap, coord: if home { c } else { c.transform() } })
        }
        _ => None,
    }
}

/// `targetbnc`: the declaration on an adjacent opposing Ball & Chain player who is a legal block
/// target of `player_id` (the first such in the engine's target order), with the first of Breathe
/// Fire, Projectile Vomit, Stab and Block the activation prompt offers him.
fn target_ball_and_chain(gs: &GameState, player_id: &str) -> Option<EngineAction> {
    use ffb_engine::legal_actions::{legal_block_targets, TeamSide};
    use ffb_model::enums::PlayerAction as PA;
    let Some(AgentPrompt::ActivatePlayer { eligible_players }) = gs.current_prompt() else { return None };
    let offered = &eligible_players.iter().find(|(id, _)| id == player_id)?.1;
    let side = if gs.game.home_playing { TeamSide::Home } else { TeamSide::Away };
    let target = legal_block_targets(&gs.game, player_id, side)
        .into_iter()
        .find(|t| gs.game.player(t).is_some_and(|p| p.has_skill(ffb_model::enums::SkillId::BallAndChain)))?;
    let choice = [
        (PA::BreatheFire, PlayerActionChoice::BreatheFire),
        (PA::ProjectileVomit, PlayerActionChoice::ProjectileVomit),
        (PA::Stab, PlayerActionChoice::Stab),
        (PA::Block, PlayerActionChoice::Block),
    ]
    .into_iter()
    .find(|(pa, _)| offered.contains(pa))?
    .1;
    Some(EngineAction::ActivatePlayer { player_id: player_id.to_string(), player_action: choice, block_defender_id: Some(target) })
}

/// `leapdt`: a player with `canLeap` at his move prompt, next to a standing opposing Diving
/// Tackle player, jumps: DeclareJump while he is not jumping and the engine would take it (the
/// heuristic agent's gates, `jump_over_first_step`: `can_still_jump`, the movement budget, a
/// valid jump square two steps away), then the first square two steps away the move prompt
/// offers.
/// (`leaparmbar`: the opposing player next to him has Arm Bar, `skill`, instead.)
fn leap_away_from_a_tackler(
    gs: &GameState,
    player_id: &str,
    squares: &[ffb_model::types::FieldCoordinate],
    skill: ffb_model::enums::SkillId,
) -> Option<EngineAction> {
    use ffb_model::model::property::named_properties::NamedProperties;
    use ffb_model::util::util_player::UtilPlayer;
    let g = &gs.game;
    let here = g.field_model.player_coordinate(player_id)?;
    let player = g.player(player_id)?;
    if !player.has_skill_property(NamedProperties::CAN_LEAP) {
        return None;
    }
    let home = g.team_home.has_player(player_id);
    let tackler_next = here.neighbours().into_iter().any(|c| {
        g.field_model.player_at(c).is_some_and(|o| {
            g.team_home.has_player(o) != home
                && g.player(o).is_some_and(|p| p.has_skill(skill))
                && g.field_model.player_state(o).is_some_and(|s| s.is_standing())
        })
    });
    if !tackler_next {
        return None;
    }
    if g.acting_player.jumping {
        let dest = squares.iter().find(|c| here.distance_in_steps(**c) == 2)?;
        return Some(EngineAction::Move { path: vec![*dest] });
    }
    let mechanic = ffb_engine::mechanic::jump_mechanic_for(g.rules);
    if !mechanic.can_still_jump(g, &g.acting_player) || !UtilPlayer::is_next_move_possible(g, true) {
        return None;
    }
    let valid = (-2i32..=2).flat_map(|dx| (-2i32..=2).map(move |dy| (dx, dy))).any(|(dx, dy)| {
        let c = ffb_model::types::FieldCoordinate::new(here.x + dx, here.y + dy);
        here.distance_in_steps(c) == 2 && c.is_on_pitch() && g.field_model.player_at(c).is_none() && mechanic.is_valid_jump(g, player, here, c)
    });
    valid.then_some(EngineAction::DeclareJump)
}

/// The first player Dwarfen Wisdom took off the pitch who is not back on his square: the
/// PlacePlayer that puts him there (from the current step's JSON).
fn wisdom_back_to_square(gs: &GameState) -> Option<EngineAction> {
    use ffb_model::types::FieldCoordinate;
    let (current, _, _) = gs.step_stack_json();
    let current = current?;
    fn find<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
        match v {
            serde_json::Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find(x, key))),
            serde_json::Value::Array(a) => a.iter().find_map(|x| find(x, key)),
            _ => None,
        }
    }
    let squares = find(&current, "playersAtCoordinates")?.as_object()?;
    let selected = find(&current, "playerIdsSelected")?.as_array()?;
    for id in selected.iter().filter_map(|v| v.as_str()) {
        let Some(square) = squares.get(id).and_then(FieldCoordinate::from_json) else { continue };
        if gs.game.field_model.player_coordinate(id) != Some(square) {
            // `UtilServerSetup::setup_player` mirrors an away player's square.
            let coord = if gs.game.team_home.has_player(id) { square } else { square.transform() };
            return Some(EngineAction::PlacePlayer { player_id: id.to_string(), coord });
        }
    }
    None
}

/// `jobs::diff_game_spec` with the job's forced actions (the same game for a job without any).
pub fn diff_game_spec(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    // (m37 r15) A job with constructed positions (`constructed.rs`).
    if constructed::scenes(spec) != 0 {
        return constructed::diff_game_scene(seed, spec, agent, ledger);
    }
    let f = forces(spec);
    let tweak = move |g: &GameState, _: usize, a: EngineAction| apply(f, g, a);
    let mut live = live_for(seed, spec, agent, &tweak);
    if let Err(m) = diff_game_on(seed, &mut live, ledger) {
        unreachable!("the live engine answers every question: {m:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::types::FieldCoordinate;

    fn spec(v: &str) -> GameSpec {
        GameSpec { opts: vec![(KEY.into(), v.into())], ..GameSpec::plain("human", "orc") }
    }

    #[test]
    fn the_forces_are_read_from_the_option() {
        assert_eq!(forces(&GameSpec::plain("human", "orc")), 0);
        let v = |names: &str| format!("{names}@{VERSION}");
        assert_eq!(forces(&spec(&v("zap"))), force::ZAP);
        assert_eq!(forces(&spec(&v("bugman+pastries+rookies2"))), force::BUGMAN | force::PASTRIES | force::ROOKIES2);
        assert_eq!(forces(&spec(&v("lashout+zapwisdom"))), force::LASH_OUT | force::ZAP_WISDOM);
        assert_eq!(forces(&spec(&v("lashball+lashmate"))), force::LASH_BALL | force::LASH_MATE);
        assert_eq!(forces(&spec(&v("mercvi+mercvll+itpick+lashball"))), force::MERC_VI | force::MERC_VLL | force::IT_PICK | force::LASH_BALL);
        assert!(std::panic::catch_unwind(|| forces(&spec(&v("lightning")))).is_err());
        // A stale or missing version stops the run.
        assert!(std::panic::catch_unwind(|| forces(&spec("zap"))).is_err());
        assert!(std::panic::catch_unwind(|| forces(&spec(&format!("zap@{}", VERSION - 1)))).is_err());
    }

    /// (m37 r15) `formation`: the first setup action of the kicking team is a PlacePlayer on the
    /// column's front, and played to the end the setup is the column (eleven squares, three on the
    /// line of scrimmage), which the engine takes.
    #[test]
    fn the_formation_builds_the_column() {
        use ffb_engine::game_engine::GameEngine;
        let mut gs = crate::harness::new_oracle_game(1, "lineman", "lineman");
        let mut agent = crate::harness::Player::new(AgentKind::Random, 1);
        let mut placed = 0;
        for _ in 0..400 {
            let Some(AgentPrompt::TeamSetup { team_id, .. }) = gs.current_prompt().cloned() else {
                if placed > 0 {
                    break;
                }
                let a = agent.act(&gs);
                let side = gs.active_side();
                gs.apply(side, a).unwrap();
                continue;
            };
            let a = apply(force::FORMATION, &gs, EngineAction::ConfirmSetup);
            if placed == 0 {
                assert!(matches!(&a, EngineAction::PlacePlayer { coord, .. } if (coord.x, coord.y) == (12, 7)), "{a:?}");
            }
            if matches!(a, EngineAction::ConfirmSetup) {
                let home = team_id == gs.game.team_home.id;
                for sq in FORMATION_SQUARES {
                    let c = FieldCoordinate::new(sq.0, sq.1);
                    let c = if home { c } else { c.transform() };
                    assert!(gs.game.field_model.player_at(c).is_some(), "{sq:?}");
                }
            } else {
                placed += 1;
            }
            let side = gs.active_side();
            gs.apply(side, a).unwrap();
        }
        assert!(placed >= 11, "{placed}");
    }

    /// The Fireball becomes a Zap on the same square; other actions and other spells stay.
    /// (m37 r16) `skillecho`: the star oracle's game 587 (necromantic with Gretchen Wächter
    /// against snotlings with Ripper Bolgrot, random agent) stopped with no prompt after the
    /// placeholder answer to Bullseye (a Swoop without the skill); with the skill echoed it runs
    /// to the end, without a difference.
    #[test]
    fn the_echoed_skill_answer_finishes_the_game() {
        let mut spec = GameSpec {
            home: crate::jobs::Side::parse("necromantic+star.gretchen_w_chter").unwrap(),
            away: crate::jobs::Side::parse("snotling+star.ripper_bolgrot").unwrap(),
            opts: Vec::new(),
        };
        let mut plain = Ledger::default();
        diff_game_spec(587, &spec, AgentKind::Random, &mut plain);
        assert_eq!(plain.stops.len(), 1, "the game stops without the echo");
        spec.opts.push((KEY.into(), format!("skillecho@{VERSION}")));
        assert_eq!(forces(&spec), force::SKILL_ECHO);
        let mut echoed = Ledger::default();
        diff_game_spec(587, &spec, AgentKind::Random, &mut echoed);
        assert!(echoed.stops.is_empty(), "stops {:?}", echoed.stops);
        assert!(echoed.out.is_empty(), "outs {:?}", echoed.out);
        assert!(echoed.differences.is_empty(), "differences {:?}", echoed.differences);
    }

    /// (F17.1) `mascot`: with free inducement cash (the line's own option) the purchase holds a
    /// Team Mascot and the re-roll dialog's answer names it, so the engine rolls the mascot
    /// (`mascotUsed`) in one of the first games; the games run without a difference.
    #[test]
    fn the_mascot_is_bought_and_rolled() {
        use std::cell::Cell;
        assert_eq!(forces(&spec(&format!("mascot@{VERSION}"))), force::MASCOT);
        assert!(force::MASCOT > u32::MAX as u64, "the bits are a u64");
        let spec = GameSpec {
            opts: vec![("freeInducementCash".into(), "2000000".into()), (KEY.into(), format!("mascot@{VERSION}"))],
            ..GameSpec::plain("human", "orc")
        };
        let f = forces(&spec);
        let mut rolled = false;
        for seed in 1..=8u64 {
            let (bought, answered, used) = (Cell::new(false), Cell::new(0), Cell::new(false));
            let tweak = |g: &GameState, _: usize, a: EngineAction| {
                let forced = apply(f, g, a);
                match &forced {
                    EngineAction::BuyInducements { purchases, .. } => bought.set(bought.get() || purchases.iter().any(|p| p.id == "teamMascot")),
                    EngineAction::UseNamedReRoll { source } if source == "Team Mascot" => answered.set(answered.get() + 1),
                    _ => {}
                }
                if g.game.report_list.get_reports().iter().any(|r| r.get_id().get_name() == "mascotUsed") {
                    used.set(true);
                }
                forced
            };
            let mut live = live_for(seed, &spec, AgentKind::Random, &tweak);
            let mut ledger = Ledger::default();
            diff_game_on(seed, &mut live, &mut ledger).expect("the live engine answers every question");
            assert!(ledger.differences.is_empty() && ledger.stops.is_empty() && ledger.out.is_empty(), "seed {seed}: {:?} {:?} {:?}", ledger.differences, ledger.stops, ledger.out);
            assert!(bought.get(), "seed {seed}: the mascot is bought");
            if answered.get() > 0 && used.get() {
                rolled = true;
                break;
            }
        }
        assert!(rolled, "no game rolled the mascot");
    }

    #[test]
    fn the_fireball_becomes_a_zap() {
        let gs = crate::harness::new_oracle_game(1, "lineman", "lineman");
        let coord = FieldCoordinate::new(5, 6);
        let fireball = EngineAction::WizardSpell { spell: WizardSpellChoice::Fireball, coord };
        assert_eq!(apply(force::ZAP, &gs, fireball.clone()), EngineAction::WizardSpell { spell: WizardSpellChoice::Zap, coord });
        assert_eq!(apply(0, &gs, fireball.clone()), fireball);
        assert_eq!(apply(force::BUGMAN, &gs, fireball.clone()), fireball);
        assert_eq!(apply(force::ZAP, &gs, EngineAction::EndTurn), EngineAction::EndTurn);
    }
}
