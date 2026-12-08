use crate::xml::i_xml_readable::IXmlReadable;
use crate::xml::i_xml_writeable::IXmlWriteable;

/// 1:1 translation of com.fumbbl.ffb.xml.IXmlSerializable: `extends IXmlReadable, IXmlWriteable`.
pub trait IXmlSerializable: IXmlReadable + IXmlWriteable {}

impl<T: IXmlReadable + IXmlWriteable> IXmlSerializable for T {}
