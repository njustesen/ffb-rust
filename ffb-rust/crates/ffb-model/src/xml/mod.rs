/// 1:1 translation of com.fumbbl.ffb.xml: reading (the standalone-server's disk roster / team
/// XML) and writing (`IXmlWriteable` over `util_xml::XmlWriter`, used by the FUMBBL result
/// upload).
pub mod i_xml_readable;
pub mod i_xml_serializable;
pub mod i_xml_writeable;
pub mod util_xml;
pub mod xml_handler;

pub use i_xml_readable::IXmlReadable;
pub use util_xml::XmlAttributes;
pub use xml_handler::XmlHandler;
