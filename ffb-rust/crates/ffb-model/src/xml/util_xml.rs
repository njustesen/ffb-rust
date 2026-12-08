/// 1:1 translation of com.fumbbl.ffb.xml.UtilXml: the attribute readers, and the writing half
/// (`startElement`, `endElement`, `addEmptyElement`, `addValueElement`, `toXml`) over
/// [`XmlWriter`], Rust's stand-in for the JDK SAX TransformerHandler.
use std::collections::HashMap;

/// The JDK TransformerHandler as UtilXml drives it: the XML declaration, escaped attributes and
/// text, an element without content as `<tag/>`, and with `indent` one element per line (the
/// serializer's indentation whitespace is not part of the document's content). Moved here from
/// FumbblResult, its first user (R4.6, 12-08).
pub struct XmlWriter {
    out: String,
    indent: bool,
    depth: usize,
    /// An element opened but not yet given content: closed as `<tag/>` if nothing follows.
    open_pending: bool,
    /// Whether the current element got text (its end tag then stays on the line).
    had_text: bool,
}

impl XmlWriter {
    pub fn new(indent: bool) -> Self {
        Self { out: String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"), indent, depth: 0, open_pending: false, had_text: false }
    }

    fn newline(&mut self) {
        if self.indent {
            self.out.push('\n');
            for _ in 0..self.depth {
                self.out.push_str("    ");
            }
        }
    }

    fn close_pending(&mut self) {
        if self.open_pending {
            self.out.push('>');
            self.open_pending = false;
        }
    }

    /// Java `UtilXml.startElement(handler, tag, attributes)`.
    pub fn start_element(&mut self, name: &str, attributes: &[(&str, String)]) {
        self.close_pending();
        self.newline();
        self.out.push('<');
        self.out.push_str(name);
        for (key, value) in attributes {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            self.out.push_str(&escape(value, true));
            self.out.push('"');
        }
        self.open_pending = true;
        self.had_text = false;
        self.depth += 1;
    }

    /// Java `UtilXml.endElement(handler, tag)`.
    pub fn end_element(&mut self, name: &str) {
        self.depth -= 1;
        if self.open_pending {
            self.out.push_str("/>");
            self.open_pending = false;
        } else {
            if !self.had_text {
                self.newline();
            }
            self.out.push_str("</");
            self.out.push_str(name);
            self.out.push('>');
        }
        self.had_text = false;
    }

    /// Java `UtilXml.addEmptyElement(handler, tag, attributes)`.
    pub fn add_empty_element(&mut self, name: &str, attributes: &[(&str, String)]) {
        self.start_element(name, attributes);
        self.end_element(name);
    }

    /// Java `UtilXml.addValueElement(handler, tag, value)`: `addCharacters` writes nothing for an
    /// empty value.
    pub fn add_value_element(&mut self, name: &str, value: &str) {
        self.start_element(name, &[]);
        if !value.is_empty() {
            self.close_pending();
            self.out.push_str(&escape(value, false));
            self.had_text = true;
        }
        self.end_element(name);
    }

    /// The document written so far.
    pub fn finish(self) -> String {
        self.out
    }
}

fn escape(s: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Java `UtilXml.toXml(IXmlWriteable, boolean pIndent)`: the writeable's document.
pub fn to_xml<W: crate::xml::i_xml_writeable::IXmlWriteable + ?Sized>(writeable: &W, indent: bool) -> String {
    let mut w = XmlWriter::new(indent);
    writeable.add_to_xml(&mut w);
    w.finish()
}

/// Java: `Attributes` — collected once per start-tag event into a plain map since
/// quick-xml attribute iterators are tied to the event's lifetime.
pub type XmlAttributes = HashMap<String, String>;

/// Java: `UtilXml.getStringAttribute(Attributes, String)`.
pub fn get_string_attribute(atts: &XmlAttributes, attribute: &str) -> Option<String> {
    atts.get(attribute).map(|v| v.trim().to_string())
}

/// Java: `UtilXml.getIntAttribute(Attributes, String, int)`.
pub fn get_int_attribute_or(atts: &XmlAttributes, attribute: &str, default_value: i32) -> i32 {
    match get_string_attribute(atts, attribute) {
        Some(v) => v.parse().unwrap_or(default_value),
        None => default_value,
    }
}

/// Java: `UtilXml.getIntAttribute(Attributes, String)`.
pub fn get_int_attribute(atts: &XmlAttributes, attribute: &str) -> i32 {
    get_int_attribute_or(atts, attribute, 0)
}

/// Java: `UtilXml.getBooleanAttribute(Attributes, String)`.
pub fn get_boolean_attribute(atts: &XmlAttributes, attribute: &str) -> bool {
    get_string_attribute(atts, attribute)
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atts(pairs: &[(&str, &str)]) -> XmlAttributes {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn get_string_attribute_trims_and_returns() {
        let a = atts(&[("id", "  42  ")]);
        assert_eq!(get_string_attribute(&a, "id"), Some("42".to_string()));
    }

    #[test]
    fn get_string_attribute_missing_returns_none() {
        let a = atts(&[]);
        assert_eq!(get_string_attribute(&a, "id"), None);
    }

    #[test]
    fn get_int_attribute_or_parses_value() {
        let a = atts(&[("size", "3")]);
        assert_eq!(get_int_attribute_or(&a, "size", -1), 3);
    }

    #[test]
    fn get_int_attribute_or_missing_returns_default() {
        let a = atts(&[]);
        assert_eq!(get_int_attribute_or(&a, "size", -1), -1);
    }

    #[test]
    fn get_int_attribute_missing_returns_zero() {
        let a = atts(&[]);
        assert_eq!(get_int_attribute(&a, "size"), 0);
    }

    #[test]
    fn get_boolean_attribute_true() {
        let a = atts(&[("recovering", "true")]);
        assert!(get_boolean_attribute(&a, "recovering"));
    }

    #[test]
    fn get_boolean_attribute_missing_is_false() {
        let a = atts(&[]);
        assert!(!get_boolean_attribute(&a, "recovering"));
    }

    #[test]
    fn get_boolean_attribute_case_insensitive() {
        let a = atts(&[("recovering", "TRUE")]);
        assert!(get_boolean_attribute(&a, "recovering"));
    }
}
