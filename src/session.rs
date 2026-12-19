//! The interactive session: terminal setup, event loop, and the only place that runs scripts.
use crate::{
    app::{App, Tone},
    console,
    journal::Journal,
    paths,
    saved_sources::SavedSources,
    texts::t,
    update,
    view::draw,
};
use crossterm::{
    cursor::Show,
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    Terminal,
};
use std::{
    io::{self, Write},
    panic, thread,
    time::Duration,
};

pub fn launch(address: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new()?;
    let saved = paths::config_directory()
        .map(SavedSources::load)
        .transpose();
    let read_failed = saved.is_err();
    app.saved_sources = saved.ok().flatten().unwrap_or_default();
    app.journal = paths::state_directory().map(|directory| Journal::new(directory.join("journal")));
    app.start(address);
    if read_failed {
        app.say(Tone::Failure, t().saved_sources_read_failed);
    }
    app.releases = Some(update::announcements());
    restore_on_panic();
    let result = interact(&mut app);
    restore_terminal();
    Ok(result?)
}

fn interact(app: &mut App) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    event_loop(&mut terminal, app)
}

/// Each step is tried even when the previous one failed: there is nothing better left to do.
fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = leave_screen(&mut io::stdout());
}

fn leave_screen(output: &mut impl Write) -> io::Result<()> {
    execute!(
        output,
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste,
        Show
    )
}

/// Without this, the message of a panic is lost and the shell becomes unusable.
fn restore_on_panic() {
    let interface = thread::current().id();
    let report = panic::take_hook();
    panic::set_hook(Box::new(move |details| {
        // A request that fails in its own thread leaves the interface running.
        if thread::current().id() == interface {
            restore_terminal();
        }
        report(details);
    }));
}

fn event_loop<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    while !app.quit {
        app.poll();
        if let Some(run) = app.next_run() {
            let outcome = console::run(&run, app.theme);
            app.finish_run(run, outcome);
            continue;
        }
        draw_app(terminal, app)?;
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => app.key(key),
            Event::Paste(text) => app.paste(&text),
            Event::Mouse(mouse) => app.mouse(mouse),
            _ => {}
        }
    }
    Ok(())
}

// Returning from script execution switches back to an empty alternate screen.
// Reset Ratatui's previous frame as well, otherwise it only paints changed cells.
pub fn draw_app<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    if std::mem::take(&mut app.needs_clear) {
        console::clear_screen(terminal)?;
    }
    terminal
        .draw(|frame| draw(frame, app))
        .map_err(console::backend_error)?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_is_given_back_as_it_was() {
        let mut output = Vec::new();
        leave_screen(&mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        for sequence in ["\x1b[?1049l", "\x1b[?1000l", "\x1b[?2004l", "\x1b[?25h"] {
            assert!(output.contains(sequence), "{output:?}");
        }
    }
}
