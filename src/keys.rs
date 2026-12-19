//! Keyboard: one table gives every shortcut to the dispatcher, the action bar and the help.
use crate::{
    app::{App, Contents, Dialog, Focus, Form, Overlay, Report, SeriesEdit, Sheet},
    input::Input,
    location::{source_for, Source, SOURCES},
    run_options::{FieldKind, OptionField},
    script::shell,
    texts::t,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    Open,
    Parent,
    Back,
    Toggle,
    Search,
    Run,
    Clear,
    Journal,
    Filter,
    Refresh,
    Address,
    Source(Source),
    SavedSources,
    Glyphs,
    Compact,
    Help,
    Quit,
}

const fn char(c: char) -> KeyCode {
    KeyCode::Char(c)
}

/// The first key of each command is the one shown on screen.
pub const BINDINGS: &[(Command, &[KeyCode])] = &[
    (Command::Up, &[KeyCode::Up, char('k')]),
    (Command::Down, &[KeyCode::Down, char('j')]),
    (Command::PageUp, &[KeyCode::PageUp]),
    (Command::PageDown, &[KeyCode::PageDown]),
    (Command::First, &[KeyCode::Home, char('g')]),
    (Command::Last, &[KeyCode::End, char('G')]),
    (Command::Open, &[KeyCode::Enter, KeyCode::Right]),
    (Command::Parent, &[KeyCode::Left, KeyCode::Backspace]),
    (Command::Back, &[KeyCode::Esc]),
    (Command::Toggle, &[char(' ')]),
    (Command::Search, &[char('/')]),
    (Command::Run, &[char('x')]),
    (Command::Clear, &[char('c')]),
    (Command::Journal, &[char('J')]),
    (Command::Filter, &[char('t')]),
    (Command::Refresh, &[char('r')]),
    (Command::Address, &[char('o')]),
    (Command::Source(Source::Local), &[char('1')]),
    (Command::Source(Source::Http), &[char('2')]),
    (Command::Source(Source::Github), &[char('3')]),
    (Command::SavedSources, &[char('f')]),
    (Command::Glyphs, &[char('i')]),
    (Command::Compact, &[char('m')]),
    (Command::Help, &[char('?')]),
    (Command::Quit, &[char('q')]),
];

pub fn keys(command: Command) -> &'static [KeyCode] {
    BINDINGS
        .iter()
        .find(|(bound, _)| *bound == command)
        .map_or(&[], |(_, keys)| keys)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Browse,
    Run,
    Reading,
    Console,
    General,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Move,
    Pages,
    Ends,
    Open,
    Parent,
    Search,
    Filter,
    Refresh,
    Sources,
    SavedSources,
    Address,
    Toggle,
    Run,
    Clear,
    ReorderSeries,
    RemoveFromSeries,
    Journal,
    Scroll,
    Execute,
    RunOptions,
    #[cfg(unix)]
    Elevate,
    StopOnError,
    Interrupt,
    History,
    Save,
    Rerun,
    Back,
    Zones,
    Glyphs,
    Compact,
    Help,
    Quit,
    QuitNow,
}

pub enum Keys {
    Of(&'static [Command]),
    Other(&'static [KeyCode]),
    /// Running, and the answer that depends on the language.
    Execute,
    Control(char),
    Shift(&'static [KeyCode]),
}

pub const EXECUTE: KeyCode = char('x');
pub const STOP_ON_ERROR: KeyCode = char('e');
pub const SERIES_UP: KeyCode = char('u');
pub const SERIES_DOWN: KeyCode = char('d');
pub const SERIES_REMOVE: KeyCode = KeyCode::Delete;
pub const RETRY: KeyCode = char('r');
pub const RERUN: KeyCode = char('r');
pub const SAVE: KeyCode = char('s');
pub const OPTIONS: KeyCode = char('a');
const ADD_FAVORITE: KeyCode = char('a');
const REMOVE_FAVORITE: KeyCode = char('d');
const SUDO: KeyCode = char('u');
const ADD_ARGUMENT: KeyCode = char('a');
const ADD_VARIABLE: KeyCode = char('v');

pub const HELP: &[(Section, &[(Topic, Keys)])] = &[
    (
        Section::Browse,
        &[
            (Topic::Move, Keys::Of(&[Command::Up, Command::Down])),
            (
                Topic::Pages,
                Keys::Of(&[Command::PageUp, Command::PageDown]),
            ),
            (Topic::Ends, Keys::Of(&[Command::First, Command::Last])),
            (Topic::Open, Keys::Of(&[Command::Open])),
            (Topic::Parent, Keys::Of(&[Command::Parent])),
            (Topic::Search, Keys::Of(&[Command::Search])),
            (Topic::Filter, Keys::Of(&[Command::Filter])),
            (Topic::Refresh, Keys::Of(&[Command::Refresh])),
            (
                Topic::Sources,
                Keys::Of(&[
                    Command::Source(Source::Local),
                    Command::Source(Source::Http),
                    Command::Source(Source::Github),
                ]),
            ),
            (Topic::SavedSources, Keys::Of(&[Command::SavedSources])),
            (Topic::Address, Keys::Of(&[Command::Address])),
        ],
    ),
    (
        Section::Run,
        &[
            (Topic::Toggle, Keys::Of(&[Command::Toggle])),
            (Topic::Run, Keys::Of(&[Command::Run])),
            (Topic::Clear, Keys::Of(&[Command::Clear])),
            (Topic::ReorderSeries, Keys::Other(&[SERIES_UP, SERIES_DOWN])),
            (Topic::RemoveFromSeries, Keys::Other(&[SERIES_REMOVE])),
            (Topic::StopOnError, Keys::Other(&[STOP_ON_ERROR])),
            (Topic::Journal, Keys::Of(&[Command::Journal])),
        ],
    ),
    (
        Section::Reading,
        &[
            (
                Topic::Scroll,
                Keys::Other(&[
                    KeyCode::Up,
                    KeyCode::Down,
                    KeyCode::PageUp,
                    KeyCode::PageDown,
                ]),
            ),
            (Topic::Execute, Keys::Execute),
            (Topic::RunOptions, Keys::Other(&[OPTIONS])),
            #[cfg(unix)]
            (Topic::Elevate, Keys::Other(&[SUDO])),
        ],
    ),
    (
        Section::Console,
        &[
            (Topic::Interrupt, Keys::Control('C')),
            (
                Topic::History,
                Keys::Shift(&[KeyCode::PageUp, KeyCode::PageDown]),
            ),
            (Topic::Rerun, Keys::Other(&[RERUN])),
            (Topic::Save, Keys::Other(&[SAVE])),
        ],
    ),
    (
        Section::General,
        &[
            (Topic::Back, Keys::Of(&[Command::Back])),
            (Topic::Zones, Keys::Other(&[KeyCode::Tab, KeyCode::BackTab])),
            (Topic::Glyphs, Keys::Of(&[Command::Glyphs])),
            (Topic::Compact, Keys::Of(&[Command::Compact])),
            (Topic::Help, Keys::Of(&[Command::Help])),
            (Topic::Quit, Keys::Of(&[Command::Quit])),
            (Topic::QuitNow, Keys::Control('C')),
        ],
    ),
];

impl Keys {
    pub fn label(&self) -> String {
        let t = t();
        let join = |codes: &[KeyCode]| {
            codes
                .iter()
                .map(|code| (t.key)(*code))
                .collect::<Vec<_>>()
                .join(" ")
        };
        match self {
            // Alternatives of a single command are all listed; groups show one key each.
            Keys::Of([command]) => join(keys(*command)),
            Keys::Of(commands) => join(&commands.iter().map(|c| keys(*c)[0]).collect::<Vec<_>>()),
            Keys::Other(codes) => join(codes),
            Keys::Execute => join(&[EXECUTE, t.yes]),
            Keys::Control(c) => format!("Ctrl+{c}"),
            Keys::Shift(codes) => format!("{}+{}", t.shift, join(codes)),
        }
    }
}

/// Text of `--help`.
pub fn command_line_help() -> String {
    let t = t();
    let mut text = t.usage.to_owned();
    for (section, topics) in HELP {
        text.push_str(&format!("\n{}\n", (t.section)(*section)));
        for (topic, keys) in *topics {
            text.push_str(&format!("  {:<18} {}\n", keys.label(), (t.topic)(*topic)));
        }
    }
    text.push('\n');
    text.push_str(t.usage_notes);
    text
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub key: KeyCode,
    pub label: &'static str,
    /// False while this action is waiting or unavailable.
    pub ready: bool,
}

impl Button {
    pub const fn new(key: KeyCode, label: &'static str) -> Self {
        Self {
            key,
            label,
            ready: true,
        }
    }
}

/// Commands of the action bar, most useful first: the last ones leave when space runs out.
pub fn actions(app: &App) -> Vec<Command> {
    if app.loading.is_some() {
        return vec![Command::Back];
    }
    let mut actions = vec![
        Command::Open,
        Command::Quit,
        Command::Help,
        Command::Search,
        Command::Run,
        Command::Toggle,
    ];
    if !app.selection.is_empty() {
        actions.push(Command::Clear);
    }
    actions.push(Command::Filter);
    if !app.at_root() {
        actions.push(Command::Parent);
    }
    actions.push(Command::Refresh);
    if app.active_source() != Source::Local {
        actions.push(Command::Address);
    }
    actions.push(Command::Journal);
    actions.push(Command::Compact);
    actions
}

/// Going back comes first in every dialog, what it asks for comes next.
pub fn buttons(app: &App, dialog: &Dialog) -> Vec<Button> {
    let t = t();
    let back = Button::new(KeyCode::Esc, t.go_back);
    let cancel = Button::new(KeyCode::Esc, t.cancel);
    let waiting = app.loading.is_some();
    match dialog {
        Dialog::SavedSources { cursor } => {
            let mut buttons = vec![back];
            if let Some((favorite, _)) = app.saved_sources.rows().nth(*cursor) {
                buttons.push(Button::new(KeyCode::Enter, t.open));
                if favorite {
                    buttons.push(Button::new(REMOVE_FAVORITE, t.remove_favorite));
                }
            }
            if app
                .current
                .as_ref()
                .is_some_and(|url| app.saved_sources.can_favorite(url))
            {
                buttons.push(Button::new(ADD_FAVORITE, t.favorite_current));
            }
            buttons
        }
        Dialog::Address { .. } if waiting => vec![cancel],
        Dialog::Address { .. } => vec![cancel, Button::new(KeyCode::Enter, t.open)],
        Dialog::Username { .. } => vec![cancel, Button::new(KeyCode::Enter, t.next)],
        Dialog::Password { .. } => vec![cancel, Button::new(KeyCode::Enter, t.sign_in)],
        Dialog::Script(sheet) => match &sheet.contents {
            Contents::Failed(_) => vec![back, Button::new(RETRY, t.retry)],
            _ if app.ready_script(sheet).is_some() => {
                let mut buttons = vec![back];
                if app.runnable(sheet).is_some() {
                    buttons.push(Button::new(EXECUTE, t.execute));
                }
                buttons.push(Button::new(OPTIONS, t.run_options));
                if sheet.sudo_available {
                    buttons.push(Button::new(SUDO, (t.sudo_button)(sheet.elevate)));
                }
                buttons
            }
            _ => vec![back],
        },
        Dialog::Options(editor) => match editor.field.as_ref().map(|field| &field.kind) {
            Some(FieldKind::Name) => vec![cancel, Button::new(KeyCode::Enter, t.next)],
            Some(_) => vec![cancel, Button::new(KeyCode::Enter, t.add_option)],
            None => {
                let mut buttons = vec![
                    cancel,
                    Button::new(SAVE, t.apply_options),
                    Button::new(ADD_ARGUMENT, t.add_argument),
                    Button::new(ADD_VARIABLE, t.add_variable),
                ];
                if editor.options.len() > 0 {
                    buttons.push(Button::new(KeyCode::Delete, t.remove_option));
                }
                buttons
            }
        },
        Dialog::Series { cursor, .. } => vec![
            back,
            Button::new(EXECUTE, t.series_start),
            Button::new(STOP_ON_ERROR, (t.stop_on_error)(app.stop_on_error)),
            Button {
                ready: *cursor > 0,
                ..Button::new(SERIES_UP, t.series_up)
            },
            Button {
                ready: *cursor < app.selection.len().saturating_sub(1),
                ..Button::new(SERIES_DOWN, t.series_down)
            },
            Button::new(SERIES_REMOVE, t.series_remove),
        ],
        Dialog::Report(_) => vec![
            Button::new(KeyCode::Esc, t.close),
            Button::new(KeyCode::Enter, t.see_output),
        ],
        Dialog::Output { .. } => vec![back, Button::new(SAVE, t.save_output)],
        Dialog::Problem { retry: Some(_), .. } => vec![
            Button::new(KeyCode::Esc, t.close),
            Button::new(RETRY, t.retry),
        ],
        Dialog::Problem { .. } | Dialog::Journal(_) | Dialog::Help(_) => {
            vec![Button::new(KeyCode::Esc, t.close)]
        }
        Dialog::Quit => vec![
            Button::new(KeyCode::Esc, t.stay),
            Button::new(char('q'), t.quit),
        ],
    }
}

impl App {
    pub fn key(&mut self, key: KeyEvent) {
        let key = if key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT) {
            KeyEvent::new(KeyCode::BackTab, key.modifiers)
        } else {
            key
        };
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        self.notice = None;
        if self.loading.is_some() {
            return match key.code {
                KeyCode::Esc => self.escape_loading(),
                // In the search field, `q` is a letter typed too early.
                KeyCode::Char('q')
                    if self.overlays.is_empty()
                        && self.series.is_none()
                        && self.focus != Focus::Search =>
                {
                    self.loading = None;
                    self.ask_to_quit();
                }
                _ => {}
            };
        }
        if !self.overlays.is_empty() {
            return self.dialog_key(key);
        }
        if self.focus == Focus::Search {
            return self.search_key(key);
        }
        if control || key.modifiers.contains(KeyModifiers::ALT) {
            return;
        }
        match (self.focus, key.code) {
            (_, KeyCode::Tab) => self.next_zone(false),
            (_, KeyCode::BackTab) => self.next_zone(true),
            (Focus::List, _) => self.shortcut(key.code),
            (_, KeyCode::Left) => {
                self.focus_index = self
                    .focus_index
                    .min(self.zone_length() - 1)
                    .saturating_sub(1)
            }
            (_, KeyCode::Right) => {
                self.focus_index = self
                    .focus_index
                    .saturating_add(1)
                    .min(self.zone_length() - 1)
            }
            (_, KeyCode::Enter | KeyCode::Char(' ')) => self.activate_zone(),
            (_, KeyCode::Esc | KeyCode::Up | KeyCode::Down) => self.focus(Focus::List),
            _ => self.shortcut(key.code),
        }
    }

    /// A pending reading leaves with its sheet; everything else stays where it was.
    fn escape_loading(&mut self) {
        self.cancel_loading();
        if matches!(
            self.overlays.last(),
            Some(Overlay {
                dialog: Dialog::Script(_),
                ..
            })
        ) {
            self.overlays.pop();
        }
    }

    fn shortcut(&mut self, code: KeyCode) {
        let command = BINDINGS
            .iter()
            .find(|(_, keys)| keys.contains(&code))
            .map(|(command, _)| *command);
        if let Some(command) = command {
            self.command(command);
        }
    }

    pub fn command(&mut self, command: Command) {
        let page = self.page.saturating_sub(1).max(1) as isize;
        match command {
            Command::Up => self.move_cursor(-1),
            Command::Down => self.move_cursor(1),
            Command::PageUp => self.move_cursor(-page),
            Command::PageDown => self.move_cursor(page),
            Command::First => self.move_cursor(isize::MIN),
            Command::Last => self.move_cursor(isize::MAX),
            Command::Open => self.open_highlighted(),
            Command::Parent => self.parent(),
            Command::Back if self.loading.is_some() => self.escape_loading(),
            Command::Back => self.back(),
            Command::Toggle => self.toggle(),
            Command::Search => self.focus(Focus::Search),
            Command::Run => self.confirm_run(),
            Command::Clear => self.clear_selection(),
            Command::Journal => self.show_journal(),
            Command::Filter => self.toggle_filter(),
            Command::Refresh => self.refresh(),
            Command::Address => match self.current.as_ref().map(source_for) {
                Some(Source::Local) | None => self.choose_source(Source::Http),
                Some(source) => self.choose_source(source),
            },
            Command::Source(source) => self.choose_source(source),
            Command::SavedSources => self.push(Dialog::SavedSources { cursor: 0 }),
            Command::Glyphs => self.theme.next_glyphs(),
            Command::Compact => self.theme.compact = !self.theme.compact,
            Command::Help => self.push(Dialog::Help(Default::default())),
            Command::Quit => self.ask_to_quit(),
        }
    }

    fn next_zone(&mut self, backwards: bool) {
        const ZONES: [Focus; 5] = [
            Focus::List,
            Focus::Actions,
            Focus::Sources,
            Focus::Path,
            Focus::Search,
        ];
        let index = ZONES
            .iter()
            .position(|zone| *zone == self.focus)
            .unwrap_or(0);
        let step = if backwards { ZONES.len() - 1 } else { 1 };
        self.focus(ZONES[(index + step) % ZONES.len()]);
    }

    /// Number of items the arrows reach in the focused zone.
    fn zone_length(&self) -> usize {
        match self.focus {
            Focus::Sources => SOURCES.len() + 1,
            Focus::Path => self.crumbs().len().max(1),
            Focus::Actions => self.zones.actions().len().max(1),
            Focus::List | Focus::Search => 1,
        }
    }

    fn activate_zone(&mut self) {
        match self.focus {
            Focus::Sources => {
                let source = SOURCES.get(self.focus_index);
                self.focus(Focus::List);
                match source {
                    Some(source) => self.choose_source(*source),
                    None => self.command(Command::SavedSources),
                }
            }
            Focus::Path => {
                let crumbs = self.crumbs();
                let index = self.focus_index.min(crumbs.len().saturating_sub(1));
                self.focus(Focus::List);
                if let Some(crumb) = crumbs.get(index) {
                    self.request(crate::app::Action::Open(crumb.url.clone()));
                }
            }
            Focus::Actions => {
                if let Some(command) = self.zones.actions().get(self.focus_index).copied() {
                    self.command(command);
                }
            }
            Focus::List | Focus::Search => {}
        }
    }

    /// The highlight follows the results while typing, so Enter opens the best match.
    fn search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.clear_search(),
            KeyCode::Enter => {
                self.open_highlighted();
            }
            KeyCode::Tab => self.focus(Focus::List),
            KeyCode::BackTab => self.focus(Focus::Path),
            KeyCode::Up => self.command(Command::Up),
            KeyCode::Down => self.command(Command::Down),
            KeyCode::PageUp => self.command(Command::PageUp),
            KeyCode::PageDown => self.command(Command::PageDown),
            KeyCode::Backspace if self.query.text.is_empty() => self.clear_search(),
            _ => {
                let before = self.query.text.clone();
                self.query.key(key);
                if self.query.text != before {
                    self.search_changed();
                }
            }
        }
    }

    /// The field that receives typed or pasted text, if any.
    pub fn field(&mut self) -> Option<&mut Input> {
        match self.overlays.last_mut() {
            Some(Overlay {
                dialog,
                button: None,
                ..
            }) => field_form(dialog).map(|form| &mut form.input),
            Some(_) => None,
            None if self.focus == Focus::Search => Some(&mut self.query),
            None => None,
        }
    }

    pub fn paste(&mut self, text: &str) {
        if self.loading.is_some() {
            return;
        }
        if let Some(Overlay {
            dialog: Dialog::Options(editor),
            button: None,
            ..
        }) = self.overlays.last_mut()
        {
            if let Some(field) = &mut editor.field {
                if text.chars().any(char::is_control) {
                    field.form.problem = Some(t().single_line_option.problem());
                } else {
                    field.form.input.insert(text);
                    field.form.problem = None;
                }
            }
            return;
        }
        let Some(input) = self.field() else { return };
        // A whole address replaces the prefix that was typed for the user.
        if matches!(input.text.as_str(), "https://" | "https://github.com/")
            && text.trim_start().starts_with("http")
        {
            input.clear();
        }
        input.insert(text.trim());
        if self.overlays.is_empty() {
            self.search_changed();
        } else {
            self.forget_problem();
        }
    }

    /// An error disappears as soon as the text it was about changes.
    fn forget_problem(&mut self) {
        let form = self
            .overlays
            .last_mut()
            .and_then(|overlay| field_form(&mut overlay.dialog));
        if let Some(form) = form {
            form.problem = None;
        }
    }

    fn dialog_key(&mut self, key: KeyEvent) {
        let Some(overlay) = self.overlays.last() else {
            return;
        };
        let count = buttons(self, &overlay.dialog).len();
        let in_field = self.field().is_some();
        let overlay = self.overlays.last_mut().expect("a dialog is open");
        let has_field = field_form(&mut overlay.dialog).is_some();
        let has_list = matches!(
            overlay.dialog,
            Dialog::SavedSources { .. }
                | Dialog::Series { .. }
                | Dialog::Report(_)
                | Dialog::Options(_)
        );
        match key.code {
            KeyCode::Tab => {
                overlay.button = match overlay.button {
                    None => Some(0),
                    Some(index) if index + 1 < count => Some(index + 1),
                    Some(_) if has_field || has_list => None,
                    Some(_) => Some(0),
                }
            }
            KeyCode::BackTab => {
                overlay.button = match overlay.button {
                    Some(0) if has_field || has_list => None,
                    Some(0) | None => Some(count - 1),
                    Some(index) => Some(index - 1),
                }
            }
            KeyCode::Left | KeyCode::Right if !in_field => {
                let step = if key.code == KeyCode::Right {
                    1
                } else {
                    count - 1
                };
                overlay.button = Some(match overlay.button {
                    Some(index) => (index + step) % count,
                    None if key.code == KeyCode::Right => 0,
                    None => count - 1,
                });
            }
            KeyCode::Up if has_field => overlay.button = None,
            KeyCode::Down if in_field => overlay.button = Some(0),
            KeyCode::Enter | KeyCode::Char(' ') if overlay.button.is_some() => {
                let index = overlay.button.unwrap_or(0);
                self.press(index);
            }
            code if in_field && !matches!(code, KeyCode::Esc | KeyCode::Enter) => {
                if let Some(form) = field_form(&mut overlay.dialog) {
                    let before = form.input.text.len();
                    form.input.key(key);
                    if form.input.text.len() != before {
                        form.problem = None;
                    }
                }
            }
            code => self.answer(code),
        }
    }

    /// Activate a button: the same as pressing the key written on it.
    pub fn press(&mut self, index: usize) {
        let Some(overlay) = self.overlays.last() else {
            return;
        };
        if let Some(button) = buttons(self, &overlay.dialog).get(index) {
            if self.loading.is_some() {
                self.escape_loading();
            } else {
                self.answer(button.key);
            }
        }
    }

    fn answer(&mut self, code: KeyCode) {
        let Some(overlay) = self.overlays.last_mut() else {
            return;
        };
        match (&mut overlay.dialog, code) {
            (Dialog::SavedSources { .. }, KeyCode::Up) => self.move_saved_cursor(-1),
            (Dialog::SavedSources { .. }, KeyCode::Down) => self.move_saved_cursor(1),
            (Dialog::SavedSources { .. }, KeyCode::PageUp) => self.move_saved_cursor(-10),
            (Dialog::SavedSources { .. }, KeyCode::PageDown) => self.move_saved_cursor(10),
            (Dialog::SavedSources { .. }, KeyCode::Home) => self.move_saved_cursor(isize::MIN),
            (Dialog::SavedSources { .. }, KeyCode::End) => self.move_saved_cursor(isize::MAX),
            (Dialog::SavedSources { cursor }, KeyCode::Enter) => {
                let index = *cursor;
                self.open_saved_source(index);
            }
            (Dialog::SavedSources { .. }, ADD_FAVORITE) => self.add_current_favorite(),
            (Dialog::SavedSources { cursor }, REMOVE_FAVORITE) => {
                let index = *cursor;
                self.remove_favorite(index);
            }
            (Dialog::Address { .. }, KeyCode::Esc) => self.close_address(),
            (Dialog::Address { .. }, KeyCode::Enter) => self.submit_address(),
            (Dialog::Username { .. } | Dialog::Password { .. }, KeyCode::Esc) => {
                self.cancel_login()
            }
            (Dialog::Username { .. } | Dialog::Password { .. }, KeyCode::Enter) => {
                self.submit_login()
            }
            (
                Dialog::Script(Sheet { reader, .. })
                | Dialog::Output { reader, .. }
                | Dialog::Journal(reader)
                | Dialog::Help(reader),
                KeyCode::Up
                | KeyCode::Down
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End,
            ) => {
                let page = reader.page_height() as isize;
                match code {
                    KeyCode::Up => reader.scroll_by(-1),
                    KeyCode::Down => reader.scroll_by(1),
                    KeyCode::PageUp => reader.scroll_by(-page),
                    KeyCode::PageDown => reader.scroll_by(page),
                    KeyCode::Home => reader.scroll_by(isize::MIN),
                    _ => reader.end(),
                }
            }
            (Dialog::Script(_), char) if is_yes(char) => self.run_sheet(),
            (Dialog::Script(_), OPTIONS) => self.configure_run(),
            (Dialog::Script(_), SUDO) => self.toggle_sudo(),
            (Dialog::Script(sheet), RETRY) if matches!(sheet.contents, Contents::Failed(_)) => {
                self.retry_reading()
            }
            (
                Dialog::Series { cursor, .. } | Dialog::Report(Report { cursor, .. }),
                KeyCode::Up | KeyCode::PageUp,
            ) => *cursor = cursor.saturating_sub(if code == KeyCode::Up { 1 } else { 10 }),
            (Dialog::Series { cursor, .. }, KeyCode::Down | KeyCode::PageDown) => {
                let step = if code == KeyCode::Down { 1 } else { 10 };
                *cursor = (*cursor + step).min(self.selection.len().saturating_sub(1));
            }
            (Dialog::Report(report), KeyCode::Down | KeyCode::PageDown) => {
                let step = if code == KeyCode::Down { 1 } else { 10 };
                report.cursor = (report.cursor + step).min(report.steps.len().saturating_sub(1));
            }
            (Dialog::Series { cursor, .. }, KeyCode::Enter) => {
                let entry = self.selection.get(*cursor).cloned();
                if let Some(entry) = entry {
                    self.read(entry, true);
                }
            }
            (Dialog::Series { .. }, STOP_ON_ERROR) => self.stop_on_error = !self.stop_on_error,
            (Dialog::Series { .. }, SERIES_UP) => self.edit_series(SeriesEdit::MoveUp),
            (Dialog::Series { .. }, SERIES_DOWN) => self.edit_series(SeriesEdit::MoveDown),
            (Dialog::Series { .. }, SERIES_REMOVE) => self.edit_series(SeriesEdit::Remove),
            (Dialog::Series { .. }, char) if is_yes(char) => {
                if self.accept_answer() {
                    self.start_series();
                }
            }
            (Dialog::Report(_), KeyCode::Enter) => self.show_output(),
            (Dialog::Options(editor), KeyCode::Esc) if editor.field.is_some() => {
                editor.field = None;
                overlay.button = None;
            }
            (Dialog::Options(editor), KeyCode::Enter) if editor.field.is_some() => {
                editor.submit();
                overlay.button = None;
            }
            (Dialog::Options(editor), SAVE) if editor.field.is_none() => self.apply_options(),
            (Dialog::Options(editor), ADD_ARGUMENT | ADD_VARIABLE) if editor.field.is_none() => {
                editor.edit(if code == ADD_ARGUMENT {
                    FieldKind::Argument
                } else {
                    FieldKind::Name
                });
                overlay.button = None;
            }
            (Dialog::Options(editor), KeyCode::Delete) if editor.field.is_none() => {
                editor.remove();
                overlay.button = None;
            }
            (Dialog::Options(editor), KeyCode::Up | KeyCode::Down) if editor.field.is_none() => {
                let step = if code == KeyCode::Up { -1 } else { 1 };
                editor.cursor = editor
                    .cursor
                    .saturating_add_signed(step)
                    .min(editor.options.len().saturating_sub(1));
                overlay.button = None;
            }
            (Dialog::Output { name, text, .. }, SAVE) => {
                let (tone, message) = crate::console::save(name, text);
                self.say(tone, message);
            }
            (Dialog::Problem { retry, .. }, RETRY) if retry.is_some() => {
                let action = retry.take();
                self.overlays.pop();
                if let Some(action) = action {
                    self.request(action);
                }
            }
            (Dialog::Help(_), KeyCode::Char('?' | 'q'))
            | (
                Dialog::Script(_)
                | Dialog::SavedSources { .. }
                | Dialog::Options(_)
                | Dialog::Series { .. }
                | Dialog::Report(_)
                | Dialog::Journal(_)
                | Dialog::Output { .. }
                | Dialog::Problem { .. }
                | Dialog::Help(_)
                | Dialog::Quit,
                KeyCode::Esc,
            ) => {
                self.overlays.pop();
            }
            (Dialog::Quit, KeyCode::Char('q')) => self.quit = true,
            _ => {}
        }
    }

    /// Whether the highlighted script can be opened but not run, and why.
    pub fn missing_shell(&self, sheet: &Sheet) -> Option<crate::script::Shell> {
        shell(&sheet.entry).filter(|_| !self.interpreters.supports(&sheet.entry))
    }

    pub fn crumbs(&self) -> Vec<crate::location::Crumb> {
        match (&self.root, &self.current) {
            (Some(root), Some(current)) => {
                crate::location::crumbs(root, current, std::env::home_dir().as_deref())
            }
            _ => Vec::new(),
        }
    }
}

fn field_form(dialog: &mut Dialog) -> Option<&mut Form> {
    match dialog {
        Dialog::Address { form, .. }
        | Dialog::Username { form, .. }
        | Dialog::Password { form, .. } => Some(form),
        Dialog::Options(editor) => editor.field.as_mut().map(|field| &mut field.form),
        _ => None,
    }
}

pub fn secret_field(dialog: &Dialog) -> bool {
    match dialog {
        Dialog::Password { .. } => true,
        Dialog::Options(editor) => matches!(
            editor.field,
            Some(OptionField {
                kind: FieldKind::Value(_),
                ..
            })
        ),
        _ => false,
    }
}

/// `x` runs everywhere; `o` and `y` answer the question on screen.
fn is_yes(code: KeyCode) -> bool {
    matches!(code, EXECUTE | KeyCode::Char('o' | 'O' | 'y' | 'Y'))
}
