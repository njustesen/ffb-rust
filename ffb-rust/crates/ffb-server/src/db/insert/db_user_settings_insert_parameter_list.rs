/// 1:1 translation of com.fumbbl.ffb.server.db.insert.DbUserSettingsInsertParameterList.
use super::db_user_settings_insert_parameter::DbUserSettingsInsertParameter;

pub struct DbUserSettingsInsertParameterList {
    parameters: Vec<DbUserSettingsInsertParameter>,
}

impl DbUserSettingsInsertParameterList {
    pub fn new() -> Self {
        Self { parameters: Vec::new() }
    }

    pub fn add_parameter(&mut self, parameter: DbUserSettingsInsertParameter) {
        self.parameters.push(parameter);
    }

    pub fn add_parameter_values(
        &mut self,
        coach: String,
        setting_name: String,
        setting_value: String,
    ) {
        self.parameters.push(DbUserSettingsInsertParameter::new(
            coach,
            setting_name,
            setting_value,
        ));
    }

    pub fn get_parameters(&self) -> &[DbUserSettingsInsertParameter] {
        &self.parameters
    }
}

impl Default for DbUserSettingsInsertParameterList {
    fn default() -> Self {
        Self::new()
    }
}

impl crate::db::i_db_update_parameter_list::IDbUpdateParameterList for DbUserSettingsInsertParameterList {
    /// Java `getParameters()` (IDbUpdateParameterList): the parameters in insertion order.
    fn get_parameters(&self) -> Vec<Box<dyn crate::db::i_db_update_parameter::IDbUpdateParameter>> {
        self.parameters
            .iter()
            .cloned()
            .map(|p| Box::new(p) as Box<dyn crate::db::i_db_update_parameter::IDbUpdateParameter>)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_parameter_values() {
        let mut list = DbUserSettingsInsertParameterList::new();
        list.add_parameter_values("c".to_string(), "n".to_string(), "v".to_string());
        assert_eq!(list.get_parameters().len(), 1);
    }
}
