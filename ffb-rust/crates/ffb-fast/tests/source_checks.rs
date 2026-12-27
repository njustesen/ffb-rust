//! Source checks on the fast core (FAST_CORE_SPEC backlog F0.2 and F3.10).
//!
//! F0.2 (ground rule 2, no JVM ever): no file of the fast crates may start a process.
//! F3.10: no heap type, environment read or formatting in `ffb-fast/src` outside its unit tests,
//! and no raw generator use outside `dice.rs`.
//!
//! Each rule is also run on a planted line, so a rule that stops matching fails here.

use std::fs;
use std::path::{Path, PathBuf};

/// Words that may not appear in any fast crate, tests included (F0.2).
const NO_PROCESS: &[&str] = &["Command::new", "std::process", "\"java\"", "java.exe", "javaw"];

/// Words that may not appear in `ffb-fast/src` outside `#[cfg(test)]` (F3.10).
const NO_HEAP: &[&str] = &[
    "String", "Vec", "Box", "HashMap", "HashSet", "BTreeMap", "Rc", "Arc", "RefCell", "std::env",
    "format!", "println!", "eprintln!", "vec!", "to_string", "to_owned",
];

/// Words that may appear only in `dice.rs` (F3.10: no generator use outside `Dice`).
const ONLY_IN_DICE: &[&str] = &["next_u64", "java_next"];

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

/// The text with `//` comments removed.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let code = match line.find("//") {
            Some(i) => &line[..i],
            None => line,
        };
        out.push_str(code);
        out.push('\n');
    }
    out
}

/// The text with every `#[cfg(test)]` item blanked: the attribute to its matching `}`, or to its
/// `;` when no `{` comes first (m37: until then the text was cut at the first `#[cfg(test)]`, so
/// the code after a test-only helper in the middle of a file was not checked).
fn without_unit_tests(text: &str) -> String {
    let code = text.as_bytes();
    let mut out = code.to_vec();
    let attr = b"#[cfg(test)]";
    let mut start = 0;
    while let Some(i) = code[start..].windows(attr.len()).position(|w| w == attr).map(|i| i + start) {
        let n = code.len();
        let mut j = i + attr.len();
        while j < n && code[j] != b'{' && code[j] != b';' {
            j += 1;
        }
        if j < n && code[j] == b'{' {
            let mut depth = 0i32;
            while j < n {
                if code[j] == b'{' {
                    depth += 1;
                } else if code[j] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
        }
        let end = (j + 1).min(n);
        for b in &mut out[i..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
        start = end;
    }
    String::from_utf8(out).unwrap()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of `words` that occur in `code` as whole tokens.
fn found(code: &str, words: &[&'static str]) -> Vec<&'static str> {
    let mut hits = Vec::new();
    for word in words {
        let mut from = 0;
        while let Some(i) = code[from..].find(word) {
            let start = from + i;
            let end = start + word.len();
            let before = code[..start].chars().next_back();
            let after = code[end..].chars().next();
            let first = word.chars().next().unwrap();
            let last = word.chars().next_back().unwrap();
            let open = !is_ident(first) || !before.map(is_ident).unwrap_or(false);
            let close = !is_ident(last) || !after.map(is_ident).unwrap_or(false);
            if open && close {
                hits.push(*word);
                break;
            }
            from = end;
        }
    }
    hits
}

fn crate_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join(name)
}

#[test]
fn no_fast_crate_can_start_a_process() {
    let own = Path::new(file!()).file_name().unwrap().to_owned();
    for name in ["ffb-fast", "ffb-fast-bridge", "ffb-fast-host", "ffb-search", "ffb-fast-start", "ffb-fast-io"] {
        let mut files = Vec::new();
        rust_files(&crate_dir(name), &mut files);
        for file in files {
            // This file names the forbidden words.
            if file.file_name() == Some(own.as_os_str()) && name == "ffb-fast" {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            let hits = found(&without_comments(&text), NO_PROCESS);
            assert!(hits.is_empty(), "{}: {:?} (ground rule 2: no JVM, no process)", file.display(), hits);
        }
    }
}

#[test]
fn the_fast_core_has_no_heap_types_env_reads_or_formatting() {
    let mut files = Vec::new();
    rust_files(&crate_dir("ffb-fast").join("src"), &mut files);
    assert!(!files.is_empty());
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let code = without_unit_tests(&without_comments(&text));
        let hits = found(&code, NO_HEAP);
        assert!(hits.is_empty(), "{}: {:?} (F3.10)", file.display(), hits);
        if file.file_name().map(|n| n != "dice.rs").unwrap_or(true) {
            let hits = found(&code, ONLY_IN_DICE);
            assert!(hits.is_empty(), "{}: {:?} outside dice.rs (F3.10)", file.display(), hits);
        }
    }
}

#[test]
fn each_rule_catches_a_planted_line() {
    for word in NO_PROCESS {
        let planted = format!("fn f() {{ let x = {word}; }}\n");
        assert_eq!(found(&without_comments(&planted), NO_PROCESS), vec![*word], "{word}");
    }
    for word in NO_HEAP {
        let planted = format!("fn f() {{ let x: {word} = y; }}\n");
        assert!(found(&without_comments(&planted), NO_HEAP).contains(word), "{word}");
    }
    for word in ONLY_IN_DICE {
        let planted = format!("fn f() {{ d.{word}(); }}\n");
        assert_eq!(found(&planted, ONLY_IN_DICE), vec![*word], "{word}");
    }
    // Not caught: the word inside a longer name, in a comment, or in the unit tests.
    assert!(found("struct StringLike; fn boxed() {} let vector = 1;", NO_HEAP).is_empty());
    assert!(found(&without_comments("let a = 1; // a Vec would allocate\n"), NO_HEAP).is_empty());
    assert!(found(&without_unit_tests("fn f() {}\n#[cfg(test)]\nmod tests { fn g() -> Vec<u8> { vec![] } }"), NO_HEAP).is_empty());
    // A test-only item in the middle of a file is skipped; the code after it is checked.
    let mid = "#[cfg(test)]\nfn helper() -> Vec<u8> { vec![] }\nfn live() -> String { x }\n";
    assert_eq!(found(&without_unit_tests(mid), NO_HEAP), vec!["String"]);
}
