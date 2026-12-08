use serde::{Deserialize, Serialize};
use std::any::Any;
use super::team_list_entry::{self, TeamListEntry};
use crate::model::game::Game;
use crate::model::team_status::TeamStatus;
use crate::xml::i_xml_readable::IXmlReadable;
use crate::xml::util_xml::{get_string_attribute, XmlAttributes};

/// Java `TeamList.XML_TAG`.
pub const XML_TAG: &str = "teams";
const XML_ATTRIBUTE_COACH: &str = "coach";

/// 1:1 translation of com.fumbbl.ffb.TeamList.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamList {
    /// Java: `fCoach`.
    pub coach: Option<String>,
    pub entries: Vec<TeamListEntry>,
}

impl TeamList {
    pub fn new() -> Self { Self::default() }
    pub fn get_coach(&self) -> Option<&str> { self.coach.as_deref() }
    pub fn get_team_list_entries(&self) -> &[TeamListEntry] { &self.entries }
    pub fn add(&mut self, entry: TeamListEntry) { self.entries.push(entry); }
    pub fn size(&self) -> usize { self.entries.len() }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    /// Java `filterActiveTeams()` (:85-93).
    pub fn filter_active_teams(&self) -> TeamList {
        let mut filtered = TeamList::new();
        for entry in &self.entries {
            if entry.get_team_status() == Some(TeamStatus::ACTIVE) {
                filtered.add(entry.clone());
            }
        }
        filtered
    }

    /// Java `filterDivisions(String[])` (:95-107): an entry once per matching division.
    pub fn filter_divisions(&self, divisions: &[&str]) -> TeamList {
        let mut filtered = TeamList::new();
        for entry in &self.entries {
            for division in divisions {
                if entry.get_division().is_some_and(|d| !d.is_empty() && d == *division) {
                    filtered.add(entry.clone());
                }
            }
        }
        filtered
    }

    /// Java: `TeamList.toJsonValue()` (:150-160).
    pub fn to_json_value(&self) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self.entries.iter().map(TeamListEntry::to_json_value).collect();
        serde_json::json!({
            "coach": self.coach,
            "teamListEntries": entries,
        })
    }

    /// Java: `TeamList.initFrom(source, jsonValue)`.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let coach = json.get("coach").and_then(|v| v.as_str()).map(str::to_string);
        let entries = json
            .get("teamListEntries")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().map(TeamListEntry::from_json).collect())
            .unwrap_or_default();
        Self { coach, entries }
    }
}

impl IXmlReadable for TeamList {
    /// Java `startXmlElement` (:130-142): the coach attribute of `<teams>`; a `<team>` starts a
    /// new entry, which is added when it completes (`end_child`).
    fn start_xml_element(&mut self, game: Option<&Game>, tag: &str, atts: &XmlAttributes) -> Option<Box<dyn IXmlReadable>> {
        if tag == XML_TAG {
            self.coach = get_string_attribute(atts, XML_ATTRIBUTE_COACH);
        }
        if tag == team_list_entry::XML_TAG {
            let mut entry = TeamListEntry::new();
            entry.start_xml_element(game, tag, atts);
            return Some(Box::new(entry));
        }
        None
    }

    /// Java `endXmlElement` (:144-146).
    fn end_xml_element(&mut self, _game: Option<&Game>, tag: &str, _value: &str) -> bool {
        tag == XML_TAG
    }

    fn end_child(&mut self, _tag: &str, child: Box<dyn IXmlReadable>) {
        if let Ok(entry) = child.into_any().downcast::<TeamListEntry>() {
            self.add(*entry);
        }
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
    fn into_any(self: Box<Self>) -> Box<dyn Any> { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::XmlHandler;

    /// The FUMBBL teams XML (TeamList.java :28-40 comment) read by XmlHandler as
    /// FumbblRequestLoadTeamList :62-66 does.
    #[test]
    fn the_fumbbl_teams_xml_is_read_into_entries() {
        let xml = r#"<teams coach="Kalimar">
  <team><id>12</id><status>1</status><division>Ranked</division><name>Reavers</name>
    <teamValue>1100000</teamValue><race>Human</race><treasury>40000</treasury></team>
  <team><id>13</id><status>4</status><name>Old</name><teamValue>900000</teamValue>
    <race>Orc</race><treasury>0</treasury></team>
</teams>"#;
        let parsed = XmlHandler::parse(None, xml, Box::new(TeamList::new()));
        let list = parsed.into_any().downcast::<TeamList>().unwrap();
        assert_eq!(list.get_coach(), Some("Kalimar"));
        assert_eq!(list.size(), 2);
        let e = &list.entries[0];
        assert_eq!((e.get_team_id(), e.get_team_name(), e.get_race()), ("12", "Reavers", Some("Human")));
        assert_eq!((e.get_team_status(), e.get_division()), (Some(TeamStatus::ACTIVE), Some("Ranked")));
        assert_eq!((e.get_team_value(), e.get_treasury()), (1_100_000, 40_000));
        assert_eq!(list.entries[1].get_team_status(), Some(TeamStatus::RETIRED));
        assert_eq!(list.filter_active_teams().size(), 1);
        assert_eq!(list.filter_divisions(&["Ranked"]).size(), 1);
    }

    /// TeamListEntry.toJsonValue (:182-192): all seven keys, the status by name, null when unset.
    #[test]
    fn an_entry_writes_java_s_seven_keys() {
        let mut list = TeamList::new();
        list.add(TeamListEntry {
            team_id: Some("12".into()), team_status: Some(TeamStatus::ACTIVE), division: None,
            team_name: Some("Reavers".into()), team_value: 1_100_000, race: Some("Human".into()), treasury: 5,
        });
        let json = list.to_json_value();
        let e = &json["teamListEntries"][0];
        assert_eq!(e["teamStatus"], "Active");
        assert!(e.get("division").is_some_and(|v| v.is_null()));
        assert_eq!(e["teamValue"], 1_100_000);
        assert_eq!(TeamList::from_json(&json), list);
    }
}
