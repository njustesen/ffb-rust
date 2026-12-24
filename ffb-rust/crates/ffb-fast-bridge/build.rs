//! The build key of the differential cache (`src/cache.rs`): a hash of every source that
//! determines what a recording keeps, computed at build time, so a recording made by another
//! build of those sources is never used. No version number to bump by hand.
//!
//! What a recording keeps (`src/cache.rs`): the engine's answers (game over, dice count, the
//! agent's action, the result of applying it, the step stack as the engine's JSON) and the
//! conversions `src/view.rs` makes of the engine's game (`convert::position_of`, the slot map,
//! the collections stream, the kick-off check). So the key covers:
//!
//! - the engine group: the crates the engine, the agents and the harness are built from, the
//!   data they read or include, the lock file;
//! - the bridge files that produce what a recording keeps (`VIEW_FILES`), and every bridge
//!   module they name with `crate::`;
//! - the fast-core modules those files name (`ffb_fast::m`), with every module those name
//!   (`crate::m`), to the closure: the types of a converted position. Two constant paths are
//!   left out because `cache.rs` hashes their values at run time (`RUNTIME_CONSTANTS`);
//! - the compiler, the target, the profile and the features (they build the engine whose
//!   answers a recording keeps). Positions are written field by field (`src/codec.rs`), not as
//!   the memory of this build's layout.
//!
//! What is not covered, on purpose: the runner (`load_payload`, the masks, `rules::ported`),
//! the fast core's rules and steps, the fast paths. A recording keeps the engine's step JSON,
//! and the runner converts it with the build's own code when the view is made.

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The crates of the engine group, relative to the workspace root.
const ENGINE_CRATES: &[&str] = &[
    "crates/ffb-model",
    "crates/ffb-mechanics",
    "crates/ffb-engine",
    "crates/ffb-protocol",
    "crates/ffb-parity",
    "crates/ffb-client",
];
/// Files and directories of the engine group besides the crates.
const ENGINE_OTHER: &[&str] = &["data", "Cargo.lock", "Cargo.toml"];
/// The bridge files whose output a recording keeps (relative to this crate's `src`).
const VIEW_FILES: &[&str] = &["convert.rs", "view.rs", "stack_convert.rs", "enum_maps.rs", "harness.rs"];
/// Bridge files hashed as text only, without the test module at their end (their references
/// are the replay's, not the recording's). `cache_run.rs`, how a run uses the recordings, is
/// not hashed.
const FORMAT_FILES: &[&str] = &["cache.rs", "codec.rs"];
/// References of the view files that are not followed: values `cache.rs` hashes at run time,
/// and the stack conversion, which runs at replay with the build's own code.
const RUNTIME_CONSTANTS: &[&str] =
    &["ffb_fast::steps::trap_door::TRAP_DOOR_SQUARES", "ffb_fast::reroll::named::", "crate::runner::stack_view"];

fn main() {
    // Every path under the canonical root, so the hashed names are relative to it (the key is
    // the same in every checkout of the same sources).
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    let manifest = root.join("crates/ffb-fast-bridge");
    let fast_src = root.join("crates/ffb-fast/src");
    let bridge_src = manifest.join("src");

    // Every hashed file: relative name → path.
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut watch: BTreeSet<PathBuf> = BTreeSet::new();

    for c in ENGINE_CRATES {
        for part in ["src", "Cargo.toml", "build.rs"] {
            add(&root, &root.join(c).join(part), &mut files, &mut watch);
        }
    }
    for o in ENGINE_OTHER {
        add(&root, &root.join(o), &mut files, &mut watch);
    }
    add(&root, &manifest.join("Cargo.toml"), &mut files, &mut watch);
    add(&root, &manifest.join("build.rs"), &mut files, &mut watch);
    add(&root, &root.join("crates/ffb-fast/Cargo.toml"), &mut files, &mut watch);
    add(&root, &fast_src.join("lib.rs"), &mut files, &mut watch);

    // The bridge closure: the view files and the bridge modules they name.
    let mut fast_mods: BTreeSet<String> = BTreeSet::new();
    let mut bridge_done: BTreeSet<String> = BTreeSet::new();
    let mut bridge_queue: Vec<String> = VIEW_FILES.iter().map(|f| f.trim_end_matches(".rs").to_string()).collect();
    while let Some(m) = bridge_queue.pop() {
        if !bridge_done.insert(m.clone()) {
            continue;
        }
        let path = bridge_src.join(format!("{m}.rs"));
        if !path.is_file() {
            continue;
        }
        add(&root, &path, &mut files, &mut watch);
        let text = without_test_module(&std::fs::read_to_string(&path).unwrap());
        fast_mods.extend(first_segments(&text, "ffb_fast::"));
        for b in first_segments(&text, "crate::") {
            bridge_queue.push(b);
        }
    }
    // The format files as text, without their test module at the end.
    let mut texts: Vec<(String, String)> = Vec::new();
    for f in FORMAT_FILES {
        let path = bridge_src.join(f);
        watch.insert(path.clone());
        let name = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        texts.push((name, without_test_module(&std::fs::read_to_string(&path).unwrap())));
    }

    // The fast-core closure.
    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = fast_mods.into_iter().collect();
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
            walk(&dir, &mut mod_files);
        }
        for f in mod_files {
            add(&root, &f, &mut files, &mut watch);
            let text = std::fs::read_to_string(&f).unwrap();
            queue.extend(first_segments(&text, "crate::"));
        }
    }

    let mut h = Sha256::new();
    for (name, path) in &files {
        let bytes = std::fs::read(path).unwrap();
        h.update(name.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    for (name, text) in &texts {
        h.update(name.as_bytes());
        h.update([1]);
        h.update((text.len() as u64).to_le_bytes());
        h.update(text.as_bytes());
    }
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
    h.update(version.as_bytes());
    for (k, v) in &env {
        h.update(k.as_bytes());
        h.update([b'=']);
        h.update(v.as_bytes());
        h.update([0]);
    }
    let key: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let fast_files: Vec<&str> = files.keys().filter(|k| k.starts_with("crates/ffb-fast/")).map(|k| k.as_str()).collect();
    println!("cargo:rustc-env=FFB_CACHE_BUILD_KEY={key}");
    println!("cargo:rustc-env=FFB_CACHE_KEY_FILES={}", files.len());
    println!("cargo:rustc-env=FFB_CACHE_KEY_COMPILER={}", version.replace('\n', " | "));
    println!("cargo:rerun-if-env-changed=RUSTUP_TOOLCHAIN");
    println!("cargo:rustc-env=FFB_CACHE_KEY_FAST={}", fast_files.join(" "));
    let bridge_files: Vec<&str> = files
        .keys()
        .map(|k| k.as_str())
        .chain(texts.iter().map(|(n, _)| n.as_str()))
        .filter(|k| k.starts_with("crates/ffb-fast-bridge/"))
        .collect();
    println!("cargo:rustc-env=FFB_CACHE_KEY_BRIDGE={}", bridge_files.join(" "));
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
