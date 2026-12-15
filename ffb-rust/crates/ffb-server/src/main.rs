use std::net::SocketAddr;
use ffb_server::commandline::inifile_param_filter::InifileParamFilter;
use ffb_server::fantasy_football_server::FantasyFootballServer;

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // Java `FantasyFootballServer.main` (:296-324): `-inifile` / `-override` filtered from the
    // arguments, the ini file loaded as Java Properties, then the override over it.
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // §U1.7: `--server-revision <tag>` (as ffb-parity's) names the upstream Java server the games
    // behave as; it is handed on as FFB_SERVER_REVISION, which `server_revision_from_env` reads.
    // An unknown tag stops the server: a silent 3.2.0 would mismeasure a newer client.
    if let Some(i) = args.iter().position(|a| a == "--server-revision") {
        let tag = args.get(i + 1).cloned().unwrap_or_else(|| panic!("--server-revision needs a tag"));
        args.drain(i..i + 2);
        std::env::set_var("FFB_SERVER_REVISION", tag.trim());
    }
    if let Ok(tag) = std::env::var("FFB_SERVER_REVISION") {
        if let Err(e) = ffb_model::model::server_revision::ServerRevision::at(&tag) {
            panic!("FFB_SERVER_REVISION: {e}");
        }
    }
    let revision = ffb_server::game_state::server_revision_from_env();
    // Every model JSON the server writes or reads (games, teams, the DB) is that Java's.
    ffb_model::model::server_revision::set_process_revision(revision);
    log::info!("server revision {} (Java {})", revision.tag(), revision.version());
    let filter = InifileParamFilter::new().filter_for_inifile(&args);
    let mut properties = std::collections::HashMap::new();
    // Java fails when the ini file is missing; the Rust server also runs without one (its
    // settings then come from the FFB_* environment variables), unless one was named.
    let ini_named = args.iter().any(|a| a == InifileParamFilter::INIFILE_PARAM);
    match std::fs::read(filter.get_ini_file_name()) {
        Ok(bytes) => ffb_server::util::java_properties::load_bytes(&mut properties, &bytes),
        Err(e) if ini_named => panic!("{}: {e}", filter.get_ini_file_name()),
        Err(_) => {}
    }
    if let Some(override_file) = filter.get_override_file_name() {
        let bytes = std::fs::read(override_file).unwrap_or_else(|e| panic!("{override_file}: {e}"));
        ffb_server::util::java_properties::load_bytes(&mut properties, &bytes);
    }

    // The listen address: an address argument, else Java's SERVER_PORT property, else 22222.
    let port_property = properties.get(ffb_engine::i_server_property::IServerProperty::SERVER_PORT).cloned();
    let addr: SocketAddr = filter.get_filtered_args().iter()
        .find_map(|s| s.parse().ok())
        .or_else(|| port_property.and_then(|p| format!("0.0.0.0:{}", p.trim()).parse().ok()))
        .unwrap_or_else(|| "0.0.0.0:22222".parse().unwrap());

    // Java `ServerMode.fromArguments(args)` (:309). Java prints its usage without a mode; the
    // Rust server serves standalone when none is given (`fumbbl` selects FUMBBL mode, R5.6).
    let mode_args: Vec<&str> = filter.get_filtered_args().iter().map(|s| s.as_str()).collect();
    let mode = ffb_engine::server_mode::ServerMode::from_arguments(&mode_args)
        .unwrap_or(ffb_engine::server_mode::ServerMode::Standalone);

    // R5.6e: the log, DB, timer and backup settings are read from these properties (the
    // FFB_* environment variables override them).
    let server = FantasyFootballServer::with_properties(properties);
    server.set_mode(mode);
    // Java start() (:167-173): an initDb mode initialises the database and serves nothing.
    if server.init_db_if_asked().await {
        return;
    }
    server.run(addr).await;
}
