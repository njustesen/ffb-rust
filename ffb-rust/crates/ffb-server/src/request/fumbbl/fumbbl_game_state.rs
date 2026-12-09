/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblGameState.
use ffb_model::model::game::Game;
use ffb_model::model::game_options::{self, GameOptions};
use ffb_model::xml::i_xml_readable::IXmlReadable;
use ffb_model::xml::util_xml::XmlAttributes;
use std::any::Any;

const XML_TAG_URL: &str = "url";
const XML_TAG_RESULT: &str = "result";
const XML_TAG_REASON: &str = "reason";
const XML_TAG_DESCRIPTION: &str = "description";
const XML_TAG_GAME_ID: &str = "gameid";

pub struct FumbblGameState {
    pub url: String,
    pub result: String,
    pub reason: String,
    pub description: String,
    pub game_id: String,
    /// Java `fOptions` (`new GameOptions(null)`, filled from `<options>`).
    pub options: GameOptions,
}

impl FumbblGameState {
    pub const XML_TAG: &'static str = "gamestate";

    pub fn new(url: String) -> Self {
        Self {
            url,
            result: String::new(),
            reason: String::new(),
            description: String::new(),
            game_id: String::new(),
            options: GameOptions::new(),
        }
    }

    pub fn is_ok(&self) -> bool {
        self.result.eq_ignore_ascii_case("ok")
    }

    pub fn get_url(&self) -> &str {
        &self.url
    }

    pub fn get_result(&self) -> &str {
        &self.result
    }

    pub fn get_reason(&self) -> &str {
        &self.reason
    }

    pub fn get_description(&self) -> &str {
        &self.description
    }

    pub fn get_game_id(&self) -> &str {
        &self.game_id
    }

    /// Java `getOptions()`.
    pub fn get_options(&self) -> &GameOptions {
        &self.options
    }

    /// Java `toXml(false)` (:84-86) -- what UtilFumbblRequest.reportFumbblError logs (:128).
    pub fn to_xml(&self) -> String {
        ffb_model::xml::util_xml::to_xml(self, false)
    }
}

/// Java `addToXml` (:68-82): the five value elements (`addCharacters` writes nothing for an
/// empty value: `<url/>`), then the options.
impl ffb_model::xml::i_xml_writeable::IXmlWriteable for FumbblGameState {
    fn add_to_xml(&self, handler: &mut ffb_model::xml::util_xml::XmlWriter) {
        handler.start_element(Self::XML_TAG, &[]);
        handler.add_value_element("url", &self.url);
        handler.add_value_element("result", &self.result);
        handler.add_value_element("reason", &self.reason);
        handler.add_value_element("description", &self.description);
        handler.add_value_element("gameid", &self.game_id);
        ffb_model::xml::i_xml_writeable::IXmlWriteable::add_to_xml(&self.options, handler);
        handler.end_element(Self::XML_TAG);
    }
}

impl IXmlReadable for FumbblGameState {
    /// Java `startXmlElement` (:88-95): `<options>` is read by the options.
    fn start_xml_element(&mut self, _game: Option<&Game>, tag: &str, _atts: &XmlAttributes) -> Option<Box<dyn IXmlReadable>> {
        if tag == game_options::XML_TAG {
            return Some(Box::new(std::mem::take(&mut self.options)));
        }
        None
    }

    /// Java `endXmlElement` (:97-114).
    fn end_xml_element(&mut self, _game: Option<&Game>, tag: &str, value: &str) -> bool {
        match tag {
            XML_TAG_URL => self.url = value.to_string(),
            XML_TAG_RESULT => self.result = value.to_string(),
            XML_TAG_REASON => self.reason = value.to_string(),
            XML_TAG_DESCRIPTION => self.description = value.to_string(),
            XML_TAG_GAME_ID => self.game_id = value.to_string(),
            _ => {}
        }
        tag == Self::XML_TAG
    }

    fn end_child(&mut self, _tag: &str, child: Box<dyn IXmlReadable>) {
        if let Ok(options) = child.into_any().downcast::<GameOptions>() {
            self.options = *options;
        }
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
    fn into_any(self: Box<Self>) -> Box<dyn Any> { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::xml::XmlHandler;

    #[test]
    fn is_ok() {
        let mut g = FumbblGameState::new(String::new());
        g.result = "ok".to_string();
        assert!(g.is_ok());
        g.result = "OK".to_string();
        assert!(g.is_ok());
    }

    #[test]
    fn to_xml_contains_all_fields() {
        let mut g = FumbblGameState::new("http://x".to_string());
        g.result = "ok".to_string();
        g.game_id = "42".to_string();
        let xml = g.to_xml();
        // Java UtilXml.toXml(this, false): declaration, empty values as <x/>, the options.
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?><gamestate><url>http://x</url>\
            <result>ok</result><reason/><description/><gameid>42</gameid><options/></gamestate>");
        g.description = "a < b".to_string();
        assert!(g.to_xml().contains("<description>a &lt; b</description>"));
    }

    /// UtilFumbblRequest.processFumbblGameStateResponse (:59-63) reads the answer with
    /// XmlHandler; GameOptions.startXmlElement (:162-167) takes each `<option>`, an unknown
    /// name adds nothing.
    #[test]
    fn the_gamestate_answer_carries_its_options() {
        let xml = r#"<gamestate><result>ok</result><description>fine</description><gameid>7</gameid>
<options><option name="overtime" value="true"/><option name="noSuchOption" value="1"/>
<option name="testMode" value="false"/></options></gamestate>"#;
        let parsed = XmlHandler::parse(None, xml, Box::new(FumbblGameState::new("u".into())));
        let state = parsed.into_any().downcast::<FumbblGameState>().unwrap();
        assert!(state.is_ok());
        assert_eq!((state.get_description(), state.get_game_id(), state.get_url()), ("fine", "7", "u"));
        assert_eq!(state.get_options().get("overtime"), Some("true"));
        assert_eq!(state.get_options().get("testMode"), Some("false"));
        assert_eq!(state.get_options().get("noSuchOption"), None);
    }
}
