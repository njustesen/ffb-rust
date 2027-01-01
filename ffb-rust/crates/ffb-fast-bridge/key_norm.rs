// The token form of Rust source for the conversion key (`build.rs`), shared with the key's tests
// (`cache.rs`, by `include!`). Kept apart from `build.rs` so the tests check the very code the
// build runs.
//
// `rust_tokens`: the text without comments (line, block and doc comments), every run of
// whitespace outside a literal made one space, and the ends trimmed. Comments and the amount of
// whitespace do not change what Rust compiles (one space is kept where there was any, so `& &x`
// stays apart from `&&x`). String, byte-string, raw-string and char literals are kept as written.
// A text naming `line!`, `column!`, `file!` or `stringify!` (whose values do depend on the
// layout) is kept whole (CRLF as LF).

pub fn rust_tokens(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    if ["line!", "column!", "file!", "stringify!"].iter().any(|m| text.contains(m)) {
        return text;
    }
    let c: Vec<char> = text.chars().collect();
    let ident = |ch: char| ch.is_alphanumeric() || ch == '_';
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    let mut i = 0;
    let push_space = |out: &mut String, space: &mut bool| {
        if *space && !out.is_empty() {
            out.push(' ');
        }
        *space = false;
    };
    while i < c.len() {
        let ch = c[i];
        // Comments: a line comment to its end, a block comment with its nesting.
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            space = true;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'*') {
            let mut depth = 0;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            space = true;
            continue;
        }
        if ch.is_whitespace() {
            space = true;
            i += 1;
            continue;
        }
        push_space(&mut out, &mut space);
        let after_ident = i > 0 && ident(c[i - 1]);
        // Raw strings: r"..", r#".."#, br#".."# (not inside an identifier).
        if !after_ident && (ch == 'r' || (ch == 'b' && c.get(i + 1) == Some(&'r'))) {
            let mut j = i + if ch == 'b' { 2 } else { 1 };
            let mut hashes = 0;
            while c.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if c.get(j) == Some(&'"') {
                let start = i;
                j += 1;
                loop {
                    if j >= c.len() {
                        break;
                    }
                    if c[j] == '"' && (1..=hashes).all(|k| c.get(j + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                out.extend(&c[start..j.min(c.len())]);
                i = j;
                continue;
            }
        }
        // Strings and byte strings, with their escapes.
        if ch == '"' {
            let start = i;
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(c.len());
            out.extend(&c[start..i]);
            continue;
        }
        // Char literals ('x', '\n', '\u{..}'); a lifetime or a label is a plain token.
        if ch == '\'' {
            if c.get(i + 1) == Some(&'\\') {
                let start = i;
                i += 2;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i = (i + 1).min(c.len());
                out.extend(&c[start..i]);
                continue;
            }
            if c.get(i + 2) == Some(&'\'') {
                out.extend(&c[i..i + 3]);
                i += 3;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}
