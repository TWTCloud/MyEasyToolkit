//! The interactive session: terminal setup, event loop, and the only place that runs scripts.
use crate::{
    app::{App, Contents, Dialog, Tone},
    console,
    journal::Journal,
    paths,
    repository::run_entry,
    saved_sources::SavedSources,
    texts::{t, Problem},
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
    io::{self, IsTerminal, Write},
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
    app.journal = journal();
    app.start(address);
    if read_failed {
        app.say(Tone::Failure, t().saved_sources_read_failed);
    }
    app.releases = Some(update::announcements());
    interact_and_restore(&mut app, false)?;
    Ok(())
}

pub fn launch_run(address: Option<&str>) -> Result<i32, Box<dyn std::error::Error>> {
    let report = |Problem { cause, advice }| {
        eprintln!("{cause}\n{advice}");
        Ok(2)
    };
    let Some(address) = address else {
        return report(t().run_usage.problem());
    };
    let entry = match run_entry(address) {
        Ok(entry) => entry,
        Err(problem) => return report(problem),
    };
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return report(t().run_terminal.problem());
    }
    let mut app = App::new()?;
    app.journal = journal();
    app.read_direct(entry);
    Ok(interact_and_restore(&mut app, true)?)
}

fn journal() -> Option<Journal> {
    paths::state_directory().map(|directory| Journal::new(directory.join("journal")))
}

fn interact_and_restore(app: &mut App, direct: bool) -> io::Result<i32> {
    restore_on_panic();
    let result = interact(app, direct);
    restore_terminal();
    result
}

fn interact(app: &mut App, direct: bool) -> io::Result<i32> {
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    event_loop(&mut terminal, app, direct)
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

fn event_loop<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    direct: bool,
) -> io::Result<i32> {
    let mut exit_code = None;
    let mut read_failed = false;
    while !app.quit {
        app.poll();
        if let Some(run) = app.next_run() {
            let outcome = console::run(&run, app.theme);
            if direct {
                exit_code = Some(outcome.as_ref().map_or(1, |outcome| outcome.code as i32));
            }
            app.finish_run(run, outcome);
            continue;
        }
        if direct {
            if let Some(overlay) = app.overlays.last() {
                read_failed = match &overlay.dialog {
                    Dialog::Script(sheet) => matches!(sheet.contents, Contents::Failed(_)),
                    Dialog::Problem { .. } => true,
                    _ => read_failed,
                };
            } else if app.loading.is_none() {
                break;
            }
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
    let canceled = crate::texts::INTERRUPTED as i32;
    Ok(if direct {
        exit_code.unwrap_or(if read_failed { 1 } else { canceled })
    } else {
        0
    })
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
