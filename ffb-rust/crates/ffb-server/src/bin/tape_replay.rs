//! FINISH_BACKLOG R6.1a: replay a recorded game tape (`FFB_TAPE_DIR` of the server) through the
//! server's own command path, checking the state hash and the dice before every command.
//! Run from the server's working directory (its `setups/`, `teams/`, `rosters/`).
//!
//! Usage: `tape_replay <tape folder>...` -- prints `OK <folder> <commands> commands[, ended]` or
//! `DIVERGED <folder>: <what>` per tape; exit 1 when any diverged.
fn main() {
    // RUST_LOG=ffb_server=debug shows what the server path did with each command.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.is_empty() {
        eprintln!("usage: tape_replay <tape folder>...");
        std::process::exit(2);
    }
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    let mut failed = false;
    for dir in &dirs {
        match runtime.block_on(ffb_server::tape::replay(std::path::Path::new(dir))) {
            Ok(outcome) => println!("OK {dir} {} commands{}", outcome.commands, if outcome.ended { ", ended" } else { "" }),
            Err(e) => {
                println!("DIVERGED {dir}: {e}");
                failed = true;
            }
        }
    }
    std::process::exit(if failed { 1 } else { 0 });
}
