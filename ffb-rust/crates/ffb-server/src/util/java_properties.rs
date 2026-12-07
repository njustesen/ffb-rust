//! `java.util.Properties.load(InputStream)`, the format of Java's `server.ini` (read by
//! `FantasyFootballServer.main` :310-322): ISO 8859-1 text, one entry per logical line.
//!
//! The grammar (JDK `Properties.load(Reader)` javadoc): blank lines and lines whose first
//! non-white character is `#` or `!` are skipped; a line ending in an odd number of `\`
//! continues on the next, whose leading white space is dropped; the key runs to the first
//! unescaped `=`, `:` or white space, after which white space and one `=` / `:` (and white
//! space again) are skipped; `\t \n \r \f \uXXXX` are escapes, any other `\c` is `c`. A later
//! entry replaces an earlier one (the override file is loaded over the ini file).

use std::collections::HashMap;

/// Java `Properties.load` over the bytes of a file (ISO 8859-1: each byte one char).
pub fn load_bytes(properties: &mut HashMap<String, String>, bytes: &[u8]) {
    let text: String = bytes.iter().map(|&b| b as char).collect();
    load(properties, &text);
}

/// Java `Properties.load(Reader)`.
pub fn load(properties: &mut HashMap<String, String>, text: &str) {
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).peekable();
    while let Some(first) = lines.next() {
        let natural = first.trim_start_matches([' ', '\t', '\x0c']);
        if natural.is_empty() || natural.starts_with('#') || natural.starts_with('!') {
            continue;
        }
        // The logical line: join while the line ends in an odd number of backslashes.
        let mut logical = String::new();
        let mut line = natural.to_string();
        loop {
            let trailing = line.chars().rev().take_while(|&c| c == '\\').count();
            if trailing % 2 == 1 {
                line.pop();
                logical.push_str(&line);
                match lines.next() {
                    Some(next) => line = next.trim_start_matches([' ', '\t', '\x0c']).to_string(),
                    None => break,
                }
            } else {
                logical.push_str(&line);
                break;
            }
        }
        let (key, value) = split_entry(&logical);
        properties.insert(unescape(key), unescape(value));
    }
}

/// The key up to the first unescaped separator; the value after the separator run.
fn split_entry(line: &str) -> (&str, &str) {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut i = 0;
    let mut key_end = line.len();
    while i < chars.len() {
        let (pos, c) = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == '=' || c == ':' || c == ' ' || c == '\t' || c == '\x0c' {
            key_end = pos;
            break;
        }
        i += 1;
    }
    let key = &line[..key_end];
    let mut rest = &line[key_end..];
    rest = rest.trim_start_matches([' ', '\t', '\x0c']);
    if let Some(r) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')) {
        rest = r.trim_start_matches([' ', '\t', '\x0c']);
    }
    (key, rest)
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JDK Properties.load grammar on the shapes Java's server.ini uses and the corners
    /// its javadoc names: comments, the three separators, continuation lines, escapes, and a
    /// later file overriding an earlier key.
    #[test]
    fn load_reads_java_properties_like_the_jdk() {
        let mut p = HashMap::new();
        load(&mut p, "# comment\n! also\n\nserver.port=22227\nserver.base = http://localhost/ \n\
            client.command.compression:true\nkey value with spaces\n\
            fruits apple, banana, \\\n    pear\nescaped\\=key=a\\tb\\u0041\nempty\n");
        assert_eq!(p["server.port"], "22227");
        assert_eq!(p["server.base"], "http://localhost/ ");
        assert_eq!(p["client.command.compression"], "true");
        assert_eq!(p["key"], "value with spaces");
        assert_eq!(p["fruits"], "apple, banana, pear");
        assert_eq!(p["escaped=key"], "a\tbA");
        assert_eq!(p["empty"], "");
        assert!(!p.contains_key("# comment"));
        load(&mut p, "server.port=1\r\n");
        assert_eq!(p["server.port"], "1", "a later load overrides");
    }
}
