//! Source check (m37): every unported or refusal site of `ffb-fast/src` has its row in
//! `docs/fast/UNPORTED_SITES.md`.
//!
//! A site is a produced `Flow::Unported`, `Recv::Unknown` or `Unported("..")` outside comments
//! and `#[cfg(test)]` items (the rules of `docs/fast/tools/unported_sites.py`, which writes the
//! table). This test counts them per file and compares the counts with the table's "Sites per
//! file" section, so a site added or removed without regenerating the table fails here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const TOKENS: [(&str, &str); 3] = [("flow", "Flow::Unported"), ("recv", "Recv::Unknown"), ("err", "Unported(\"")];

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

/// Each line cut at `//`, and every `#[cfg(test)]` item blanked (to its matching `}`, or to its
/// `;` when no `{` comes first). The script's `code_of`.
fn code_of(text: &str) -> Vec<u8> {
    let mut code = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            code.push('\n');
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        code.push_str(match line.find("//") {
            Some(k) => &line[..k],
            None => line,
        });
    }
    let code = code.into_bytes();
    let mut out = code.clone();
    let attr = b"#[cfg(test)]";
    let mut start = 0;
    while let Some(i) = find(&code, attr, start) {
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
    out
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|i| i + from)
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// Not compared (`==`, `!=` before it) and not matched (`=>` or a single `|` after it).
fn produced(code: &[u8], start: usize, end: usize) -> bool {
    let mut j = start as isize - 1;
    while j >= 0 && is_space(code[j as usize]) {
        j -= 1;
    }
    if j >= 1 {
        let two = &code[j as usize - 1..=j as usize];
        if two == b"==" || two == b"!=" {
            return false;
        }
    }
    let mut k = end;
    while k < code.len() && is_space(code[k]) {
        k += 1;
    }
    let rest = &code[k..];
    !(rest.starts_with(b"=>") || (rest.starts_with(b"|") && !rest.starts_with(b"||")))
}

/// Sites of `code` per kind.
fn count(code: &[u8]) -> [usize; 3] {
    let mut n = [0; 3];
    for (t, (kind, tok)) in TOKENS.iter().enumerate() {
        let tok = tok.as_bytes();
        let mut from = 0;
        while let Some(i) = find(code, tok, from) {
            from = i + tok.len();
            if i > 0 && is_ident(code[i - 1]) {
                continue;
            }
            if *kind != "err" && from < code.len() && is_ident(code[from]) {
                continue;
            }
            if *kind == "err" || produced(code, i, from) {
                n[t] += 1;
            }
        }
    }
    n
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The "Sites per file" rows of the table: file → (flow, recv, err).
fn table() -> BTreeMap<String, [usize; 3]> {
    let md = crate_dir().join("../../docs/fast/UNPORTED_SITES.md");
    let text = fs::read_to_string(&md).unwrap_or_else(|e| panic!("{}: {e}", md.display()));
    let section = text.split("## Sites per file").nth(1).expect("a \"Sites per file\" section");
    let section = section.split("\n## ").next().unwrap();
    let mut rows = BTreeMap::new();
    for line in section.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() < 6 || !cells[1].starts_with("src/") {
            continue;
        }
        let num = |i: usize| cells[i].parse::<usize>().unwrap_or_else(|_| panic!("bad row {line}"));
        rows.insert(cells[1].to_string(), [num(2), num(3), num(4)]);
    }
    rows
}

fn source_counts() -> BTreeMap<String, [usize; 3]> {
    let mut files = Vec::new();
    rust_files(&crate_dir().join("src"), &mut files);
    assert!(!files.is_empty());
    let mut out = BTreeMap::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        let n = count(&code_of(&text));
        if n != [0; 3] {
            let rel = file.strip_prefix(crate_dir()).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(rel, n);
        }
    }
    out
}

#[test]
fn every_unported_site_has_its_row() {
    let want = table();
    let got = source_counts();
    let mut bad = Vec::new();
    for (file, n) in &got {
        let w = want.get(file).copied().unwrap_or([0; 3]);
        if *n != w {
            bad.push(format!("{file}: source flow/recv/err {n:?}, table {w:?}"));
        }
    }
    for (file, w) in &want {
        if !got.contains_key(file) {
            bad.push(format!("{file}: no site in the source, table {w:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "the unported-site table is stale (run python -I docs/fast/tools/unported_sites.py and read the new rows):\n{}",
        bad.join("\n")
    );
}

#[test]
fn the_site_rules_catch_a_planted_line() {
    let src = "fn f() -> Flow {\n    if x { return Flow::Unported; }\n    if flow == Flow::Unported { return flow; }\n    match f { Flow::Unported => {} _ => {} }\n    // Flow::Unported in a comment\n    let r = Recv::Unknown;\n    Err(Unported(\"why\"))\n}\n#[cfg(test)]\nmod tests { fn g() -> Flow { Flow::Unported } }\n";
    assert_eq!(count(&code_of(src)), [1, 1, 1]);
    // A test item in the middle of a file is skipped and the code after it counted.
    let mid = "#[cfg(test)]\nfn only_in_tests() -> Flow { Flow::Unported }\nfn live() -> Flow { Flow::Unported }\n";
    assert_eq!(count(&code_of(mid)), [1, 0, 0]);
}
