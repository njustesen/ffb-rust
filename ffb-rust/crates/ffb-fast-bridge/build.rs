//! The build keys of the differential cache (`src/cache.rs`): hashes of the sources that
//! determine what a recording keeps, computed at build time, so a recording made by another
//! build of those sources is never used as it is. No version number to bump by hand.
//!
//! A recording keeps two kinds of things, under two keys:
//!
//! - the engine's side (`FFB_CACHE_BUILD_KEY`, the "slow" key, in the recording's place and
//!   identity): what the engine and the agents answer (game over, dice count, the agent's
//!   action, the result of applying it, the step stack as the engine's JSON, the collections
//!   stream, the pushback lock, the coaches' settings, each interval's step counts, skill
//!   touches, prompt and reports). It covers the engine group (the crates the engine, the agents
//!   and the harness are built from, the data they read or include, the lock file), the bridge
//!   files that build the games and read the engine (`SLOW_FILES`, as text without their test
//!   module), this crate's manifest and this file, and the compiler, the target, the profile
//!   and the features. Nothing of `crates/ffb-fast` and nothing of the conversion is in it.
//! - the conversion (`FFB_CACHE_CONV_KEY`, stored in the recording): what `convert.rs` makes of
//!   the engine's game (the slot maps, the converted positions with their players' tables as
//!   `codec.rs` writes them, the kick-off check). It covers `CONV_FILES`, every bridge module
//!   they name with `crate::`, and the fast-core modules they name (`ffb_fast::m`) with every
//!   module those name (`crate::m`), to the closure: the types of a converted position. Two
//!   constant paths are left out because `cache.rs` hashes their values at run time
//!   (`RUNTIME_CONSTANTS`), and the recording hooks the closure calls are left out because they
//!   cannot change a position (`HOOKS`).
//!
//!   (F17.1 close-out) The closure's Rust files are hashed in their token form
//!   (`key_norm.rs` `rust_tokens`: no comments, no test module, whitespace as one space), and
//!   references are followed in that form only, so a comment, a doc or a test edit moves
//!   nothing. `lib.rs` is hashed without the `mod` lines of modules outside the closure, so a new
//!   report, rule or step module moves nothing either. Before this (m38 to ece79c2f8) every
//!   closure file was hashed whole, and followed with its tests: e9d610615 (the chomp
//!   observer's report hook, in `board.rs`) and every `pub mod` added to `lib.rs` changed the
//!   key. A changed conversion key never drops a recording (below): it costs a replay of the
//!   engine per game.
//!
//! A recording whose conversion key is not the build's is not thrown away: `cache_run.rs`
//! plays its engine again with the recorded actions (no agent) and converts with the build's
//! own code (`Recorder` with a script), checking the dice count and every apply against the
//! recording, and keeps the new conversion.
//!
//! What is in neither key, on purpose: the runner (`load_payload`, the masks, `rules::ported`),
//! the fast core's rules and steps, the fast paths, how a run uses the recordings
//! (`cache_run.rs`). A recording keeps the engine's step JSON, and the runner converts it with
//! the build's own code when the view is made.
//!
//! Text is hashed with CRLF read as LF, so two checkouts with other line endings agree.

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

include!("key_norm.rs");

/// (F17.1 close-out) This file and `key_norm.rs` are in the slow key by this number, not by
/// their text: they decide what is keyed, not what a recording holds. Their text without
/// comments is hashed into `FFB_CACHE_GUARD_BUILD`, and `cache.rs`
/// `the_unkeyed_slow_files_match_their_versions` fails when it changes without the pair
/// (version, hash) being updated: bump the version when an edit can let a recording of other
/// engine sources pass as this build's (a file taken out of the slow key, a weaker hash).
const KEY_VERSION: u32 = 1;

/// The crates of the engine group, relative to the workspace root.
const ENGINE_CRATES: &[&str] = &[
    "crates/ffb-model",
    "crates/ffb-mechanics",
    "crates/ffb-engine",
    "crates/ffb-protocol",
    "crates/ffb-parity",
    "crates/ffb-client",
];
/// Files of the engine group besides the crates. The workspace manifest is hashed without its
/// `[profile.*]` sections (a profile another build uses changes nothing here; the build's own
/// profile is in the key by `PROFILE`, `OPT_LEVEL`, `DEBUG` and the `cfg` values).
const ENGINE_OTHER: &[&str] = &["Cargo.lock"];
/// `data/`: every directory but the team directories (`data/teams*`), which the engine reads at
/// run time by name: a game's identity holds the bytes of the two team files it reads
/// (`jobs::team_files_digest`, m37 r19), so a new team directory moves nothing.
const DATA_RUNTIME_PREFIX: &str = "teams";
/// The bridge files that build the games and read the engine's side (relative to this crate's
/// `src`), hashed as text without their test module. Their references to the conversion
/// (`convert`, `codec`, `runner::stack_view`, the fast core) are not followed: the conversion
/// is the other key's.
///
/// (m37 r19) Not in this list, keyed by a version number instead: `harness.rs` (the engine
/// agents' answers, `harness::AGENT_VERSION`) and `cache.rs` (the recording: its format and the
/// inducement rows it computes, `cache::MAGIC`). Their text without the test module is hashed
/// into `FFB_CACHE_GUARD_{HARNESS,CACHE}`, and a test (`cache.rs`
/// `the_unkeyed_slow_files_match_their_versions`) fails when one changes without its pair
/// (version, hash) being updated: bump the version when the engine's side of a game can change.
const SLOW_FILES: &[&str] = &["jobs.rs", "view.rs", "stack_convert.rs"];
/// The guarded files ([`SLOW_FILES`]' note) and their variables.
const GUARDED: &[(&str, &str)] = &[("harness.rs", "FFB_CACHE_GUARD_HARNESS"), ("cache.rs", "FFB_CACHE_GUARD_CACHE")];
/// The bridge files of the conversion (relative to this crate's `src`).
const CONV_FILES: &[&str] = &["convert.rs", "codec.rs", "enum_maps.rs"];
/// References of the conversion files that are not followed: values `cache.rs` hashes at run
/// time, and the stack conversion, which runs at replay with the build's own code.
const RUNTIME_CONSTANTS: &[&str] =
    &["ffb_fast::steps::trap_door::TRAP_DOOR_SQUARES", "ffb_fast::reroll::named::", "crate::runner::stack_view"];
/// (F17.1 close-out) Fast-core recording hooks the closure calls, not followed: each takes the
/// board by shared reference and returns nothing (`Board` has no interior mutability), so it
/// cannot change a converted position. `cache.rs`
/// `the_conversion_key_skips_comments_tests_and_the_report_hooks` checks both conditions.
const HOOKS: &[&str] = &["chomp_obs"];

/// A file's bytes as hashed: text with CRLF as LF.
fn hashed_bytes(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    match String::from_utf8(bytes) {
        Ok(text) => text.replace("\r\n", "\n").into_bytes(),
        Err(e) => e.into_bytes(),
    }
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// The hash of named files and named texts.
fn digest(files: &BTreeMap<String, PathBuf>, texts: &[(String, String)], extra: &[u8]) -> String {
    let mut h = Sha256::new();
    for (name, path) in files {
        let bytes = hashed_bytes(path);
        h.update(name.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    for (name, text) in texts {
        h.update(name.as_bytes());
        h.update([1]);
        h.update((text.len() as u64).to_le_bytes());
        h.update(text.as_bytes());
    }
    h.update(extra);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    // Every path under the canonical root, so the hashed names are relative to it (the key is
    // the same in every checkout of the same sources).
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    let manifest = root.join("crates/ffb-fast-bridge");
    let fast_src = root.join("crates/ffb-fast/src");
    let bridge_src = manifest.join("src");
    let rel = |p: &Path| p.strip_prefix(&root).unwrap_or(p).to_string_lossy().replace('\\', "/");

    let mut watch: BTreeSet<PathBuf> = BTreeSet::new();

    // The slow key's files: the engine group, this crate's manifest and build script.
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for c in ENGINE_CRATES {
        for part in ["src", "Cargo.toml", "build.rs"] {
            add(&root, &root.join(c).join(part), &mut files, &mut watch);
        }
    }
    for o in ENGINE_OTHER {
        add(&root, &root.join(o), &mut files, &mut watch);
    }
    let data = root.join("data");
    watch.insert(data.clone());
    let mut data_entries: Vec<PathBuf> = std::fs::read_dir(&data).unwrap().map(|e| e.unwrap().path()).collect();
    data_entries.sort();
    for p in data_entries {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if p.is_dir() && name.starts_with(DATA_RUNTIME_PREFIX) {
            continue;
        }
        add(&root, &p, &mut files, &mut watch);
    }
    add(&root, &manifest.join("Cargo.toml"), &mut files, &mut watch);
    // This file and `key_norm.rs`: by `KEY_VERSION`, guarded by their token form.
    let mut texts: Vec<(String, String)> = Vec::new();
    texts.push(("build key version".to_string(), KEY_VERSION.to_string()));
    {
        let mut h = Sha256::new();
        for f in ["build.rs", "key_norm.rs"] {
            let path = manifest.join(f);
            watch.insert(path.clone());
            h.update(rust_tokens(&read_text(&path)).as_bytes());
            h.update([0]);
        }
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        println!("cargo:rustc-env=FFB_CACHE_GUARD_BUILD={}", &hex[..16]);
        println!("cargo:rustc-env=FFB_CACHE_KEY_VERSION={KEY_VERSION}");
    }
    // The slow bridge files as text, without their test module at the end.
    let workspace_manifest = root.join("Cargo.toml");
    watch.insert(workspace_manifest.clone());
    texts.push(("Cargo.toml".to_string(), without_profiles(&read_text(&workspace_manifest))));
    for f in SLOW_FILES {
        let path = bridge_src.join(f);
        watch.insert(path.clone());
        texts.push((rel(&path), without_test_module(&read_text(&path))));
    }
    for (f, var) in GUARDED {
        let path = bridge_src.join(f);
        watch.insert(path.clone());
        let mut h = Sha256::new();
        h.update(without_test_module(&read_text(&path)).as_bytes());
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        println!("cargo:rustc-env={var}={}", &hex[..16]);
    }

    // The conversion key's files: the conversion closure in the bridge, then in the fast core.
    let mut conv_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut conv_texts: Vec<(String, String)> = Vec::new();
    add(&root, &root.join("crates/ffb-fast/Cargo.toml"), &mut conv_files, &mut watch);
    let mut fast_mods: BTreeSet<String> = BTreeSet::new();
    let mut bridge_done: BTreeSet<String> = BTreeSet::new();
    let mut bridge_queue: Vec<String> = CONV_FILES.iter().map(|f| f.trim_end_matches(".rs").to_string()).collect();
    while let Some(m) = bridge_queue.pop() {
        if !bridge_done.insert(m.clone()) {
            continue;
        }
        let path = bridge_src.join(format!("{m}.rs"));
        if !path.is_file() {
            continue;
        }
        watch.insert(path.clone());
        let text = rust_tokens(&without_test_module(&read_text(&path)));
        fast_mods.extend(first_segments(&text, "ffb_fast::"));
        for b in first_segments(&text, "crate::") {
            bridge_queue.push(b);
        }
        conv_texts.push((rel(&path), text));
    }
    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = fast_mods.into_iter().filter(|m| !HOOKS.contains(&m.as_str())).collect();
    while let Some(m) = queue.pop() {
        if !done.insert(m.clone()) {
            continue;
        }
        let mut mod_files = Vec::new();
        let file = fast_src.join(format!("{m}.rs"));
        if file.is_file() {
            mod_files.push(file);
        }
        let dir = fast_src.join(&m);
        if dir.is_dir() {
            watch.insert(dir.clone());
            walk(&dir, &mut mod_files);
        }
        for f in mod_files {
            watch.insert(f.clone());
            // The token form without the test module: what the file compiles to outside tests.
            let text = rust_tokens(&without_test_module(&read_text(&f)));
            queue.extend(first_segments(&text, "crate::").into_iter().filter(|m| !HOOKS.contains(&m.as_str())));
            conv_texts.push((rel(&f), text));
        }
    }
    // `lib.rs` without the `mod` lines of the modules outside the closure (their adding or
    // removing changes no type of the closure); the rest in its token form.
    {
        let path = fast_src.join("lib.rs");
        watch.insert(path.clone());
        let kept: String = without_test_module(&read_text(&path))
            .lines()
            .filter(|line| {
                let t = line.trim();
                let name = t.strip_prefix("pub mod ").or_else(|| t.strip_prefix("mod ")).and_then(|r| r.strip_suffix(';'));
                name.map_or(true, |n| done.contains(n.trim()))
            })
            .map(|l| format!("{l}\n"))
            .collect();
        conv_texts.push((rel(&path), rust_tokens(&kept)));
    }
    conv_texts.sort();
    // The compiler, the target, the profile, the features. The compiler is named by files, not
    // asked (no fast crate starts a process): the toolchain's channel manifest, which holds its
    // exact version, and the compiler binary when `RUSTC` is a path to it.
    let mut version = String::new();
    for k in ["RUSTC", "RUSTUP_TOOLCHAIN"] {
        version.push_str(&format!("{k}={}\n", std::env::var(k).unwrap_or_default()));
    }
    let mut compiler_files: Vec<PathBuf> = Vec::new();
    if let (Ok(home), Ok(toolchain)) = (std::env::var("RUSTUP_HOME"), std::env::var("RUSTUP_TOOLCHAIN")) {
        let dir = PathBuf::from(home).join("toolchains").join(toolchain);
        compiler_files.push(dir.join("lib/rustlib/multirust-channel-manifest.toml"));
        compiler_files.push(dir.join("lib/rustlib/components"));
    }
    if let Ok(rustc) = std::env::var("RUSTC") {
        compiler_files.push(PathBuf::from(rustc));
    }
    for f in compiler_files {
        if let Ok(bytes) = std::fs::read(&f) {
            version.push_str(&format!("{} {} ", f.display(), bytes.len()));
            let mut fh = Sha256::new();
            fh.update(&bytes);
            version.extend(fh.finalize().iter().map(|b| format!("{b:02x}")));
            version.push('\n');
        }
    }
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            k.starts_with("CARGO_FEATURE_")
                || k.starts_with("CARGO_CFG_")
                || ["TARGET", "PROFILE", "OPT_LEVEL", "DEBUG", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"].contains(&k.as_str())
        })
        .collect();
    env.sort();
    let mut extra = version.clone().into_bytes();
    for (k, v) in &env {
        extra.extend_from_slice(k.as_bytes());
        extra.push(b'=');
        extra.extend_from_slice(v.as_bytes());
        extra.push(0);
    }
    let key = digest(&files, &texts, &extra);
    let conv = digest(&conv_files, &conv_texts, &[]);
    println!("cargo:rustc-env=FFB_CACHE_BUILD_KEY={key}");
    println!("cargo:rustc-env=FFB_CACHE_CONV_KEY={conv}");
    println!("cargo:rustc-env=FFB_CACHE_KEY_FILES={}", files.len());
    println!("cargo:rustc-env=FFB_CACHE_KEY_COMPILER={}", version.replace('\n', " | "));
    println!("cargo:rerun-if-env-changed=RUSTUP_TOOLCHAIN");
    let slow_files: Vec<&str> = files.keys().map(|k| k.as_str()).chain(texts.iter().map(|(n, _)| n.as_str())).collect();
    let bridge_files: Vec<&str> = slow_files.iter().copied().filter(|k| k.starts_with("crates/ffb-fast-bridge/")).collect();
    println!("cargo:rustc-env=FFB_CACHE_KEY_BRIDGE={}", bridge_files.join(" "));
    // The slow key holds nothing of the fast core (a test checks it).
    let fast_in_slow: Vec<&str> = slow_files.iter().copied().filter(|k| k.starts_with("crates/ffb-fast/")).collect();
    println!("cargo:rustc-env=FFB_CACHE_KEY_SLOW_FAST={}", fast_in_slow.join(" "));
    let conv_names: Vec<&str> = conv_files.keys().map(|k| k.as_str()).chain(conv_texts.iter().map(|(n, _)| n.as_str())).collect();
    println!("cargo:rustc-env=FFB_CACHE_KEY_CONV={}", conv_names.join(" "));
    for w in &watch {
        println!("cargo:rerun-if-changed={}", w.display());
    }
}

/// Adds a file, or every file under a directory, to the hashed set (a missing path is left
/// out: an optional `build.rs`).
fn add(root: &Path, path: &Path, files: &mut BTreeMap<String, PathBuf>, watch: &mut BTreeSet<PathBuf>) {
    let mut found = Vec::new();
    if path.is_dir() {
        walk(path, &mut found);
    } else if path.is_file() {
        found.push(path.to_path_buf());
    } else {
        return;
    }
    watch.insert(path.to_path_buf());
    for f in found {
        let name = f.strip_prefix(root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        files.insert(name, f);
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The text without a test module at its end (`#[cfg(test)] mod ..`), when nothing but the
/// module follows; otherwise the whole text (a reference in test code then counts too).
fn without_test_module(text: &str) -> String {
    let Some(at) = text.find("#[cfg(test)]\nmod ").or_else(|| text.find("#[cfg(test)]\r\nmod ")) else {
        return text.to_string();
    };
    let rest = &text[at..];
    let Some(open) = rest.find('{') else { return text.to_string() };
    let mut depth = 0i64;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let after = &rest[open + i + 1..];
                    return if after.trim().is_empty() { text[..at].to_string() } else { text.to_string() };
                }
            }
            _ => {}
        }
    }
    text.to_string()
}

/// A manifest without its `[profile.*]` sections (each runs to the next `[` header).
fn without_profiles(text: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('[') {
            skip = t.starts_with("[profile.") || t.starts_with("[profile]");
        }
        if !skip {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The first path segments after `prefix` (`prefix::a::..`, `prefix::{a::.., b}`), without the
/// references of [`RUNTIME_CONSTANTS`].
fn first_segments(text: &str, prefix: &str) -> BTreeSet<String> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = BTreeSet::new();
    let mut from = 0;
    while let Some(i) = text[from..].find(prefix) {
        let start = from + i;
        from = start + prefix.len();
        if text[..start].chars().next_back().is_some_and(ident) {
            continue;
        }
        let path: String = text[start..].chars().take_while(|c| ident(*c) || *c == ':').collect();
        if RUNTIME_CONSTANTS.iter().any(|r| path.starts_with(r)) {
            continue;
        }
        let rest = &text[from..];
        if let Some(group) = rest.strip_prefix('{') {
            // The names at the group's first level.
            let mut depth = 0;
            let mut word = String::new();
            let mut take = true;
            for c in group.chars() {
                match c {
                    '{' => depth += 1,
                    '}' if depth == 0 => break,
                    '}' => depth -= 1,
                    ',' if depth == 0 => take = true,
                    c if ident(c) && take && depth == 0 => word.push(c),
                    _ => {
                        if !word.is_empty() {
                            out.insert(std::mem::take(&mut word));
                        }
                        if !c.is_whitespace() {
                            take = false;
                        }
                    }
                }
            }
            if !word.is_empty() {
                out.insert(word);
            }
        } else {
            let name: String = rest.chars().take_while(|c| ident(*c)).collect();
            if !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out.remove("self");
    out.remove("super");
    out
}
