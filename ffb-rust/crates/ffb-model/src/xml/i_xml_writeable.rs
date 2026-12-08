use crate::xml::util_xml::XmlWriter;

/// 1:1 translation of com.fumbbl.ffb.xml.IXmlWriteable: `addToXml(TransformerHandler)` and
/// `toXml(boolean pIndent)`; the latter is `UtilXml.toXml(this, pIndent)` in every Java
/// implementation, so it is the trait's default.
pub trait IXmlWriteable {
    fn add_to_xml(&self, handler: &mut XmlWriter);

    fn to_xml(&self, indent: bool) -> String {
        crate::xml::util_xml::to_xml(self, indent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Probe;

    impl IXmlWriteable for Probe {
        fn add_to_xml(&self, handler: &mut XmlWriter) {
            handler.start_element("probe", &[("a", "x&y".to_string())]);
            handler.add_value_element("v", "1<2");
            handler.add_empty_element("e", &[]);
            handler.end_element("probe");
        }
    }

    /// UtilXml.toXml over a writeable: declaration, escaped attribute and text, empty element.
    #[test]
    fn to_xml_writes_the_document() {
        assert_eq!(Probe.to_xml(false),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><probe a=\"x&amp;y\"><v>1&lt;2</v><e/></probe>");
    }
}
