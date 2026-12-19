//! Interactive script console. Output stays in the application's alternate screen.
use crate::{
    app::{Run, Tone},
    cells::{compact_location, truncate, width},
    keys::{Button, RERUN, SAVE},
    location::location_label,
    mouse::{Target, Zones},
    paint::{key_label, piece, Painter},
    repository::GITHUB_TOKEN_ENV,
    script::prepare_script,
    texts::{t, Problem, INTERRUPTED},
    theme::Theme,
};
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use ratatui::{
    backend::{Backend, ClearType, CrosstermBackend},
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame, Terminal,
};
use std::{
    io::{self, Read, Write},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const HISTORY_LINES: usize = 10_000;

// Ratatui 0.30 laisse chaque backend choisir son type d'erreur ; on le ramène à io::Error.
pub(crate) fn backend_error<E: std::error::Error>(error: E) -> io::Error {
    io::Error::other(error.to_string())
}

// Terminal::clear interroge la position du curseur depuis Ratatui 0.30 : sans réponse du
// terminal (multiplexeur, SSH, émulateur de test) l'attente de 2 s échoue. On efface l'écran
// et on vide le tampon précédent pour obtenir le même redessin complet.
pub(crate) fn clear_screen<B: Backend>(terminal: &mut Terminal<B>) -> io::Result<()> {
    terminal
        .backend_mut()
        .clear_region(ClearType::All)
        .map_err(backend_error)?;
    terminal.swap_buffers();
    Ok(())
}

fn key_bytes(key: KeyEvent, application_cursor: bool) -> Vec<u8> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        if let KeyCode::Char(c) = key.code {
            let lower = c.to_ascii_lowercase();
            if lower.is_ascii_lowercase() {
                return vec![lower as u8 - b'a' + 1];
            }
        }
    }
    if application_cursor {
        let suffix = match key.code {
            KeyCode::Up => Some('A'),
            KeyCode::Down => Some('B'),
            KeyCode::Right => Some('C'),
            KeyCode::Left => Some('D'),
            _ => None,
        };
        if let Some(suffix) = suffix {
            return format!("\x1bO{suffix}").into_bytes();
        }
    }
    let sequence = match key.code {
        KeyCode::Enter => "\r",
        KeyCode::Backspace => "\x7f",
        KeyCode::Tab => "\t",
        KeyCode::BackTab => "\x1b[Z",
        KeyCode::Esc => "\x1b",
        KeyCode::Up => "\x1b[A",
        KeyCode::Down => "\x1b[B",
        KeyCode::Right => "\x1b[C",
        KeyCode::Left => "\x1b[D",
        KeyCode::Home => "\x1b[H",
        KeyCode::End => "\x1b[F",
        KeyCode::Delete => "\x1b[3~",
        KeyCode::Insert => "\x1b[2~",
        KeyCode::PageUp => "\x1b[5~",
        KeyCode::PageDown => "\x1b[6~",
        KeyCode::F(1) => "\x1bOP",
        KeyCode::F(2) => "\x1bOQ",
        KeyCode::F(3) => "\x1bOR",
        KeyCode::F(4) => "\x1bOS",
        KeyCode::F(5) => "\x1b[15~",
        KeyCode::F(6) => "\x1b[17~",
        KeyCode::F(7) => "\x1b[18~",
        KeyCode::F(8) => "\x1b[19~",
        KeyCode::F(9) => "\x1b[20~",
        KeyCode::F(10) => "\x1b[21~",
        KeyCode::F(11) => "\x1b[23~",
        KeyCode::F(12) => "\x1b[24~",
        KeyCode::Char(c) => {
            let mut out = Vec::new();
            if key.modifiers.contains(KeyModifiers::ALT) {
                out.push(0x1b);
            }
            let mut buffer = [0; 4];
            out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            return out;
        }
        _ => return Vec::new(),
    };
    sequence.as_bytes().to_vec()
}

/// Mouse position translated to the screen of the script, drawn at `area`.
fn mouse_bytes(mouse: MouseEvent, screen: &vt100::Screen, area: Rect) -> Option<Vec<u8>> {
    use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};
    let mode = screen.mouse_protocol_mode();
    if mode == Mode::None {
        return None;
    }
    let (rows, cols) = screen.size();
    let x = mouse.column.checked_sub(area.x)?;
    let y = mouse.row.checked_sub(area.y)?;
    if x >= cols || y >= rows {
        return None;
    }
    let button = |button| match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    let (mut code, release) = match mouse.kind {
        MouseEventKind::Down(b) => (button(b), false),
        MouseEventKind::Up(b) if mode != Mode::Press => (button(b), true),
        MouseEventKind::Drag(b) if matches!(mode, Mode::ButtonMotion | Mode::AnyMotion) => {
            (button(b) + 32, false)
        }
        MouseEventKind::Moved if mode == Mode::AnyMotion => (35, false),
        MouseEventKind::ScrollUp => (64, false),
        MouseEventKind::ScrollDown => (65, false),
        _ => return None,
    };
    if mouse.modifiers.contains(KeyModifiers::SHIFT) {
        code += 4;
    }
    if mouse.modifiers.contains(KeyModifiers::ALT) {
        code += 8;
    }
    if mouse.modifiers.contains(KeyModifiers::CONTROL) {
        code += 16;
    }
    let (x, y) = (u32::from(x) + 1, u32::from(y) + 1);
    match screen.mouse_protocol_encoding() {
        Encoding::Sgr => {
            Some(format!("\x1b[<{code};{x};{y}{}", if release { 'm' } else { 'M' }).into_bytes())
        }
        encoding => {
            if release {
                code = 3;
            }
            let mut output = b"\x1b[M".to_vec();
            for value in [code + 32, x + 32, y + 32] {
                if encoding == Encoding::Default {
                    output.push(u8::try_from(value).ok()?);
                } else {
                    let mut buf = [0; 4];
                    output
                        .extend_from_slice(char::from_u32(value)?.encode_utf8(&mut buf).as_bytes());
                }
            }
            Some(output)
        }
    }
}

/// Title, rule, then the script on the full width, then its state and what can be done.
struct Areas {
    title: Rect,
    rule: Rect,
    screen: Rect,
    footer: Rect,
}

impl Areas {
    fn new(area: Rect) -> Self {
        let row = |y: u16| Rect::new(area.x, area.y + y, area.width, 1).intersection(area);
        Self {
            title: row(0),
            rule: row(1),
            screen: Rect::new(
                area.x,
                area.y + 2,
                area.width.max(1),
                area.height.saturating_sub(3).max(1),
            ),
            footer: row(area.height.saturating_sub(1)),
        }
    }
    fn pty_size(&self) -> PtySize {
        PtySize {
            rows: self.screen.height,
            cols: self.screen.width,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

fn areas() -> io::Result<Areas> {
    let (cols, rows) = crossterm::terminal::size()?;
    Ok(Areas::new(Rect::new(0, 0, cols, rows)))
}

fn color(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(n) => Color::Indexed(n),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn render(screen: &vt100::Screen) -> Vec<Line<'static>> {
    let (rows, cols) = screen.size();
    (0..rows)
        .map(|row| {
            let mut spans = Vec::new();
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let mut style = Style::default()
                    .fg(color(cell.fgcolor()))
                    .bg(color(cell.bgcolor()));
                if cell.bold() {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.italic() {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                if cell.inverse() {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                spans.push(Span::styled(
                    if cell.has_contents() {
                        cell.contents()
                    } else {
                        " ".to_owned()
                    },
                    style,
                ));
            }
            Line::from(spans)
        })
        .collect()
}

/// How a script ended. `output` is its text, as it could be read by scrolling.
pub struct Outcome {
    pub code: u32,
    pub duration: Duration,
    pub output: String,
    pub rerun: bool,
}

/// Everything the history still holds, oldest line first.
fn transcript(parser: &mut vt100::Parser) -> String {
    let (rows, cols) = parser.screen().size();
    let page = usize::from(rows);
    let position = parser.screen().scrollback();
    parser.set_scrollback(usize::MAX);
    let mut above = parser.screen().scrollback();
    let mut lines: Vec<String> = Vec::new();
    loop {
        parser.set_scrollback(above);
        let visible = parser.screen().rows(0, cols);
        lines.extend(visible.take(page).map(|line| line.trim_end().to_owned()));
        if above == 0 {
            break;
        }
        // The last page overlaps the one before when the history is not a whole number of pages.
        if above < page {
            lines.truncate(lines.len() - (page - above));
        }
        above = above.saturating_sub(page);
    }
    parser.set_scrollback(position);
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

/// Write an output next to where the tool was started, never over an existing file.
pub fn save(script: &str, output: &str) -> (Tone, String) {
    match write_new_file(&std::env::current_dir().unwrap_or_default(), script, output) {
        Ok(file) => (Tone::Success, (t().output_saved)(&file)),
        Err(error) => (Tone::Failure, (t().output_not_saved)(&error.to_string())),
    }
}

fn write_new_file(folder: &std::path::Path, script: &str, output: &str) -> io::Result<String> {
    // The name may come from a web page: keep it inside the folder.
    let stem: String = script
        .rsplit_once('.')
        .map_or(script, |(stem, _)| stem)
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        // An output may contain secrets.
        options.mode(0o600);
    }
    let mut copy = 1;
    loop {
        let name = match copy {
            1 => format!("{stem}.log"),
            _ => format!("{stem}-{copy}.log"),
        };
        match options.open(folder.join(&name)) {
            Ok(mut file) => {
                file.write_all(output.as_bytes())?;
                file.write_all(b"\n")?;
                return Ok(name);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => copy += 1,
            Err(error) => return Err(error),
        }
    }
}

struct State<'a> {
    run: &'a Run,
    parser: vt100::Parser,
    elapsed: Duration,
    /// Exit code, once all the output has been read.
    ended: Option<u32>,
    /// Ctrl+C was pressed: the exit code alone does not always tell.
    interrupted: bool,
    message: Option<(Tone, String)>,
}

impl State<'_> {
    fn buttons(&self) -> Vec<Button> {
        let t = t();
        if self.ended.is_none() {
            return Vec::new();
        }
        vec![
            Button::new(KeyCode::Enter, t.go_back),
            Button::new(RERUN, t.rerun),
            Button::new(SAVE, t.save_output),
            Button::new(KeyCode::PageUp, t.history),
        ]
    }
}

fn draw(frame: &mut Frame, state: &State, theme: Theme) -> Zones {
    let t = t();
    let areas = Areas::new(frame.area());
    let mut painter = Painter::new(frame, theme);
    let pad = || piece(" ", Style::new());

    let elapsed = format!("{} ", (t.duration)(state.elapsed));
    let mut title = vec![pad()];
    if let Some((position, total)) = state.run.series {
        title.push(piece(
            format!("{}  ", (t.series_progress)(position, total)),
            theme.accent(),
        ));
    }
    let name = truncate(&state.run.entry.name, areas.title.width.into());
    title.push(piece(name, theme.strong()));
    let used = crate::paint::pieces_width(&title) + width(&elapsed) + 6;
    let room = usize::from(areas.title.width).saturating_sub(used);
    if room >= 20 {
        let location = compact_location(&location_label(&state.run.entry.url), room);
        title.push(piece(format!("   {location}"), theme.dim()));
    }
    painter.split_line(areas.title, title, vec![piece(elapsed, theme.dim())]);

    painter.rule(areas.rule);
    let hint = state
        .ended
        .filter(|code| *code != 0)
        .map(|code| if state.interrupted { INTERRUPTED } else { code })
        .and_then(t.exit_hint)
        .map(str::to_owned);
    let message = state
        .message
        .clone()
        .or_else(|| hint.map(|hint| (Tone::Failure, hint)));
    if let Some((tone, text)) = message {
        let style = match tone {
            Tone::Success => theme.success(),
            Tone::Failure => theme.error(),
            Tone::Neutral => theme.strong(),
        };
        let place = Rect::new(2, areas.rule.y, areas.rule.width.saturating_sub(4), 1);
        painter.line(place, vec![piece(format!(" {text} "), style)]);
    }

    let screen = state.parser.screen();
    let place = areas.screen.intersection(painter.frame.area());
    painter
        .frame
        .render_widget(Paragraph::new(render(screen)), place);
    if state.ended.is_none() && screen.scrollback() == 0 && !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        if row < place.height && col < place.width {
            painter
                .frame
                .set_cursor_position((place.x + col, place.y + row));
        }
    }

    let (status, style) = match state.ended {
        None => (
            format!("{} {}", theme.spinner(state.elapsed), t.running),
            theme.accent(),
        ),
        Some(0) => (
            format!("{} {}", theme.success_glyph(), t.finished),
            theme.success(),
        ),
        Some(code) => (
            format!("{} {}", theme.failure_glyph(), (t.failed)(code)),
            theme.error(),
        ),
    };
    let rest = painter.line(
        areas.footer,
        vec![pad(), piece(status, style), piece("  ", Style::new())],
    );
    if state.ended.is_some() {
        painter.buttons(rest, &state.buttons(), Some(0));
    } else {
        let interrupt = painter.shortcut("Ctrl+C", t.interrupt, false);
        let rest = painter.group(rest, interrupt, Target::Key(KeyCode::Char('c')));
        let history = format!("   {}+{}", t.shift, key_label(KeyCode::PageUp));
        let history = painter.shortcut(&history, t.history, false);
        painter.line(rest, history.into());
    }
    painter.zones
}

/// Run a confirmed script until it ends and, outside a series, until the user leaves it.
pub fn run(run: &Run, theme: Theme) -> Result<Outcome, Problem> {
    let (command, _temporary) =
        prepare_script(&run.entry, &run.code.bytes, &run.options, run.elevate)?;
    run_command(run, &command, theme).map_err(|error| (t().console_problem)(&error.to_string()))
}

fn pty_command(command: &Command, elevate: bool) -> CommandBuilder {
    let mut builder = CommandBuilder::new(command.get_program());
    builder.args(command.get_args());
    if elevate {
        builder.env_clear();
        for name in ["TERM", "LANG", "LC_ALL", "LC_MESSAGES"] {
            if let Some(value) = std::env::var_os(name) {
                builder.env(name, value);
            }
        }
    } else {
        for (name, value) in command.get_envs() {
            if let Some(value) = value {
                builder.env(name, value);
            } else {
                builder.env_remove(name);
            }
        }
    }
    builder.env_remove(GITHUB_TOKEN_ENV);
    if let Some(dir) = command.get_current_dir() {
        builder.cwd(dir);
    }
    builder
}

fn run_command(run: &Run, command: &Command, theme: Theme) -> io::Result<Outcome> {
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    // This terminal shares the alternate screen with the explorer. Clear the
    // old frame before Ratatui compares against its initially empty buffer.
    clear_screen(&mut terminal)?;
    let mut dimensions = areas()?.pty_size();
    let pair = native_pty_system()
        .openpty(dimensions)
        .map_err(io::Error::other)?;
    let mut reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
    let mut writer = pair.master.take_writer().map_err(io::Error::other)?;
    let mut child = pair
        .slave
        .spawn_command(pty_command(command, run.elevate))
        .map_err(|error| {
            // Some PTY backends include the full command line in a spawn error.
            if run.options.len() > 0 {
                io::Error::other(t().spawn_options_failed)
            } else {
                io::Error::other(error)
            }
        })?;
    drop(pair.slave);
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(128);
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let started = Instant::now();
    let mut state = State {
        run,
        parser: vt100::Parser::new(dimensions.rows, dimensions.cols, HISTORY_LINES),
        elapsed: Duration::ZERO,
        ended: None,
        interrupted: false,
        message: None,
    };
    let mut completed: Option<(u32, Instant)> = None;
    let result = (|| -> io::Result<bool> {
        loop {
            let mut disconnected = false;
            let mut queue_empty = false;
            for _ in 0..128 {
                match rx.try_recv() {
                    Ok(bytes) => state.parser.process(&bytes),
                    Err(mpsc::TryRecvError::Empty) => {
                        queue_empty = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if completed.is_none() {
                completed = child
                    .try_wait()?
                    .map(|status| (status.exit_code(), Instant::now()));
            }
            state.elapsed = completed.map_or_else(Instant::now, |(_, at)| at) - started;
            if let Some((code, at)) = completed {
                if disconnected || (queue_empty && at.elapsed() >= Duration::from_millis(500)) {
                    state.ended = Some(code);
                    // The report of the series gathers the outputs: no stop between scripts.
                    if run.series.is_some() {
                        return Ok(false);
                    }
                }
            }
            let mut zones = Zones::default();
            terminal.draw(|frame| zones = draw(frame, &state, theme))?;
            if !event::poll(Duration::from_millis(50))? {
                continue;
            }
            let mut event = event::read()?;
            // A click on a written key is that key.
            if let Event::Mouse(mouse) = event {
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    let pressed = match zones.at(mouse.column, mouse.row) {
                        Some((_, Target::Button(index))) => state
                            .buttons()
                            .get(*index)
                            .map(|button| KeyEvent::new(button.key, KeyModifiers::NONE)),
                        Some((_, Target::Key(code))) => {
                            Some(KeyEvent::new(*code, KeyModifiers::CONTROL))
                        }
                        _ => None,
                    };
                    if let Some(key) = pressed {
                        event = Event::Key(key);
                    }
                }
            }
            match event {
                Event::Resize(_, _) => {
                    dimensions = areas()?.pty_size();
                    pair.master.resize(dimensions).map_err(io::Error::other)?;
                    state.parser.set_size(dimensions.rows, dimensions.cols);
                    clear_screen(&mut terminal)?;
                }
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    let ended = state.ended.is_some();
                    let page = usize::from(dimensions.rows);
                    let position = state.parser.screen().scrollback();
                    let history = ended || key.modifiers.contains(KeyModifiers::SHIFT);
                    match key.code {
                        KeyCode::PageUp if history => {
                            state.parser.set_scrollback(position.saturating_add(page))
                        }
                        KeyCode::PageDown if history => {
                            state.parser.set_scrollback(position.saturating_sub(page))
                        }
                        KeyCode::Up if ended => state.parser.set_scrollback(position + 1),
                        KeyCode::Down if ended => {
                            state.parser.set_scrollback(position.saturating_sub(1))
                        }
                        KeyCode::Home if ended => state.parser.set_scrollback(usize::MAX),
                        KeyCode::End if ended => state.parser.set_scrollback(0),
                        KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') if ended => {
                            return Ok(false)
                        }
                        RERUN if ended => return Ok(true),
                        SAVE if ended => {
                            let output = transcript(&mut state.parser);
                            state.message = Some(save(&run.entry.name, &output));
                        }
                        _ if completed.is_none() => {
                            state.interrupted |= key.code == KeyCode::Char('c')
                                && key.modifiers.contains(KeyModifiers::CONTROL);
                            state.parser.set_scrollback(0);
                            let application = state.parser.screen().application_cursor();
                            writer.write_all(&key_bytes(key, application))?;
                            writer.flush()?;
                        }
                        _ => {}
                    }
                }
                Event::Paste(text) if completed.is_none() => {
                    state.parser.set_scrollback(0);
                    let bracketed = state.parser.screen().bracketed_paste();
                    if bracketed {
                        writer.write_all(b"\x1b[200~")?;
                    }
                    writer.write_all(text.as_bytes())?;
                    if bracketed {
                        writer.write_all(b"\x1b[201~")?;
                    }
                    writer.flush()?;
                }
                Event::Mouse(mouse)
                    if completed.is_none()
                        && state.parser.screen().mouse_protocol_mode()
                            != vt100::MouseProtocolMode::None =>
                {
                    let area = areas()?.screen;
                    if area.contains(Position::new(mouse.column, mouse.row)) {
                        if let Some(bytes) = mouse_bytes(mouse, state.parser.screen(), area) {
                            writer.write_all(&bytes)?;
                            writer.flush()?;
                        }
                    }
                }
                Event::Mouse(mouse) => {
                    let position = state.parser.screen().scrollback();
                    match mouse.kind {
                        MouseEventKind::ScrollUp => state.parser.set_scrollback(position + 3),
                        MouseEventKind::ScrollDown => {
                            state.parser.set_scrollback(position.saturating_sub(3))
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    })();
    if result.is_err() && completed.is_none() {
        #[cfg(unix)]
        let stopped = run.elevate && stop_sudo(&mut *child);
        #[cfg(not(unix))]
        let stopped = false;
        if !stopped {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    Ok(Outcome {
        rerun: result?,
        code: state.ended.unwrap_or(1),
        duration: state.elapsed,
        output: transcript(&mut state.parser),
    })
}

#[cfg(unix)]
fn stop_sudo(child: &mut dyn portable_pty::Child) -> bool {
    use rustix::process::{kill_process, Pid, Signal};

    let Some(pid) = child.process_id().and_then(|pid| Pid::from_raw(pid as i32)) else {
        return false;
    };
    if matches!(child.try_wait(), Ok(Some(_))) {
        return true;
    }
    // Let sudo relay the termination signal to the privileged command.
    if kill_process(pid, Signal::TERM).is_ok() {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => thread::sleep(Duration::from_millis(25)),
                Err(_) => break,
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudo_pty_does_not_use_script_environment_options() {
        let mut command = Command::new("sudo");
        command.env("SUDO_PROMPT", "custom prompt");
        command.env(GITHUB_TOKEN_ENV, "test token");
        let isolated = pty_command(&command, true);
        assert!(isolated.get_env("SUDO_PROMPT").is_none());
        assert!(isolated.get_env(GITHUB_TOKEN_ENV).is_none());
    }
    #[test]
    fn input_encodes_navigation_control_and_unicode() {
        assert_eq!(
            key_bytes(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                false
            ),
            b"\x03"
        );
        assert_eq!(
            key_bytes(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), false),
            b"\x1b[A"
        );
        assert_eq!(
            key_bytes(KeyEvent::new(KeyCode::Char('é'), KeyModifiers::NONE), false),
            "é".as_bytes()
        );
    }
    #[test]
    fn terminal_keeps_output_and_scrollback() {
        let mut parser = vt100::Parser::new(2, 30, HISTORY_LINES);
        parser.process(b"first\r\nsecond\r\nerror\r\n");
        assert!(parser.screen().contents().contains("error"));
        parser.set_scrollback(2);
        assert!(parser.screen().contents().contains("first"));
    }

    #[test]
    fn transcript_is_complete_whatever_the_history_length() {
        for count in [1, 4, 5, 6, 9, 10, 11, 23] {
            let expected: Vec<String> = (1..=count).map(|n| format!("ligne {n}")).collect();
            let mut parser = vt100::Parser::new(5, 30, HISTORY_LINES);
            parser.process(expected.join("\r\n").as_bytes());
            assert_eq!(
                transcript(&mut parser),
                expected.join("\n"),
                "{count} lignes"
            );
            parser.process(b"\r\n");
            assert_eq!(
                transcript(&mut parser),
                expected.join("\n"),
                "{count} lignes"
            );
        }
    }

    #[test]
    fn outputs_are_saved_beside_each_other_and_stay_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let save = |name| write_new_file(folder.path(), name, "sortie").unwrap();
        assert_eq!(save("essai.sh"), "essai.log");
        assert_eq!(save("essai.sh"), "essai-2.log");
        assert_eq!(save("../../.profile.sh"), "_______profile.log");
        assert_eq!(
            std::fs::read_to_string(folder.path().join("essai-2.log")).unwrap(),
            "sortie\n"
        );
    }
}
