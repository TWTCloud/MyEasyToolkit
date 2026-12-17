mod app;
#[cfg(test)]
mod app_tests;
mod console;
mod description;
mod input;
mod keys;
mod location;
mod mouse;
mod repository;
mod script;
mod view;

use app::{Action, App, Mode};
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use location::Source;
use mouse::mouse;
use ratatui::{backend::CrosstermBackend, Terminal};
use repository::{github_url, normalize_url};
use std::{io, time::Duration};
use view::draw_app;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        Some("--version" | "-V") => {
            println!("myeasytoolkit {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("Usage : myeasytoolkit [URL_DU_DEPOT]\nNaviguez avec le clavier ou la souris ; confirmez avant chaque exécution.");
            if let Some(source_url) = option_env!("MET_SOURCE_URL") {
                println!("Sources de cette version : {source_url}");
            }
            return Ok(());
        }
        _ => {}
    }
    let mut app = App::new().map_err(io::Error::other)?;
    if let Some(url) = argument {
        let github = url.starts_with("https://github.com/");
        app.input_source = if github { Source::Github } else { Source::Http };
        app.input.insert(&url);
        match if github {
            github_url(&url)
        } else {
            normalize_url(&url)
        } {
            Ok(url) => app.action(Action::OpenRoot(url)),
            Err(e) => {
                app.message = e;
                app.mode = Mode::Url;
            }
        }
    } else {
        app.select_source(Source::Local);
        if matches!(app.mode, Mode::Browsing) {
            app.focus_sources();
        }
    }
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let result = (|| -> io::Result<()> {
        loop {
            if app.batch.is_some() && matches!(app.mode, Mode::Browsing) {
                app.advance_batch();
                continue;
            }
            draw_app(&mut terminal, &mut app)?;
            if !event::poll(Duration::from_millis(100))? {
                continue;
            }
            match event::read()? {
                Event::Key(key) if key.kind == event::KeyEventKind::Press => {
                    if !app.key(key) {
                        break;
                    }
                }
                Event::Paste(text)
                    if matches!(
                        app.mode,
                        Mode::Url | Mode::Username(_) | Mode::Password(_, _)
                    ) =>
                {
                    if app.auth_focus != 0 {
                        continue;
                    }
                    if matches!(app.mode, Mode::Url)
                        && (app.input.text == "https://" || app.input.text == "https://github.com/")
                        && text.trim_start().starts_with("http")
                    {
                        app.input.clear();
                    }
                    app.input.insert(&text);
                    app.message.clear();
                }
                Event::Mouse(event) if !mouse(&mut app, event, terminal.get_frame().area()) => {
                    break
                }
                _ => {}
            }
        }
        Ok(())
    })();
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()?;
    result?;
    Ok(())
}
