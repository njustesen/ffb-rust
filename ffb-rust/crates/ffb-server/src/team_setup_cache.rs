/// 1:1 translation of com.fumbbl.ffb.server.TeamSetupCache (`init` + `getTeamSetups`).
///
/// Java standalone stores team setups in the DB table that `DbInitializer.initTableTeamSetups`
/// seeds from this very cache (`setups/*.xml`); `UtilServerSetup.loadTeamSetup` then queries the
/// table and `saveTeamSetup` / `deleteTeamSetup` write it. The Rust server runs without a DB
/// (BACKLOG §P DEVIATION, same as the DB-less join), so the cache answers those queries and takes
/// those writes itself -- the same rows (R5.4f2: setups saved for any team, not only the seeded
/// ones). With a DB configured the writes also go to the table.
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;

use ffb_model::model::team_setup::TeamSetup;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::file_iterator::FileIterator;
use ffb_model::xml::XmlHandler;

use crate::db::i_db_table_team_setups::IDbTableTeamSetups;

struct TeamSetupsTable;
impl IDbTableTeamSetups for TeamSetupsTable {}

#[derive(Default)]
pub struct TeamSetupCache {
    /// Java: `fSetupBySetupKey` (key = team id + name).
    setups: Mutex<Vec<TeamSetup>>,
}

impl TeamSetupCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java: `add(TeamSetup)` -- `put` replaces a setup with the same team id and name.
    pub fn add(&self, setup: TeamSetup) {
        let mut setups = self.setups.lock().unwrap();
        setups.retain(|s| !(s.team_id == setup.team_id && s.name == setup.name));
        setups.push(setup);
    }

    /// Java: `getTeamSetups()` -- every setup in the cache.
    pub fn get_team_setups(&self) -> Vec<TeamSetup> {
        self.setups.lock().unwrap().clone()
    }

    /// `DbTeamSetupsDelete(teamId, name)` on the table this cache stands in for.
    pub fn remove(&self, team_id: &str, name: &str) {
        self.setups.lock().unwrap().retain(|s| !(s.team_id == team_id && s.name == name));
    }

    /// Java: `init(File pSetupDirectory)`.
    pub fn init(&mut self, setup_directory: &Path) -> io::Result<()> {
        let mut files = FileIterator::with_options(setup_directory, false, |p| {
            p.extension().and_then(|e| e.to_str()) == Some("xml")
        });
        while let Some(file) = files.next() {
            let content = fs::read_to_string(&file)?;
            let parsed = XmlHandler::parse(None, &content, Box::new(TeamSetup::new()));
            if let Ok(setup) = parsed.into_any().downcast::<TeamSetup>() {
                self.add(*setup);
            }
        }
        Ok(())
    }

    /// `DbTeamSetupsForTeamQuery.execute(team)`: the setup names of a team.
    pub fn names_for_team(&self, team_id: &str) -> Vec<String> {
        let setups = self.setups.lock().unwrap();
        let mut names: Vec<String> = setups.iter().filter(|s| s.team_id == team_id).map(|s| s.name.clone()).collect();
        names.sort();
        names
    }

    /// `DbTeamSetupsQuery.execute(teamId, setupName)`.
    pub fn get(&self, team_id: &str, name: &str) -> Option<TeamSetup> {
        self.setups.lock().unwrap().iter().find(|s| s.team_id == team_id && s.name == name).cloned()
    }

    /// Java `UtilServerSetup.saveTeamSetup` (:59-88): the setup it builds -- the name cut to
    /// `IDbTableTeamSetups.LENGTH_NAME`, the team, each (coordinate, number) pair.
    pub fn build_setup(team_id: &str, setup_name: &str, player_numbers: &[i32], player_coordinates: &[FieldCoordinate]) -> TeamSetup {
        let mut setup = TeamSetup::new();
        setup.name = setup_name.chars().take(TeamSetupsTable::LENGTH_NAME).collect();
        setup.team_id = team_id.to_string();
        for (number, coordinate) in player_numbers.iter().zip(player_coordinates) {
            setup.add_coordinate(*coordinate, *number);
        }
        setup
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java saveTeamSetup (:68-77) cuts the name to LENGTH_NAME (40) and keeps the pairs; the
    /// delete + insert replaces a setup of the same team and name; deleteTeamSetup removes it.
    #[test]
    fn save_replaces_and_delete_removes() {
        let cache = TeamSetupCache::new();
        let long_name: String = std::iter::repeat('x').take(50).collect();
        let setup = TeamSetupCache::build_setup("t1", &long_name, &[3, 4], &[FieldCoordinate::new(12, 7), FieldCoordinate::new(12, 8)]);
        assert_eq!(setup.name.len(), 40);
        assert_eq!(setup.get_coordinate(4), Some(FieldCoordinate::new(12, 8)));
        cache.add(setup);
        cache.add(TeamSetupCache::build_setup("t1", &long_name, &[3], &[FieldCoordinate::new(10, 7)]));
        assert_eq!(cache.names_for_team("t1").len(), 1);
        assert_eq!(cache.get("t1", &long_name[..40]).unwrap().get_coordinate(3), Some(FieldCoordinate::new(10, 7)));
        cache.remove("t1", &long_name[..40]);
        assert!(cache.names_for_team("t1").is_empty());
    }
}
