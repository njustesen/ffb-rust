/// 1:1 translation of com.fumbbl.ffb.server.request.fumbbl.FumbblRequestLoadTeamList.
use ffb_model::model::team_list::TeamList;
use ffb_model::xml::XmlHandler;
use super::util_fumbbl_request::{HttpClient, UtilFumbblRequest};

pub struct FumbblRequestLoadTeamList {
    pub coach: String,
    request_url: String,
}

impl FumbblRequestLoadTeamList {
    pub fn new(coach: String) -> Self {
        Self { coach, request_url: String::new() }
    }

    pub fn get_coach(&self) -> &str {
        &self.coach
    }

    pub fn get_request_url(&self) -> &str {
        &self.request_url
    }

    pub fn set_request_url(&mut self, url: String) {
        self.request_url = url;
    }

    /// Java `process` (:50-70), the load: the FUMBBL_TEAMS URL bound with the URL-encoded
    /// coach, the page fetched and, when it has text, read into a `TeamList` (XmlHandler.parse).
    /// `Ok(None)` for an empty page (Java sends nothing); Java turns an I/O failure into a
    /// FantasyFootballException, here an `Err`.
    pub fn process(&mut self, client: &dyn HttpClient, teams_url_template: &str) -> Result<Option<TeamList>, String> {
        let url = UtilFumbblRequest::bind(teams_url_template, &[&UtilFumbblRequest::url_encode(&self.coach)]);
        self.set_request_url(url);
        let teams_xml = client.fetch_page(self.get_request_url())?;
        if teams_xml.is_empty() {
            return Ok(None);
        }
        let parsed = XmlHandler::parse(None, &teams_xml, Box::new(TeamList::new()));
        Ok(parsed.into_any().downcast::<TeamList>().ok().map(|list| *list))
    }
}

/// The request on the processor (Java `ServerRequest.process(ServerRequestProcessor)`): the
/// list, when there is one, goes to the joining session as `ServerCommandTeamList`
/// (`server.getCommunication().sendTeamList(getSession(), teamList)`, :67-69).
pub struct QueuedFumbblRequestLoadTeamList {
    request: std::sync::Mutex<FumbblRequestLoadTeamList>,
    client: std::sync::Arc<dyn HttpClient + Send + Sync>,
    teams_url_template: String,
    session: tokio::sync::mpsc::UnboundedSender<String>,
}

impl QueuedFumbblRequestLoadTeamList {
    pub fn new(
        request: FumbblRequestLoadTeamList,
        client: std::sync::Arc<dyn HttpClient + Send + Sync>,
        teams_url_template: impl Into<String>,
        session: tokio::sync::mpsc::UnboundedSender<String>,
    ) -> Self {
        Self { request: std::sync::Mutex::new(request), client, teams_url_template: teams_url_template.into(), session }
    }
}

impl crate::request::server_request::ServerRequest for QueuedFumbblRequestLoadTeamList {
    fn java_class_name(&self) -> &'static str {
        "com.fumbbl.ffb.server.request.fumbbl.FumbblRequestLoadTeamList"
    }

    fn process(&self) -> Result<(), String> {
        let team_list = self.request.lock().unwrap().process(self.client.as_ref(), &self.teams_url_template)?;
        if let Some(team_list) = team_list {
            let command = ffb_protocol::commands::server_command_team_list::ServerCommandTeamList::new(team_list);
            let _ = self.session.send(command.to_json_value().to_string());
        }
        Ok(())
    }

    fn get_request_url(&self) -> &str {
        ""
    }

    fn set_request_url(&mut self, _url: String) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;
    use crate::request::server_request::ServerRequest;
    use std::sync::Arc;

    const TEAMS: &str = r#"<teams coach="Kalimar"><team><id>12</id><status>1</status><name>Reavers</name><teamValue>1000000</teamValue><race>Human</race><treasury>0</treasury></team></teams>"#;

    /// Java :54-55: the coach is URL-encoded into the FUMBBL_TEAMS URL.
    #[test]
    fn process_binds_the_encoded_coach_and_reads_the_list() {
        let client = MockHttpClient { response: Ok(TEAMS.to_string()) };
        let mut r = FumbblRequestLoadTeamList::new("Lord Crunchy".to_string());
        let list = r.process(&client, "http://fumbbl/teams/$1").unwrap().unwrap();
        assert_eq!(r.get_request_url(), "http://fumbbl/teams/Lord+Crunchy");
        assert_eq!(list.size(), 1);
        assert_eq!(list.entries[0].get_team_name(), "Reavers");
    }

    #[test]
    fn process_empty_response_returns_none() {
        let client = MockHttpClient { response: Ok(String::new()) };
        let mut r = FumbblRequestLoadTeamList::new("coach".to_string());
        assert!(r.process(&client, "http://fumbbl/teams/$1").unwrap().is_none());
    }

    /// Java :67-69: the list goes to the requesting session; an empty page sends nothing.
    #[test]
    fn the_queued_request_sends_the_team_list_to_the_session() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let client: Arc<dyn HttpClient + Send + Sync> = Arc::new(MockHttpClient { response: Ok(TEAMS.to_string()) });
        QueuedFumbblRequestLoadTeamList::new(FumbblRequestLoadTeamList::new("Kalimar".into()), client, "u/$1", tx)
            .process().unwrap();
        let sent: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(sent["netCommandId"], "serverTeamList");
        assert_eq!(sent["teamList"]["coach"], "Kalimar");
        assert_eq!(sent["teamList"]["teamListEntries"][0]["teamId"], "12");

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let client: Arc<dyn HttpClient + Send + Sync> = Arc::new(MockHttpClient { response: Ok(String::new()) });
        QueuedFumbblRequestLoadTeamList::new(FumbblRequestLoadTeamList::new("Kalimar".into()), client, "u/$1", tx)
            .process().unwrap();
        assert!(rx.try_recv().is_err());
    }
}
