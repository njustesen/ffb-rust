//! FINISH_BACKLOG R6.1a: replay a recorded game tape (`FFB_TAPE_DIR` of the server) through the
//! server's own command path, checking the state hash and the dice before every command.
//! Run from the server's working directory (its `setups/`, `teams/`, `rosters/`).
//!
//! Usage: `tape_replay [--server-revision TAG] <tape folder>...` -- prints
//! `OK <folder> <commands> commands[, ended]` or `DIVERGED <folder>: <what>` per tape; exit 1 when
//! any diverged. §U1.3: without the flag each tape is replayed at its `meta.json` `revision`, or
//! at the 3.2.0 base when it names none.
//!
//! U5.1: with `FFB_TAPE_STREAMS=<folder>` the replay writes its states, reports and events there
//! (`tape::Streams`; Java's TapeReplay writes its twins under the same variable), and
//! `tape_replay --compare <folder>` compares the two replays: `SAME <counts>` or `DIFFER <what>`
//! (exit 1).
fn main() {
    // RUST_LOG=ffb_server=debug shows what the server path did with each command.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--compare") {
        let Some(dir) = args.get(1) else {
            eprintln!("usage: tape_replay --compare <streams folder>");
            std::process::exit(2);
        };
        match ffb_server::tape::compare_streams(std::path::Path::new(dir)) {
            Ok(counts) => println!("SAME {counts}"),
            Err(e) => {
                println!("DIFFER {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut force: Option<String> = None;
    if let Some(i) = args.iter().position(|a| a == "--server-revision") {
        if i + 1 >= args.len() {
            eprintln!("usage: tape_replay [--server-revision TAG] <tape folder>...");
            std::process::exit(2);
        }
        let tag = args.remove(i + 1);
        args.remove(i);
        if let Err(e) = ffb_model::model::server_revision::ServerRevision::at(&tag) {
            eprintln!("tape_replay: {e}");
            std::process::exit(2);
        }
        force = Some(tag);
    }
    if args.is_empty() {
        eprintln!("usage: tape_replay [--server-revision TAG] <tape folder>...");
        std::process::exit(2);
    }
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    let mut failed = false;
    for dir in &args {
        match runtime.block_on(ffb_server::tape::replay_at(std::path::Path::new(dir), force.as_deref())) {
            Ok(outcome) => println!("OK {dir} {} commands{}", outcome.commands, if outcome.ended { ", ended" } else { "" }),
            Err(e) => {
                println!("DIVERGED {dir}: {e}");
                failed = true;
            }
        }
    }
    std::process::exit(if failed { 1 } else { 0 });
}
