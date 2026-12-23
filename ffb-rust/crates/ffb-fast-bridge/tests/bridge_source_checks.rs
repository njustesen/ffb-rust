//! Ground rule 2 (no JVM, ever) for the bridge's one dependency on the parity harness: the
//! bridge may name `ffb_parity::harness_api` (team construction) and nothing else of that crate,
//! so no parity-mode function, which could start a JVM, is reachable from here.

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push(path);
        }
    }
}

/// Uses of the parity crate in `text` that are not its `harness_api` module.
fn other_uses(text: &str) -> Vec<String> {
    let crate_name = ["ffb", "parity"].join("_");
    let allowed = format!("{crate_name}::harness_api");
    text.lines()
        .filter(|l| l.contains(&crate_name) && l.replace(&allowed, "").contains(&crate_name))
        .map(|l| l.trim().to_string())
        .collect()
}

#[test]
fn the_bridge_names_only_the_harness_api_of_the_parity_crate() {
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(!files.is_empty());
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        let hits = other_uses(&text);
        assert!(hits.is_empty(), "{}: {hits:?}", f.display());
    }
}

#[test]
fn the_rule_catches_a_planted_line() {
    let crate_name = ["ffb", "parity"].join("_");
    assert_eq!(other_uses(&format!("use {crate_name}::runner::run_one;")).len(), 1);
    assert_eq!(other_uses(&format!("let t = {crate_name}::harness_api::make_team(a, b, c);")).len(), 0);
    assert_eq!(other_uses(&format!("{crate_name}::harness_api::x({crate_name}::model_agent::y)")).len(), 1);
}
