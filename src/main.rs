mod app;
#[cfg(test)]
mod app_tests;
mod cells;
mod code;
mod console;
mod description;
mod dialogs;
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        Some("--version" | "-V") => {
            println!("myeasytoolkit {}", env!("CARGO_PKG_VERSION"));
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
            let arguments: Vec<_> = std::env::args().skip(2).collect();
            std::process::exit(update::run(&arguments));
        }
        _ => {}
    }
    session::launch(argument.as_deref())
}
