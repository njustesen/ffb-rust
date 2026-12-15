//! BB2025 step sequences — 1:1 port of Java generator classes.
//! Each function returns a `Vec<SequenceStep>` that the driver pushes onto the step stack.
use ffb_model::enums::{ApothecaryMode, InducementPhase};
use super::framework::{StepId, SequenceStep, StepParameter};

/// Java bb2025 `Kickoff.pushSequence`: `isOptionEnabled(ASK_FOR_KICK_AFTER_ROLL)` ?
/// KICKOFF_SCATTER_ROLL_ASK_AFTER : KICKOFF_SCATTER_ROLL (only the bb2025 generator reads the
/// option; §Q3.8 it was never read). Applied to the hand-built kickoff sequences below wherever a
/// bb2025 game pushes one.
pub fn apply_ask_for_kick_after_roll(seq: &mut [SequenceStep], game: &ffb_model::model::game::Game) {
    if game.rules == ffb_model::enums::Rules::Bb2025
        && ffb_model::option::util_game_option::is_option_enabled(
            game, ffb_model::option::game_option_id::ASK_FOR_KICK_AFTER_ROLL)
    {
        for step in seq.iter_mut().filter(|s| s.step_id == StepId::KickoffScatterRoll) {
            step.step_id = StepId::KickoffScatterRollAskAfter;
        }
    }
}

/// §U1.5 `DWARFEN_WISDOM`: upstream bb2025 `Kickoff.java` (0909 :35-36, `6de4a3ebb`) adds
/// `DWARFEN_WISDOM(HANDLE_RECEIVING_TEAM=false)`, `DWARFEN_WISDOM(true)` after the two SETUPs and
/// before the SWARMING pair. 3.2.0 has no such step; a bb2025 game at the base keeps its sequence.
pub fn apply_dwarfen_wisdom(seq: &mut Vec<SequenceStep>, game: &ffb_model::model::game::Game) {
    if game.rules != ffb_model::enums::Rules::Bb2025
        || !game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_WISDOM)
    {
        return;
    }
    // After the last SETUP (the receiving team's), i.e. where Java's generator lists them.
    if let Some(at) = seq.iter().rposition(|s| s.step_id == StepId::Setup) {
        seq.insert(at + 1, SequenceStep::with_params(StepId::DwarfenWisdom, vec![StepParameter::HandleReceivingTeam(true)]));
        seq.insert(at + 1, SequenceStep::with_params(StepId::DwarfenWisdom, vec![StepParameter::HandleReceivingTeam(false)]));
    }
}

pub fn start_game_sequence() -> Vec<SequenceStep> {
    start_game_sequence_for(ffb_model::enums::Rules::Bb2025)
}

/// Edition-aware parity pregame. BB2016's Java `StartGame` runs WEATHER *before* SPECTATORS
/// (bb2016/StartGame.java), the reverse of BB2020+/mixed. Both then flow into the same flattened
/// kickoff steps (CoinChoice → ReceiveChoice → …). The per-team dice inside SPECTATORS also differ
/// (2D6 bb2016 vs 1D3 bb2020+) — routed by `make_step_for`, not here.
pub fn start_game_sequence_for(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
    use ffb_model::enums::Rules;
    let pregame: Vec<SequenceStep> = if rules == Rules::Bb2016 {
        vec![
            SequenceStep::new(StepId::InitStartGame),
            SequenceStep::new(StepId::Weather),
            SequenceStep::new(StepId::Spectators),
        ]
    } else {
        vec![
            SequenceStep::new(StepId::InitStartGame),
            SequenceStep::new(StepId::Spectators),
            SequenceStep::new(StepId::Weather),
        ]
    };
    let mut seq = pregame;
    seq.extend(kickoff_tail(rules));
    seq
}

/// The game-opening kickoff (with the coin toss): what Java's `Kickoff.pushSequence(params,
/// withCoinChoice = true)` builds when the BB2020/BB2025 buy-inducements step leaves (BACKLOG
/// §I.9). It is the same hand-tuned tail the flattened pregame ran and every parity gate has
/// certified, rather than `generator::mixed::kickoff`, which still differs from Java (it swarms
/// after the scatter in BB2025 and labels steps in every edition).
pub fn opening_kickoff_sequence_for(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
    kickoff_tail(rules)
}

/// The parity harness's flattened kickoff tail.
///
/// BB2020 additionally needs the two GOTO labels Java's `generator/mixed/Kickoff` threads onto
/// APPLY_KICKOFF_RESULT, plus the labelled `BLITZ_TURN` / `KICKOFF_ANIMATION` / `END_KICKOFF`
/// targets and the jump that skips the blitz turn on the normal path — BB2020's kickoff table maps
/// roll 10 to BLITZ, whose handler does `GOTO_LABEL fGotoLabelOnBlitz`. Without them the goto target
/// is the empty string and the whole step stack drains.
fn kickoff_tail(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
    use ffb_model::enums::Rules;
    let bb2020 = rules == Rules::Bb2020;
    let mut seq = vec![
        SequenceStep::new(StepId::CoinChoice),
        SequenceStep::new(StepId::ReceiveChoice),
        SequenceStep::new(StepId::InitKickoff),
        SequenceStep::new(StepId::Setup),
        SequenceStep::new(StepId::Setup),
        SequenceStep::new(StepId::Kickoff),
        SequenceStep::new(StepId::KickoffScatterRoll),
        // SWARMING x2 -- Java `generator/mixed/Kickoff.java` runs it between the scatter and the
        // kickoff return, once for the kicking team and once for the receiving team. Its absence
        // here is why `StepSwarming` had NEVER been constructed in any edition: the two kickoff
        // GENERATORS list it, but this hardcoded sequence is what actually runs, and it did not.
        // Java spends two d3s per kickoff on `rollSwarmingPlayers`, so every game with a swarming
        // team read the kickoff-result dice one pair early (snotling 0/100 in bb2020 AND bb2025:
        // 4+2=6 Cheering Fans in Rust against Java's 5+2=7 Brilliant Coaching). See BACKLOG §H.
        SequenceStep::with_params(StepId::Swarming,
            vec![StepParameter::HandleReceivingTeam(false)]),
        SequenceStep::with_params(StepId::Swarming,
            vec![StepParameter::HandleReceivingTeam(true)]),
        SequenceStep::new(StepId::KickoffReturn),
        // NOTE: Java's sequence has SWARMING x2 and KICKOFF_RETURN here and this one does not, so
        // `StepKickoffReturn` -- translated 1:1 -- has never run: `FFB_DRIVE_TRACE` counts 3 each
        // of the other kickoff steps and ZERO of it. That is why Rust goes straight to a REGULAR
        // turn and bumps the receiving team's turn counter where Java opens a KICKOFF_RETURN
        // window and leaves it alone (bb2020 amazon seed 1 step 142). Simply adding the step here
        // makes Rust stall on the very first kickoff -- the window needs its agent contract on
        // both sides first. See docs/HISTORY.md (formerly PARITY_AMAZON_CAMPAIGN.md) ITER8.
        SequenceStep::new(StepId::KickoffResultRoll),
        SequenceStep::new(StepId::ApplyKickoffResult),
        // Java `generator/mixed/Kickoff.java:45-46`:
        //     sequence.add(StepId.APOTHECARY, from(APOTHECARY_MODE, ApothecaryMode.HOME));
        //     sequence.add(StepId.APOTHECARY, from(APOTHECARY_MODE, ApothecaryMode.AWAY));
        // These consume the INJURY_RESULT that a kickoff event publishes for a hit player and APPLY
        // it. Without them the result was published into a sequence that had no consumer: the
        // Officious Ref's Ball & Chain injury was rolled and then dropped, leaving the goblin Fanatic
        // Standing where Java has it Ko (goblin bb2020 seed 38 i=1, `a02`).
        SequenceStep::with_params(StepId::Apothecary,
            vec![StepParameter::ApothecaryMode(ApothecaryMode::Home)]),
        SequenceStep::with_params(StepId::Apothecary,
            vec![StepParameter::ApothecaryMode(ApothecaryMode::Away)]),
        // Java Kickoff generator: KICKOFF_ANIMATION between APPLY_KICKOFF_RESULT and
        // CATCH_SCATTER_THROW_IN — it sets ballInPlay(true) and publishes the CATCH_KICKOFF
        // mode. Omitting it left ball_in_play false for the entire drive, which silently
        // disabled every pickup/catch roll (StepPickUp guards on ball_in_play).
        SequenceStep::new(StepId::KickoffAnimation),
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::new(StepId::Touchback),
        // Java: a second CATCH_SCATTER_THROW_IN resolves the post-touchback ball placement.
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::new(StepId::EndKickoff),
    ];
    if rules == Rules::Bb2025 {
        // Java `generator/bb2025/Kickoff.java` has no APOTHECARY steps after APPLY_KICKOFF_RESULT
        // (the mixed generator does); FINISH_BACKLOG R2.3's step-stack digest shows the stacks.
        seq.retain(|s| s.step_id != StepId::Apothecary);
    }
    if bb2020 || rules == Rules::Bb2025 {
        add_bb2020_kickoff_labels(&mut seq);
    }
    if rules == Rules::Bb2025 {
        reorder_swarming_before_kickoff(&mut seq);
        insert_master_chef_before_kickoff(&mut seq);
    }
    seq
}

/// Java `generator/bb2025/Kickoff.java:35-38` — SWARMING, SWARMING, **MASTER_CHEF**, KICKOFF. The
/// flattened bb2025 tails never carried the step, so a bought Halfling Master Chef was never rolled
/// (§Q2.8, human vs halfling with inducement cash: Java `masterChefRoll` at the opening kickoff).
/// With no chef bought, StepMasterChef rolls no dice and reports nothing.
fn insert_master_chef_before_kickoff(seq: &mut Vec<SequenceStep>) {
    if let Some(at) = seq.iter().position(|s| s.step_id == StepId::Kickoff) {
        seq.insert(at, SequenceStep::new(StepId::MasterChef));
    }
}

/// Give a flattened kickoff sequence the labels Java's `generator/mixed/Kickoff.pushSequence`
/// threads, so BB2020's `BLITZ` (roll 10) and the `GOTO_LABEL_ON_END` fall-through have somewhere
/// to jump:
///
/// ```java
/// sequence.add(APPLY_KICKOFF_RESULT, from(GOTO_LABEL_ON_END, END_KICKOFF),
///                                    from(GOTO_LABEL_ON_BLITZ, BLITZ_TURN));
/// ...
/// sequence.jump(KICKOFF_ANIMATION);
/// sequence.add(BLITZ_TURN, IStepLabel.BLITZ_TURN);
/// sequence.add(KICKOFF_ANIMATION, IStepLabel.KICKOFF_ANIMATION);
/// ...
/// sequence.add(END_KICKOFF, IStepLabel.END_KICKOFF);
/// ```
///
/// Without them the goto target is the empty string and the whole step stack drains — the game ends
/// mid-drive (bb2020 human seed 23 at the opening kickoff, seed 38 at the half-2 kickoff).
fn add_bb2020_kickoff_labels(seq: &mut Vec<SequenceStep>) {
    use crate::step::generator::sequence::labels;
    if let Some(akr) = seq.iter_mut().find(|st| st.step_id == StepId::ApplyKickoffResult) {
        akr.params.push(StepParameter::GotoLabelOnEnd(labels::END_KICKOFF.into()));
        akr.params.push(StepParameter::GotoLabelOnBlitz(labels::BLITZ_TURN.into()));
    }
    let anim = match seq.iter().position(|st| st.step_id == StepId::KickoffAnimation) {
        Some(i) => i,
        None => return,
    };
    // The jump target must itself be labelled, or the GotoLabel drains the stack in turn.
    seq[anim].label = Some(labels::KICKOFF_ANIMATION.into());
    seq.insert(anim, SequenceStep::labelled(StepId::BlitzTurn, labels::BLITZ_TURN, Vec::new()));
    seq.insert(anim, SequenceStep::with_params(StepId::GotoLabel,
        vec![StepParameter::GotoLabel(labels::KICKOFF_ANIMATION.into())]));
    if let Some(last) = seq.last_mut() {
        last.label = Some(labels::END_KICKOFF.into());
    }
}

/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.EndTurn.pushSequence`.
/// `check_forgo` is forwarded to StepForgoneStalling (true only when the acting player
/// may have stalled their activation intentionally).
pub fn end_turn_sequence(check_forgo: bool) -> Vec<SequenceStep> {
    vec![
        SequenceStep::with_params(StepId::ForgoneStalling, vec![StepParameter::CheckForgo(check_forgo)]),
        SequenceStep::with_params(StepId::SteadyFooting, vec![StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer)]),
        SequenceStep::new(StepId::PlaceBall),
        SequenceStep::with_params(StepId::Apothecary, vec![StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer)]),
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::new(StepId::EndTurn),
    ]
}

/// Java `factory.forName(SequenceGenerator.Type.EndTurn.name())`: `generator.bb2025.EndTurn`
/// for a BB2025 game (the six steps above), `generator.mixed.EndTurn` for BB2016 and BB2020
/// -- the single END_TURN step. Shared steps (END_KICKOFF, the end-player-action helper) must
/// ask this, not `end_turn_sequence`.
pub fn end_turn_sequence_for(rules: ffb_model::enums::Rules, check_forgo: bool) -> Vec<SequenceStep> {
    match rules {
        ffb_model::enums::Rules::Bb2016 | ffb_model::enums::Rules::Bb2020 =>
            crate::step::generator::mixed::EndTurn::build_sequence(),
        _ => end_turn_sequence(check_forgo),
    }
}

/// Mirrors Java `com.fumbbl.ffb.server.step.generator.bb2025.EndGame.pushSequence`.
pub fn end_game_sequence(admin_mode: bool) -> Vec<SequenceStep> {
    end_game_sequence_for(ffb_model::enums::Rules::Bb2025, admin_mode)
}

/// Edition-aware end-game sequence. Java `generator/bb2016/EndGame.java` runs **FAN_FACTOR**
/// where bb2020+ (`generator/mixed/EndGame.java`) run DEDICATED_FANS; everything else is the
/// same. The edition-blind version above handed every bb2016 game the BB2020+ step, so
/// `fanFactorRoll` (2d6/3d6 per team, `StepFanFactor`) never happened in Rust while Java
/// reported it in 5,765 games of the 2026-09-17 sweep (oracle check). Hash-safe: the game-end
/// hash carries the score, not the fan factor, and Java rolls these dice too.
/// The edition's `EndGame` generator (Java `factory.forName("EndGame").pushSequence`). bb2020's
/// alone has ASSIGN_TOUCHDOWNS after INIT_END_GAME (`generator/bb2020/EndGame.java:27`); the
/// hand-written list this replaced left it out, so a bb2020 concession never awarded the
/// winning team its touchdowns (orc bb2020 seed 1006018: Java "is awarded a touchdown").
pub fn end_game_sequence_for(rules: ffb_model::enums::Rules, admin_mode: bool) -> Vec<SequenceStep> {
    end_game_sequence_at(rules, admin_mode, ffb_model::model::server_revision::ServerRevision::base())
}

/// `end_game_sequence_for` at the game's server revision (bb2025 EndGame gains
/// ASSIGN_TOUCHDOWNS from switch ASSIGN_TOUCHDOWNS, §U1.5).
pub fn end_game_sequence_at(rules: ffb_model::enums::Rules, admin_mode: bool,
                            server_revision: ffb_model::model::server_revision::ServerRevision) -> Vec<SequenceStep> {
    use crate::step::generator::{bb2016, bb2020, bb2025};
    match rules {
        ffb_model::enums::Rules::Bb2016 =>
            bb2016::end_game::EndGame::build_sequence(&bb2016::end_game::EndGameParams { admin_mode }),
        ffb_model::enums::Rules::Bb2020 =>
            bb2020::end_game::EndGame::build_sequence(&bb2020::end_game::EndGameParams { admin_mode }),
        ffb_model::enums::Rules::Bb2025 | ffb_model::enums::Rules::Common =>
            bb2025::end_game::EndGame::build_sequence(&bb2025::end_game::EndGameParams { admin_mode, server_revision }),
    }
}

/// The half-2 / post-touchdown kickoff. BB2020 needs the same labels as `kickoff_tail` — its
/// kickoff table can roll BLITZ here too (bb2020 human seed 38 died at the half-2 kickoff).
/// BB2025 runs SWARMING x2 BEFORE KICKOFF (so before the scatter); BB2016/BB2020 run it AFTER the scatter.
///
/// Java `generator/bb2025/Kickoff.java:35-36` adds both SWARMING steps ahead of
/// `KICKOFF_SCATTER_ROLL` (:42), while `generator/mixed/Kickoff.java` puts them after the scatter.
/// The dice prove it: on snotling seed 1 Java bb2025 rolls the two `rollSwarmingPlayers` d3s at
/// positions 6-7 and scatters at 8-9, whereas bb2020 scatters at 6-7 and swarms at 8-9. The base
/// sequences here are written in the bb2020 order, so bb2025 moves them.
fn reorder_swarming_before_kickoff(seq: &mut Vec<SequenceStep>) {
    let swarming: Vec<SequenceStep> = seq.iter()
        .filter(|s| s.step_id == StepId::Swarming)
        .cloned()
        .collect();
    if swarming.is_empty() {
        return;
    }
    seq.retain(|s| s.step_id != StepId::Swarming);
    // Java bb2025/Kickoff.java:32-38 — SETUP, SETUP, SWARMING, SWARMING, MASTER_CHEF, KICKOFF:
    // the swarmers are placed before KICKOFF, whose kick command runs
    // updatePlayerStateDependentProperties (the `leader` report). Inserting at the scatter left
    // the leader report ahead of `swarmingPlayersRoll` (snotling vs renegades bb2025 seed 1).
    // StepKickoff rolls no dice, so the dice order is unchanged.
    if let Some(at) = seq.iter().position(|s| s.step_id == StepId::Kickoff) {
        for (i, step) in swarming.into_iter().enumerate() {
            seq.insert(at + i, step);
        }
    }
}

pub fn h2_kickoff_sequence_for(rules: ffb_model::enums::Rules) -> Vec<SequenceStep> {
    let mut seq = h2_kickoff_sequence();
    if rules == ffb_model::enums::Rules::Bb2020 {
        // Java `generator/mixed/Kickoff.java:45-46`: APOTHECARY(HOME), APOTHECARY(AWAY) after
        // APPLY_KICKOFF_RESULT, as the opening `kickoff_tail` already has. The post-touchdown /
        // second-half kickoff lacked them, so a Ball & Chain player stunned by an Officious Ref
        // had its injury rolled and dropped (star tier: Kreek the Verminator, human vs norse
        // bb2020 seed 2 -- Java KO, Rust standing).
        if let Some(i) = seq.iter().position(|st| st.step_id == StepId::ApplyKickoffResult) {
            seq.insert(i + 1, SequenceStep::with_params(StepId::Apothecary,
                vec![StepParameter::ApothecaryMode(ApothecaryMode::Away)]));
            seq.insert(i + 1, SequenceStep::with_params(StepId::Apothecary,
                vec![StepParameter::ApothecaryMode(ApothecaryMode::Home)]));
        }
        add_bb2020_kickoff_labels(&mut seq);
    }
    if rules == ffb_model::enums::Rules::Bb2025 {
        // Java `generator/bb2025/Kickoff.java:47-57` threads the same labels, the jump and the
        // BLITZ_TURN step as the mixed generator (FINISH_BACKLOG R2.3: the step-stack digest showed
        // them missing at every bb2025 Kick-off Return decision, amazon / lizardman seeds).
        add_bb2020_kickoff_labels(&mut seq);
        reorder_swarming_before_kickoff(&mut seq);
        insert_master_chef_before_kickoff(&mut seq);
    }
    seq
}

pub fn h2_kickoff_sequence() -> Vec<SequenceStep> {
    vec![
        SequenceStep::new(StepId::InitKickoff),
        SequenceStep::new(StepId::Setup),
        SequenceStep::new(StepId::Setup),
        SequenceStep::new(StepId::Kickoff),
        SequenceStep::new(StepId::KickoffScatterRoll),
        // SWARMING x2 -- Java `generator/mixed/Kickoff.java` runs it between the scatter and the
        // kickoff return, once for the kicking team and once for the receiving team. Its absence
        // here is why `StepSwarming` had NEVER been constructed in any edition: the two kickoff
        // GENERATORS list it, but this hardcoded sequence is what actually runs, and it did not.
        // Java spends two d3s per kickoff on `rollSwarmingPlayers`, so every game with a swarming
        // team read the kickoff-result dice one pair early (snotling 0/100 in bb2020 AND bb2025:
        // 4+2=6 Cheering Fans in Rust against Java's 5+2=7 Brilliant Coaching). See BACKLOG §H.
        SequenceStep::with_params(StepId::Swarming,
            vec![StepParameter::HandleReceivingTeam(false)]),
        SequenceStep::with_params(StepId::Swarming,
            vec![StepParameter::HandleReceivingTeam(true)]),
        SequenceStep::new(StepId::KickoffReturn),
        // NOTE: Java's sequence has SWARMING x2 and KICKOFF_RETURN here and this one does not, so
        // `StepKickoffReturn` -- translated 1:1 -- has never run: `FFB_DRIVE_TRACE` counts 3 each
        // of the other kickoff steps and ZERO of it. That is why Rust goes straight to a REGULAR
        // turn and bumps the receiving team's turn counter where Java opens a KICKOFF_RETURN
        // window and leaves it alone (bb2020 amazon seed 1 step 142). Simply adding the step here
        // makes Rust stall on the very first kickoff -- the window needs its agent contract on
        // both sides first. See docs/HISTORY.md (formerly PARITY_AMAZON_CAMPAIGN.md) ITER8.
        SequenceStep::new(StepId::KickoffResultRoll),
        SequenceStep::new(StepId::ApplyKickoffResult),
        // See start_game_sequence: KICKOFF_ANIMATION sets ballInPlay(true) (pickups/catches
        // are dead without it), and the touchback resolves via a second CST step.
        SequenceStep::new(StepId::KickoffAnimation),
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::new(StepId::Touchback),
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::new(StepId::EndKickoff),
    ]
}

/// Mirrors Java `com.fumbbl.ffb.server.step.generator.common.Inducement.pushSequence`
/// with the 3-arg `SequenceParams` constructor (`checkForgo` defaults to `false`).
pub fn inducement_sequence(phase: InducementPhase, home_team: bool) -> Vec<SequenceStep> {
    inducement_sequence_with_check_forgo(phase, home_team, false)
}

/// Mirrors Java `com.fumbbl.ffb.server.step.generator.common.Inducement.pushSequence`
/// with the 4-arg `SequenceParams` constructor, forwarding an explicit `checkForgo` value
/// to the `END_INDUCEMENT` step (used by `StepEndFeeding`'s end-of-opponent-turn call).
pub fn inducement_sequence_with_check_forgo(phase: InducementPhase, home_team: bool, check_forgo: bool) -> Vec<SequenceStep> {
    vec![
        SequenceStep::with_params(StepId::InitInducement, vec![
            StepParameter::InducementPhase(phase),
            StepParameter::HomeTeam(home_team),
        ]),
        SequenceStep::with_params(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Defender),
        ]),
        SequenceStep::with_params(StepId::Apothecary, vec![
            StepParameter::ApothecaryMode(ApothecaryMode::Attacker),
        ]),
        SequenceStep::new(StepId::CatchScatterThrowIn),
        SequenceStep::with_params(StepId::EndInducement, vec![
            StepParameter::CheckForgo(check_forgo),
        ]),
    ]
}

/// Java: HitAndRun / ball-enters-square sequence — PickUp followed by CatchScatterThrowIn.
pub fn pick_up_catch_scatter_sequence() -> Vec<SequenceStep> {
    use crate::step::generator::sequence::labels;
    // Java `StepHitAndRun` (bb2025 :156-162, bb2020 :148-154) builds FOUR entries:
    //     sequence.add(PICK_UP, from(GOTO_LABEL_ON_FAILURE, SCATTER_BALL));
    //     sequence.jump(NEXT);                                  // a GOTO_LABEL step
    //     sequence.add(CATCH_SCATTER_THROW_IN, SCATTER_BALL);
    //     sequence.add(NEXT_STEP, NEXT);
    // A failed pick-up gotos SCATTER_BALL; a successful one falls into the GOTO_LABEL, which jumps
    // over the catch-scatter step to the NEXT_STEP labelled NEXT. (An earlier port dropped the jump
    // AND the NEXT_STEP target together; a bare GotoLabel("NEXT") then had no target and drained
    // the stack. The stack digest showed the missing pair: bc-set s1227682, bb2025.)
    vec![
        SequenceStep::with_params(StepId::PickUp,
            vec![StepParameter::GotoLabelOnFailure(labels::SCATTER_BALL.into())]),
        SequenceStep::with_params(StepId::GotoLabel,
            vec![StepParameter::GotoLabel(labels::NEXT.into())]),
        SequenceStep::labelled(StepId::CatchScatterThrowIn, labels::SCATTER_BALL, Vec::new()),
        SequenceStep::labelled(StepId::NextStep, labels::NEXT, Vec::new()),
    ]
}

pub fn select_sequence() -> Vec<SequenceStep> {
    // Until ITER29 this was a STUB -- `InitSelecting` + 18 `NoOp` + `EndSelecting` -- and
    // `StepKickoffReturn` was its only live caller, which is how the kickoff-return window came to
    // run a Select sequence unlike any Java has. The step now builds the edition's real sequence
    // itself (`StepKickoffReturn::window_select_sequence`); this helper survives for the tests that
    // reach for "a select sequence" and is the bb2025 real one. Production code has no caller.
    use crate::step::generator::bb2025::select::{Select, SelectParams};
    Select::build_sequence(&SelectParams {
        update_persistence: false,
        is_blitz_move: false,
        block_targets: Vec::new(),
        rules: ffb_model::enums::Rules::Bb2025,
    })
}

#[cfg(test)]
mod tests {

    /// §Q3.8 Java bb2025 Kickoff: ASK_FOR_KICK_AFTER_ROLL swaps the scatter step for its
    /// ask-after twin; other editions (whose generators never read the option) keep theirs.
    #[test]
    fn ask_for_kick_after_roll_swaps_the_bb2025_scatter_step() {
        use super::*;
        use ffb_model::enums::Rules;
        use ffb_model::model::{game::Game, team::Team};
        for (rules, enabled, expect_ask_after) in [
            (Rules::Bb2025, false, false), (Rules::Bb2025, true, true), (Rules::Bb2020, true, false),
        ] {
            let mut game = Game::new(Team::default(), Team::default(), rules);
            if enabled {
                game.options.set(ffb_model::option::game_option_id::ASK_FOR_KICK_AFTER_ROLL, "true");
            }
            let mut seq = h2_kickoff_sequence_for(rules);
            apply_ask_for_kick_after_roll(&mut seq, &game);
            let has = |id: StepId| seq.iter().any(|s| s.step_id == id);
            assert_eq!(has(StepId::KickoffScatterRollAskAfter), expect_ask_after, "{rules:?} {enabled}");
            assert_eq!(has(StepId::KickoffScatterRoll), !expect_ask_after, "{rules:?} {enabled}");
        }
    }

    /// §U1.5 DWARFEN_WISDOM: 3.2.0 bb2025 `Kickoff.java:32-36` runs SETUP, SETUP, SWARMING x2;
    /// 0909 `Kickoff.java:32-38` puts DWARFEN_WISDOM(false), DWARFEN_WISDOM(true) between them.
    /// Other editions' generators never list it.
    #[test]
    fn dwarfen_wisdom_follows_the_setups_from_its_switch_on() {
        use super::*;
        use ffb_model::enums::Rules;
        use ffb_model::model::{game::Game, team::Team, server_revision::ServerRevision};
        for (rules, rev, expect) in [(Rules::Bb2025, "3.2.0", false), (Rules::Bb2025, "0909", true), (Rules::Bb2020, "0909", false)] {
            let mut game = Game::new(Team::default(), Team::default(), rules);
            game.server_revision = ServerRevision::at(rev).unwrap();
            for mut seq in [opening_kickoff_sequence_for(rules), h2_kickoff_sequence_for(rules)] {
                apply_dwarfen_wisdom(&mut seq, &game);
                let ids: Vec<StepId> = seq.iter().map(|s| s.step_id).collect();
                assert_eq!(ids.contains(&StepId::DwarfenWisdom), expect, "{rules:?} {rev}");
                if expect {
                    let at = ids.iter().position(|i| *i == StepId::DwarfenWisdom).unwrap();
                    assert_eq!(&ids[at - 2..at + 3], &[StepId::Setup, StepId::Setup, StepId::DwarfenWisdom,
                        StepId::DwarfenWisdom, StepId::Swarming]);
                    assert!(seq[at].params.iter().any(|p| matches!(p, StepParameter::HandleReceivingTeam(false))));
                    assert!(seq[at + 1].params.iter().any(|p| matches!(p, StepParameter::HandleReceivingTeam(true))));
                }
            }
        }
    }

    /// Java `generator/mixed/Kickoff.java:45-46` places APOTHECARY(HOME) and APOTHECARY(AWAY)
    /// immediately after APPLY_KICKOFF_RESULT. They consume and APPLY the INJURY_RESULT a kickoff
    /// event publishes for a hit player; without them the Officious Ref's Ball & Chain injury was
    /// rolled and then silently dropped (goblin bb2020 seed 38: the Fanatic stayed Standing where
    /// Java has it Ko).
    /// Java `StepHitAndRun` threads GOTO_LABEL_ON_FAILURE=SCATTER_BALL onto its PICK_UP and labels
    /// the following CATCH_SCATTER_THROW_IN with it. Without the pair a FAILED pick-up gotos the
    /// unset label `""`, which drains the whole step stack and ends the game (amazon bb2020 seed 8:
    /// Rust logged 11 steps where Java played 263). Java's `sequence.jump(NEXT)` is a GOTO_LABEL
    /// step whose target is the NEXT_STEP labelled NEXT at the end (bb2025 StepHitAndRun
    /// :156-162, bb2020 :148-154): a successful pick-up skips the catch-scatter step.
    #[test]
    fn pick_up_catch_scatter_routes_a_failed_pick_up_to_the_scatter_label() {
        use crate::step::generator::sequence::labels;
        let seq = pick_up_catch_scatter_sequence();
        let ids: Vec<StepId> = seq.iter().map(|st| st.step_id).collect();
        assert_eq!(ids, vec![StepId::PickUp, StepId::GotoLabel, StepId::CatchScatterThrowIn,
            StepId::NextStep]);
        assert!(seq[0].params.iter().any(|p| matches!(p,
            StepParameter::GotoLabelOnFailure(l) if l == labels::SCATTER_BALL)),
            "a failed pick-up must goto SCATTER_BALL, not the unset label");
        assert!(seq[1].params.iter().any(|p| matches!(p,
            StepParameter::GotoLabel(l) if l == labels::NEXT)), "sequence.jump(NEXT)");
        assert_eq!(seq[2].label.as_deref(), Some(labels::SCATTER_BALL),
            "the goto target must exist in the same sequence");
        assert_eq!(seq[3].label.as_deref(), Some(labels::NEXT),
            "the jump's target closes the sequence");
    }

    #[test]
    fn kickoff_sequence_applies_kickoff_event_injuries() {
        use ffb_model::enums::Rules;
        // Java `generator/mixed/Kickoff.java:45-46`; the bb2025 generator has no such steps
        // (`kickoff_sequences_follow_java_bb2025_kickoff` below).
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let seq = kickoff_tail(rules);
            let akr = seq.iter().position(|st| st.step_id == StepId::ApplyKickoffResult)
                .unwrap_or_else(|| panic!("{rules:?}: no ApplyKickoffResult"));
            let modes: Vec<ApothecaryMode> = seq[akr + 1..].iter()
                .take_while(|st| st.step_id == StepId::Apothecary)
                .filter_map(|st| st.params.iter().find_map(|p| match p {
                    StepParameter::ApothecaryMode(m) => Some(*m),
                    _ => None,
                }))
                .collect();
            assert_eq!(modes, vec![ApothecaryMode::Home, ApothecaryMode::Away],
                "{rules:?}: APPLY_KICKOFF_RESULT must be followed by APOTHECARY(HOME) then AWAY");
        }
    }

    #[test]
    fn bb2020_post_touchdown_kickoff_also_applies_kickoff_event_injuries() {
        let seq = h2_kickoff_sequence_for(ffb_model::enums::Rules::Bb2020);
        let akr = seq.iter().position(|st| st.step_id == StepId::ApplyKickoffResult).unwrap();
        let modes: Vec<ApothecaryMode> = seq[akr + 1..].iter()
            .take_while(|st| st.step_id == StepId::Apothecary)
            .filter_map(|st| st.params.iter().find_map(|p| match p {
                StepParameter::ApothecaryMode(m) => Some(*m),
                _ => None,
            }))
            .collect();
        assert_eq!(modes, vec![ApothecaryMode::Home, ApothecaryMode::Away]);
    }
    /// Java's `generator/mixed/Kickoff.pushSequence` threads GOTO_LABEL_ON_END/ON_BLITZ onto
    /// APPLY_KICKOFF_RESULT and labels BLITZ_TURN / KICKOFF_ANIMATION / END_KICKOFF. BB2020's
    /// kickoff table maps roll 10 to BLITZ, whose handler GOTOs the blitz label, so a flattened
    /// BB2020 kickoff sequence without those labels drains the entire step stack and ends the game
    /// mid-drive — seed 23 at the opening kickoff, seed 38 at the half-2 one. Both entry points
    /// must therefore carry them, and no other edition may be affected.
    #[test]
    fn bb2020_kickoff_sequences_carry_the_blitz_labels() {
        use ffb_model::enums::Rules;
        use crate::step::generator::sequence::labels;

        for seq in [
            start_game_sequence_for(Rules::Bb2020),
            h2_kickoff_sequence_for(Rules::Bb2020),
        ] {
            let akr = seq.iter().find(|st| st.step_id == StepId::ApplyKickoffResult)
                .expect("sequence contains ApplyKickoffResult");
            assert!(akr.params.iter().any(|p|
                matches!(p, StepParameter::GotoLabelOnBlitz(l) if l == labels::BLITZ_TURN)),
                "ApplyKickoffResult must carry GotoLabelOnBlitz");
            assert!(akr.params.iter().any(|p|
                matches!(p, StepParameter::GotoLabelOnEnd(l) if l == labels::END_KICKOFF)),
                "ApplyKickoffResult must carry GotoLabelOnEnd");
            // Every goto target the step can name must exist as a label in the same sequence.
            for want in [labels::BLITZ_TURN, labels::KICKOFF_ANIMATION, labels::END_KICKOFF] {
                assert!(seq.iter().any(|st| st.label.as_deref() == Some(want)),
                    "missing labelled target {want}");
            }
            // The blitz turn must be skipped on the normal path (Java: `sequence.jump(...)`).
            let jump = seq.iter().position(|st| st.step_id == StepId::GotoLabel)
                .expect("sequence jumps past BLITZ_TURN");
            let blitz = seq.iter().position(|st| st.label.as_deref() == Some(labels::BLITZ_TURN))
                .expect("sequence has a labelled BlitzTurn");
            assert!(jump < blitz, "the jump must precede the labelled BLITZ_TURN step");
        }
    }

    /// BB2016 keeps the lighter flattened sequences: it reroutes through StepSpectators' full
    /// generator.
    #[test]
    fn bb2016_kickoff_sequences_are_unchanged() {
        use ffb_model::enums::Rules;
        for seq in [start_game_sequence_for(Rules::Bb2016), h2_kickoff_sequence_for(Rules::Bb2016)] {
            assert!(!seq.iter().any(|st| st.step_id == StepId::BlitzTurn), "Bb2016 must not gain a BlitzTurn step");
            let akr = seq.iter().find(|st| st.step_id == StepId::ApplyKickoffResult).unwrap();
            assert!(akr.params.is_empty(), "Bb2016 ApplyKickoffResult must stay bare");
        }
    }

    /// Java `generator/bb2025/Kickoff.java:44-57`, after the scatter: KICKOFF_RETURN,
    /// KICKOFF_RESULT_ROLL, APPLY_KICKOFF_RESULT(END_KICKOFF, BLITZ_TURN), jump(KICKOFF_ANIMATION),
    /// BLITZ_TURN [BLITZ_TURN], KICKOFF_ANIMATION [KICKOFF_ANIMATION], CATCH_SCATTER_THROW_IN,
    /// TOUCHBACK, CATCH_SCATTER_THROW_IN, END_KICKOFF [END_KICKOFF] -- no APOTHECARY steps. Both
    /// flattened entry points follow it (FINISH_BACKLOG R2.3's step-stack digest found them apart).
    #[test]
    fn kickoff_sequences_follow_java_bb2025_kickoff() {
        use ffb_model::enums::Rules;
        use crate::step::generator::sequence::labels;
        for seq in [opening_kickoff_sequence_for(Rules::Bb2025), h2_kickoff_sequence_for(Rules::Bb2025)] {
            let from = seq.iter().position(|s| s.step_id == StepId::KickoffReturn).unwrap();
            let tail: Vec<(StepId, Option<&str>)> = seq[from..].iter()
                .map(|s| (s.step_id, s.label.as_deref())).collect();
            assert_eq!(tail, vec![
                (StepId::KickoffReturn, None), (StepId::KickoffResultRoll, None), (StepId::ApplyKickoffResult, None),
                (StepId::GotoLabel, None), (StepId::BlitzTurn, Some(labels::BLITZ_TURN)),
                (StepId::KickoffAnimation, Some(labels::KICKOFF_ANIMATION)), (StepId::CatchScatterThrowIn, None),
                (StepId::Touchback, None), (StepId::CatchScatterThrowIn, None),
                (StepId::EndKickoff, Some(labels::END_KICKOFF)),
            ]);
            let akr = seq.iter().find(|s| s.step_id == StepId::ApplyKickoffResult).unwrap();
            assert!(akr.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnBlitz(l) if l == labels::BLITZ_TURN)));
            assert!(akr.params.iter().any(|p| matches!(p, StepParameter::GotoLabelOnEnd(l) if l == labels::END_KICKOFF)));
        }
    }

    use super::*;

    #[test]
    fn start_game_sequence_starts_with_init_start_game() {
        let seq = start_game_sequence();
        assert_eq!(seq[0].step_id, StepId::InitStartGame);
    }

    #[test]
    fn bb2016_end_game_runs_fan_factor_not_dedicated_fans() {
        // Java generator/bb2016/EndGame.java: INIT_END_GAME, PENALTY_SHOOTOUT, MVP, WINNINGS,
        // FAN_FACTOR, PLAYER_LOSS, END_GAME. bb2020+ (generator/mixed) swap FAN_FACTOR for
        // DEDICATED_FANS. The edition-blind sequence gave bb2016 the bb2020+ step, so Rust never
        // rolled the post-match fan factor Java reported in 5,765 games (oracle check 2026-09-17).
        use ffb_model::enums::Rules;
        let ids = |rules| end_game_sequence_for(rules, false).iter().map(|s| s.step_id).collect::<Vec<_>>();
        assert_eq!(ids(Rules::Bb2016), vec![
            StepId::InitEndGame, StepId::PenaltyShootout, StepId::Mvp, StepId::Winnings,
            StepId::FanFactor, StepId::PlayerLoss, StepId::EndGame,
        ]);
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            assert!(ids(rules).contains(&StepId::DedicatedFans), "{rules:?}");
            assert!(!ids(rules).contains(&StepId::FanFactor), "{rules:?}");
        }
    }

    /// Java `generator/bb2020/EndGame.java:25-33`: ASSIGN_TOUCHDOWNS comes right after
    /// INIT_END_GAME (a concession's touchdowns), in bb2020 only (bb2016 / bb2025 EndGame have
    /// none). The edition-blind list left it out.
    #[test]
    fn bb2020_end_game_assigns_the_conceded_touchdowns() {
        use ffb_model::enums::Rules;
        let ids = |rules| end_game_sequence_for(rules, false).iter().map(|s| s.step_id).collect::<Vec<_>>();
        assert_eq!(ids(Rules::Bb2020), vec![
            StepId::InitEndGame, StepId::AssignTouchdowns, StepId::PenaltyShootout, StepId::Mvp,
            StepId::Winnings, StepId::DedicatedFans, StepId::PlayerLoss, StepId::EndGame,
        ]);
        assert!(!ids(Rules::Bb2025).contains(&StepId::AssignTouchdowns));
        assert!(!ids(Rules::Bb2016).contains(&StepId::AssignTouchdowns));
    }

    #[test]
    fn end_turn_sequence_ends_with_end_turn() {
        let seq = end_turn_sequence(false);
        assert_eq!(seq.last().unwrap().step_id, StepId::EndTurn);
    }

    #[test]
    fn bb2016_pregame_rolls_weather_before_spectators() {
        // Java bb2016/StartGame: WEATHER then SPECTATORS (reverse of bb2020+/mixed).
        use ffb_model::enums::Rules;
        let seq = start_game_sequence_for(Rules::Bb2016);
        let w = seq.iter().position(|s| s.step_id == StepId::Weather).unwrap();
        let s = seq.iter().position(|s| s.step_id == StepId::Spectators).unwrap();
        assert!(w < s, "bb2016 must run Weather before Spectators, got w={w} s={s}");
    }

    #[test]
    fn bb2025_pregame_rolls_spectators_before_weather() {
        use ffb_model::enums::Rules;
        let seq = start_game_sequence_for(Rules::Bb2025);
        let w = seq.iter().position(|s| s.step_id == StepId::Weather).unwrap();
        let s = seq.iter().position(|s| s.step_id == StepId::Spectators).unwrap();
        assert!(s < w, "bb2025 must run Spectators before Weather");
    }

    #[test]
    fn end_turn_sequence_check_forgo_param_propagates() {
        let seq = end_turn_sequence(true);
        assert!(matches!(seq[0].params[0], StepParameter::CheckForgo(true)));
    }

    #[test]
    fn inducement_sequence_carries_phase_param() {
        let seq = inducement_sequence(InducementPhase::AfterKickoffToOpponent, true);
        assert!(matches!(seq[0].params[0], StepParameter::InducementPhase(InducementPhase::AfterKickoffToOpponent)));
    }

    #[test]
    fn select_sequence_ends_in_end_selecting_and_carries_the_label() {
        // Java `generator/bb2025/Select`: the END_SELECTING label sits on RESET_FUMBLEROOSKIE, the
        // step BEFORE END_SELECTING -- the stub put it on END_SELECTING itself, and this test used
        // to pin that.
        let seq = select_sequence();
        assert_eq!(seq.last().unwrap().step_id, StepId::EndSelecting);
        assert!(seq.iter().any(|s| s.label.as_deref() == Some("END_SELECTING")));
        assert!(seq.iter().all(|s| s.step_id != StepId::NoOp));
    }
}
