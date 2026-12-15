use std::collections::HashSet;
use std::process::Command;
use ffb_engine::agent::{RandomAgent, Agent};
use ffb_engine::step::GameState;
use ffb_engine::legal_actions::TeamSide;
use ffb_model::events::GameEvent;
use ffb_model::data::loader::position_json_to_roster_position;
use ffb_model::data::roster_json::PositionJson;
use ffb_model::data::{bb2016_rosters, bb2020_rosters, bb2025_rosters};
use ffb_model::enums::{PlayerGender, PlayerType, Rules};
use ffb_model::enums::SkillId;
use ffb_model::enums::SkillCategory;
use ffb_model::model::player::Player;
use ffb_model::model::roster_position::RosterPosition;
use ffb_model::model::team::Team;
use ffb_model::prompts::AgentPrompt;
use ffb_model::option::game_option_id::{INDUCEMENTS, MAX_PLAYERS_ON_FIELD, MIN_PLAYERS_ON_LOS, MAX_PLAYERS_IN_WIDE_ZONE, MB_STACKS_AGAINST_CHAINSAW, CLAW_DOES_NOT_STACK, ENABLE_STALLING_CHECK, ALLOW_BALL_AND_CHAIN_RE_ROLL,
    WIZARD_AVAILABLE, INDUCEMENT_IGORS_MAX, INDUCEMENT_APOS_MAX, INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG,
    INDUCEMENT_PRAYERS_MAX, INDUCEMENT_PRAYERS_COST, ALLOW_STAFF_ON_BOTH_TEAMS, INDUCEMENT_BRIBES_REDUCED_MAX,
    INDUCEMENT_CHEFS_REDUCED_MAX, FORCE_TREASURY_TO_PETTY_CASH, PETTY_CASH_AFFECTS_TV, MVP_NOMINATIONS};
use crate::log_format::{GameLog, LogLine, java_log_path_for, rust_log_path_for, rust_events_path_for, rust_reports_path_for};
use crate::state_hash::state_hash;
use ffb_model::util::state_hash::state_string;

/// Baseline setup-validity options every headless full-game run needs: `Game::new` leaves every
/// option unset (0/false), but `SetupMechanic::check_setup` treats `MAX_PLAYERS_ON_FIELD`/
/// `MIN_PLAYERS_ON_LOS`/`MAX_PLAYERS_IN_WIDE_ZONE` literally — left at their 0 default, it
/// rejects a legitimate 11-player formation as "too many players on the field" (`11 > 0`),
/// stalling the game at the very first kickoff. Values match Java's real
/// `GameOptionFactory` defaults (11 / 3 / 2) exactly.
pub const BASELINE_SETUP_OPTIONS: &[(&str, &str)] = &[
    (MAX_PLAYERS_ON_FIELD, "11"),
    (MIN_PLAYERS_ON_LOS, "3"),
    (MAX_PLAYERS_IN_WIDE_ZONE, "2"),
    // Java's parity game runs with mbStacksAgainstChainsaw enabled (confirmed via JAVA_AVBROKE:
    // a knocked-down Chainsaw wielder's own chainsaw AND the opponent's Mighty Blow both apply to
    // its fall armour). The factory default is false in both engines, so Rust must set it to match
    // Java — otherwise a fallen Looney's armour holds (chainsaw-only +3) where Java breaks it
    // (chainsaw +3 + Mighty Blow +2), diverging the dice (goblin seed 99).
    (MB_STACKS_AGAINST_CHAINSAW, "true"),
    // Java UtilServerStartGame.addDefaultGameOptions (STANDALONE = the parity harness):
    // `ballAndChainRr.setValue(true); game.getOptions().addOption(ballAndChainRr)` — the
    // mixed StepMoveBallAndChain offers a TEAM re-roll of the scatter direction only when
    // this is enabled; Java re-rolled a Fanatic's direction (JBCMOVE same from/orig, fresh
    // roll, r3→r2) while Rust never offered (goblin bb2020 seed 6 i=103).
    (ALLOW_BALL_AND_CHAIN_RE_ROLL, "true"),
    // Same shape, opposite direction. Java's `UtilServerStartGame:247-249` explicitly sets
    // clawDoesNotStack=false, but Rust never applies its equivalent defaults: the list in
    // `util_server_start_game.rs` exists and `add_default_game_options` is DEAD CODE, called from
    // nowhere in any crate. An unset option falls back to the FACTORY default, and this one's
    // factory default is TRUE, so Rust silently ran with Claws-does-not-stack while Java did not.
    //
    // Effect: with Claws AND Mighty Blow on the attacker, Java stacks them (JAVA_AVBROKE
    // `mods=Claws,Mighty Blow modTotal=1 reduced=8 broken=true` on a roll of 7), while Rust
    // discarded the stack and kept Claws alone (`mods=[Claws] modTotal=0 broken=false`), leaving
    // the defender Prone instead of KO'd — necromantic bb2020 seed 65, where a Knuckle Dusters
    // prayer grants the Claws Werewolf a temporary Mighty Blow (+1).
    (CLAW_DOES_NOT_STACK, "false"),
    // Third of the same shape. `UtilServerStartGame:301-303` builds an ENABLE_STALLING_CHECK option
    // set to FALSE and then does NOT add it -- the `addOption` line is commented out -- so Java
    // falls back to `GameOptionFactory`'s default, which is TRUE. Rust treats an unset option as
    // disabled, so its BB2025 stalling rule never ran at all.
    //
    // Effect: Java rolls a d6 in `StallingExtension.handleStaller` for a lone ball-carrier with an
    // open path to the endzone, and Rust rolls nothing (bb2025 seed 26 step 25, uniform sampling:
    // identical boards, rng_calls 46 against 45). Every die after it is then read one position
    // early. The whole rule -- `StepForgoneStalling`, `StallingExtension`, `ReportStallerDetected`
    // -- is implemented and faithful on the Rust side; it was simply switched off.
    (ENABLE_STALLING_CHECK, "true"),
    // The PREGAME half of `UtilServerStartGame.addDefaultGameOptions` (STANDALONE), which only
    // matters now that parity games run the real petty-cash / inducement phase (BACKLOG §I.9).
    // Each is an `addOption` line that is NOT commented out in Java. Two differ from the factory
    // default and decide behaviour: underdog Prayers OFF (else the Prayers step would shuffle
    // prayers Java never draws) and treasury NOT forced into petty cash. The rest are copied
    // verbatim so both engines carry the same option set.
    (WIZARD_AVAILABLE, "true"),
    (INDUCEMENT_IGORS_MAX, "9"),
    (INDUCEMENT_APOS_MAX, "9"),
    (INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG, "false"),
    (INDUCEMENT_PRAYERS_MAX, "3"),
    (INDUCEMENT_PRAYERS_COST, "30000"),
    (ALLOW_STAFF_ON_BOTH_TEAMS, "true"),
    (INDUCEMENT_BRIBES_REDUCED_MAX, "5"),
    (INDUCEMENT_CHEFS_REDUCED_MAX, "5"),
    (FORCE_TREASURY_TO_PETTY_CASH, "false"),
    (PETTY_CASH_AFFECTS_TV, "true"),
    // Fourth of the same shape, found by the REPORT diff — see BACKLOG §H.51; ENABLED in §J now
    // that StepMvp raises the MVP PlayerChoice prompt and RandomAgent answers it with the first
    // eligible player, exactly as ParityRunner does.
    // `UtilServerStartGame:224-226` sets `MVP_NOMINATIONS = 6` for the headless game; Rust's unset
    // option reads 0, so `StepMvp` takes Java's `else` branch and ROLLS a random MVP per team (two
    // `randomPlayerId` dice Java never throws) where Java nominates through a player-choice dialog
    // that `ParityRunner` answers with the first eligible player. Invisible to the state hash (it
    // is the last step of the game and MVP only moves SPP), and the two engines award the MVP to
    // different players in every game.
    //
    // Setting it here is NOT enough on its own: Rust's `StepMvp` dialog branch returns
    // `StepOutcome::cont()` with NO prompt, so the game would end three reports early
    // (mostValuablePlayers, winnings, dedicatedFans). Verified by running it: parity stays 10/10 on
    // lineman bb2025 / goblin bb2020 / chaos bb2016 and the payload differences drop to ZERO, but
    // the tail of the report stream is lost. The complete fix is the option PLUS a player-choice
    // prompt from `StepMvp` answered with the first eligible player, mirroring ParityRunner.
    (MVP_NOMINATIONS, "6"),
];

/// Invoke the Java parity runner as a subprocess.
///
/// Uses `java -cp <classpath> com.fumbbl.ffb.ai.parity.ParityRunner`
/// Env vars:
///   PARITY_CP  — Java classpath (default: scans for ffb-ai fat jar)
///   FFB_SERVER_DIR — path to the ffb-server directory
/// Writes `parity/seed_{seed}_java.jsonl`.
/// `home_team_id` / `away_team_id` are Java server team IDs (e.g. "teamHumanKalimar").
/// `home_race` / `away_race` are the Rust race names used for the output directory.
pub fn run_java_headless(seed: u64, home_team_id: &str, away_team_id: &str, home_race: &str, away_race: &str, tier: u8, edition: &str) {
    let output_path = java_log_path_for(seed, edition, home_race, away_race);
    let dir = std::path::Path::new(&output_path).parent().unwrap_or(std::path::Path::new("parity"));
    std::fs::create_dir_all(dir).ok();

    let cp = std::env::var("PARITY_CP").unwrap_or_else(|_| {
        // IN-REPO ONLY. These used to lead with an absolute path into a SEPARATE checkout
        // (niels/ffb), so the harness ran a jar that lived outside version control while
        // `ffb-java/` quietly went stale -- by 2026-09-16 the in-repo copy was missing
        // ReportSink, the --reports flag and SetupPlacement entirely, and nobody noticed
        // because the external path always won the search. The Java tree is now synced into
        // `ffb-java/` and that is the only tree we build or run.
        let candidates = [
            "../ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
            "ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
            "ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
        ];
        for c in &candidates {
            if std::path::Path::new(c).exists() {
                return c.to_string();
            }
        }
        "ffb-ai-jar-with-dependencies.jar".to_string()
    });

    let server_dir = std::env::var("FFB_SERVER_DIR").unwrap_or_else(|_| {
        // IN-REPO ONLY -- see the jar candidates above.
        let candidates = [
            "../ffb-java/ffb/ffb-server",
            "ffb-java/ffb/ffb-server",
            "ffb-server",
        ];
        for c in &candidates {
            if std::path::Path::new(c).exists() {
                return c.to_string();
            }
        }
        "ffb-server".to_string()
    });

    let mut args: Vec<String> = vec!["-cp".into(), cp.clone()];
    if let Some(opt) = jvm_core_opt() { args.push(opt); }
    // `java.util.Collections`' one-arg `shuffle(List)` uses a private shared `Random` seeded from
    // system entropy — non-deterministic within Java itself, and reachable in bb2020 via
    // `StepApplyKickoffResult.handleCheeringFans` (which picks a Prayer to Nuffle). ParityRunner
    // seeds that field by reflection so the engine becomes reproducible; JDK 17 needs the module
    // opened for it. Rust reproduces the identical permutation via
    // `ffb_model::util::java_random::collections_shuffle`.
    args.push("--add-opens".into());
    args.push("java.base/java.util=ALL-UNNAMED".into());

    // Mirror the Rust-side trace env vars onto the Java process.
    if std::env::var_os("FFB_DICE_TRACE").is_some() {
        args.push("-Dffb.diceTrace=true".into());
    }
    if std::env::var_os("FFB_TRACE").is_some() {
        args.push("-Dffb.parityDebug=true".into());
        if std::env::var_os("FFB_DICE_DEEP").is_some() { args.push("-Dffb.parityDebugDeep=true".into()); }
    }
    args.extend([
        "com.fumbbl.ffb.ai.parity.ParityRunner".into(),
        server_dir.clone(),
        home_team_id.into(),
        away_team_id.into(),
        seed.to_string(),
        output_path.clone(),
    ]);
    // Tier 2 invocations stay byte-identical to the historical CLI so older jars work.
    if tier >= 3 {
        args.push("--tier".into());
        args.push(tier.to_string());
    }
    if let Some(rs) = java_ruleset_arg(edition) {
        args.push("--ruleset".into());
        args.push(rs.into());
    }
    let status = Command::new("java").args(&args).status();

    match status {
        Ok(s) if s.success() => {}
        Ok(s) => log::warn!("Java parity runner exited with status {s} for seed {seed}"),
        Err(e) => log::warn!("Could not launch Java parity runner for seed {seed}: {e}"),
    }
}

/// Java ruleset override for non-default editions. The Java side hardcodes RULESVERSION=BB2025
/// (UtilServerStartGame.addDefaultGameOptions), so bb2025 passes nothing (older jars keep
/// working) and other editions send `--ruleset <RULES>` for ParityRunner/HeadlessGameSetup.
fn java_ruleset_arg(edition: &str) -> Option<&'static str> {
    match edition {
        "bb2016" => Some("BB2016"),
        "bb2020" => Some("BB2020"),
        _ => None,
    }
}

/// When many JVMs run concurrently (parallel matrix), each one otherwise sizes its parallel-GC
/// and JIT-compiler thread pools to ALL visible cores, so N JVMs spawn ~N×cores threads and
/// thrash. `PARITY_JVM_CORES=k` passes `-XX:ActiveProcessorCount=k` so each JVM only sees k cores.
/// Unset (solo runs) → no flag, JVM uses all cores at full speed.
fn jvm_core_opt() -> Option<String> {
    let n = std::env::var("PARITY_JVM_CORES").ok()?;
    let n = n.trim();
    n.parse::<u32>().ok().filter(|&k| k >= 1).map(|k| format!("-XX:ActiveProcessorCount={k}"))
}

/// Resolve the Java classpath (fat jar) — env `PARITY_CP` or the first existing candidate.
fn resolve_parity_cp() -> String {
    std::env::var("PARITY_CP").unwrap_or_else(|_| {
        // IN-REPO ONLY. These used to lead with an absolute path into a SEPARATE checkout
        // (niels/ffb), so the harness ran a jar that lived outside version control while
        // `ffb-java/` quietly went stale -- by 2026-09-16 the in-repo copy was missing
        // ReportSink, the --reports flag and SetupPlacement entirely, and nobody noticed
        // because the external path always won the search. The Java tree is now synced into
        // `ffb-java/` and that is the only tree we build or run.
        let candidates = [
            "../ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
            "ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
            "ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
        ];
        for c in &candidates {
            if std::path::Path::new(c).exists() { return c.to_string(); }
        }
        "ffb-ai-jar-with-dependencies.jar".to_string()
    })
}

/// Resolve the ffb-server directory — env `FFB_SERVER_DIR` or the first existing candidate.
fn resolve_server_dir() -> String {
    std::env::var("FFB_SERVER_DIR").unwrap_or_else(|_| {
        // IN-REPO ONLY -- see the jar candidates above.
        let candidates = [
            "../ffb-java/ffb/ffb-server",
            "ffb-java/ffb/ffb-server",
            "ffb-server",
        ];
        for c in &candidates {
            if std::path::Path::new(c).exists() { return c.to_string(); }
        }
        "ffb-server".to_string()
    })
}

/// BATCH variant of [`run_java_headless`]: run the whole seed range `[seed_start, seed_end]` in a
/// SINGLE JVM invocation via ParityRunner's `--seed-end` batch mode, writing one JSONL per seed to
/// the same paths [`java_log_path_for`] produces. This amortizes JVM start-up, fat-jar
/// class-loading and server construction across every seed (they were paid per-seed before).
pub fn run_java_headless_range(
    seed_start: u64, seed_end: u64,
    home_team_id: &str, away_team_id: &str, home_race: &str, away_race: &str, tier: u8,
    edition: &str, agent_spec: AgentSpec,
) {
    let dir = crate::log_format::matchup_dir(edition, home_race, away_race);
    std::fs::create_dir_all(&dir).ok();
    // Path template: ParityRunner substitutes {seed} per seed → matches java_log_path_for exactly.
    let output_template = format!("{dir}/seed_{{seed}}_java.jsonl");

    let cp = resolve_parity_cp();
    let server_dir = resolve_server_dir();

    let mut args: Vec<String> = vec!["-cp".into(), cp];
    if let Some(opt) = jvm_core_opt() { args.push(opt); }
    // `java.util.Collections`' one-arg `shuffle(List)` uses a private shared `Random` seeded from
    // system entropy — non-deterministic within Java itself, and reachable in bb2020 via
    // `StepApplyKickoffResult.handleCheeringFans` (which picks a Prayer to Nuffle). ParityRunner
    // seeds that field by reflection so the engine becomes reproducible; JDK 17 needs the module
    // opened for it. Rust reproduces the identical permutation via
    // `ffb_model::util::java_random::collections_shuffle`.
    args.push("--add-opens".into());
    args.push("java.base/java.util=ALL-UNNAMED".into());

    if std::env::var_os("FFB_DICE_TRACE").is_some() { args.push("-Dffb.diceTrace=true".into()); }
    if std::env::var_os("FFB_TRACE").is_some() { args.push("-Dffb.parityDebug=true".into()); }
    if std::env::var_os("FFB_DICE_DEEP").is_some() { args.push("-Dffb.parityDebugDeep=true".into()); }
    args.extend([
        "com.fumbbl.ffb.ai.parity.ParityRunner".into(),
        server_dir,
        home_team_id.into(),
        away_team_id.into(),
        seed_start.to_string(),
        output_template,
    ]);
    // Batch always implies the tier-3 CLI shape (matrix runs are tier 3).
    args.push("--tier".into());
    args.push(tier.to_string());
    args.push("--seed-end".into());
    args.push(seed_end.to_string());
    // Java's report stream, captured from `sendModelSync` — the twin of `rust_reports_path_for`.
    args.push("--reports".into());
    args.push(format!("{dir}/seed_{{seed}}_java_reports.jsonl"));
    if let Some(rs) = java_ruleset_arg(edition) {
        args.push("--ruleset".into());
        args.push(rs.into());
    }
    // The heuristic ladder: BOTH engines must be given the same scale and the same class mask, or
    // they disagree about which side answers a prompt -- a divergence produced by the harness
    // rather than by either engine. See AGENT_CONTRACT_HEURISTIC.md.
    if let AgentSpec::Random { multimove } = agent_spec {
        if multimove > 1 {
            args.push("--multimove".into());
            args.push(multimove.to_string());
        }
    }
    if let AgentSpec::Heuristic { temp_scale, classes, .. } = agent_spec {
        args.push("--agent".into());
        args.push("heuristic".into());
        args.push("--heur-scale".into());
        args.push(temp_scale.to_string());
        args.push("--heur-classes".into());
        args.push(classes.to_spec());
    }

    // FINISH_BACKLOG S1: a suite worker's persistent JVM (`FFB_JAVA_SERVER=<port>`, ParityServe)
    // plays the batch without a JVM start. Not with a trace flag: those are JVM options.
    let traced = ["FFB_DICE_TRACE", "FFB_TRACE", "FFB_DICE_DEEP"].iter().any(|v| std::env::var_os(v).is_some());
    let class_at = args.iter().position(|a| a == "com.fumbbl.ffb.ai.parity.ParityRunner").unwrap();
    // FFB_JAVA_SERVER names a running server; FFB_JAVA_SERVE_DIR (one folder per suite worker)
    // starts one on the first cell and reuses it for the rest.
    let port = if traced { None } else {
        std::env::var("FFB_JAVA_SERVER").ok().or_else(|| std::env::var("FFB_JAVA_SERVE_DIR").ok()
            .and_then(|dir| match ensure_java_server(&dir, &args[..class_at]) {
                Ok(p) => Some(p),
                Err(e) => { log::warn!("Java parity server in {dir}: {e}; starting a JVM"); None }
            }))
    };
    if let Some(port) = port {
        match run_on_java_server(&port, &args[class_at + 1..]) {
            Ok(0) => return,
            Ok(rc) => {
                log::warn!("Java parity server (batch {seed_start}-{seed_end}) answered rc {rc}");
                return;
            }
            Err(e) => log::warn!("Java parity server on port {port} unreachable ({e}); starting a JVM"),
        }
    }

    match Command::new("java").args(&args).status() {
        Ok(s) if s.success() => {}
        Ok(s) => log::warn!("Java parity runner (batch {seed_start}-{seed_end}) exited with status {s}"),
        Err(e) => log::warn!("Could not launch Java parity runner (batch {seed_start}-{seed_end}): {e}"),
    }
}

/// FINISH_BACKLOG S1: the port of the persistent JVM that serves this suite worker's folder `dir`,
/// starting one when none answers. The server runs with exactly the JVM options a one-shot cell
/// would use (`jvm_args`: classpath, core count, `--add-opens`); a folder whose server was started
/// with other options gets a new one (the old one exits after 10 idle minutes, as every server
/// does, so a finished suite leaves no JVM behind). The server inherits this process's CPU
/// affinity (the 70 % pinning) and is detached so it outlives the cell that started it.
pub fn ensure_java_server(dir: &str, jvm_args: &[String]) -> Result<String, String> {
    let d = std::path::Path::new(dir);
    std::fs::create_dir_all(d).map_err(|e| format!("create {dir}: {e}"))?;
    let port_file = d.join("port");
    let args_file = d.join("jvm_args");
    let wanted = jvm_args.join("\u{1f}");
    let alive = |p: &str| std::net::TcpStream::connect_timeout(
        &format!("127.0.0.1:{}", p.trim()).parse().map_err(|_| ())?, std::time::Duration::from_millis(500)).map_err(|_| ());
    if let (Ok(port), Ok(old)) = (std::fs::read_to_string(&port_file), std::fs::read_to_string(&args_file)) {
        if old == wanted && alive(&port).is_ok() {
            return Ok(port.trim().to_string());
        }
    }
    let _ = std::fs::remove_file(&port_file);
    std::fs::write(&args_file, &wanted).map_err(|e| e.to_string())?;
    let out = std::fs::File::create(d.join("serve.out")).map_err(|e| e.to_string())?;
    let err = std::fs::File::create(d.join("serve.err")).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("java");
    cmd.args(jvm_args)
        .arg("com.fumbbl.ffb.ai.parity.ParityRunner")
        .args(["--serve-port", "0", "--port-file"]).arg(&port_file)
        .args(["--idle-exit-ms", "600000"])
        .stdin(std::process::Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    // S1f: CreateProcess hands the child every INHERITABLE handle of this process, including this
    // cell's own stdout / stderr (a pipe when a driver captures the output). The server outlives
    // the cell, so a pipe it holds never reaches end-of-file and the driver waits forever. Clear
    // the inherit flag on our std handles for the spawn and restore it after (a fallback
    // one-shot JVM inherits them on purpose).
    let saved = no_inherit_std_handles();
    let spawned = cmd.spawn();
    restore_std_handles(saved);
    spawned.map_err(|e| format!("spawn java: {e}"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while std::time::Instant::now() < deadline {
        if let Ok(port) = std::fs::read_to_string(&port_file) {
            if alive(&port).is_ok() {
                return Ok(port.trim().to_string());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("no server port in {} after 60 s (see serve.err there)", port_file.display()))
}

#[cfg(windows)]
#[allow(non_snake_case)]
mod win_handles {
    pub type Handle = *mut core::ffi::c_void;
    extern "system" {
        pub fn GetStdHandle(n: u32) -> Handle;
        pub fn GetHandleInformation(h: Handle, flags: *mut u32) -> i32;
        pub fn SetHandleInformation(h: Handle, mask: u32, flags: u32) -> i32;
    }
    /// STD_INPUT_HANDLE / STD_OUTPUT_HANDLE / STD_ERROR_HANDLE ((DWORD)-10 / -11 / -12).
    pub const STD: [u32; 3] = [-10i32 as u32, -11i32 as u32, -12i32 as u32];
    pub const HANDLE_FLAG_INHERIT: u32 = 1;
}

/// S1f: clears HANDLE_FLAG_INHERIT on this process's std handles; returns what to restore.
fn no_inherit_std_handles() -> Vec<(usize, u32)> {
    #[cfg(windows)]
    unsafe {
        use win_handles::*;
        let mut saved = Vec::new();
        for n in STD {
            let h = GetStdHandle(n);
            let mut flags = 0u32;
            if !h.is_null() && h as isize != -1 && GetHandleInformation(h, &mut flags) != 0 {
                saved.push((h as usize, flags & HANDLE_FLAG_INHERIT));
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
        saved
    }
    #[cfg(not(windows))]
    Vec::new()
}

fn restore_std_handles(saved: Vec<(usize, u32)>) {
    #[cfg(windows)]
    unsafe {
        for (h, flag) in saved {
            win_handles::SetHandleInformation(h as win_handles::Handle, win_handles::HANDLE_FLAG_INHERIT, flag);
        }
    }
    #[cfg(not(windows))]
    let _ = saved;
}

/// FINISH_BACKLOG S1: sends one batch to the worker's persistent JVM (ParityServe.java) and relays
/// its output as a fresh JVM's would appear: `O` lines to stdout, `E` lines to stderr. The request
/// carries this process's `FFB_*` variables, which the batch reads in place of the JVM's own.
/// Returns the batch's rc (0 = returned normally).
pub fn run_on_java_server(port: &str, runner_args: &[String]) -> Result<i32, String> {
    use std::io::{BufRead, Write};
    let addr = format!("127.0.0.1:{}", port.trim());
    let stream = std::net::TcpStream::connect(&addr).map_err(|e| format!("connect {addr}: {e}"))?;
    let env: serde_json::Map<String, serde_json::Value> = std::env::vars()
        .filter(|(k, _)| k.starts_with("FFB_"))
        .map(|(k, v)| (k, serde_json::Value::String(v)))
        .collect();
    let request = serde_json::json!({ "args": runner_args, "env": env });
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    writer.write_all(format!("{request}\n").as_bytes()).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    let reader = std::io::BufReader::new(stream);
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Some(rest) = line.strip_prefix("O ") {
            println!("{rest}");
        } else if let Some(rest) = line.strip_prefix("E ") {
            eprintln!("{rest}");
        } else if let Some(rc) = line.strip_prefix("DONE ") {
            return Ok(rc.trim().parse().unwrap_or(1));
        } else if line == "O" || line == "E" {
            if line == "O" { println!() } else { eprintln!() }
        }
    }
    Err("the Java parity server closed the connection without DONE".to_string())
}

// ── Java log reuse ────────────────────────────────────────────────────────────
//
// Roughly 98% of a matrix gate's wall-clock is the JVM: the Rust engine plays a full game in
// milliseconds, Java takes seconds. But an iteration that only edits the Rust engine cannot
// change a single byte of what Java produced, so re-running it re-derives an identical file.
// `--reuse-java` skips the JVM when the logs on disk provably came from the same inputs.
//
// "Provably" is the whole point — a stale Java log silently turns a red into a green, which is
// worse than a slow gate. The fingerprint below covers every input that can change Java's
// output: the jar itself, the Java-side team/roster XMLs (regenerated by
// gen_java_parity_data.py after any data change), the team ids, the tier, the edition, and the
// trace flags (which alter what ParityRunner records). Anything not matching → run the JVM.

/// One recorded Java batch, written next to the logs it produced.
fn java_fingerprint(
    home_team_id: &str, away_team_id: &str, tier: u8, edition: &str, agent_spec: AgentSpec,
) -> serde_json::Value {
    // Which agent drove the Java side. Without this a heuristic-arm log could be served to a
    // random-arm gate (or the reverse) as if it were current -- the exact shape of silent-stale
    // failure that turned a 100/100 gate into 30/100 on 2026-08-27.
    let (agent, agent_scale, agent_classes) = match agent_spec {
        AgentSpec::Random { multimove } => ("random", format!("mm{multimove}"), String::new()),
        AgentSpec::Heuristic { temp_scale, mode, classes } => {
            ("heuristic", format!("{temp_scale}:{mode:?}"), classes.to_spec())
        }
    };
    let cp = resolve_parity_cp();
    let server_dir = resolve_server_dir();
    serde_json::json!({
        "version": 1,
        "jar": file_stamp(std::path::Path::new(&cp)),
        "server_data": dir_stamp(std::path::Path::new(&server_dir)),
        "home_team_id": home_team_id,
        "away_team_id": away_team_id,
        "tier": tier,
        "edition": edition,
        // ParityRunner records extra lines under these, so a log captured with tracing on is
        // not interchangeable with one captured without it.
        "dice_trace": std::env::var_os("FFB_DICE_TRACE").is_some(),
        "trace": std::env::var_os("FFB_TRACE").is_some(),
        "dice_deep": std::env::var_os("FFB_DICE_DEEP").is_some(),
        "agent": agent,
        "agent_scale": agent_scale,
        "agent_classes": agent_classes,
    })
}

/// `len:mtime_nanos` for one file, or `"missing"`. Cheap and change-sensitive; a rebuilt jar
/// always moves at least one of the two.
fn file_stamp(path: &std::path::Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) => {
            let mtime = m.modified().ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos()).unwrap_or(0);
            format!("{}:{}", m.len(), mtime)
        }
        Err(_) => "missing".to_string(),
    }
}

/// Stamp of the Java server's parity DATA — the `teams/` and `rosters/` XMLs that
/// `scripts/gen_java_parity_data.py` writes. A roster edit that is not mirrored into these
/// files is exactly the kind of change that must invalidate a cached Java log.
fn dir_stamp(server_dir: &std::path::Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for sub in ["teams", "rosters"] {
        let dir = server_dir.join(sub);
        let mut entries: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).collect(),
            Err(_) => continue,
        };
        entries.sort();
        for p in entries {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            parts.push(format!("{sub}/{name}={}", file_stamp(&p)));
        }
    }
    format!("{:016x}", ffb_model::util::state_hash::fnv1a64(parts.join("|").as_bytes()))
}

fn manifest_path(edition: &str, home_race: &str, away_race: &str) -> String {
    format!("{}/java_manifest.json", crate::log_format::matchup_dir(edition, home_race, away_race))
}

/// True when every Java log for `[seed_start, seed_end]` is already on disk AND was produced
/// by the same inputs. Refuses (returns false) on any doubt — a missing manifest, a changed
/// jar, a missing or empty seed log, or a batch that covered a narrower seed range.
#[allow(clippy::too_many_arguments)]
pub fn java_logs_reusable(
    seed_start: u64, seed_end: u64,
    home_team_id: &str, away_team_id: &str, home_race: &str, away_race: &str, tier: u8,
    edition: &str, agent_spec: AgentSpec,
) -> Result<(), String> {
    let path = manifest_path(edition, home_race, away_race);
    let raw = std::fs::read_to_string(&path)
        .map_err(|_| format!("no cached Java batch at {path}"))?;
    let recorded: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("unreadable manifest {path}: {e}"))?;
    let want = java_fingerprint(home_team_id, away_team_id, tier, edition, agent_spec);
    for key in ["version", "jar", "server_data", "home_team_id", "away_team_id", "tier",
                "edition", "dice_trace", "trace", "dice_deep",
                "agent", "agent_scale", "agent_classes"] {
        if recorded.get(key) != want.get(key) {
            return Err(format!("cached Java batch differs on `{key}`"));
        }
    }
    for seed in seed_start..=seed_end {
        let log = crate::log_format::java_log_path_for(seed, edition, home_race, away_race);
        match std::fs::metadata(&log) {
            Ok(m) if m.len() > 0 => {}
            _ => return Err(format!("cached Java batch is missing {log}")),
        }
    }
    Ok(())
}

/// Record the fingerprint of the batch just produced, so a later `--reuse-java` can trust it.
pub fn write_java_manifest(
    home_team_id: &str, away_team_id: &str, home_race: &str, away_race: &str, tier: u8,
    edition: &str, agent_spec: AgentSpec,
) {
    let path = manifest_path(edition, home_race, away_race);
    let fp = java_fingerprint(home_team_id, away_team_id, tier, edition, agent_spec);
    if let Ok(s) = serde_json::to_string_pretty(&fp) {
        let _ = std::fs::write(&path, s);
    }
}

#[cfg(test)]
mod reuse_tests {
    use super::*;

    /// A reuse decision must FAIL CLOSED. A cached Java log that is silently trusted when it
    /// should not be turns a red into a green, which is strictly worse than a slow gate, so
    /// anything short of a matching manifest plus every seed log present has to decline.
    #[test]
    fn reuse_declines_without_a_cached_batch() {
        let err = java_logs_reusable(
            1, 5, "teamA", "teamB", "no_such_roster", "no_such_roster", 3,
            "no_such_edition", AgentSpec::Random { multimove: 0 },
        ).unwrap_err();
        assert!(err.contains("no cached Java batch"), "unexpected reason: {err}");
    }

    /// The fingerprint has to move when any input Java reads moves. Team ids are the cheapest
    /// input to check without touching the filesystem.
    #[test]
    fn fingerprint_distinguishes_inputs() {
        let base = java_fingerprint("teamA", "teamB", 3, "bb2025", AgentSpec::Random { multimove: 0 });
        assert_ne!(base, java_fingerprint("teamZ", "teamB", 3, "bb2025", AgentSpec::Random { multimove: 0 }));
        assert_ne!(base, java_fingerprint("teamA", "teamB", 2, "bb2025", AgentSpec::Random { multimove: 0 }));
        assert_ne!(base, java_fingerprint("teamA", "teamB", 3, "bb2020", AgentSpec::Random { multimove: 0 }));
        // The agent arm changes what Java produces, so serving a random-arm log to a heuristic
        // gate (or the reverse) must be refused. Without this, `--reuse-java` would silently
        // compare two different experiments -- the failure mode that turned a 100/100 gate into
        // 30/100 on 2026-08-27.
        let heur = AgentSpec::Heuristic {
            temp_scale: 0.0,
            mode: ffb_engine::agent::Mode::Wide,
            classes: ffb_engine::agent::ClassMask::NONE,
        };
        assert_ne!(base, java_fingerprint("teamA", "teamB", 3, "bb2025", heur));
        let heur_more = AgentSpec::Heuristic {
            temp_scale: 0.0,
            mode: ffb_engine::agent::Mode::Wide,
            classes: ffb_engine::agent::ClassMask::NONE.with(ffb_engine::agent::PromptClass::CoinChoice),
        };
        assert_ne!(
            java_fingerprint("teamA", "teamB", 3, "bb2025", heur),
            java_fingerprint("teamA", "teamB", 3, "bb2025", heur_more),
            "a different class mask must invalidate the cache"
        );
    }
}

/// Run the Rust headless engine and write a JSONL parity log. Returns the log lines plus
/// all GameEvents emitted during the run (for coverage analysis).
///
/// Uses `RandomAgent::new_parity(seed)` — Xoshiro256StarStar seeded with
/// `seed ^ 0xDEAD_BEEF_CAFE_0001`, matching Java's decisionRng exactly.
/// `tier` selects the agent behavior and step-logging granularity:
///   2 — T2 agent (`act_parity_v1`: 1 decisionRng pick then EndTurn), one log step per
///       turn boundary (Phase-1 INIT_SELECTING with no acting player). Matches the
///       historical T2 Java logs.
///   3 — T3 Phase 2 agent (`act`: real activations), one log step per ActivatePlayer,
///       matching Java's per-activation recordStep().
/// Which agent drives the Rust side of a parity run.
///
/// `Random` is the historical parity driver whose RNG consumption is byte-matched against
/// `ParityRunner.java` (`AGENT_CONTRACT.md`). `Heuristic` is the Java-port ladder
/// (`AGENT_CONTRACT_HEURISTIC.md`): it scores only the prompt classes in `classes` and answers
/// everything else through an embedded `RandomAgent::new_parity`, so an empty mask is
/// indistinguishable from `Random` and the gate is green before any Java exists.
#[derive(Clone, Copy, Debug)]
pub enum AgentSpec {
    /// `multimove`: 0/1 = the historical one-square-per-activation behaviour. Greater than 1 is
    /// the spike from `docs/HISTORY.md (formerly PARITY_HEURISTIC_CAMPAIGN.md)` -- submit a planned path of up to N
    /// squares in ONE Move, mirrored by `ParityRunner --multimove N`, to test whether the two
    /// engines consume a multi-square move stack identically before the heuristic agent's scorer
    /// is ported to Java.
    Random { multimove: usize },
    Heuristic { temp_scale: f32, mode: ffb_engine::agent::Mode, classes: ffb_engine::agent::ClassMask },
}

/// The parity run's decision-maker. An enum rather than `Box<dyn Agent>` because tier 2 needs
/// `RandomAgent::pick_t2_activation`, which is not part of the `Agent` trait and has no meaning
/// for the heuristic agent.
enum Driver {
    Random(RandomAgent),
    Heuristic(Box<ffb_engine::agent::HeuristicAgent>),
}

impl Driver {
    fn new(spec: AgentSpec, seed: u64) -> Driver {
        match spec {
            AgentSpec::Random { multimove } => {
                let mut a = RandomAgent::new_parity(seed);
                a.multimove = multimove;
                Driver::Random(a)
            }
            AgentSpec::Heuristic { temp_scale, mode, classes } => Driver::Heuristic(Box::new(
                ffb_engine::agent::HeuristicAgent::with_classes(seed, temp_scale, mode, classes),
            )),
        }
    }

    fn act(&mut self, gs: &GameState) -> ffb_engine::action::Action {
        use ffb_engine::agent::Agent as _;
        // The agents' own look-ahead asks skill questions too; only the ENGINE's count (§M).
        let _quiet = ffb_model::skill_touch::suppress();
        match self {
            Driver::Random(a) => a.act(gs),
            Driver::Heuristic(a) => a.act(gs),
        }
    }

    /// Tier 2 only: consume the single decisionRng draw Java's tier-2 path spends on the player
    /// pick, then end the turn. The heuristic agent has no tier-2 contract, so pairing it with
    /// `--tier 2` is a caller error rather than something to paper over.
    fn pick_t2_activation(&mut self, n: usize) {
        match self {
            Driver::Random(a) => {
                a.pick_t2_activation(n);
            }
            Driver::Heuristic(_) => {
                panic!("--agent heuristic requires --tier 3 or higher; tier 2 has no heuristic contract")
            }
        }
    }

    /// Tier 2's turn-boundary pick: the index drawn (see `RandomAgent::pick_t2_index`).
    fn pick_t2_index(&mut self, n: usize) -> usize {
        match self {
            Driver::Random(a) => a.pick_t2_index(n),
            Driver::Heuristic(_) => {
                panic!("--agent heuristic requires --tier 3 or higher; tier 2 has no heuristic contract")
            }
        }
    }
}

/// §U1.3: the server revision a parity game behaves as, from `FFB_SERVER_REVISION` (set by
/// `--server-revision`, validated there). Unset: the 3.2.0 base, the revision of the in-repo jar,
/// so a parity run compares like with like until an oracle jar for a later revision exists.
pub fn server_revision_from_env() -> ffb_model::model::server_revision::ServerRevision {
    use ffb_model::model::server_revision::ServerRevision;
    std::env::var("FFB_SERVER_REVISION").ok()
        .and_then(|t| ServerRevision::at(&t).ok())
        .unwrap_or_else(ServerRevision::base)
}

/// §U1.8: the `addDefaultGameOptions` lines (STANDALONE, the parity harness) a later upstream
/// added, for a game at `rev`. [`BASELINE_SETUP_OPTIONS`] is the 3.2.0 list.
/// - DIVING_CATCH_CHOICE (c9f8dc6b4, master 08-28; u14head UtilServerStartGame.java:322-324):
///   bombBouncesOnEmptySquares = false (bb2025 StepInitBomb :188-191 explodes the bomb where it
///   lands; goblin bb2025 seed 1293407 i=6, Rust bounced a d8 where Java rolled the blast d6).
/// - BRETONNIAN_PASTRIES (40bd49f83; u14head :325-327): inducementBretonnianPastriesMax = 5.
pub fn revision_setup_options(rev: ffb_model::model::server_revision::ServerRevision) -> Vec<(&'static str, &'static str)> {
    use ffb_model::model::server_revision::sw;
    use ffb_model::option::game_option_id::{BOMB_BOUNCES_ON_EMPTY_SQUARES, INDUCEMENT_BRETONNIAN_PASTRIES_MAX};
    let mut options = Vec::new();
    if rev.is_on(sw::DIVING_CATCH_CHOICE) {
        options.push((BOMB_BOUNCES_ON_EMPTY_SQUARES, "false"));
    }
    if rev.is_on(sw::BRETONNIAN_PASTRIES) {
        options.push((INDUCEMENT_BRETONNIAN_PASTRIES_MAX, "5"));
    }
    options
}

/// R3.5d: the hands `FFB_CARDS=<home cards>;<away cards>` names (each comma-separated, in that
/// order; the part after `;` may be missing). Names resolve by the ruleset's `CardFactory.forName`
/// (case-insensitive, canonical spelling); unknown names and rulesets without cards give nothing.
/// The hands must not share a card: a deck holds one copy of each, and Java's own-team lookup
/// (`findAllowedPlayersForCard`) asks the home set first. ParityRunner's `HeadlessGameSetup.create`
/// reads the same variable.
pub fn fixed_card_hands(rules: ffb_model::enums::Rules) -> (Vec<String>, Vec<String>) {
    let Ok(spec) = std::env::var("FFB_CARDS") else { return (Vec::new(), Vec::new()) };
    let hand = |part: &str| -> Vec<String> {
        part.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|name| ffb_model::factory::card_factory::for_name_in(rules, name).ok().flatten())
            .collect()
    };
    let mut parts = spec.splitn(2, ';');
    let home = hand(parts.next().unwrap_or(""));
    let away = hand(parts.next().unwrap_or(""));
    (home, away)
}

/// R3.6b: `FFB_CONCEDE=<half>:<turn>:<home|away>` -- the turn at whose start that team concedes.
pub fn concede_spec() -> Option<(i32, i32, bool)> {
    let spec = std::env::var("FFB_CONCEDE").ok()?;
    let mut parts = spec.split(':');
    let half = parts.next()?.trim().parse().ok()?;
    let turn = parts.next()?.trim().parse().ok()?;
    let home = match parts.next()?.trim() {
        "home" => true,
        "away" => false,
        _ => return None,
    };
    Some((half, turn, home))
}

/// R3.6a: the `FFB_GAME_OPTIONS=<name>=<value>,...` entries (Java `GameOptionId` names), in order.
/// Java's `HeadlessGameSetup.create` skips names its `GameOptionIdFactory` does not know.
pub fn game_option_overrides() -> Vec<(String, String)> {
    let Ok(spec) = std::env::var("FFB_GAME_OPTIONS") else { return Vec::new() };
    spec.split(',')
        .filter_map(|entry| entry.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

pub fn run_rust_headless(seed: u64, home_roster: &str, away_roster: &str, edition: &str, verbose: bool, tier: u8, agent_spec: AgentSpec) -> (Vec<LogLine>, Vec<GameEvent>, i32, i32) {
    let game_t0 = std::time::Instant::now();
    let rust_path = rust_log_path_for(seed, edition, home_roster, away_roster);
    let dir = std::path::Path::new(&rust_path).parent().unwrap_or(std::path::Path::new("parity"));
    std::fs::create_dir_all(dir).ok();

    let rules = edition_to_rules(edition);
    // §U1.5: data of this game is read (skill names) and written (JSON) as of its revision.
    let _loading_revision = ffb_model::model::server_revision::LoadingRevision::set(server_revision_from_env());
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);

    // Skill-touch telemetry (BACKLOG §M phase 0): count from a clean slate for this game.
    ffb_model::skill_touch::set_enabled(true);
    let _ = ffb_model::skill_touch::take();
    // §Q3.1: `FFB_OVERTIME=1` switches OVERTIME on in BOTH engines (HeadlessGameSetup reads the
    // same variable), so drawn games play half 3. Off by default, as Java's commented-out addOption.
    let overrides = game_option_overrides();
    let mut options: Vec<(&str, &str)> = BASELINE_SETUP_OPTIONS.to_vec();
    options.extend(revision_setup_options(server_revision_from_env()));
    if std::env::var_os("FFB_OVERTIME").is_some() {
        options.push(("overtime", "true"));
    }
    // `FFB_GOLDEN_GOAL=1` (with FFB_OVERTIME): the first half-3 touchdown ends the game (bb2020/bb2025
    // `touchdownEndsGame`; bb2016 always ends on it). Java default false; HeadlessGameSetup mirrors.
    if std::env::var_os("FFB_GOLDEN_GOAL").is_some() {
        options.push(("overtimeGoldenGoal", "true"));
    }
    // §Q2.8: `FFB_INDUCEMENT_CASH=<gold>` sets FREE_INDUCEMENT_CASH in both engines, so even teams of
    // equal CTV get a (parallel) inducement phase -- the parity drafts sit within 50k of each other.
    let inducement_cash = std::env::var("FFB_INDUCEMENT_CASH").ok();
    if let Some(cash) = inducement_cash.as_deref() {
        options.push(("freeInducementCash", cash));
    }
    // R3.6a: `FFB_GAME_OPTIONS=<name>=<value>,...` sets any game option by its Java name in both
    // engines (HeadlessGameSetup.create mirrors it); later entries win, as Java's addOption.
    for (name, value) in &overrides {
        options.push((name.as_str(), value.as_str()));
    }
    // R3.5d: `FFB_CARDS=<home>;<away>` hands the teams those bb2016 cards as available before the
    // start sequence (HeadlessGameSetup.create mirrors it), so card play is gated on fixed hands
    // (JD-003: Java's drawn card cannot be reproduced). Unknown names and editions without cards
    // are skipped in both harnesses.
    let mut engine = GameState::new_full_pregame_prepared(home, away, rules, seed, &options, |game| {
        let (home_hand, away_hand) = fixed_card_hands(game.rules);
        for name in home_hand {
            game.turn_data_home.inducement_set.add_available_card(name.as_str());
        }
        for name in away_hand {
            game.turn_data_away.inducement_set.add_available_card(name.as_str());
        }
        game.server_revision = server_revision_from_env();
    });
    // ONE shared agent for both teams, mirroring ParityRunner's single-object shape.
    // `new_parity` seeds both decision and action RNGs to match Java's decisionRng and actionRng
    // exactly; the heuristic agent seeds its own single stream and embeds a parity RandomAgent for
    // every class outside its mask. The two-agent home/away split used by `run_heuristic_game`
    // exists only for head-to-head A/B and must NOT be used here -- see
    // AGENT_CONTRACT_HEURISTIC.md section 7.
    let mut agent = Driver::new(agent_spec, seed);

    // GameStart hash = the fresh game BEFORE any roll (Java logs it pre-pregame). The engine
    // snapshots it during construction, since `new` runs the pregame to the first prompt.
    let initial_hash = engine.initial_state_hash().to_string();
    let mut lines: Vec<LogLine> = Vec::new();
    let mut all_events: Vec<GameEvent> = Vec::new();
    // U6.1: the step index of each event, the one its reports get from collect_reports.
    let mut all_event_steps: Vec<u64> = Vec::new();
    // The report stream (see `rust_reports_path_for`): every report the engine has added so far,
    // as JSON, tagged with the step index it was produced under. `game.report_list` is append-only
    // for the life of a game (nothing clears it mid-game), so the tail after each `apply` is exactly
    // what that apply produced; the pregame reports (coin toss, weather, ...) are collected here
    // under i=0 before the first agent action.
    let mut report_lines: Vec<String> = Vec::new();
    let mut reports_seen = 0usize;
    let mut collect_reports = |engine: &GameState, i: u64, out: &mut Vec<String>, seen: &mut usize| {
        let reports = engine.game.report_list.get_reports();
        for r in &reports[(*seen).min(reports.len())..] {
            let mut v = r.to_json().unwrap_or_else(|| serde_json::json!({"reportId": r.get_id().get_name()}));
            if let Some(obj) = v.as_object_mut() {
                obj.insert("i".to_string(), serde_json::Value::from(i));
            }
            out.push(v.to_string());
        }
        *seen = reports.len();
    };
    collect_reports(&engine, 0, &mut report_lines, &mut reports_seen);
    // U6.1: the pregame's events under i=0 with its reports (otherwise the first apply returns
    // them under its own index).
    let pregame_events = engine.take_all_events();
    all_event_steps.extend(std::iter::repeat(0).take(pregame_events.len()));
    all_events.extend(pregame_events);
    lines.push(LogLine::GameStart {
        i: 0,
        home: home_roster.to_string(),
        away: away_roster.to_string(),
        seed,
        state_hash: initial_hash,
    });

    let max_iters = 100_000usize;
    let mut step_index = 1u64;
    let mut pending_steps: Vec<PendingStep> = Vec::new();
    // No-progress guard: a healthy loop always advances something (state hash, dice
    // count, or the prompt kind). If none change for many consecutive iterations the
    // engine and agent are stuck re-prompting each other (e.g. a response that
    // silently no-ops against a missing pending) — abort with a diagnostic instead
    // of burning to max_iters.
    let mut stall: (String, u64, Option<std::mem::Discriminant<AgentPrompt>>) =
        (String::new(), 0, None);
    let mut stall_count = 0u32;
    let mut conceded = false;
    // Why the loop ended, written to the game_end line (§Q1.2): only "finished" is a played game.
    let mut end_reason = "max_iterations";
    // True once `reset_current_team` ran for the setup attempt now being answered.
    let mut setup_reset_done = false;
    // Tier 2: the accepted pick was activated and is waiting for its phase-2 deselect, after
    // which the next activation prompt ends the turn (Java's justDeselected latch).
    let mut t2_deselect_pending = false;
    // FFB_RESUME_CHECK: the Game paths already reported as changed by a reload.
    let mut resume_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    // U6.2: the dialog decisions met (legal_set::DecisionLog).
    let mut decision_log = crate::legal_set::DecisionLog::default();
    let lean = lean_mode();
    let setup_ns = game_t0.elapsed().as_nanos();
    add_phase(|t| t.setup_ns += setup_ns);

    for _ in 0..max_iters {
        if engine.is_finished() { end_reason = "finished"; break; }
        if engine.current_prompt().is_none() { end_reason = "no_prompt"; break; }

        // Mirror of `ParityRunner.resetCurrentTeam` (§H.30, both branches). Java's
        // `SetupMechanic.checkSetup` counts `playersOnField` purely by COORDINATE, so an injured
        // player still standing on the pitch counts as fielded and a full 11 makes 12. Java's
        // engine boxes only `canBeSetUpNextDrive()` players at end of drive
        // (`bb2020/StepEndTurn:615` -> `UtilBox.putAllPlayersIntoBox`), and BADLY_HURT is not one
        // of those eight states — so BOTH engines leave such a player on the pitch, symmetrically
        // and invisibly to the hash, until a setup has to be validated. The Java harness now boxes
        // them; this is the same move on the Rust side, so the two harnesses submit the same board.
        //
        // It lives in the HARNESS, not the engine: Java's engine does not do this either, and an
        // engine-side version would be a divergence rather than a 1:1 port. `put_player_into_box`
        // picks the box column FROM the state and leaves the state alone.
        //
        // Java runs `resetCurrentTeam` ONCE per `handleStep(SETUP)` call, before it places anyone
        // and sends the END_TURN; Rust's StepSetup re-prompts after every PlacePlayer, so the reset
        // runs at the first TeamSetup prompt of each setup attempt only (`setup_reset_done` is
        // cleared by any action other than PlacePlayer).
        if let Some(AgentPrompt::TeamSetup { team_id, .. }) = engine.current_prompt().cloned() {
            if !setup_reset_done {
                reset_current_team(&mut engine.game, &team_id);
                setup_reset_done = true;
            }
        }

        // FINISH_BACKLOG R5.4e: save the game state as Java's JSON and continue from the reloaded
        // copy (Java GameState.initFrom), so any state the JSON loses shows up as a divergence.
        if std::env::var_os("FFB_RESUME_CHECK").is_some() {
            let before = state_string(&engine.game);
            let before_game = serde_json::to_value(&engine.game).unwrap_or_default();
            if let Err(e) = engine.reload_from_json() {
                eprintln!("FFB_RESUME_CHECK: reload failed: {e}");
            }
            let after = state_string(&engine.game);
            // Every Rust Game field the reload changed (serde view), each path once per game.
            let after_game = serde_json::to_value(&engine.game).unwrap_or_default();
            let mut changed = Vec::new();
            resume_diff("game", &before_game, &after_game, &mut changed);
            for path in changed {
                // Not state: a player result Rust creates lazily (Java writes every one), and the
                // wall-clock turn timer.
                if (path.contains(".player_results.") && path.contains(": null -> "))
                    || path.starts_with("game.turn_time_started") {
                    continue;
                }
                let key = path.split(": ").next().unwrap_or("").to_string();
                if resume_seen.insert(key) {
                    eprintln!("FFB_RESUME_CHECK: reload changed {path}");
                }
            }
            if before != after {
                let (b, a): (Vec<&str>, Vec<&str>) = (before.split([' ', '|']).collect(), after.split([' ', '|']).collect());
                let diff: Vec<String> = b.iter().zip(a.iter()).filter(|(x, y)| x != y)
                    .map(|(x, y)| format!("{x} -> {y}")).take(6).collect();
                eprintln!("FFB_RESUME_CHECK: state changed by the reload: {}", diff.join(" ; "));
            }
        }

        // Capture state BEFORE the agent acts.
        // Tier 2 logs one step per genuine Phase-1 turn boundary: first ActivatePlayer of a
        // new turn (eligible≠[] AND no player currently active). This excludes Blitz block
        // re-offers (eligible≠[] but acting_player still active) and Phase 2 (eligible=[]).
        let is_turn_boundary = match engine.current_prompt() {
            Some(AgentPrompt::ActivatePlayer { eligible_players })
                if !eligible_players.is_empty() && !engine.game.acting_player.is_active() => true,
            _ => false,
        };
        let turn_nr = if engine.game.home_playing {
            engine.game.turn_data_home.turn_nr
        } else {
            engine.game.turn_data_away.turn_nr
        };
        // ParityRunner records every activation; its turn guard meant none happened at turn 0.
        // R3.3c: under the coverage bias a kick-off Blitz turn (turn 0) is played, so its
        // activations are logged too (ffb_engine::agent::kickoff_window_played).
        let log_turn = turn_nr >= 1 || ffb_engine::agent::kickoff_window_played(&engine.game);
        let half = engine.game.half;
        let t_hash = std::time::Instant::now();
        let pre_hash = state_hash(&engine.game);
        let d_hash = t_hash.elapsed().as_nanos();
        let t_legal = std::time::Instant::now();
        // U6.2: the dialog this prompt answers (ParityRunner looks where it calls handleDialog,
        // under its next step index).
        if !lean {
            decision_log.observe(step_index, &engine.game, engine.current_prompt());
        }
        let d_legal = t_legal.elapsed().as_nanos();
        add_phase(|t| { t.hash_ns += d_hash; t.legal_ns += d_legal; });
        // BACKLOG §P P2 gate: the whole client-visible game (Java JSON) before the step, written
        // next to Java's twin when FFB_CLIENT_VIEW_DIR is set (scripts/client_view_check.py).
        let pre_view = std::env::var_os("FFB_CLIENT_VIEW_DIR")
            .map(|_| engine.game.to_json_value().unwrap_or_else(|e| serde_json::json!({ "error": e })));
        // FINISH_BACKLOG R5.4a: the server game state (GameState.toJsonValue without the log) at
        // each activation, next to ParityRunner.dumpGameState's "act" lines.
        let pre_gamestate = std::env::var_os("FFB_GAMESTATE_DIR").map(|_| engine.to_json_value());
        let active_str = if engine.game.home_playing { "home" } else { "away" };
        let pre_rng = engine.rng_call_count();
        let pre_state_str = if verbose || std::env::var_os("FFB_TRACE").is_some() {
            Some(state_string(&engine.game))
        } else {
            None
        };
        // FFB_IDSTATE: full-board coordinate + state dump for EVERY player (both teams, all nr),
        // keyed by parity step index — the Rust mirror of ParityRunner's JIDSTATE. Diff the two by
        // `i=` to see any player (including hash-blind nr>11) whose coord/state diverges.
        let pre_idstate = if std::env::var_os("FFB_IDSTATE").is_some() {
            let g = &engine.game;
            let mut s = String::new();
            for team in [&g.team_home, &g.team_away] {
                for p in &team.players {
                    let c = g.field_model.player_coordinate(&p.id);
                    let st = g.field_model.player_state(&p.id);
                    s.push_str(&format!(
                        "{}={}/{} ",
                        p.id,
                        c.map(|c| format!("{},{}", c.x, c.y)).unwrap_or_else(|| "?".into()),
                        st.map(|st| format!("{:x}", st.base())).unwrap_or_else(|| "?".into())
                    ));
                }
            }
            Some(s)
        } else {
            None
        };
        let probe = (
            pre_hash.clone(),
            engine.rng_call_count(),
            engine.current_prompt().map(std::mem::discriminant),
        );
        if probe == stall {
            stall_count += 1;
            if stall_count >= 50 {
                eprintln!(
                    "NO_PROGRESS seed={seed} half={half} turn={turn_nr} active={active_str}: \
                     50 iterations with unchanged hash={} rng_calls={} prompt={:?} — aborting game",
                    probe.0, probe.1, engine.current_prompt()
                );
                end_reason = "stalled";
                break;
            }
        } else {
            stall = probe;
            stall_count = 0;
        }

        // R3.6b `FFB_CONCEDE=<half>:<turn>:<home|away>`: at that team's activation choice of that
        // turn (REGULAR mode, nobody acting) the coach concedes (CLIENT_CONCEDE_GAME CONFIRMED),
        // logged as a "Concede" step; ParityRunner's activation branch mirrors it. Needs
        // allowConcessions (FFB_GAME_OPTIONS).
        if tier >= 3 && !conceded {
            if let Some((c_half, c_turn, c_home)) = concede_spec() {
                let at_choice = matches!(engine.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. }))
                    && !engine.game.acting_player.is_active()
                    && engine.game.turn_mode == ffb_model::enums::TurnMode::Regular;
                if at_choice && half == c_half && turn_nr == c_turn && engine.game.home_playing == c_home {
                    conceded = true;
                    if log_turn {
                        let (pre_stack, pre_actions) = decision_snapshot(&engine, lean);
                        pending_steps.push(PendingStep {
                            i: step_index,
                            turn: turn_nr,
                            half,
                            active: active_str.to_string(),
                            hash: pre_hash.clone(),
                            chosen: "Concede".to_string(),
                            state: pre_state_str.clone(),
                            stack: pre_stack.clone(),
                            actions: pre_actions.clone(),
                        });
                        step_index += 1;
                    }
                    let home = engine.game.home_playing;
                    engine.concede_game(ffb_model::model::ConcedeGameStatus::CONFIRMED, home);
                    let evs = engine.take_all_events();
                    all_event_steps.extend(std::iter::repeat(step_index.saturating_sub(1)).take(evs.len()));
                    all_events.extend(evs);
                    collect_reports(&engine, step_index.saturating_sub(1), &mut report_lines, &mut reports_seen);
                    continue;
                }
            }
        }

        let side = engine.active_side();
        // Tier 2's logged picks at a turn boundary (Java ParityRunner :928-993 with tier 2): each
        // pick is recorded as `Activate(pid,actions[0])` BEFORE its CLIENT_ACTING_PLAYER, which
        // StepInitSelecting (:111-112) refuses for an inactive player -- the acting player stays
        // unset and the next phase 1 picks again from the shrunk list -- and accepts for an active
        // one, whose phase-2 deselect then ends the turn (:1215, unlogged). A turn whose list runs
        // out ends without a step.
        let mut t2_labels: Vec<String> = Vec::new();
        let t_agent = std::time::Instant::now();
        let action = if tier >= 3 {
            agent.act(&engine)
        } else {
            // Pre-activation prompts (coin, receive, kick) still go through the agent.
            match engine.current_prompt() {
                // Java's justDeselected latch: the activation prompt after the deselect ends the turn.
                Some(AgentPrompt::ActivatePlayer { .. }) if t2_deselect_pending => {
                    t2_deselect_pending = false;
                    ffb_engine::action::Action::EndTurn
                }
                // The accepted pick's phase-2 deselect (:1215), on whatever its activation prompts.
                _ if t2_deselect_pending => ffb_engine::action::Action::EndPlayerAction,
                Some(AgentPrompt::ActivatePlayer { eligible_players }) if is_turn_boundary => {
                    let mut remaining = eligible_players.clone();
                    let mut accepted = None;
                    while !remaining.is_empty() {
                        let idx = agent.pick_t2_index(remaining.len());
                        let (pid, acts) = remaining.remove(idx);
                        let Some(first) = acts.first().copied() else { continue };
                        // `action_label`'s Activate shape, over the listed PlayerAction.
                        t2_labels.push(format!("Activate({pid},{first:?})"));
                        let active = engine.game.field_model.player_state(&pid).is_some_and(|s| s.is_active());
                        if active {
                            accepted = Some((pid, first));
                            break;
                        }
                    }
                    match accepted {
                        // Java injects CLIENT_ACTING_PLAYER(pid, actions[0]) (:1201): a real
                        // activation (its playerAction report), deselected on the next prompt.
                        Some((pid, first)) => {
                            t2_deselect_pending = true;
                            ffb_engine::action::Action::ActivatePlayer {
                                player_id: pid,
                                player_action: ffb_engine::agent::player_action_to_pac(&first),
                                block_defender_id: None,
                            }
                        }
                        None => ffb_engine::action::Action::EndTurn,
                    }
                }
                Some(AgentPrompt::ActivatePlayer { eligible_players }) => {
                    agent.pick_t2_activation(eligible_players.len());
                    ffb_engine::action::Action::EndTurn
                }
                _ => agent.act(&engine),
            }
        };
        let d_agent = t_agent.elapsed().as_nanos();
        add_phase(|t| t.agent_ns += d_agent);
        let chosen = action_label(&action);
        let is_activation = matches!(action, ffb_engine::action::Action::ActivatePlayer { .. });
        if !matches!(action, ffb_engine::action::Action::PlacePlayer { .. }) {
            setup_reset_done = false;
        }
        // The step stack and activation set of this decision, taken only when the decision is
        // logged as a step (below): the agent read the engine and nothing changed it since, so
        // this is the state it chose from. Suite review 2026-12-15 step 1: computing them at every
        // prompt (most prompts are not logged) cost a whole legal-move enumeration each time.
        let t_snap = std::time::Instant::now();
        let (pre_stack, pre_actions) = if log_turn && (if tier >= 3 { is_activation } else { is_turn_boundary }) {
            decision_snapshot(&engine, lean)
        } else {
            (String::new(), None)
        };
        let d_snap = t_snap.elapsed().as_nanos();
        add_phase(|t| t.legal_ns += d_snap);
        if ffb_engine::parity_trace_enabled() {
            if let ffb_engine::action::Action::Move { path } = &action {
                let sq: Vec<String> = path.iter().map(|c| format!("[{}, {}]", c.x, c.y)).collect();
                eprintln!("RUST_MOVEPATH len={} path=[{}]", path.len(), sq.join(", "));
            }
        }

        let t_engine = std::time::Instant::now();
        let applied = engine.apply(side, action);
        let d_engine = t_engine.elapsed().as_nanos();
        add_phase(|t| t.engine_ns += d_engine);
        match applied {
            Ok(evs) => { all_event_steps.extend(std::iter::repeat(step_index).take(evs.len())); all_events.extend(evs) }
            Err(e) => {
                log::warn!("engine error at seed {seed}: {e}");
                end_reason = "engine_error";
                break;
            }
        }
        let t_reports = std::time::Instant::now();
        collect_reports(&engine, step_index, &mut report_lines, &mut reports_seen);
        let d_reports = t_reports.elapsed().as_nanos();
        add_phase(|t| t.logs_ns += d_reports);

        if ffb_engine::parity_trace_enabled() {
            eprintln!("LOOP applied={chosen} prompt_after={:?} finished={}",
                engine.current_prompt(), engine.is_finished());
        }

        // Tier 2: one step line per INIT_SELECTING turn boundary (historical T2 format).
        // Tier 3: one step line per player activation (Phase 1 and Phase 2), matching
        // Java's per-activation recordStep().
        let log_step = if tier >= 3 { is_activation } else { is_turn_boundary };
        if log_step && log_turn && std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RUST_STEP i={} rng_calls={} turn={} half={} active={} chosen={} state={}", step_index, pre_rng, turn_nr, half, active_str, chosen, pre_state_str.as_deref().unwrap_or("?"));
        }
        if log_step && log_turn {
            if let Some(ref ids) = pre_idstate {
                eprintln!("RIDSTATE i={} {}", step_index, ids);
            }
            if let (Some(view), Some(dir)) = (&pre_view, std::env::var_os("FFB_CLIENT_VIEW_DIR")) {
                use std::io::Write;
                let path = std::path::Path::new(&dir).join(format!("seed_{seed}_rust_view.jsonl"));
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    let _ = writeln!(f, "{}", serde_json::json!({ "i": step_index, "game": view }));
                }
            }
            if let (Some(gs), Some(dir)) = (&pre_gamestate, std::env::var_os("FFB_GAMESTATE_DIR")) {
                use std::io::Write;
                let path = std::path::Path::new(&dir).join(format!("seed_{seed}_rust_gamestate.jsonl"));
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    let _ = writeln!(f, "{}", serde_json::json!({ "i": step_index, "at": "act", "gameState": gs }));
                }
            }
            // Tier 2: one step per logged pick, all on the same pre-state (see `t2_labels`).
            let labels = if tier >= 3 { vec![chosen] } else { t2_labels };
            for label in labels {
                pending_steps.push(PendingStep {
                    i: step_index,
                    turn: turn_nr,
                    half,
                    active: active_str.to_string(),
                    hash: pre_hash.clone(),
                    chosen: label,
                    state: pre_state_str.clone(),
                    stack: pre_stack.clone(),
                    actions: pre_actions.clone(),
                });
                step_index += 1;
            }
        }
    }

    // §Q1.4: the client view AFTER the game (SPP, MVP, winnings, fan factor) -- the per-step dumps
    // stop before the last activation. Same `i` as the game_end line; ParityRunner writes its twin.
    if let Some(dir) = std::env::var_os("FFB_CLIENT_VIEW_DIR") {
        use std::io::Write;
        let view = engine.game.to_json_value().unwrap_or_else(|e| serde_json::json!({ "error": e }));
        let path = std::path::Path::new(&dir).join(format!("seed_{seed}_rust_view.jsonl"));
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{}", serde_json::json!({ "i": step_index, "game": view }));
        }
    }

    // Fill post_hashes retroactively
    let end_hash = state_hash(&engine.game);
    if std::env::var_os("FFB_TRACE").is_some() {
        eprintln!("RUST_END state={}", ffb_model::util::state_hash::state_string(&engine.game));
    }
    for i in 0..pending_steps.len() {
        let post_hash = if i + 1 < pending_steps.len() {
            pending_steps[i + 1].hash.clone()
        } else {
            end_hash.clone()
        };
        let s = &pending_steps[i];
        lines.push(LogLine::Step {
            i: s.i,
            turn: s.turn,
            half: s.half,
            active: s.active.clone(),
            dialog: "None".to_string(),
            state_hash: s.hash.clone(),
            actions: s.actions.clone(),
            chosen: s.chosen.clone(),
            dice: vec![],
            post_hash,
            state: s.state.clone(),
            stack: Some(s.stack.clone()),
        });
    }
    // U6.2: the dialog decisions, after the steps (ParityRunner writes them in the same place).
    for (i, dialog, actions) in decision_log.lines {
        lines.push(LogLine::Decision { i, dialog, actions });
    }

    let score_home = engine.game.game_result.home.score;
    let score_away = engine.game.game_result.away.score;
    // Counterpart to ParityRunner's `JAVA_END state=`. A divergence in the resolution of the LAST
    // logged step has no following step to diff, so without this the end-of-game state can only be
    // compared as an opaque hash.
    if std::env::var_os("FFB_TRACE").is_some() {
        eprintln!("RUST_END state={}", state_string(&engine.game));
    }
    // The loop can also exit on its first check after the engine finished during the last apply.
    if engine.is_finished() { end_reason = "finished"; }
    lines.push(LogLine::GameEnd {
        i: step_index,
        home_score: score_home,
        away_score: score_away,
        state_hash: end_hash,
        end_reason: Some(end_reason.to_string()),
        loops_cleared: None,
    });

    // Write step log to disk
    let t_write = std::time::Instant::now();
    let log = GameLog {
        seed,
        home_roster: home_roster.to_string(),
        away_roster: away_roster.to_string(),
        lines: lines.clone(),
    };
    if let Err(e) = log.write_to_file(&rust_path) {
        log::warn!("Could not write Rust log for seed {seed}: {e}");
    }

    // Write events log to disk (one JSON line per GameEvent).
    let events_path = rust_events_path_for(seed, edition, home_roster, away_roster);
    if let Ok(mut f) = std::fs::File::create(&events_path) {
        use std::io::Write;
        for (k, ev) in all_events.iter().enumerate() {
            // U6.1: "i" = the step index its reports carry (rust_reports.jsonl), for the per-step
            // event check.
            if let Ok(mut v) = serde_json::to_value(ev) {
                if let (Some(o), Some(i)) = (v.as_object_mut(), all_event_steps.get(k)) {
                    o.insert("i".to_string(), serde_json::json!(i));
                }
                let _ = writeln!(f, "{}", v);
            }
        }
    }

    // Write the report stream (one JSON line per IReport, Java-shaped keys, plus `i`).
    let reports_path = rust_reports_path_for(seed, edition, home_roster, away_roster);
    if let Ok(mut f) = std::fs::File::create(&reports_path) {
        use std::io::Write;
        for line in &report_lines {
            let _ = writeln!(f, "{}", line);
        }
    }

    // Skill touches (§M): {"Block": n, ...} keyed by Java class name, beside the reports.
    let touches: serde_json::Map<String, serde_json::Value> = ffb_model::skill_touch::take()
        .into_iter()
        .map(|(id, n)| (id.class_name().to_string(), serde_json::Value::from(n)))
        .collect();
    let skills_path = reports_path.replace("_rust_reports.jsonl", "_rust_skills.json");
    let _ = std::fs::write(&skills_path, serde_json::Value::Object(touches).to_string());
    let d_write = t_write.elapsed().as_nanos();
    let d_total = game_t0.elapsed().as_nanos();
    add_phase(|t| { t.logs_ns += d_write; t.total_ns += d_total; });

    (lines, all_events, score_home, score_away)
}

/// Suite review 2026-12-15 step 1: where `run_rust_headless`'s time goes, summed over the games
/// of one process (`take_phase_timing`, printed by main.rs as `TIMING_RUST`). `legal` is the
/// per-decision bookkeeping the ACTIONS / STACK comparisons need (activation set, step-stack
/// digest, dialog decision); `hash` the state hashes; `logs` collecting reports and writing the
/// JSONL files.
#[derive(Default, Clone, Copy, Debug)]
pub struct PhaseTiming {
    pub setup_ns: u128,
    pub hash_ns: u128,
    pub legal_ns: u128,
    pub agent_ns: u128,
    pub engine_ns: u128,
    pub logs_ns: u128,
    pub total_ns: u128,
}

thread_local! {
    static PHASES: std::cell::Cell<PhaseTiming> = std::cell::Cell::new(PhaseTiming::default());
}

/// The phase times summed since the last call, and zero them.
pub fn take_phase_timing() -> PhaseTiming {
    PHASES.with(|p| p.replace(PhaseTiming::default()))
}

fn add_phase(f: impl FnOnce(&mut PhaseTiming)) {
    PHASES.with(|p| {
        let mut t = p.get();
        f(&mut t);
        p.set(t);
    });
}

/// Suite review 2026-12-15 step 1, a measurement switch only: `FFB_PARITY_LEAN=1` leaves out the
/// ACTIONS, EVENTS and STACK comparisons and the Rust bookkeeping they need (activation sets,
/// step-stack digests, dialog decisions), so PARITY + REPORTS alone can be timed. A lean run's
/// EVENTS / STACK lines say "0/0 ... skipped": it can never pass a suite judge.
pub fn lean_mode() -> bool {
    static LEAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LEAN.get_or_init(|| std::env::var_os("FFB_PARITY_LEAN").is_some())
}

// ── Private helpers ───────────────────────────────────────────────────────────

/// The step-stack digest (FINISH_BACKLOG R2.3, ParityRunner.stepStackDigest) and the activation
/// set (U6.2: the engine's ActivatePlayer prompt; ParityRunner.recordStep's
/// computeEligiblePlayers) of the decision the engine waits on. Lean mode: neither.
fn decision_snapshot(engine: &GameState, lean: bool) -> (String, Option<Vec<String>>) {
    if lean {
        return (String::new(), None);
    }
    let stack = engine.step_stack_digest();
    let actions = match engine.current_prompt() {
        Some(AgentPrompt::ActivatePlayer { eligible_players }) =>
            crate::legal_set::activation_set(&engine.game, eligible_players),
        _ => crate::legal_set::activation_set(&engine.game,
            &ffb_engine::legal_actions::eligible_players_for_activation(&engine.game)),
    };
    (stack, Some(actions))
}

struct PendingStep {
    i: u64,
    turn: i32,
    half: i32,
    active: String,
    hash: String,
    chosen: String,
    state: Option<String>,
    /// FINISH_BACKLOG R2.3: DriverGameState::step_stack_digest at this decision.
    stack: String,
    /// U6.2: the activation set at this decision (`legal_set::activation_set`).
    actions: Option<Vec<String>>,
}

/// Build a team. `roster_name` is "lineman" (generic) or a race name like "human".
/// `side` is "home" or "away" (used for player IDs). `edition` is "bb2016"/"bb2020"/"bb2025".
///
/// Preference order:
///   1. the hand-drafted team spec `data/teams/<edition>/team_<race>.json` (rule-legal
///      drafts, see docs/TEAM_DRAFTS_*.md) — mirrored to Java by gen_java_parity_data.py
///   2. the legacy first-11-by-(quantity,cost) builder (kept for bb2020 and ad-hoc rosters)
pub(crate) fn make_team(roster_name: &str, side: &str, edition: &str) -> Team {
    if roster_name == "lineman"
        || roster_name == "teamLinemanParityHome"
        || roster_name == "teamLinemanParityAway"
    {
        return make_lineman_team(side, roster_name);
    }
    match make_team_from_file(roster_name, side, edition) {
        Ok(mut team) => {
            // Java `Team.updateRoster` keeps `fRoster`; the inducement types read it (§Q2.8:
            // wanderingApothecaries needs `roster.hasApothecary()`, the Master Chef discount the
            // roster keyword). Assigned directly: positions and players stay as drafted.
            if team.roster.is_none() {
                team.roster = ffb_model::data::loader::find_roster(&team.roster_id, edition_to_rules(edition))
                    .map(Box::new);
            }
            // §Q2.8 part 7: under the hire gate the roster offers the squad's stars at the buy prompt.
            if crate::stars::hire_gate() {
                crate::stars::offer_stars(&mut team, edition, roster_name)
                    .unwrap_or_else(|e| panic!("hire gate: {e}"));
            }
            // Star tier (BACKLOG §L): one hired star on top of the squad, see `stars.rs`.
            if let Some(star) = crate::stars::star_for(side) {
                crate::stars::apply_star(&mut team, side, edition, roster_name, &star)
                    .unwrap_or_else(|e| panic!("star tier: {e}"));
            }
            return team;
        }
        Err(e) => log::debug!("No team file for '{roster_name}' ({edition}): {e}; using legacy builder"),
    }
    make_team_from_roster(roster_name, side, edition)
        .unwrap_or_else(|e| {
            log::warn!("Could not load roster '{roster_name}': {e}; falling back to lineman");
            make_lineman_team(side, roster_name)
        })
}

/// Deserialized `data/teams/<edition>/team_<race>.json` (hand-drafted team spec).
#[derive(serde::Deserialize)]
pub(crate) struct TeamFileJson {
    pub race: String,
    pub roster_id: String,
    pub rerolls: i32,
    pub apothecaries: i32,
    /// Sideline Staff. 0-6 each at 10,000 gold in every edition
    /// (`rules/core_rules/04_drafting_a_blood_bowl_team.md`). These were absent from the spec
    /// until 2026-09-10 and hardcoded to 0 on both sides, so Brilliant Coaching and Cheering
    /// Fans were decided 0-against-0 in all 33,300 games of the matrix — see
    /// `docs/PARITY_COVERAGE_REQUIREMENTS.md` §19 defect 3. `default` so a spec written before
    /// the field existed still parses.
    #[serde(default)]
    pub assistant_coaches: i32,
    #[serde(default)]
    pub cheerleaders: i32,
    pub dedicated_fans: i32,
    pub fan_factor: i32,
    pub treasury: i32,
    pub team_value: i32,
    #[serde(default)]
    pub special_rules: Vec<String>,
    pub players: Vec<TeamFilePlayer>,
}

#[derive(serde::Deserialize)]
pub(crate) struct TeamFilePlayer {
    pub nr: i32,
    pub position_id: String,
    /// BACKLOG §M phase 2: advancement skills of a SKILLED squad (data/teams_skills), loaded as
    /// `extra_skills`. Java reads the same list from the team XML's player `<skillList>`.
    #[serde(default)]
    pub skills: Vec<ffb_model::data::roster_json::SkillEntry>,
}

/// Locate `data/teams/<edition>/team_<race>.json` (env `FFB_TEAMS_DIR` overrides the root).
fn team_file_path(roster_name: &str, edition: &str) -> Option<std::path::PathBuf> {
    let file = format!("{edition}/team_{roster_name}.json");
    if let Ok(root) = std::env::var("FFB_TEAMS_DIR") {
        let p = std::path::Path::new(&root).join(&file);
        return p.exists().then_some(p);
    }
    let candidates = [
        "data/teams",
        "../data/teams",
        "../../data/teams",
        r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams",
        // §M phase 2 skilled squads (`<squad>_sk`), kept apart so the certified sweeps,
        // which glob data/teams, never pick them up.
        "data/teams_skills",
        "../data/teams_skills",
        "../../data/teams_skills",
        r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams_skills",
        // §M phase 2b(h) stat-increase squads (`<squad>_st`, scripts/draft_stat_squads.py):
        // League-play characteristic improvements, kept apart from the Matched Play `_sk` set.
        "data/teams_stats",
        "../data/teams_stats",
        "../../data/teams_stats",
        r"C:\Users\Admin\niels\ffb-rust\ffb-rust\data\teams_stats",
    ];
    candidates.iter()
        .map(|c| std::path::Path::new(c).join(&file))
        .find(|p| p.exists())
}

/// Build a team from its hand-drafted spec file. The Java engine loads the XML mirror of
/// the SAME spec (team<Race>Parity{25,16}{Home,Away} referencing roster `<race>.<edition>`),
/// so both engines see an identical team.
pub fn make_team_from_file(roster_name: &str, side: &str, edition: &str) -> Result<Team, String> {
    let path = team_file_path(roster_name, edition)
        .ok_or_else(|| format!("no team file data/teams/{edition}/team_{roster_name}.json"))?;
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let spec: TeamFileJson = serde_json::from_str(&text)
        .map_err(|e| format!("{}: {e}", path.display()))?;

    let rosters = match edition {
        "bb2016" => bb2016_rosters(),
        "bb2020" => bb2020_rosters(),
        "bb2025" | _ => bb2025_rosters(),
    };
    let roster_json = rosters.into_iter()
        .find(|r| r.id == spec.roster_id)
        .ok_or_else(|| format!("roster id '{}' not found in edition '{}'", spec.roster_id, edition))?;

    let mut players: Vec<Player> = Vec::new();
    for pl in &spec.players {
        // §M 2b(n): a squad may hire an Infamous Staff member (Josef Bugman); Java's roster XML
        // has him as an ordinary <position> (gen_java_parity_data.py emits the drafted one).
        let pos_json = roster_json.positions.iter()
            .chain(roster_json.infamous_staff.iter())
            .find(|p| p.id == pl.position_id)
            .ok_or_else(|| format!("position '{}' not in roster '{}'", pl.position_id, spec.roster_id))?;
        let rp = position_json_to_roster_position(pos_json, &roster_json.id, roster_json.undead, edition_to_rules(edition));
        let mut player = Player::from_position(
            format!("{side}_{:02}", pl.nr),
            format!("{} {} {}", side, rp.name, pl.nr),
            pl.nr,
            &rp,
        );
        // Advancements are strict: a name Rust cannot resolve is an error, never a silent drop
        // (Java would resolve it through SkillFactory.forName and the engines would disagree).
        for entry in &pl.skills {
            let sw = ffb_model::data::loader::skill_entry_to_skill_with_value(entry)
                .ok_or_else(|| format!("{}: player {} skill {:?} does not resolve", path.display(), pl.nr, entry.name()))?;
            if !player.all_skill_ids().any(|s| s == sw.skill_id) {
                player.extra_skills.push(sw);
            }
        }
        // Java `HeadlessGameSetup` -> `team.updateRoster(roster, rules)` -> `RosterPlayer.
        // updatePosition(.., updateStats=true, ..)`: stats reset from the position (done by
        // `from_position`), then every skill behaviour's PlayerModifier -- the stat increases
        // +MA/+ST/+AG/+PA/+AV (BACKLOG §M phase 2b(h)). No lasting injuries exist in parity games.
        ffb_engine::skill_behaviour::registry::apply_player_modifiers_from_behaviours(
            &mut player, edition_to_rules(edition));
        players.push(player);
    }

    // There is deliberately NO star-player path here. A star on a Team Draft List is an
    // Inducement: Matched Play requires its gold cost AND 2 Skill Points within the team's Tier
    // allowance ("Skill Points must also be spent if a team wishes to take a Star Player on their
    // Team Draft List as an Inducement", `rules/core_rules/06_matched_play.md`), and a mirror
    // match has no inducement gold at all. The squads field none — see
    // `docs/PARITY_COVERAGE_REQUIREMENTS.md` §19. A `stars` key in a spec is a validation error,
    // not a supported feature; it is rejected by `validate_teams.py` and by
    // `all_hand_drafted_team_files_are_legal`.

    // Keep the roster in squad-nr order regardless of spec-file order: Java's player list is
    // nr-ordered, and the harness activation snapshots index into the list (idx % N), so an
    // out-of-order list silently pairs the same idx with different players (dwarf bb2016 star
    // pilot, seed 1 half 2: pick=8 N=10 gave Java nr 12 and Rust nr 13). gen_java_parity_data.py
    // applies the same sort to the emitted team XML.
    players.sort_by_key(|p| p.nr);

    // §M phase 2: twin of ParityRunner's `JSKILLS` (FFB_SKILL_DUMP); the state hash carries no
    // skill lists, so this is how a skill one engine failed to load is caught. `{:?}` of a SkillId
    // is Java's class simple name.
    if std::env::var_os("FFB_SKILL_DUMP").is_some() {
        for p in &players {
            let mut names: Vec<String> = p.all_skill_ids().map(|s| format!("{s:?}")).collect();
            names.sort();
            eprintln!("RSKILLS {side} {} {}", p.nr, names.join(","));
        }
    }

    Ok(Team {
        id: format!("{side}_{}", roster_json.id),
        // The Java twin's name (gen_java_parity_data.py: `<roster name> Parity<25|20|16> <Side>`):
        // bb2025's ReportPrayerRoll carries the team NAME (§Q2.8).
        name: format!("{} Parity{} {}", roster_json.name,
            match edition { "bb2016" => "16", "bb2020" => "20", _ => "25" },
            if side == "home" { "Home" } else { "Away" }),
        race: roster_json.name.clone(),
        roster_id: roster_json.id.clone(),
        coach: format!("Coach_{side}"),
        rerolls: spec.rerolls,
        apothecaries: spec.apothecaries,
        bribes: 0,
        master_chefs: 0,
        prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
        cheerleaders: spec.cheerleaders,
        assistant_coaches: spec.assistant_coaches,
        fan_factor: spec.fan_factor,
        dedicated_fans: spec.dedicated_fans,
        team_value: spec.team_value,
        treasury: spec.treasury,
        special_rules: spec.special_rules.clone(),
        players,
        vampire_lord: roster_json.has_vampire_lord(), roster: None, base_icon_path: None, logo_url: None,
        necromancer: roster_json.has_necromancer(),
    })
}

fn make_lineman_team(side: &str, roster_id: &str) -> Team {
    let players: Vec<Player> = (1..=11).map(|nr| Player {
        id: format!("{side}_{nr:02}"),
        name: format!("{side} Player {nr}"),
        nr,
        position_id: "lineman".to_string(),
        player_type: PlayerType::Regular,
        gender: PlayerGender::Male,
        movement: 6,
        strength: 3,
        agility: 3,
        passing: 4,
        armour: 8,
        starting_skills: vec![],
        extra_skills: vec![],
        temporary_skills: vec![],
        used_skills: HashSet::new(),
        // Mirrors the Java twin of this fixture, ffb-server/rosters/roster_lineman_parity.xml:
        //     <skillCategoryList>
        //       <normal>General</normal>
        //       <double>Agility</double> <double>Strength</double> <double>Passing</double>
        //     </skillCategoryList>
        // Only the NORMAL list is modelled, because that is the one Java reads
        // (`getSkillCategories(false)`) when the Intensive Training prayer builds its skill list.
        // Without it the offered list is empty and the prayer is silently wasted, while Java grants
        // a skill (lineman bb2020 seed 50: Java's Home2 gets Block and so does not fall on Both Down).
        skill_categories_normal: vec![SkillCategory::General],
        niggling_injuries: 0,
        stat_injuries: vec![],
        current_spps: 0,
        career_spps: 0,
        race: None,
        // `roster_lineman_parity.xml` <cost>50000</cost>: the heuristic setup scorer reads the
        // position cost on both sides, so the synthetic twin has to carry the XML's value.
        position_cost: 50_000,
        ..Default::default()
    }).collect();

    Team {
        id: format!("{side}_{roster_id}"),
        name: format!("{} ({})", side, roster_id),
        race: roster_id.to_string(),
        roster_id: roster_id.to_string(),
        coach: format!("Coach_{side}"),
        rerolls: 3,
        apothecaries: 1,
        bribes: 0,
        master_chefs: 0,
        prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
        cheerleaders: 0,
        assistant_coaches: 0,
        // Java's parity team sheets carry <fanFactor>5 for BOTH lineman teams
        // (`ffb-server/teams/team_lineman_parity_{home,away}.xml`); Rust's synthetic twin hard-coded
        // 0. Fan factor feeds the spectator count, which sets FAME, which decides the kickoff
        // extra-re-roll contest — so Rust computed a different winner (bb2016 lineman seed 65: Java
        // spectators 8000/11000 → fameA=1 → a 3-3 tie and BOTH teams gain; Rust 3000/6000 → fameA=2
        // → away only). Invisible until re-rolls entered the state hash.
        fan_factor: 5,
        dedicated_fans: 0,
        // Java GameCache.updateRoster recomputes the value with UtilTeamValue.findTeamValue
        // (:15-33): reRolls * reRollCost (roster_lineman_parity.xml 50000) + fanFactor * 10000
        // + apothecaries * 50000 + each player's position cost (50000, no skills) = 800,000 for
        // 11 linemen. The hard-coded 1,000,000 split every default tier-2 gate at step 1.
        team_value: lineman_team_value(players.len() as i32),
        treasury: 0,
        special_rules: vec![],
        players,
        vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
        necromancer: false,
    }
}

/// Java `UtilTeamValue.findTeamValue` for the synthetic lineman team: 3 re-rolls at the roster's
/// 50,000, fan factor 5, one apothecary, `players` linemen at 50,000 with no skills.
fn lineman_team_value(players: i32) -> i32 {
    let (rerolls, reroll_cost, fan_factor, apothecaries, position_cost) = (3, 50_000, 5, 1, 50_000);
    rerolls * reroll_cost + fan_factor * 10_000 + apothecaries * 50_000 + players * position_cost
}

/// Build a 11-player team from a named roster (e.g. "human", "orc") for the given edition.
/// Positions are filled in roster order up to 11 players, respecting each position's max quantity.
pub fn make_team_from_roster(roster_name: &str, side: &str, edition: &str) -> Result<Team, String> {
    let rosters = match edition {
        "bb2016" => bb2016_rosters(),
        "bb2020" => bb2020_rosters(),
        "bb2025" | _ => bb2025_rosters(),
    };

    // Explicit aliases for rosters whose JSON id/name don't match the race short-name.
    let roster_name = match roster_name.to_ascii_lowercase().as_str() {
        "renegades" => "chaos renegade",
        "chaos_chosen" => "chaos",
        // FUMBBL league-import rosters carry a numeric FUMBBL roster `id` (e.g. "4959") and a
        // generic race `name` ("Dark Elf") that collides with the standard roster's name, so
        // neither matches the CLI key by name. Alias each to its unique numeric roster id so the
        // find() below matches on `norm(id)`. Without this, make_team_from_roster returned Err and
        // make_team() silently fell back to an all-generic-lineman team (AG3, no skills), diverging
        // from Java's real roster at the first dodge (dark_elf_league_fumbbl seed 1 step 9).
        "dark_elf_league_fumbbl" => "4959",
        "khemri_fumbbl" => "55051",
        "slann_fumbbl" => "744258",
        _ => roster_name,
    };
    // Normalize: lowercase, strip non-alphanumeric (collapses "Chaos Dwarf" = "chaos_dwarf" = "chaosdwarf")
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let roster_norm = norm(roster_name);
    let roster_json = rosters
        .into_iter()
        .find(|r| {
            norm(&r.name) == roster_norm
                || norm(&r.id) == roster_norm
                || r.id.to_ascii_lowercase().starts_with(&format!("{}.", roster_name.to_ascii_lowercase()))
                || norm(&r.id).starts_with(&roster_norm)
        })
        .ok_or_else(|| format!("roster '{}' not found in edition '{}'", roster_name, edition))?;

    // Sort positions by (quantity ASC, cost DESC) — premium/limited positions first,
    // cheap/abundant filler (linemen) last. Matches gen_java_teams.py's sort order so
    // both engines build the exact same 11-player composition.
    let mut non_star: Vec<&PositionJson> = roster_json.positions.iter()
        .filter(|p| p.player_type != "Star" && p.player_type != "Infamous Staff" && p.quantity > 0)
        .collect();
    non_star.sort_by_key(|p| (p.quantity, -(p.cost)));

    let mut players: Vec<Player> = Vec::new();
    let mut nr = 1i32;

    'outer: for pos_json in &non_star {
        let rp = position_json_to_roster_position(pos_json, &roster_json.id, roster_json.undead, edition_to_rules(edition));
        let max_this = pos_json.quantity.min(11 - players.len() as i32);
        for _ in 0..max_this {
            if players.len() >= 11 {
                break 'outer;
            }
            let player = Player::from_position(
                format!("{side}_{nr:02}"),
                format!("{} {} {nr}", side, rp.name),
                nr,
                &rp,
            );
            players.push(player);
            nr += 1;
        }
    }

    if players.is_empty() {
        return Err(format!("roster '{}' has no non-star positions", roster_name));
    }

    let team_value: i32 = players.iter()
        .zip(non_star.iter().flat_map(|p| std::iter::repeat(p.cost).take(p.quantity as usize)))
        .map(|(_, cost)| cost)
        .sum();

    Ok(Team {
        id: format!("{side}_{}", roster_json.id),
        name: format!("{} {}", side, roster_json.name),
        race: roster_json.name.clone(),
        roster_id: roster_json.id.clone(),
        coach: format!("Coach_{side}"),
        rerolls: 3,
        apothecaries: if roster_json.apothecary { 1 } else { 0 },
        bribes: 0,
        master_chefs: 0,
        prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
        cheerleaders: 0,
        assistant_coaches: 0,
        fan_factor: 0,
        dedicated_fans: 0,
        team_value,
        treasury: 0,
        special_rules: roster_json.special_rules.clone(),
        players,
        vampire_lord: roster_json.has_vampire_lord(), roster: None, base_icon_path: None, logo_url: None,
        necromancer: roster_json.has_necromancer(),
    })
}


pub(crate) fn edition_to_rules(edition: &str) -> Rules {
    match edition {
        "bb2016" => Rules::Bb2016,
        "bb2020" => Rules::Bb2020,
        _ => Rules::Bb2025,
    }
}

/// Every non-star roster name available for the given edition (used by `--uniform` to
/// sweep the full roster catalog rather than a single hardcoded matchup).
pub fn roster_names_for_edition(edition: &str) -> Vec<String> {
    let rosters = match edition {
        "bb2016" => bb2016_rosters(),
        "bb2020" => bb2020_rosters(),
        _ => bb2025_rosters(),
    };
    rosters.into_iter().map(|r| r.name).collect()
}

/// Map a snake_case race name + side + edition to the Java server parity team ID.
/// Uses PascalCase conversion matching gen_java_parity_data.py exactly.
/// e.g. "dark_elf" + "home" + "bb2025" → "teamDarkElfParity25Home".
/// The synthetic "lineman" fixture keeps the legacy "Parity" id
/// (team_lineman_parity_<side>.xml, generated by the old gen_java_teams.py); every real
/// roster uses the per-edition ids emitted by gen_java_parity_data.py.
pub fn java_team_id(race_name: &str, side: &str, edition: &str) -> String {
    let side_suffix = if side == "away" { "Away" } else { "Home" };
    let parity = if race_name == "lineman" {
        "Parity"
    } else {
        match edition {
            "bb2025" => "Parity25",
            "bb2020" => "Parity20",
            "bb2016" => "Parity16",
            _ => "Parity",
        }
    };
    let suffix = format!("{parity}{side_suffix}");
    let pascal: String = race_name
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    format!("team{pascal}{suffix}")
}


pub(crate) fn action_label(action: &ffb_engine::action::Action) -> String {
    use ffb_engine::action::Action;
    match action {
        Action::CoinChoice { heads } => if *heads { "Heads".into() } else { "Tails".into() },
        Action::ReceiveChoice { receive } => if *receive { "Receive".into() } else { "Kick".into() },
        Action::KickBall { coord } => format!("Kick({},{})", coord.x, coord.y),
        Action::Touchback { player_id } => format!("Touchback({player_id})"),
        Action::ActivatePlayer { player_id, player_action, .. } => format!("Activate({player_id},{player_action:?})"),
        Action::EndPlayerAction => "EndPlayerAction".into(),
        Action::EndTurn => "EndTurn".into(),
        Action::Move { path } => path.last().map(|c| format!("Move→({},{})", c.x, c.y)).unwrap_or("Move".into()),
        Action::Block { defender_id } => format!("Block→{defender_id}"),
        Action::Stab { defender_id } => format!("Stab→{defender_id}"),
        Action::BlockChoice { die_index, .. } => format!("BlockChoice({die_index})"),
        Action::PushTo { coord } => format!("Push({},{})", coord.x, coord.y),
        Action::FollowUp { follow_up } => if *follow_up { "FollowUp".into() } else { "NoFollowUp".into() },
        Action::Pass { coord } => format!("Pass({},{})", coord.x, coord.y),
        Action::HandOff { receiver_id } => format!("HandOff→{receiver_id}"),
        Action::Foul { target_id } => format!("Foul→{target_id}"),
        Action::UseReRoll { use_reroll } => if *use_reroll { "UseReRoll".into() } else { "NoReRoll".into() },
        Action::UseSkill { skill_id, use_skill } => if *use_skill { format!("UseSkill({skill_id:?})") } else { format!("NoSkill({skill_id:?})") },
        Action::SelectPlayer { player_id } => format!("Select({player_id})"),
        Action::UseApothecary { use_apothecary, .. } => if *use_apothecary { "Heal".into() } else { "AcceptInjury".into() },
        _ => format!("{action:?}"),
    }
}

// ── Visual snapshot types ─────────────────────────────────────────────────────

#[derive(serde::Serialize)]
pub struct PlayerSnap {
    pub id: String,
    pub nr: i32,
    pub nm: String,
    pub h: bool,
    pub x: i32,
    pub y: i32,
    pub st: i32,
    pub ma: i32,
    pub ag: i32,
    pub pa: i32,
    pub av: i32,
    pub pos: String,
    pub skls: Vec<String>,
    pub bs: u32,
    pub act: bool,
    pub cur: bool,
}

/// How many options a dumped decision keeps. The agent considers every reachable square, which is
/// over two thousand on an open pitch; a viewer needs the shape of the distribution, not all of it.
const DUMP_OPTION_CAP: usize = 40;

/// One decision, with the board it was made on and the full distribution behind it.
///
/// Written only when `FFB_HEUR_DUMP=<path>` is set. The point of carrying every option and its
/// probability -- rather than just the action taken -- is that the interesting thing to look at is
/// what the agent *considered*: a pick tells you nothing about whether it was forced or a coin flip.
#[derive(serde::Serialize)]
pub struct DecisionRec {
    pub i: usize,
    pub side: String,
    pub prompt: String,
    pub chosen: usize,
    /// The most likely options only - see DUMP_OPTION_CAP. A full activation now offers over two
    /// thousand, and serialising every one of them for every prompt would make the file unusable.
    pub options: Vec<ffb_engine::agent::ScoredOption>,
    /// How many options there really were, and how much probability the kept ones account for.
    pub n_options: usize,
    pub p_shown: f32,
    /// What was actually sent to the engine. Recorded even when `options` is empty: a prompt
    /// answered from the activation plan still DID something, and a reader needs to see what.
    pub taken: String,
    pub snap: GameSnap,
}

#[derive(serde::Serialize)]
pub struct GameSnap {
    pub i: usize,
    pub l: String,
    pub hl: i32,
    pub t: i32,
    pub hp: bool,
    pub hs: i32,
    pub aw: i32,
    pub hr: i32,
    pub ar: i32,
    pub hb: i32,
    pub ab: i32,
    pub bx: Option<i32>,
    pub by: Option<i32>,
    pub bp: bool,
    /// Player who currently holds the ball (on-pitch ball carrier), if any
    pub ball_carrier: Option<String>,
    /// Currently acting player ID + move spent/max for MA display
    pub act_id: Option<String>,
    pub act_ma_spent: i32,
    pub act_ma_max: i32,
    pub ps: Vec<PlayerSnap>,
    pub evs: Vec<ffb_model::events::GameEvent>,
}

fn snap(engine: &GameState, step: usize, label: String,
        evs: Vec<ffb_model::events::GameEvent>) -> GameSnap {
    use ffb_model::enums::PlayerState;
    let g = &engine.game;
    let acting_id: Option<&str> = g.acting_player.player_id.as_deref();
    let turn_nr = if g.home_playing { g.turn_data_home.turn_nr } else { g.turn_data_away.turn_nr };

    // Find ball carrier: player on the ball's square
    let ball_carrier = g.field_model.ball_coordinate
        .filter(|c| c.is_on_pitch() && g.field_model.ball_in_play)
        .and_then(|c| g.field_model.player_at(c))
        .map(|id| id.to_string());

    // Acting player MA info
    let (act_id, act_ma_spent, act_ma_max) = if let Some(pid) = acting_id {
        let ma = g.team_home.player(pid).or_else(|| g.team_away.player(pid))
            .map(|p| p.movement).unwrap_or(0);
        (Some(pid.to_string()), g.acting_player.current_move, ma)
    } else {
        (None, 0, 0)
    };

    let mut ps = Vec::new();
    for is_home in [true, false] {
        let team = if is_home { &g.team_home } else { &g.team_away };
        for p in &team.players {
            let coord = g.field_model.player_coordinates.get(&p.id).copied();
            let state = g.field_model.player_states.get(&p.id).copied().unwrap_or(PlayerState(0));
            let dx = if is_home { -1 } else { 30 };
            let skls: Vec<String> = p.all_skill_ids().map(|s| format!("{s:?}")).collect();
            ps.push(PlayerSnap {
                id: p.id.clone(), nr: p.nr, nm: p.name.clone(), h: is_home,
                x: coord.map(|c| c.x).unwrap_or(dx),
                y: coord.map(|c| c.y).unwrap_or(7),
                st: p.strength, ma: p.movement, ag: p.agility, pa: p.passing, av: p.armour,
                pos: p.position_id.clone(), skls,
                bs: state.base(), act: state.is_active(),
                cur: acting_id == Some(p.id.as_str()),
            });
        }
    }
    GameSnap {
        i: step, l: label, hl: g.half, t: turn_nr, hp: g.home_playing,
        hs: g.game_result.home.score, aw: g.game_result.away.score,
        hr: g.turn_data_home.rerolls, ar: g.turn_data_away.rerolls,
        hb: g.team_home.bribes, ab: g.team_away.bribes,
        bx: g.field_model.ball_coordinate.map(|c| c.x),
        by: g.field_model.ball_coordinate.map(|c| c.y),
        bp: g.field_model.ball_in_play,
        ball_carrier, act_id, act_ma_spent, act_ma_max,
        ps, evs,
    }
}

/// The game of two drafted teams before anything is played (ml/setup_bc viewer input): the
/// teams exactly as every headless run builds them, each side's turn data carrying its team's
/// re-rolls and apothecaries so the record reads like a first kick-off.
pub fn setup_scenario_game(home_roster: &str, away_roster: &str, edition: &str) -> ffb_model::model::game::Game {
    let rules = edition_to_rules(edition);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    let mut game = GameState::new_full_pregame(home, away, rules, 1, BASELINE_SETUP_OPTIONS).game;
    game.half = 1;
    game.turn_data_home.rerolls = game.team_home.rerolls;
    game.turn_data_home.apothecaries = game.team_home.apothecaries;
    game.turn_data_away.rerolls = game.team_away.rerolls;
    game.turn_data_away.apothecaries = game.team_away.apothecaries;
    game
}

/// Run a complete game using RandomAgent for both sides, collecting snapshots after
/// every engine action for HTML replay generation.
pub fn run_visual_game(
    seed: u64,
    home_roster: &str,
    away_roster: &str,
    edition: &str,
) -> Vec<GameSnap> {
    use ffb_engine::agent::Agent;

    let rules = edition_to_rules(edition);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    let mut engine = GameState::new_full_pregame(home, away, rules, seed, BASELINE_SETUP_OPTIONS);

    // Separate agents for home and away so they don't share RNG state.
    let mut home_agent = ffb_engine::agent::RandomAgent::new(seed);
    let mut away_agent = ffb_engine::agent::RandomAgent::new(seed ^ 0xFFFF_FFFF);

    let mut snaps: Vec<GameSnap> = Vec::new();
    let mut idx = 0usize;

    snaps.push(snap(&engine, idx, "Game Start".into(), vec![]));
    idx += 1;

    for _ in 0..200_000 {
        if engine.is_finished() { break; }
        if engine.current_prompt().is_none() { break; }
        let side = engine.active_side();
        let action = if matches!(side, TeamSide::Home) {
            home_agent.act(&engine)
        } else {
            away_agent.act(&engine)
        };
        let label = action_label(&action);
        let evs = engine.apply(side, action).unwrap_or_default();
        snaps.push(snap(&engine, idx, label, evs));
        idx += 1;
    }

    snaps
}

/// Run a complete game using RandomAgent, collecting all GameEvents for coverage reporting.
pub fn run_coverage_game(
    seed: u64,
    home_roster: &str,
    away_roster: &str,
    edition: &str,
) -> (Vec<GameEvent>, i32, i32) {
    use ffb_engine::agent::Agent;

    let rules = edition_to_rules(edition);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    let mut engine = GameState::new_full_pregame(home, away, rules, seed, BASELINE_SETUP_OPTIONS);

    let mut home_agent = ffb_engine::agent::RandomAgent::new(seed);
    let mut away_agent = ffb_engine::agent::RandomAgent::new(seed ^ 0xFFFF_FFFF);

    let mut all_events: Vec<GameEvent> = Vec::new();

    for _ in 0..200_000 {
        if engine.is_finished() { break; }
        if engine.current_prompt().is_none() { break; }
        let side = engine.active_side();
        let action = if matches!(side, TeamSide::Home) {
            home_agent.act(&engine)
        } else {
            away_agent.act(&engine)
        };
        match engine.apply(side, action) {
            Ok(evs) => all_events.extend(evs),
            Err(e) => { eprintln!("engine error seed {seed}: {e}"); break; }
        }
    }

    let score_home = engine.game.game_result.home.score;
    let score_away = engine.game.game_result.away.score;
    (all_events, score_home, score_away)
}

/// Run a complete game using `UniformAgent` (uniform sampling over every legal action,
/// including inducement purchases — unlike `RandomAgent`, which is fixed-response on
/// several pre-game prompts to preserve Java-parity RNG-stream sync). Collects all
/// `GameEvent`s for coverage reporting plus the names of any prompts `UniformAgent`
/// couldn't turn into a real choice (see `UniformAgent::last_unhandled_prompt`).
pub fn run_uniform_game(
    seed: u64,
    home_roster: &str,
    away_roster: &str,
    edition: &str,
) -> (Vec<GameEvent>, i32, i32, Vec<String>) {
    use ffb_engine::agent::{Agent, UniformAgent};

    let rules = edition_to_rules(edition);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    // `GameState::new`/`new_with_options` drive the flattened pregame
    // (`sequences::start_game_sequence()`) that the Java-parity RNG contract depends on —
    // it skips PettyCash/BuyInducements entirely. `new_full_pregame` uses the real,
    // edition-aware generator sequence so PettyCash/BuyInducements actually run; combined
    // with enabling INDUCEMENTS (every option starts disabled — no ruleset-loader hook at
    // this synchronous layer), `StepBuyInducements` now actually fires instead of
    // auto-skipping to DONE. This is the whole point of a "uniform sampling including
    // inducements" run.
    let mut options: Vec<(&str, &str)> = vec![(INDUCEMENTS, "true")];
    options.extend_from_slice(BASELINE_SETUP_OPTIONS);
    let mut engine = GameState::new_full_pregame(home, away, rules, seed, &options);

    let mut home_agent = UniformAgent::new(seed);
    let mut away_agent = UniformAgent::new(seed ^ 0xFFFF_FFFF);

    let mut all_events: Vec<GameEvent> = Vec::new();
    let mut unhandled_prompts: Vec<String> = Vec::new();

    for _ in 0..200_000 {
        if engine.is_finished() { break; }
        if engine.current_prompt().is_none() { break; }
        let side = engine.active_side();
        let action = if matches!(side, TeamSide::Home) {
            let a = home_agent.act(&engine);
            if let Some(p) = home_agent.last_unhandled_prompt.take() { unhandled_prompts.push(p); }
            a
        } else {
            let a = away_agent.act(&engine);
            if let Some(p) = away_agent.last_unhandled_prompt.take() { unhandled_prompts.push(p); }
            a
        };
        match engine.apply(side, action) {
            Ok(evs) => all_events.extend(evs),
            Err(e) => { eprintln!("engine error seed {seed}: {e}"); break; }
        }
    }

    let score_home = engine.game.game_result.home.score;
    let score_away = engine.game.game_result.away.score;
    (all_events, score_home, score_away, unhandled_prompts)
}

/// One-line description of the agent's answer, for the FFB_SEQ decision trace.
fn describe_action(a: &ffb_engine::action::Action) -> String {
    use ffb_engine::action::Action as A;
    match a {
        A::ActivatePlayer { player_id, player_action, block_defender_id } => format!(
            "Activate({player_id}, {player_action:?}{})",
            block_defender_id.as_ref().map(|t| format!(", target={t}")).unwrap_or_default()),
        A::Move { path } => format!(
            "Move({} squares -> {})", path.len(),
            path.last().map(|c| format!("{},{}", c.x, c.y)).unwrap_or_default()),
        A::BlockChoice { die_index, .. } => format!("BlockChoice(die {die_index})"),
        A::PushTo { coord } => format!("PushTo({},{})", coord.x, coord.y),
        A::FollowUp { follow_up } => format!("FollowUp({follow_up})"),
        A::UseReRoll { use_reroll } => format!("UseReRoll({use_reroll})"),
        A::SelectPlayer { player_id } => format!("SelectPlayer({player_id})"),
        A::EndPlayerAction => "EndPlayerAction".into(),
        A::EndTurn => "EndTurn".into(),
        A::PlacePlayer { player_id, coord } => {
            format!("PlacePlayer({player_id} -> {},{})", coord.x, coord.y)
        }
        A::ConfirmSetup => "ConfirmSetup".into(),
        A::KickBall { coord } => format!("KickBall({},{})", coord.x, coord.y),
        A::Touchback { player_id } => format!("Touchback({player_id})"),
        A::Block { defender_id } => format!("Block({defender_id})"),
        A::Stab { defender_id } => format!("Stab({defender_id})"),
        A::Foul { target_id } => format!("Foul({target_id})"),
        A::HandOff { receiver_id } => format!("HandOff({receiver_id})"),
        A::Pass { coord } => format!("Pass(-> {},{})", coord.x, coord.y),
        A::Intercept { attempt } => format!("Intercept({attempt})"),
        A::UseSkill { skill_id, use_skill } => format!("UseSkill({skill_id:?}, {use_skill})"),
        A::CoinChoice { heads } => {
            format!("CoinChoice({})", if *heads { "heads" } else { "tails" })
        }
        A::ReceiveChoice { receive } => {
            format!("ReceiveChoice({})", if *receive { "receive" } else { "kick" })
        }
        A::RaidingPartyTarget { coord } => {
            format!("RaidingPartyTarget({},{})", coord.x, coord.y)
        }
        A::HitAndRun { coord } => match coord {
            Some(c) => format!("HitAndRun({},{})", c.x, c.y),
            None => "HitAndRun(decline)".into(),
        },
        A::Acknowledge => "Acknowledge".into(),
        // Generous, and only a backstop: the arms above cover everything these games produce.
        // The old 48-char cut was a SEQ-trace nicety that silently truncated the dump mid-word.
        other => format!("{other:?}").chars().take(200).collect(),
    }
}

/// The block die faces by name. `Action::BlockChoice` carries only an index, so the face has to
/// come from the prompt that offered it.
fn die_face(d: i32) -> &'static str {
    match d {
        1 => "Skull",
        2 => "Both Down",
        3 | 4 => "Push",
        5 => "Defender Stumbles",
        6 => "Defender Down",
        _ => "?",
    }
}

/// Prompt-variant name, for the per-class timing breakdown.
fn prompt_class(p: &AgentPrompt) -> &'static str {
    match p {
        AgentPrompt::ActivatePlayer { .. } => "ActivatePlayer",
        AgentPrompt::Move { .. } => "Move",
        AgentPrompt::BlockChoice { .. } => "BlockChoice",
        AgentPrompt::BlockChoiceProperties { .. } => "BlockChoiceProperties",
        AgentPrompt::BlockSkillReRoll { .. } => "BlockSkillReRoll",
        AgentPrompt::GazeTarget { .. } => "GazeTarget",
        AgentPrompt::BlitzTarget { .. } => "BlitzTarget",
        AgentPrompt::BlockTarget { .. } => "BlockTarget",
        AgentPrompt::Pushback { .. } => "Pushback",
        AgentPrompt::FollowUp { .. } => "FollowUp",
        AgentPrompt::ReRollOffer { .. } => "ReRollOffer",
        AgentPrompt::SkillUse { .. } => "SkillUse",
        AgentPrompt::Interception { .. } => "Interception",
        AgentPrompt::KickBall => "KickBall",
        AgentPrompt::Touchback { .. } => "Touchback",
        AgentPrompt::CoinChoice { .. } => "CoinChoice",
        AgentPrompt::ReceiveChoice { .. } => "ReceiveChoice",
        AgentPrompt::TeamSetup { .. } => "TeamSetup",
        AgentPrompt::ApothecaryChoice { .. } => "ApothecaryChoice",
        AgentPrompt::PlayerChoice { .. } => "PlayerChoice",
        AgentPrompt::KickoffEventPlacement { .. } => "KickoffEventPlacement",
        _ => "other",
    }
}

/// Run a complete game with `HeuristicAgent` on BOTH sides at the given temperature scale.
///
/// `temp_scale = 1.0` is the §8 table. A very large scale makes every softmax uniform over the
/// **identical** option set, which is the control arm of the §16 experiment: same enumeration,
/// same code path, only the sampling differs.
pub fn run_heuristic_game(
    seed: u64,
    home_roster: &str,
    away_roster: &str,
    edition: &str,
    temp_scale: f32,
    away_scale: Option<f32>,
    mode: ffb_engine::agent::Mode,
    mode_away: ffb_engine::agent::Mode,
    classes_home: &str,
    classes_away: &str,
) -> (Vec<GameEvent>, i32, i32) {
    use ffb_engine::agent::{Agent, ClassMask, HeuristicAgent};
    let mask = |spec: &str| ClassMask::parse(spec).unwrap_or_else(|e| {
        eprintln!("ffb-parity: bad class mask {spec:?}: {e}");
        std::process::exit(2);
    });

    let rules = edition_to_rules(edition);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    let mut options: Vec<(&str, &str)> = vec![(INDUCEMENTS, "true")];
    options.extend_from_slice(BASELINE_SETUP_OPTIONS);
    let mut engine = GameState::new_full_pregame(home, away, rules, seed, &options);

    let mut home_agent = HeuristicAgent::with_classes(seed, temp_scale, mode, mask(classes_home));
    let mut away_agent = HeuristicAgent::with_classes(
        seed ^ 0xFFFF_FFFF, away_scale.unwrap_or(temp_scale), mode_away, mask(classes_away));

    let mut all_events: Vec<GameEvent> = Vec::new();
    // `FFB_HEUR_TIME=1` separates AGENT time from ENGINE time. Wall-clock per game confounds the
    // two badly here: the sharper arms produce ~70% more events per game, so they do more engine
    // work for reasons that have nothing to do with how long scoring takes.
    let timed = std::env::var_os("FFB_HEUR_TIME").is_some();
    let dump_path = std::env::var("FFB_HEUR_DUMP").ok();
    let mut dump: Vec<DecisionRec> = Vec::new();
    let mut agent_ns: u128 = 0;
    let mut engine_ns: u128 = 0;
    let mut decisions: u64 = 0;
    // Per-prompt-class accounting. The arms score identically, so a difference in the AVERAGE
    // cost per decision can only come from a different MIX of decisions -- this is what proves
    // that rather than asserting it. Also a whole-loop timer, so `agent + engine + residual`
    // has to add up to the wall clock and nothing can hide outside the two brackets.
    let mut per_class: std::collections::BTreeMap<&'static str, (u64, u128)> = Default::default();
    // FFB_GIVE_TRACE: was the give the ONLY way that touchdown could happen?
    //
    // A touchdown after a hand-off or a pass is not evidence the give earned it - the carrier may
    // have been able to walk it in himself. The counterfactual that matters is the thrower's
    // position AT THE START OF HIS TEAM'S TURN: if the endzone was already within his own
    // movement plus two rushes, running was available and the give was a stylistic choice. If it
    // was not, the give created a touchdown that no amount of running could have produced.
    //
    // The event stream cannot answer this - it carries no coordinates for the thrower - so the
    // reach has to be snapshotted at every turn change, before any movement happens, and looked
    // up when the give resolves.
    let give_trace = std::env::var_os("FFB_GIVE_TRACE").is_some();
    let mut turn_reach: std::collections::HashMap<String, (i32, i32)> = Default::default();
    let mut turn_key: Option<(String, i32)> = None;
    let loop_start = std::time::Instant::now();
    for _ in 0..200_000 {
        if engine.is_finished() { break; }
        if engine.current_prompt().is_none() { break; }
        let side = engine.active_side();
        let class: &'static str = if timed {
            match engine.current_prompt() {
                Some(p) => prompt_class(p),
                None => "none",
            }
        } else {
            ""
        };
        let seq = std::env::var_os("FFB_SEQ").is_some();
        let seq_class: &'static str = if seq {
            engine.current_prompt().map(prompt_class).unwrap_or("none")
        } else {
            ""
        };
        // The snapshot has to be taken BEFORE the action is applied: the picture must show the
        // board the agent was looking at when it scored, not the board its choice produced.
        let pre_snap = if dump_path.is_some() {
            Some(snap(&engine, dump.len(), String::new(), Vec::new()))
        } else {
            None
        };
        let dump_prompt: String = if dump_path.is_some() {
            engine.current_prompt().map(prompt_class).unwrap_or("none").to_string()
        } else {
            String::new()
        };
        let dump_dice: Option<Vec<i32>> = if dump_path.is_some() {
            match engine.current_prompt() {
                Some(AgentPrompt::BlockChoice { dice, .. }) => Some(dice.clone()),
                _ => None,
            }
        } else {
            None
        };
        if give_trace {
            let g = &engine.game;
            let home_turn = matches!(side, TeamSide::Home);
            let td = if home_turn { &g.turn_data_home } else { &g.turn_data_away };
            let key = (format!("{:?}", side), td.turn_nr);
            if turn_key.as_ref() != Some(&key) {
                // New team turn: record every player's distance to the endzone he is attacking and
                // his own reach, BEFORE he has moved a square this turn.
                turn_key = Some(key);
                turn_reach.clear();
                for (pid, c) in g.field_model.player_coordinates.iter() {
                    if let Some(pl) = g.player(pid) {
                        let ez = if home_turn { 25 } else { 0 };
                        let d = (c.x - ez).abs();
                        let reach = pl.movement_with_modifiers() + 2;
                        turn_reach.insert(pid.clone(), (d, reach));
                    }
                }
            }
        }
        let t0 = if timed { Some(std::time::Instant::now()) } else { None };
        let action = if matches!(side, TeamSide::Home) {
            home_agent.act(&engine)
        } else {
            away_agent.act(&engine)
        };
        if let Some(sn) = pre_snap {
            let ag = if matches!(side, TeamSide::Home) { &home_agent } else { &away_agent };
            // Keep the most likely options and the one actually taken; report the rest as a total.
            let mut idx: Vec<usize> = (0..ag.last_options.len()).collect();
            idx.sort_by(|&a, &b| {
                ag.last_options[b].p
                    .partial_cmp(&ag.last_options[a].p)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.cmp(&b))
            });
            idx.truncate(DUMP_OPTION_CAP);
            if !idx.contains(&ag.last_chosen) && ag.last_chosen < ag.last_options.len() {
                idx.pop();
                idx.push(ag.last_chosen);
            }
            let kept_chosen = idx.iter().position(|&j| j == ag.last_chosen).unwrap_or(0);
            let kept: Vec<_> = idx.iter().map(|&j| ag.last_options[j].clone()).collect();
            let p_shown: f32 = kept.iter().map(|o| o.p).sum();
            dump.push(DecisionRec {
                i: dump.len(),
                side: format!("{:?}", side).to_lowercase(),
                prompt: dump_prompt,
                chosen: kept_chosen,
                options: kept,
                n_options: ag.last_options.len(),
                p_shown,
                taken: {
                    let mut t = describe_action(&action);
                    if let (Some(dice), ffb_engine::action::Action::BlockChoice { die_index, .. }) =
                        (&dump_dice, &action)
                    {
                        if let Some(d) = dice.get(*die_index) {
                            t = format!("BlockChoice(die {die_index} = {})", die_face(*d));
                        }
                    }
                    t
                },
                snap: sn,
            });
        }
        if seq {
            eprintln!("SEQ {:>6} {:<22} -> {}", format!("{:?}", side), seq_class,
                      describe_action(&action));
        }
        if let Some(t) = t0 {
            let d = t.elapsed().as_nanos();
            agent_ns += d;
            decisions += 1;
            let e = per_class.entry(class).or_insert((0, 0));
            e.0 += 1;
            e.1 += d;
        }
        let t1 = if timed { Some(std::time::Instant::now()) } else { None };
        let r = engine.apply(side, action);
        if let Some(t) = t1 { engine_ns += t.elapsed().as_nanos(); }
        match r {
            Ok(evs) => {
                if give_trace {
                    for e in &evs {
                        let (kind, thrower) = match e {
                            GameEvent::HandOver { from_id, .. } => ("handoff", Some(from_id.clone())),
                            GameEvent::PassRoll { player_id, .. } => ("pass", Some(player_id.clone())),
                            _ => ("", None),
                        };
                        // Touchdown and turn-end markers, so the correlation can be done from this
                        // one stream: a give "converted" if a touchdown by the giving side follows
                        // it before that side's turn ends.
                        match e {
                            GameEvent::Touchdown { player_id, .. } =>
                                eprintln!("GTD scorer={player_id}"),
                            GameEvent::TurnEnd { team_id, turn_nr } =>
                                eprintln!("GEND team={team_id} turn={turn_nr}"),
                            _ => {}
                        }
                        if let Some(tid) = thrower {
                            let (d, reach) = turn_reach.get(&tid).copied().unwrap_or((-1, -1));
                            // in_range: the thrower could have reached the endzone himself, from
                            // where he stood when the turn began.
                            let in_range = d >= 0 && d <= reach;
                            eprintln!(
                                "GIVE kind={kind} thrower={tid} d_turn_start={d} reach={reach} in_range={in_range}"
                            );
                        }
                    }
                }
                all_events.extend(evs)
            }
            Err(e) => { eprintln!("engine error seed {seed}: {e}"); break; }
        }
    }
    if let Some(path) = &dump_path {
        let mut out = String::new();
        for r in &dump {
            out.push_str(&serde_json::to_string(r).unwrap_or_default());
            out.push('\n');
        }
        std::fs::write(path, out).expect("write heuristic dump");
        eprintln!("HDUMP {} decisions -> {}", dump.len(), path);
    }
    if timed {
        let total_ns = loop_start.elapsed().as_nanos();
        let residual = total_ns.saturating_sub(agent_ns + engine_ns);
        eprintln!(
            "HTOTAL seed={seed} loop_ms={:.1} agent_ms={:.1} engine_ms={:.1}              residual_ms={:.1} residual_pct={:.2}%",
            total_ns as f64 / 1e6,
            agent_ns as f64 / 1e6,
            engine_ns as f64 / 1e6,
            residual as f64 / 1e6,
            100.0 * residual as f64 / total_ns.max(1) as f64,
        );
        for (k, (n, ns)) in &per_class {
            eprintln!(
                "HCLASS seed={seed} class={k} n={n} total_ms={:.2} us_each={:.1}",
                *ns as f64 / 1e6,
                *ns as f64 / 1e3 / (*n).max(1) as f64,
            );
        }
        eprintln!(
            "HTIME seed={seed} decisions={decisions} agent_ms={:.1} engine_ms={:.1}              agent_us_per_decision={:.1} agent_share={:.1}%",
            agent_ns as f64 / 1e6,
            engine_ns as f64 / 1e6,
            agent_ns as f64 / 1e3 / decisions.max(1) as f64,
            100.0 * agent_ns as f64 / (agent_ns + engine_ns).max(1) as f64,
        );
    }

    let score_home = engine.game.game_result.home.score;
    let score_away = engine.game.game_result.away.score;
    (all_events, score_home, score_away)
}

/// 1:1 with Java `ParityRunner.resetCurrentTeam(Game)` (ffb-ai, harness): before a team sets up,
/// EVERY player of that team is re-boxed in `team.getPlayers()` order --
///
/// ```java
/// for (Player<?> p : team.getPlayers()) {
///     PlayerState ps = fm.getPlayerState(p);
///     if (ps.canBeSetUpNextDrive()) {
///         fm.setPlayerState(p, ps.changeBase(PlayerState.RESERVE));
///         UtilBox.putPlayerIntoBox(game, p);
///     } else {
///         UtilBox.putPlayerIntoBox(game, p);
///     }
/// }
/// ```
///
/// `putPlayerIntoBox` removes the player and gives him the FIRST FREE row of his state's column,
/// so a column with a gap is refilled in TEAM order, not in row order. The gap comes from bb2016
/// `StepEndTurn.removeUsedSecretWeapons`, which bans a Secret Weapon that is already a casualty
/// (BH -> BANNED, no `refreshBoxes`): the BH column keeps rows 1,2 and the lower-numbered of the
/// two then takes row 0. Rust used to box only the non-settable players still ON THE PITCH and
/// left the rest to `refresh_boxes`, which packs in row order (bb2016 goblin v goblin seed 4,
/// i=63: client view `playerCoordinate` java=[32, 0] rust=[32, 1]).
///
/// A player without a state entry is skipped: Java always has one, and `put_player_into_box`
/// has no column for it.
pub(crate) fn reset_current_team(game: &mut ffb_model::model::game::Game, team_id: &str) {
    use ffb_model::enums::PS_RESERVE;
    use ffb_model::util::util_box::UtilBox;
    let player_ids: Vec<String> = {
        let team = if team_id == game.team_home.id { &game.team_home } else { &game.team_away };
        team.players.iter().map(|p| p.id.clone()).collect()
    };
    for pid in player_ids {
        let Some(ps) = game.field_model.player_state(&pid) else { continue };
        if ps.can_be_set_up_next_drive() {
            game.field_model.set_player_state(&pid, ps.change_base(PS_RESERVE));
        }
        UtilBox::put_player_into_box(game, &pid);
    }
}

#[cfg(test)]
mod reset_current_team_tests {
    use super::*;
    use ffb_model::enums::{PlayerState, PS_BADLY_HURT, PS_BANNED, PS_RESERVE, PS_STANDING};
    use ffb_model::model::game::Game;
    use ffb_model::types::{FieldCoordinate, BAN_AWAY_X, BH_AWAY_X, RSV_AWAY_X, RSV_HOME_X};
    use ffb_model::util::util_box::UtilBox;

    fn game() -> Game {
        let home = make_team("lineman", "home", "bb2016");
        let away = make_team("lineman", "away", "bb2016");
        assert!(home.players.len() >= 11 && away.players.len() >= 11);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Java `ParityRunner.resetCurrentTeam` + `UtilBox.putPlayerIntoBox` ("remove, then the first
    /// free row"): BH column [nr5, nr11, nr1] loses nr5 to a Secret Weapon ban, leaving rows 1
    /// (nr11) and 2 (nr1). In team order nr1 is re-boxed first and takes row 0; nr11 is removed
    /// from row 1 and gets row 1 back. `refresh_boxes` alone would give nr11 row 0.
    #[test]
    fn a_gap_in_a_casualty_column_is_refilled_in_team_order() {
        let mut g = game();
        let ids: Vec<String> = g.team_away.players.iter().map(|p| p.id.clone()).collect();
        let (p1, p5, p11) = (ids[0].clone(), ids[4].clone(), ids[10].clone());
        for pid in &ids {
            g.field_model.set_player_state(pid, PlayerState::new(PS_RESERVE));
            UtilBox::put_player_into_box(&mut g, pid);
        }
        for pid in [&p5, &p11, &p1] {
            g.field_model.set_player_state(pid, PlayerState::new(PS_BADLY_HURT));
            UtilBox::put_player_into_box(&mut g, pid);
        }
        assert_eq!(g.field_model.player_coordinate(&p1), Some(FieldCoordinate::new(BH_AWAY_X, 2)));
        // bb2016 removeUsedSecretWeapons: BANNED + putPlayerIntoBox, no refreshBoxes.
        g.field_model.set_player_state(&p5, PlayerState::new(PS_BANNED));
        UtilBox::put_player_into_box(&mut g, &p5);

        let team_id = g.team_away.id.clone();
        reset_current_team(&mut g, &team_id);

        assert_eq!(g.field_model.player_coordinate(&p1), Some(FieldCoordinate::new(BH_AWAY_X, 0)));
        assert_eq!(g.field_model.player_coordinate(&p11), Some(FieldCoordinate::new(BH_AWAY_X, 1)));
        assert_eq!(g.field_model.player_coordinate(&p5), Some(FieldCoordinate::new(BAN_AWAY_X, 0)));
        // A second pass changes nothing (no gap is left below any player).
        reset_current_team(&mut g, &team_id);
        assert_eq!(g.field_model.player_coordinate(&p1), Some(FieldCoordinate::new(BH_AWAY_X, 0)));
        assert_eq!(g.field_model.player_coordinate(&p11), Some(FieldCoordinate::new(BH_AWAY_X, 1)));
    }

    /// Java's settable branch: `changeBase(RESERVE)` + `putPlayerIntoBox` for every
    /// `canBeSetUpNextDrive()` player of the CURRENT team; a casualty still on the pitch is boxed
    /// by its state; the other team is not touched.
    #[test]
    fn settable_players_go_back_to_reserve_and_only_the_named_team_is_touched() {
        let mut g = game();
        let h1 = g.team_home.players[0].id.clone();
        let h2 = g.team_home.players[1].id.clone();
        let a1 = g.team_away.players[0].id.clone();
        g.field_model.set_player_state(&h1, PlayerState::new(PS_STANDING));
        g.field_model.set_player_coordinate(&h1, FieldCoordinate::new(5, 5));
        g.field_model.set_player_state(&h2, PlayerState::new(PS_BADLY_HURT));
        g.field_model.set_player_coordinate(&h2, FieldCoordinate::new(6, 6));
        g.field_model.set_player_state(&a1, PlayerState::new(PS_STANDING));
        g.field_model.set_player_coordinate(&a1, FieldCoordinate::new(20, 5));

        let team_id = g.team_home.id.clone();
        reset_current_team(&mut g, &team_id);

        assert_eq!(g.field_model.player_state(&h1).unwrap().base(), PS_RESERVE);
        assert_eq!(g.field_model.player_coordinate(&h1), Some(FieldCoordinate::new(RSV_HOME_X, 0)));
        assert_eq!(g.field_model.player_state(&h2).unwrap().base(), PS_BADLY_HURT);
        assert_eq!(g.field_model.player_coordinate(&h2).unwrap().x, ffb_model::types::BH_HOME_X);
        assert_eq!(g.field_model.player_coordinate(&a1), Some(FieldCoordinate::new(20, 5)));
        assert_ne!(g.field_model.player_coordinate(&a1).unwrap().x, RSV_AWAY_X);
    }
}

#[cfg(test)]
mod baseline_option_tests {
    use super::BASELINE_SETUP_OPTIONS;
    use ffb_model::option::game_option_id::MB_STACKS_AGAINST_CHAINSAW;

    /// Regression (goblin seed 99): the parity game must enable mbStacksAgainstChainsaw to match
    /// Java's runtime (a knocked-down Chainsaw wielder's own chainsaw AND the opponent's Mighty Blow
    /// both apply to its fall armour). Dropping this reverts a fallen Looney's KO to a prone-only
    /// result and desyncs the shared dice stream.
    #[test]
    fn baseline_enables_mb_stacks_against_chainsaw() {
        assert!(
            BASELINE_SETUP_OPTIONS.iter().any(|(k, v)| *k == MB_STACKS_AGAINST_CHAINSAW && *v == "true"),
            "BASELINE_SETUP_OPTIONS must set mbStacksAgainstChainsaw=true to match Java parity",
        );
    }

    /// §U1.8: the harness's options follow u14head UtilServerStartGame.addDefaultGameOptions
    /// (:322-324 bombBouncesOnEmptySquares false from c9f8dc6b4, :325-327 pastries max 5) the same
    /// way the engine's `add_default_game_options` does; 3.2.0 adds neither.
    #[test]
    fn revision_options_follow_the_head_default_game_options() {
        use ffb_model::model::game::Game;
        use ffb_model::model::server_revision::ServerRevision;
        for tag in ["base", "0909", "1121", "u14head"] {
            let rev = ServerRevision::at(tag).unwrap();
            let mut game = Game::new(crate::runner::make_team("goblin", "home", "bb2025"),
                crate::runner::make_team("goblin", "away", "bb2025"), ffb_model::enums::Rules::Bb2025);
            game.server_revision = rev;
            ffb_engine::util::util_server_start_game::UtilServerStartGame::add_default_game_options(&mut game);
            for (k, v) in super::revision_setup_options(rev) {
                assert_eq!(game.options.get(k), Some(v), "{tag} {k}");
            }
            for k in [ffb_model::option::game_option_id::BOMB_BOUNCES_ON_EMPTY_SQUARES,
                      ffb_model::option::game_option_id::INDUCEMENT_BRETONNIAN_PASTRIES_MAX] {
                assert_eq!(game.options.get(k).is_some(), super::revision_setup_options(rev).iter().any(|(n, _)| *n == k),
                    "{tag} {k}");
            }
        }
        assert!(super::revision_setup_options(ServerRevision::base()).is_empty());
    }
}

#[cfg(test)]
mod team_file_tests {
    use super::*;

    fn teams_root() -> std::path::PathBuf {
        for c in ["data/teams", "../data/teams", "../../data/teams"] {
            let p = std::path::Path::new(c);
            if p.exists() { return p.to_path_buf(); }
        }
        panic!("data/teams not found from test cwd");
    }

    /// Validate every hand-drafted team spec (data/teams/) against the drafting rules and
    /// heuristics documented in docs/TEAM_DRAFTS_*.md: 11-16 players within position quantity
    /// caps, >=2 rerolls <= roster max, spend <= 1,100,000, team_value per UtilTeamValue, and
    /// both sides materialize through make_team_from_file.
    /// BACKLOG §M phase 2: every SKILLED squad (data/teams_skills, scripts/draft_skill_squads.py)
    /// loads strictly (an unresolved advancement is an error), keeps its base squad's players,
    /// and obeys Tier-1 Matched Play: <= 1 advancement per player, <= 6 skill points (Primary 1,
    /// Secondary 2), <= 1 Secondary, <= 4 Elite skills; each advancement lands in extra_skills.
    #[test]
    fn all_skilled_squads_load_and_obey_matched_play_limits() {
        let mut n = 0;
        for ed in ["bb2016", "bb2020", "bb2025"] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/teams_skills").join(ed);
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let Some(squad) = name.strip_prefix("team_").and_then(|s| s.strip_suffix(".json")) else { continue };
                let spec: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(e.path()).unwrap()).unwrap();
                let base = spec["skilled_from"].as_str().unwrap_or_else(|| panic!("{ed}/{squad}: no skilled_from"));
                // U4.3 (12-14): a second squad of one base carries a tag, `<base>_<tag>_sk`
                // (bb2016 ogre_ktm_sk, bb2020 dark_elf_stabmb_sk).
                assert!(squad == format!("{base}_sk")
                        || (squad.starts_with(&format!("{base}_")) && squad.ends_with("_sk")),
                    "{ed}/{squad}: name must be <base>_sk or <base>_<tag>_sk");
                let (mut points, mut secondary, mut elite, mut captains) = (0, 0, 0, 0);
                for pl in spec["players"].as_array().unwrap() {
                    let Some(sk) = pl.get("skills").and_then(|s| s.as_array()) else { continue };
                    // §M 2b(l): the BB2025 Team Captain special rule is not an advancement -- the
                    // nominated non-Big-Guy gains `Team Captain` + `Pro` free (one per squad).
                    if pl["advancement"] == "team_captain" {
                        assert_eq!(ed, "bb2025", "{squad}: Team Captain is a BB2025 rule");
                        assert_eq!(sk, &vec![serde_json::json!("Team Captain"), serde_json::json!("Pro")],
                            "{ed}/{squad} nr {}: a captain carries exactly Team Captain + Pro", pl["nr"]);
                        captains += 1;
                        continue;
                    }
                    assert_eq!(sk.len(), 1, "{ed}/{squad} nr {}: one advancement per player", pl["nr"]);
                    let primary = pl["advancement"] == "primary";
                    points += if primary { 1 } else { 2 };
                    secondary += (!primary) as i32;
                    let nm = sk[0].get("name").and_then(|v| v.as_str()).or(sk[0].as_str()).unwrap();
                    elite += ["Block", "Dodge", "Guard", "Mighty Blow"].contains(&nm) as i32;
                }
                assert!(points <= 6 && secondary <= 1 && elite <= 4 && captains <= 1,
                    "{ed}/{squad}: points {points}, secondary {secondary}, elite {elite}, captains {captains}");
                let team = make_team_from_file(squad, "home", ed).unwrap_or_else(|e| panic!("{ed}/{squad}: {e}"));
                let extras: usize = team.players.iter().map(|p| p.extra_skills.len()).sum();
                assert!(extras > 0, "{ed}/{squad}: no advancement reached extra_skills");
                // §M 2b(q): BB2025 Violent Innovator -- "A player can only have this Skill if they
                // have a Trait that allows them to perform a Special Action" (rules/core_rules/
                // 08_skills_and_traits.md :204; scripts/draft_skill_squads.py PREREQ).
                {
                    use ffb_model::enums::SkillId as S;
                    const SPECIAL_ACTION_TRAITS: [S; 8] = [S::BallAndChain, S::Bombardier, S::BreatheFire,
                        S::Chainsaw, S::HypnoticGaze, S::KickTeamMate, S::ProjectileVomit, S::Stab];
                    for p in &team.players {
                        if p.extra_skills.iter().any(|sw| sw.skill_id == S::ViolentInnovator) {
                            assert!(p.starting_skills.iter().any(|sw| SPECIAL_ACTION_TRAITS.contains(&sw.skill_id)),
                                "{ed}/{squad} nr {}: Violent Innovator without a Special Action trait", p.nr);
                        }
                    }
                }
                n += 1;
            }
        }
        assert!(n >= 100, "expected the ~110 skilled squads, found {n}");
    }

    /// BACKLOG §M phase 2b(h): every stat-increase squad (data/teams_stats, `<base>_st`) loads,
    /// and each improvement moved exactly its stat by one step the way the Java
    /// `*IncreaseBehaviour` PlayerModifier does (AG/PA are target numbers from BB2020 on; a "-"
    /// PA becomes 6+); every other stat equals the position's.
    #[test]
    fn stat_increase_squads_apply_the_java_player_modifiers() {
        let mut n = 0;
        for ed in ["bb2016", "bb2020", "bb2025"] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/teams_stats").join(ed);
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let Some(squad) = name.strip_prefix("team_").and_then(|s| s.strip_suffix(".json")) else { continue };
                let team = make_team_from_file(squad, "home", ed).unwrap_or_else(|e| panic!("{ed}/{squad}: {e}"));
                let mut improved = 0;
                for p in &team.players {
                    let base = [p.position_movement, p.position_strength, p.position_agility, p.position_passing, p.position_armour];
                    let mut want = base;
                    for s in &p.extra_skills {
                        improved += 1;
                        let tn = ed != "bb2016";
                        match s.skill_id {
                            SkillId::MovementIncrease => want[0] += 1,
                            SkillId::StrengthIncrease => want[1] += 1,
                            SkillId::AgilityIncrease => want[2] += if tn { -1 } else { 1 },
                            SkillId::PassingIncrease => want[3] = if want[3] <= 0 { 6 } else { want[3] - 1 },
                            SkillId::ArmourIncrease => want[4] += 1,
                            other => panic!("{ed}/{squad} nr {}: {other:?} is not a stat increase", p.nr),
                        }
                    }
                    assert_eq!([p.movement, p.strength, p.agility, p.passing, p.armour], want,
                        "{ed}/{squad} nr {}", p.nr);
                }
                assert!(improved >= 4, "{ed}/{squad}: only {improved} improvements loaded");
                n += 1;
            }
        }
        assert_eq!(n, 6, "expected the 6 stat-increase squads");
    }

    /// Java UtilTeamValue.findTeamValue (:15-33) over `team_lineman_parity_{home,away}.xml` +
    /// `roster_lineman_parity.xml`: 3 x 50,000 re-rolls + fan factor 5 x 10,000 + 1 apothecary x
    /// 50,000 + 11 linemen x 50,000 = 800,000 (Java's state hash for the default tier-2 gate).
    #[test]
    fn the_synthetic_lineman_team_carries_the_java_team_value() {
        let team = make_lineman_team("home", "lineman");
        assert_eq!(team.players.len(), 11);
        assert_eq!(team.team_value, 800_000);
    }

    /// Java GameCache.updateRoster recomputes a team's value with UtilTeamValue.findTeamValue, which
    /// adds each improvement's `Skill.getCost(player)`: +MA 30k (common); +ST 50k / 80k / 60k
    /// (bb2016 / bb2020 / bb2025); +AG 40k (mixed bb2016, bb2020) / 30k (bb2025); +PA 30k (bb2020)
    /// / 20k (bb2025); +AV 30k (bb2016) / 10k (mixed bb2020, bb2025). The Rust TeamResult value comes
    /// from the squad file, so the file must carry it (cert17: all 6 squads 0/10 at step 1).
    #[test]
    fn stat_increase_squads_carry_the_java_team_value() {
        let cost = |ed: &str, s: SkillId| -> i32 {
            match (ed, s) {
                (_, SkillId::MovementIncrease) => 30_000,
                ("bb2016", SkillId::StrengthIncrease) => 50_000,
                ("bb2020", SkillId::StrengthIncrease) => 80_000,
                (_, SkillId::StrengthIncrease) => 60_000,
                ("bb2025", SkillId::AgilityIncrease) => 30_000,
                (_, SkillId::AgilityIncrease) => 40_000,
                ("bb2020", SkillId::PassingIncrease) => 30_000,
                (_, SkillId::PassingIncrease) => 20_000,
                ("bb2016", SkillId::ArmourIncrease) => 30_000,
                (_, SkillId::ArmourIncrease) => 10_000,
                (_, other) => panic!("{other:?} is not a stat increase"),
            }
        };
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut n = 0;
        for ed in ["bb2016", "bb2020", "bb2025"] {
            for base in ["dwarf", "human"] {
                let read = |p: std::path::PathBuf| -> serde_json::Value {
                    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?}: {e}"))).unwrap()
                };
                let st = read(data.join("teams_stats").join(ed).join(format!("team_{base}_st.json")));
                let base_tv = read(data.join("teams").join(ed).join(format!("team_{base}.json")))["team_value"].as_i64().unwrap() as i32;
                let team = make_team_from_file(&format!("{base}_st"), "home", ed).unwrap();
                let added: i32 = team.players.iter().flat_map(|p| p.extra_skills.iter()).map(|s| cost(ed, s.skill_id)).sum();
                assert_eq!(st["team_value"].as_i64().unwrap() as i32, base_tv + added, "{ed}/{base}_st");
                n += 1;
            }
        }
        assert_eq!(n, 6);
    }

    #[test]
    fn all_hand_drafted_team_files_are_legal() {
        // All THREE editions. This used to iterate ["bb2016", "bb2025"], leaving every one of
        // the 40 bb2020 squads unchecked by any test in the repo -- only the Python validator
        // saw them (docs/PARITY_COVERAGE_REQUIREMENTS.md sec.19).
        for edition in ["bb2016", "bb2020", "bb2025"] {
            let rosters = match edition {
                "bb2016" => bb2016_rosters(),
                "bb2020" => bb2020_rosters(),
                _ => bb2025_rosters(),
            };
            let dir = teams_root().join(edition);
            let mut checked = 0;
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") { continue; }
                let race = path.file_stem().unwrap().to_str().unwrap()
                    .strip_prefix("team_").unwrap().to_string();
                let spec: TeamFileJson = serde_json::from_str(
                    &std::fs::read_to_string(&path).unwrap()).unwrap();
                let roster = rosters.iter().find(|r| r.id == spec.roster_id)
                    .unwrap_or_else(|| panic!("{edition}/{race}: roster id {} missing", spec.roster_id));

                let n = spec.players.len();
                assert!((11..=16).contains(&n), "{edition}/{race}: {n} players");
                assert!(spec.rerolls >= 2, "{edition}/{race}: fewer than 2 rerolls");
                assert!(spec.rerolls <= roster.max_rerolls, "{edition}/{race}: rerolls over roster max");

                let mut players_cost = 0i32;
                let mut counts: std::collections::HashMap<&str, i32> = Default::default();
                for pl in &spec.players {
                    let pos = roster.positions.iter().find(|p| p.id == pl.position_id)
                        .unwrap_or_else(|| panic!("{edition}/{race}: unknown position {}", pl.position_id));
                    players_cost += pos.cost;
                    *counts.entry(pos.id.as_str()).or_default() += 1;
                }
                for (pid, cnt) in &counts {
                    let q = roster.positions.iter().find(|p| p.id == *pid).unwrap().quantity;
                    assert!(*cnt <= q, "{edition}/{race}: {cnt}x {pid} exceeds quantity cap {q}");
                }

                // R6 staff bounds: 0-6 assistant coaches and 0-6 cheerleaders at 10,000 each,
                // at most one apothecary, and only where the roster may hire one.
                assert!((0..=6).contains(&spec.assistant_coaches),
                    "{edition}/{race}: {} assistant coaches", spec.assistant_coaches);
                assert!((0..=6).contains(&spec.cheerleaders),
                    "{edition}/{race}: {} cheerleaders", spec.cheerleaders);
                assert!((0..=1).contains(&spec.apothecaries),
                    "{edition}/{race}: {} apothecaries", spec.apothecaries);
                assert!(spec.apothecaries == 0 || roster.apothecary,
                    "{edition}/{race}: apothecary on a roster that may not hire one");

                // R6 fans, per edition -- getting this wrong is sec.19 defects 4 and 5.
                // bb2016 CRP: Fan Factor 0-9 at 10,000, and it COUNTS in Team Value.
                // bb2020 exhibition: Dedicated Fans start at 0, up to 6, at 10,000 each.
                // bb2025 matched play: Dedicated Fans start at 1, up to 3, at 5,000 each.
                let (fans_cost, fans_in_tv) = match edition {
                    "bb2016" => {
                        assert!((0..=9).contains(&spec.fan_factor),
                            "{edition}/{race}: fan factor {}", spec.fan_factor);
                        assert_eq!(spec.dedicated_fans, 0,
                            "{edition}/{race}: bb2016 has no Dedicated Fans");
                        (spec.fan_factor * 10_000, true)
                    }
                    "bb2020" => {
                        assert!((0..=6).contains(&spec.dedicated_fans),
                            "{edition}/{race}: dedicated fans {}", spec.dedicated_fans);
                        assert_eq!(spec.fan_factor, 0,
                            "{edition}/{race}: bb2020 has no Fan Factor");
                        (spec.dedicated_fans * 10_000, false)
                    }
                    _ => {
                        assert!((1..=3).contains(&spec.dedicated_fans),
                            "{edition}/{race}: dedicated fans {}", spec.dedicated_fans);
                        assert_eq!(spec.fan_factor, 0,
                            "{edition}/{race}: bb2025 has no Fan Factor");
                        ((spec.dedicated_fans - 1).max(0) * 5_000, false)
                    }
                };

                let apo_cost = spec.apothecaries * 50_000;
                let staff_cost = (spec.assistant_coaches + spec.cheerleaders) * 10_000;
                let spend = players_cost + spec.rerolls * roster.reroll_cost + apo_cost
                    + staff_cost + fans_cost;
                assert!(spend <= 1_100_000, "{edition}/{race}: spend {spend} over 1.1M budget");
                assert_eq!(spend + spec.treasury, 1_100_000,
                    "{edition}/{race}: spend {spend} + treasury {} != 1.1M", spec.treasury);

                // Java UtilTeamValue.findTeamValue, 1:1: rerolls*rrCost + fanFactor*10k
                // + assistantCoaches*10k + cheerleaders*10k + apothecaries*50k + player costs.
                // Dedicated Fans are NOT part of TV; Fan Factor is.
                let tv = spec.rerolls * roster.reroll_cost + apo_cost + staff_cost + players_cost
                    + if fans_in_tv { fans_cost } else { 0 };
                assert_eq!(spec.team_value, tv, "{edition}/{race}: team_value mismatch");

                // No stars anywhere. A star on a Team Draft List is an Inducement, needing
                // gold AND Skill Points in Matched Play, and a mirror match has no inducement
                // gold at all (sec.19 defect 1). The key must be ABSENT, not merely empty.
                let raw: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(&path).unwrap()).unwrap();
                assert!(raw.get("stars").is_none(),
                    "{edition}/{race}: spec carries a 'stars' list -- stars are Inducements,                      see docs/PARITY_COVERAGE_REQUIREMENTS.md sec.19");

                for side in ["home", "away"] {
                    let team = make_team_from_file(&race, side, edition)
                        .unwrap_or_else(|e| panic!("{edition}/{race}/{side}: {e}"));
                    assert_eq!(team.players.len(), n, "{edition}/{race}/{side}: player count");
                    assert_eq!(team.rerolls, spec.rerolls);
                    assert_eq!(team.dedicated_fans, spec.dedicated_fans);
                    assert_eq!(team.assistant_coaches, spec.assistant_coaches);
                    assert_eq!(team.cheerleaders, spec.cheerleaders);
                }
                checked += 1;
            }
            // 110 cells: 29 bb2016 + 40 bb2020 + 41 bb2025. bb2020 lost
            // team_chaos_pact_renegadetroll.json in the 2026-09-10 re-draft: it existed to
            // work around a group Big-Guy cap that the rules do not impose on a roster with no
            // official page, so the base squad now fields all four Big Guys itself and the
            // variant had become an exact duplicate of it (sec.19).
            let want = match edition { "bb2016" => 29, "bb2020" => 40, _ => 41 };
            assert_eq!(checked, want, "{edition}: expected {want} team files, found {checked}");
        }
    }
}

/// The coverage squads added for PARITY_COVERAGE_REQUIREMENTS §8 must build their REAL roster.
///
/// `make_team` ends in `unwrap_or_else(|_| make_lineman_team(..))`, so a typo'd roster_id or
/// position_id yields an all-lineman team that STILL produces perfectly matched parity games —
/// a green gate on nothing. This bit the FUMBBL variants once (see `fumbbl_roster_tests`).
/// These tests therefore go through the live `make_team` path and assert, per squad:
///   * the exact fielded position_id multiset (fallback players are all `position_id == "lineman"`)
///   * every player's stat line equals its roster position's (fallback is uniformly 6/3/3/4/8)
///   * a fingerprint positional carries a fingerprint starting skill (fallback has none)
///   * R2/R4: every positional of the roster is fielded by the cell's squad set
#[cfg(test)]
mod coverage_squad_tests {
    use super::*;
    use ffb_model::enums::SkillId;

    /// (edition, squad CLI name, roster race, fingerprint position, fingerprint skill)
    const SQUADS: &[(&str, &str, &str, &str, SkillId)] = &[
        ("bb2025", "black_orc", "black_orc", "blackorc.trained_troll", SkillId::AlwaysHungry),
        ("bb2025", "gnome", "gnome", "gnome.woodland_fox", SkillId::MyBall),
        ("bb2025", "imperial_nobility", "imperial_nobility", "imperialnobility.ogre", SkillId::BoneHead),
        ("bb2025", "khorne", "khorne", "khorne.bloodspawn", SkillId::UnchannelledFury),
        ("bb2025", "old_world_alliance_ogre", "old_world_alliance", "oldworldalliance.ogre", SkillId::BoneHead),
        ("bb2025", "old_world_alliance_treeman", "old_world_alliance", "oldworldalliance.altern_forest_treeman", SkillId::TakeRoot),
        ("bb2025", "snotling", "snotling", "snotling.trained_troll", SkillId::AlwaysHungry),
        ("bb2025", "bretonnian", "bretonnian", "bretonnian.grail_knight", SkillId::Dauntless),
        ("bb2020", "black_orc", "black_orc", "blackorc.trained_troll", SkillId::AlwaysHungry),
        ("bb2020", "gnome", "gnome", "gnome.woodland_fox", SkillId::MyBall),
        ("bb2020", "imperial_nobility", "imperial_nobility", "imperialnobility.ogre", SkillId::BoneHead),
        ("bb2020", "khorne", "khorne", "khorne.bloodspawn", SkillId::UnchannelledFury),
        ("bb2020", "old_world_alliance_ogre", "old_world_alliance", "oldworldalliance.ogre", SkillId::BoneHead),
        ("bb2020", "old_world_alliance_treeman", "old_world_alliance", "oldworldalliance.altern_forest_treeman", SkillId::TakeRoot),
        ("bb2020", "snotling", "snotling", "snotling.trained_troll", SkillId::AlwaysHungry),

        // ---- §8 R2/R4 closure on EXISTING races -------------------------------------------
        // 13 positionals were never fielded by any squad, so their stat lines and starting
        // skills had no parity evidence at all. Four squads were AMENDED (bb2016 orc,
        // bb2020 dwarf/undead/underworld); the rest of the misses are Big Guys behind a
        // "may have a single Big Guy" / "up to three Big Guys" page cap, so they are R3
        // VARIANTS reusing the base roster. Both the base squad and its variants are listed
        // here, because the R4 union check below is what proves the cell complete.
        ("bb2016", "orc", "orc", "orc.troll", SkillId::AlwaysHungry),
        ("bb2020", "chaos", "chaos", "chaos.minotaur", SkillId::UnchannelledFury),
        ("bb2020", "chaos_chaosogre", "chaos", "chaos.chaosogre", SkillId::BoneHead),
        ("bb2020", "chaos_chaostroll", "chaos", "chaos.chaostroll", SkillId::AlwaysHungry),
        ("bb2020", "chaos_pact", "chaos_pact", "chaospact.renegadeogre", SkillId::BoneHead),
        ("bb2020", "dwarf", "dwarf", "dwarf.trollslayer", SkillId::Frenzy),
        ("bb2020", "renegades", "renegades", "37732", SkillId::UnchannelledFury),
        ("bb2020", "renegades_37730", "renegades", "37730", SkillId::AlwaysHungry),
        ("bb2020", "undead", "undead", "undead.skeleton", SkillId::Regeneration),
        ("bb2020", "underworld", "underworld", "37844.underworldsnotling", SkillId::RightStuff),
        ("bb2020", "underworld_underworldtroll", "underworld", "37844.underworldtroll", SkillId::AlwaysHungry),
        ("bb2025", "chaos", "chaos", "chaos.minotaur", SkillId::UnchannelledFury),
        ("bb2025", "chaos_ogre", "chaos", "chaos.ogre", SkillId::BoneHead),
        ("bb2025", "chaos_troll", "chaos", "chaos.troll", SkillId::AlwaysHungry),
        ("bb2025", "renegades", "renegades", "37732", SkillId::UnchannelledFury),
        ("bb2025", "renegades_37733", "renegades", "37733", SkillId::AnimalSavagery),
        ("bb2025", "underworld", "underworld", "underworld.troll.warpstone", SkillId::AlwaysHungry),
        ("bb2025", "underworld_37844", "underworld", "37844", SkillId::AnimalSavagery),
    ];

    fn rosters_for(edition: &str) -> Vec<ffb_model::data::roster_json::RosterJson> {
        match edition {
            "bb2016" => bb2016_rosters(),
            "bb2020" => bb2020_rosters(),
            _ => bb2025_rosters(),
        }
    }

    fn spec_of(edition: &str, squad: &str) -> TeamFileJson {
        let path = team_file_path(squad, edition)
            .unwrap_or_else(|| panic!("data/teams/{edition}/team_{squad}.json missing"));
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    #[test]
    fn coverage_squads_build_their_real_roster_not_the_lineman_fallback() {
        for &(edition, squad, _race, fp_pos, fp_skill) in SQUADS {
            let spec = spec_of(edition, squad);
            let rosters = rosters_for(edition);
            let roster = rosters.iter().find(|r| r.id == spec.roster_id)
                .unwrap_or_else(|| panic!("{edition}/{squad}: roster id {} missing", spec.roster_id));

            for side in ["home", "away"] {
                // The LIVE path, fallback included: this is what a gate measures.
                let team = make_team(squad, side, edition);
                assert_ne!(team.roster_id, "lineman",
                    "{edition}/{squad}/{side}: fell back to the lineman fixture");
                assert_eq!(team.players.len(), spec.players.len(),
                    "{edition}/{squad}/{side}: player count");

                let mut want: Vec<&str> = spec.players.iter()
                    .map(|p| p.position_id.as_str()).collect();
                let mut got: Vec<&str> = team.players.iter()
                    .map(|p| p.position_id.as_str()).collect();
                want.sort_unstable();
                got.sort_unstable();
                assert_eq!(got, want, "{edition}/{squad}/{side}: fielded positions");

                for p in team.players.iter() {
                    let pos = roster.positions.iter().find(|q| q.id == p.position_id)
                        .unwrap_or_else(|| panic!("{edition}/{squad}: {} not in roster", p.position_id));
                    assert_eq!(
                        (p.movement, p.strength, p.agility, p.armour),
                        (pos.ma, pos.st, pos.ag, pos.av),
                        "{edition}/{squad}/{side}: stat line of {} (fallback is 6/3/3/8)", p.position_id);
                }

                let fp = team.players.iter().find(|p| p.position_id == fp_pos)
                    .unwrap_or_else(|| panic!("{edition}/{squad}/{side}: {fp_pos} not fielded"));
                assert!(fp.starting_skills.iter().any(|s| s.skill_id == fp_skill),
                    "{edition}/{squad}/{side}: {fp_pos} lacks its fingerprint skill {fp_skill:?} \
                     (a fallback lineman has no starting skills at all)");
            }
        }
    }

    /// R2 / R4: the union of a cell's squads fields 100% of that roster's positionals.
    #[test]
    fn coverage_cells_field_every_positional() {
        let mut by_cell: std::collections::BTreeMap<(&str, &str), std::collections::BTreeSet<String>> =
            Default::default();
        for &(edition, squad, race, _, _) in SQUADS {
            let spec = spec_of(edition, squad);
            by_cell.entry((edition, race)).or_default()
                .extend(spec.players.iter().map(|p| p.position_id.clone()));
        }
        for ((edition, race), fielded) in by_cell {
            let rosters = rosters_for(edition);
            let spec = spec_of(edition, race_squad_name(edition, race));
            let roster = rosters.iter().find(|r| r.id == spec.roster_id).unwrap();
            for pos in roster.positions.iter().filter(|p| p.quantity > 0) {
                assert!(fielded.contains(&pos.id),
                    "{edition}/{race}: positional {} is never fielded (R2/R4)", pos.id);
            }
        }
    }

    /// Any squad name of the cell serves to resolve the shared roster_id.
    fn race_squad_name(edition: &'static str, race: &'static str) -> &'static str {
        SQUADS.iter()
            .find(|s| s.0 == edition && s.2 == race)
            .map(|s| s.1)
            .expect("cell has at least one squad")
    }
}

#[cfg(test)]
mod fumbbl_roster_tests {
    use super::make_team;
    use ffb_model::enums::SkillId;

    fn teams_root() -> std::path::PathBuf {
        for c in ["data/teams", "../data/teams", "../../data/teams"] {
            let p = std::path::Path::new(c);
            if p.exists() { return p.to_path_buf(); }
        }
        panic!("data/teams not found from test cwd");
    }

    /// Regression (dark_elf_league_fumbbl seed 1 step 9): the FUMBBL league-import rosters have a
    /// numeric FUMBBL `id` and a generic race `name` that collides with the standard roster, so the
    /// CLI key ("dark_elf_league_fumbbl") matched neither. make_team_from_roster returned Err and
    /// make_team fell back to an all-generic-lineman team (AG3, no skills), diverging from Java's
    /// real roster at the first dodge. The id alias must build the real roster: the away team's
    /// first player is a Witch Elf (AG2, Dodge/Frenzy/Jump Up), never a bare AG3 lineman.
    #[test]
    fn fumbbl_dark_elf_builds_real_roster_not_lineman_fallback() {
        // Addressed by SKILL, not by players[0]: shirt numbers are a drafting output, and the
        // 2026-09-10 re-draft renumbers every squad round-by-round so the positionals take the
        // low shirts. A test that pins a positional to shirt 1 breaks on a legal re-draft while
        // still not checking the thing it cares about.
        let team = make_team("dark_elf_league_fumbbl", "away", "bb2025");
        let witch = team.players.iter()
            .find(|p| p.starting_skills.iter().any(|s| s.skill_id == SkillId::Dodge))
            .expect("squad must contain a Witch Elf with Dodge; a fallback lineman has no skills");
        assert_eq!(witch.agility, 2, "the Witch Elf is AG2, not the AG3 lineman fallback");
        assert!((11..=16).contains(&team.players.len()));
    }

    #[test]
    fn fumbbl_khemri_and_slann_build_real_rosters() {
        // Both share the same numeric-id lookup gap; a fallback would make every player an
        // identical AG3 lineman, so assert the built teams are not uniformly the lineman default.
        for roster in ["khemri_fumbbl", "slann_fumbbl"] {
            let team = make_team(roster, "home", "bb2025");
            // Hand-drafted specs (data/teams/) field 11-16 players; the point here is only
            // that the REAL roster loaded (not the generic-lineman fallback).
            assert!((11..=16).contains(&team.players.len()), "{roster} must build a full team");
            let all_bare_linemen = team.players.iter()
                .all(|p| p.agility == 3 && p.movement == 6 && p.armour == 8 && p.starting_skills.is_empty());
            assert!(!all_bare_linemen, "{roster} must not fall back to a uniform generic-lineman team");
        }
    }

    /// Regression (slann_fumbbl seed 1 step 9): the FUMBBL slann roster (744258) spells the Kroxigor's
    /// trait "Bone-head" (hyphen). Java's bb2025 SkillFactory keys the skill by its canonical name
    /// "Bone Head" (space) and `forName` does an exact case-insensitive match — so "bone-head" resolves
    /// to null and the Kroxigor gets NO Bone Head. Rust's lenient resolver used to keep it, adding a
    /// per-activation negatrait d6 Java never rolled, desyncing the dice stream (the Kroxigor's dodge
    /// then failed → turnover). bb2025 must therefore build the Kroxigor WITHOUT Bone Head to match Java.
    /// Java's parity team sheets (`ffb-server/teams/team_lineman_parity_{home,away}.xml`) carry
    /// `<fanFactor>5`; Rust's synthetic twin hard-coded 0. Fan factor feeds the spectator count,
    /// which sets FAME, which decides the kickoff extra-re-roll contest — so the two engines picked
    /// different winners (bb2016 lineman seed 65: Java 8000/11000 spectators → fameA=1 → a 3-3 tie
    /// where BOTH teams gain; Rust 3000/6000 → fameA=2 → away only). Invisible until re-roll counts
    /// entered the state hash.
    #[test]
    fn lineman_parity_team_matches_the_java_sheet_fan_factor() {
        for side in ["home", "away"] {
            let team = make_team("lineman", side, "bb2016");
            assert_eq!(team.fan_factor, 5, "{side} must match <fanFactor>5 in the Java team sheet");
            assert_eq!(team.rerolls, 3, "{side} must match <reRolls>3 in the Java team sheet");
        }
    }

    /// The squad list must come out nr-SORTED, and every squad must be numbered 1..N with no
    /// gaps. Both harnesses index their activation snapshots by POSITION in this list
    /// (`idx % N`), so an out-of-order or gappy list pairs the same idx with different players
    /// in the two engines. This was found the hard way while stars were still being injected
    /// after the regular players (dwarf bb2016, seed 1 half 2: pick=8 N=10 gave Java nr 12 and
    /// Rust nr 13, 5/10 seeds red until the sort). The stars are gone; the invariant is not.
    #[test]
    fn every_squad_is_numbered_one_to_n_and_nr_sorted() {
        for edition in ["bb2016", "bb2020", "bb2025"] {
            let dir = teams_root().join(edition);
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") { continue; }
                let squad = path.file_stem().unwrap().to_str().unwrap()
                    .strip_prefix("team_").unwrap().to_string();
                let team = make_team(&squad, "home", edition);
                let nrs: Vec<i32> = team.players.iter().map(|p| p.nr).collect();
                let want: Vec<i32> = (1..=nrs.len() as i32).collect();
                assert_eq!(nrs, want, "{edition}/{squad}: squad numbers must be 1..N in order");
            }
        }
    }

    /// No squad may field a star player. A star on a Team Draft List is an Inducement: Matched
    /// Play charges its gold cost AND 2 Skill Points against the team's Tier allowance, and a
    /// mirror match -- which every parity gate is -- generates no inducement gold at all. The
    /// injection path in `make_team_from_file` is gone, so this guards the DATA: a `stars` key
    /// would now be silently ignored, which is worse than failing.
    /// See docs/PARITY_COVERAGE_REQUIREMENTS.md sec.19 defect 1.
    #[test]
    fn no_squad_drafts_a_star_player() {
        let mut checked = 0;
        for edition in ["bb2016", "bb2020", "bb2025"] {
            let dir = teams_root().join(edition);
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") { continue; }
                let raw: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(&path).unwrap()).unwrap();
                assert!(raw.get("stars").is_none(),
                    "{edition}/{:?} carries a 'stars' list", path.file_name().unwrap());
                checked += 1;
            }
        }
        assert_eq!(checked, 110, "expected 110 squad files, found {checked}");
    }

    #[test]
    fn fumbbl_slann_kroxigor_has_no_bonehead_in_bb2025() {
        let team = make_team("slann_fumbbl", "away", "bb2025");
        // Found by strength, not by shirt number -- see the note in
        // fumbbl_dark_elf_builds_real_roster_not_lineman_fallback.
        let kroxigor = team.players.iter().find(|p| p.strength == 5)
            .expect("slann_fumbbl squad must contain the ST5 Kroxigor");
        assert!(
            !kroxigor.starting_skills.iter().any(|s| s.skill_id == SkillId::BoneHead),
            "bb2025 Kroxigor must NOT carry Bone Head — the roster's hyphen spelling \"Bone-head\" \
             does not resolve against Java's canonical \"Bone Head\"",
        );
        // Sanity: the rest of the Kroxigor's traits (spelled with spaces) still resolve.
        assert!(
            kroxigor.starting_skills.iter().any(|s| s.skill_id == SkillId::PrehensileTail),
            "Kroxigor's other traits (Prehensile Tail etc.) must still be present",
        );
    }
}

// ── Benchmark mode (`--bench N`) ───────────────────────────────────────────────
//
// The gate's `TIMING java_total=... rust_total=...` line is NOT an engine comparison: the Rust
// number is one whole harness game (team build + pregame + per-iteration state hash + JSONL
// logging + event serialization) and the Java number carries JVM start-up plus the same harness
// work on its side. Reading a speed-up out of it attributes harness cost to the engine.
//
// This mode times the Rust side with each layer switchable, so the engine, the agent and the
// harness can each be quoted on their own:
//
//   setup   -- make_team x2 + GameState::new_with_options (the whole pregame)
//   agent   -- Driver::act
//   engine  -- GameState::apply
//   hash    -- state_hash per loop iteration (harness only; the engine never needs it)
//   log     -- building the LogLine/GameLog structures (harness only)
//   write   -- writing the step JSONL + the events JSONL (harness only)

#[derive(Clone, Copy)]
pub struct BenchOpts {
    /// Compute `state_hash` every iteration, as `run_rust_headless` does.
    pub hash: bool,
    /// Build the parity log lines (strings) for every activation, as `run_rust_headless` does.
    pub log: bool,
    /// Write the step JSONL and the per-event JSONL to disk, as `run_rust_headless` does.
    pub write: bool,
}

#[derive(Default, Clone, Copy)]
pub struct BenchTotals {
    pub games: u64,
    pub setup_ns: u128,
    pub agent_ns: u128,
    pub engine_ns: u128,
    pub hash_ns: u128,
    pub log_ns: u128,
    pub write_ns: u128,
    pub total_ns: u128,
    pub decisions: u64,
    pub steps: u64,
    pub events: u64,
    pub rng_calls: u64,
}

/// Run one Rust game with per-layer timing. No Java, no comparison, no progress file.
pub fn run_bench_game(
    seed: u64, home_roster: &str, away_roster: &str, edition: &str, tier: u8,
    agent_spec: AgentSpec, opts: BenchOpts, t: &mut BenchTotals,
) -> (i32, i32) {
    let game_t0 = std::time::Instant::now();
    let rules = edition_to_rules(edition);

    let setup_t0 = std::time::Instant::now();
    // Skill touches accumulate across the bench run; main prints them as `BENCH skills` (§M).
    // Enabled BEFORE the teams load: the stat-increase PlayerModifiers fire at load time.
    ffb_model::skill_touch::set_enabled(true);
    let home = make_team(home_roster, "home", edition);
    let away = make_team(away_roster, "away", edition);
    for p in home.players.iter().chain(away.players.iter()) {
        p.all_skill_ids().for_each(ffb_model::skill_touch::field);
    }
    let mut engine = GameState::new_full_pregame(home, away, rules, seed, BASELINE_SETUP_OPTIONS);
    let mut agent = Driver::new(agent_spec, seed);
    t.setup_ns += setup_t0.elapsed().as_nanos();

    let mut lines: Vec<LogLine> = Vec::new();
    let mut all_events: Vec<GameEvent> = Vec::new();
    let mut pending_steps: Vec<PendingStep> = Vec::new();
    let mut step_index = 1u64;
    if opts.log {
        let log_t0 = std::time::Instant::now();
        let initial_hash = engine.initial_state_hash().to_string();
        lines.push(LogLine::GameStart {
            i: 0,
            home: home_roster.to_string(),
            away: away_roster.to_string(),
            seed,
            state_hash: initial_hash,
        });
        t.log_ns += log_t0.elapsed().as_nanos();
    }

    for _ in 0..100_000usize {
        if engine.is_finished() { break; }
        if engine.current_prompt().is_none() { break; }

        let hash_t0 = std::time::Instant::now();
        let pre_hash = if opts.hash { state_hash(&engine.game) } else { String::new() };
        t.hash_ns += hash_t0.elapsed().as_nanos();

        let turn_nr = if engine.game.home_playing {
            engine.game.turn_data_home.turn_nr
        } else {
            engine.game.turn_data_away.turn_nr
        };
        let log_turn = turn_nr >= 1 || ffb_engine::agent::kickoff_window_played(&engine.game);
        let half = engine.game.half;
        let active_str = if engine.game.home_playing { "home" } else { "away" };

        let side = engine.active_side();
        let agent_t0 = std::time::Instant::now();
        let action = if tier >= 3 {
            agent.act(&engine)
        } else {
            match engine.current_prompt() {
                Some(AgentPrompt::ActivatePlayer { eligible_players }) => {
                    agent.pick_t2_activation(eligible_players.len());
                    ffb_engine::action::Action::EndTurn
                }
                _ => agent.act(&engine),
            }
        };
        t.agent_ns += agent_t0.elapsed().as_nanos();
        t.decisions += 1;

        let log_t0 = std::time::Instant::now();
        let chosen = if opts.log { action_label(&action) } else { String::new() };
        let is_activation = matches!(action, ffb_engine::action::Action::ActivatePlayer { .. });
        t.log_ns += log_t0.elapsed().as_nanos();

        let engine_t0 = std::time::Instant::now();
        let r = engine.apply(side, action);
        t.engine_ns += engine_t0.elapsed().as_nanos();
        match r {
            Ok(evs) => { t.events += evs.len() as u64; all_events.extend(evs); }
            Err(_) => break,
        }

        if opts.log && is_activation && log_turn {
            let log_t0 = std::time::Instant::now();
            pending_steps.push(PendingStep {
                i: step_index,
                turn: turn_nr,
                half,
                active: active_str.to_string(),
                hash: pre_hash,
                chosen,
                state: None,
                stack: String::new(),
                actions: None,
            });
            step_index += 1;
            t.steps += 1;
            t.log_ns += log_t0.elapsed().as_nanos();
        }
    }

    if opts.log {
        let log_t0 = std::time::Instant::now();
        let end_hash = state_hash(&engine.game);
        for i in 0..pending_steps.len() {
            let post_hash = if i + 1 < pending_steps.len() {
                pending_steps[i + 1].hash.clone()
            } else {
                end_hash.clone()
            };
            let s = &pending_steps[i];
            lines.push(LogLine::Step {
                i: s.i,
                turn: s.turn,
                half: s.half,
                active: s.active.clone(),
                dialog: "None".to_string(),
                state_hash: s.hash.clone(),
                actions: None,
                chosen: s.chosen.clone(),
                dice: vec![],
                post_hash,
                state: s.state.clone(),
                stack: None,
            });
        }
        lines.push(LogLine::GameEnd {
            i: step_index,
            home_score: engine.game.game_result.home.score,
            away_score: engine.game.game_result.away.score,
            state_hash: end_hash,
            end_reason: None,
            loops_cleared: None,
        });
        t.log_ns += log_t0.elapsed().as_nanos();
    }

    if opts.write {
        let write_t0 = std::time::Instant::now();
        let rust_path = rust_log_path_for(seed, edition, home_roster, away_roster);
        if let Some(dir) = std::path::Path::new(&rust_path).parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let log = GameLog {
            seed,
            home_roster: home_roster.to_string(),
            away_roster: away_roster.to_string(),
            lines: lines.clone(),
        };
        let _ = log.write_to_file(&rust_path);
        let events_path = rust_events_path_for(seed, edition, home_roster, away_roster);
        if let Ok(mut f) = std::fs::File::create(&events_path) {
            use std::io::Write;
            for ev in &all_events {
                if let Ok(line) = serde_json::to_string(ev) {
                    let _ = writeln!(f, "{}", line);
                }
            }
        }
        t.write_ns += write_t0.elapsed().as_nanos();
    }

    t.rng_calls += engine.rng_call_count();
    t.games += 1;
    t.total_ns += game_t0.elapsed().as_nanos();
    tally_report_strings(&engine.game);
    // `FFB_BENCH_GREP=<substring>`: name every seed whose report stream contains it, so a rare
    // mechanic found by the Rust-only bench can be gated against Java on exactly those seeds.
    if let Ok(needle) = std::env::var("FFB_BENCH_GREP") {
        let hits = engine.game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json())
            .filter(|v| v.to_string().contains(&needle))
            .count();
        if hits > 0 {
            println!("BENCH hit seed={seed} count={hits}");
        }
    }
    (engine.game.game_result.home.score, engine.game.game_result.away.score)
}

thread_local! {
    static REPORT_STRINGS: std::cell::RefCell<std::collections::BTreeMap<String, u64>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// §M skill ledger: tally every reportId (as `id:<name>`) and every free-text string a report
/// carries (modifier names, re-roll sources, skill names), skipping id-valued keys. The ledger
/// matches these against the skill catalogue; the report stream is Java-identical, so a name
/// here is a name Java wrote too.
fn tally_report_strings(game: &ffb_model::model::game::Game) {
    fn walk(key: &str, v: &serde_json::Value, out: &mut std::collections::BTreeMap<String, u64>) {
        match v {
            serde_json::Value::String(s) => {
                if key == "reportId" {
                    *out.entry(format!("id:{s}")).or_default() += 1;
                } else if !key.ends_with("Id") && !key.ends_with("Ids") && !s.is_empty() {
                    *out.entry(format!("{key}:{s}")).or_default() += 1;
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(key, x, out)),
            serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| walk(k, x, out)),
            _ => {}
        }
    }
    REPORT_STRINGS.with(|m| {
        let mut m = m.borrow_mut();
        for r in game.report_list.get_reports() {
            if let Some(v) = r.to_json() {
                walk("", &v, &mut m);
            }
        }
    });
}

/// Drain the bench run's report-string tally (see `tally_report_strings`).
pub fn take_report_strings() -> std::collections::BTreeMap<String, u64> {
    REPORT_STRINGS.with(|m| std::mem::take(&mut *m.borrow_mut()))
}

/// FINISH_BACKLOG R5.4e (`FFB_RESUME_CHECK`): the paths where two serde views of a value differ
/// (objects by key, arrays by index, at most 200 paths).
fn resume_diff(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value;
    if out.len() >= 200 || a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                resume_diff(&format!("{path}.{k}"), v, y.get(k).unwrap_or(&Value::Null), out);
            }
            for (k, v) in y {
                if !x.contains_key(k) {
                    resume_diff(&format!("{path}.{k}"), &Value::Null, v, out);
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                resume_diff(&format!("{path}[{i}]"), v, w, out);
            }
        }
        _ => out.push(format!("{path}: {} -> {}", short(a), short(b))),
    }
}

fn short(v: &serde_json::Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 120 { format!("{}...", s.chars().take(120).collect::<String>()) } else { s }
}
