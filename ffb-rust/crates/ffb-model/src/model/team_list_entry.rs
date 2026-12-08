use serde::{Deserialize, Serialize};
use std::any::Any;
use crate::model::game::Game;
use crate::model::team::Team;
use crate::model::team_status::TeamStatus;
use crate::xml::i_xml_readable::IXmlReadable;
use crate::xml::util_xml::XmlAttributes;

/// Java `TeamListEntry.XML_TAG`.
pub const XML_TAG: &str = "team";
const XML_TAG_ID: &str = "id";
const XML_TAG_STATUS: &str = "status";
const XML_TAG_DIVISION: &str = "division";
const XML_TAG_NAME: &str = "name";
const XML_TAG_TEAM_VALUE: &str = "teamValue";
const XML_TAG_RACE: &str = "race";
const XML_TAG_TREASURY: &str = "treasury";

/// 1:1 translation of com.fumbbl.ffb.TeamListEntry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamListEntry {
    pub team_id: Option<String>,
    pub team_status: Option<TeamStatus>,
    pub division: Option<String>,
    pub team_name: Option<String>,
    pub team_value: i32,
    pub race: Option<String>,
    pub treasury: i32,
}

impl TeamListEntry {
    pub fn new() -> Self { Self::default() }

    /// Java `init(Team)` (:60-69). The Rust `Team` drops `<division>` when it parses a team
    /// (team.rs end_xml_element), so the division stays unset here.
    pub fn init(&mut self, team: Option<&Team>) {
        if let Some(team) = team {
            self.team_id = Some(team.id.clone());
            self.team_name = Some(team.name.clone());
            self.race = Some(team.race.clone());
            self.team_value = team.team_value;
            self.treasury = team.treasury;
        }
    }

    pub fn get_team_id(&self) -> &str { self.team_id.as_deref().unwrap_or("") }
    pub fn get_team_status(&self) -> Option<TeamStatus> { self.team_status }
    pub fn get_division(&self) -> Option<&str> { self.division.as_deref() }
    pub fn get_team_name(&self) -> &str { self.team_name.as_deref().unwrap_or("") }
    pub fn get_team_value(&self) -> i32 { self.team_value }
    pub fn get_race(&self) -> Option<&str> { self.race.as_deref() }
    pub fn get_treasury(&self) -> i32 { self.treasury }

    /// Java `toJsonValue()` (:182-192): every key written, a missing value as null.
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "teamId": self.team_id,
            "teamStatus": self.team_status.map(|s| s.get_name()),
            "division": self.division,
            "teamName": self.team_name,
            "teamValue": self.team_value,
            "race": self.race,
            "treasury": self.treasury,
        })
    }

    /// Java `initFrom(source, jsonValue)` (:194-204); the status by name (TeamStatusFactory.forName).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let s = |k: &str| json.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let i = |k: &str| json.get(k).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        Self {
            team_id: s("teamId"),
            team_status: json.get("teamStatus").and_then(|v| v.as_str()).and_then(TeamStatus::for_name),
            division: s("division"),
            team_name: s("teamName"),
            team_value: i("teamValue"),
            race: s("race"),
            treasury: i("treasury"),
        }
    }
}

impl IXmlReadable for TeamListEntry {
    /// Java `startXmlElement` (:150-152): stays on this element.
    fn start_xml_element(&mut self, _game: Option<&Game>, _tag: &str, _atts: &XmlAttributes) -> Option<Box<dyn IXmlReadable>> {
        None
    }

    /// Java `endXmlElement` (:154-178). Java's `Integer.parseInt` throws on a bad number; here
    /// it reads as 0 (status: unknown).
    fn end_xml_element(&mut self, _game: Option<&Game>, tag: &str, value: &str) -> bool {
        match tag {
            XML_TAG_ID => self.team_id = Some(value.to_string()),
            XML_TAG_STATUS => self.team_status = value.trim().parse().ok().and_then(TeamStatus::for_id),
            XML_TAG_DIVISION => self.division = Some(value.to_string()),
            XML_TAG_NAME => self.team_name = Some(value.to_string()),
            XML_TAG_TEAM_VALUE => self.team_value = value.trim().parse().unwrap_or(0),
            XML_TAG_RACE => self.race = Some(value.to_string()),
            XML_TAG_TREASURY => self.treasury = value.trim().parse().unwrap_or(0),
            _ => {}
        }
        tag == XML_TAG
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
    fn into_any(self: Box<Self>) -> Box<dyn Any> { self }
}
