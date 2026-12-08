//! Java `com.fumbbl.ffb.server.admin.AdminConnector.main` (:58-281): `-inifile` / `-override`
//! filtered from the arguments, the ini file and the override loaded as Java Properties, then
//! the admin command run against the server's `/admin` servlet, each URL and answer printed.
use ffb_server::admin::admin_connector::AdminConnector;
use ffb_server::commandline::inifile_param_filter::InifileParamFilter;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let filter = InifileParamFilter::new().filter_for_inifile(&args);
    let command = filter.get_filtered_args().to_vec();
    let mut properties = std::collections::HashMap::new();
    if !command.is_empty() && !command[0].is_empty() {
        // Java :70-80: the ini file (a missing one is an error), then the override over it.
        let ini = filter.get_ini_file_name();
        let bytes = std::fs::read(ini).unwrap_or_else(|e| panic!("{ini}: {e}"));
        ffb_server::util::java_properties::load_bytes(&mut properties, &bytes);
        if let Some(override_file) = filter.get_override_file_name() {
            let bytes = std::fs::read(override_file).unwrap_or_else(|e| panic!("{override_file}: {e}"));
            ffb_server::util::java_properties::load_bytes(&mut properties, &bytes);
        }
    }
    let client = ffb_server::request::fumbbl::util_fumbbl_request::ReqwestHttpClient::new();
    match AdminConnector::new().run(&command, &client, &properties) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
