//! The interactive session: terminal setup, event loop, and the only place that runs scripts.
use crate::{app::App, console, view::draw};
use crossterm::{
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
use std::{io, time::Duration};

pub fn launch(address: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new()?;
    app.start(address);
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let result = event_loop(&mut terminal, &mut app);
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()?;
    Ok(result?)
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
