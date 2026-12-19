mod app;
#[cfg(test)]
mod app_tests;
mod cells;
mod code;
mod console;
mod description;
mod dialogs;
mod elevation;
mod input;
mod journal;
mod keys;
mod location;
mod mouse;
mod paint;
mod paths;
mod repository;
mod run_options;
mod saved_sources;
mod script;
mod session;
mod texts;
mod theme;
mod update;
mod view;

const VERSION: &str = match option_env!("MET_DISTRIBUTION_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let argument = arguments.next();
    match argument.as_deref() {
        Some("--version" | "-V") => {
            println!("myeasytoolkit {VERSION}");
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("{}", keys::command_line_help());
            if let Some(source_url) = option_env!("MET_SOURCE_URL") {
                println!("{}", (texts::t().sources_of_this_version)(source_url));
            }
            return Ok(());
        }
        Some("update") => {
            let arguments: Vec<_> = arguments.collect();
            std::process::exit(update::run(&arguments));
        }
        Some("run") => {
            let address = arguments.next().filter(|_| arguments.next().is_none());
            std::process::exit(session::launch_run(address.as_deref())?);
        }
        _ => {}
    }
    session::launch(argument.as_deref())
}
