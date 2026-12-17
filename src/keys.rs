use crate::{
    app::{Action, App, Focus, Mode},
    location::Source,
    repository::{github_url, normalize_url},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    // Authentication inputs keep normal caret navigation while Tab moves to buttons.
    pub fn auth_key(&mut self, key: KeyEvent) -> Option<bool> {
        match key.code {
            KeyCode::Esc => return Some(false),
            KeyCode::Tab => self.auth_focus = (self.auth_focus + 1) % 3,
            KeyCode::BackTab => self.auth_focus = (self.auth_focus + 2) % 3,
            KeyCode::Down if self.auth_focus == 0 => self.auth_focus = 1,
            KeyCode::Up if self.auth_focus != 0 => self.auth_focus = 0,
            KeyCode::Left | KeyCode::Right if self.auth_focus != 0 => {
                self.auth_focus = 3 - self.auth_focus
            }
            KeyCode::Enter => return Some(self.auth_focus != 2),
            KeyCode::Char(' ') if self.auth_focus != 0 => return Some(self.auth_focus != 2),
            _ if self.auth_focus == 0 => self.input.key(key),
            _ => {}
        }
        None
    }
    pub fn key(&mut self, key: KeyEvent) -> bool {
        let key = if key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT) {
            KeyEvent {
                code: KeyCode::BackTab,
                ..key
            }
        } else {
            key
        };
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return false;
        }
        if matches!(self.mode, Mode::Browsing) && self.focus == Focus::Location {
            match key.code {
                KeyCode::Tab | KeyCode::Down | KeyCode::Right => {
                    self.focus = Focus::Filter;
                    return true;
                }
                KeyCode::BackTab | KeyCode::Up | KeyCode::Left => {
                    self.focus_sources();
                    return true;
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    self.edit_location();
                    return true;
                }
                _ => {}
            }
        }
        if matches!(self.mode, Mode::Browsing) && self.focus == Focus::Filter {
            match key.code {
                KeyCode::Tab | KeyCode::Down | KeyCode::Right => {
                    self.focus_contents();
                    return true;
                }
                KeyCode::BackTab | KeyCode::Left => {
                    if self.active_source() == Source::Local {
                        self.focus_sources();
                    } else {
                        self.focus = Focus::Location;
                    }
                    return true;
                }
                KeyCode::Up => {
                    self.focus_sources();
                    return true;
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    self.toggle_filter();
                    return true;
                }
                _ => {}
            }
        }
        if matches!(self.mode, Mode::Browsing) && self.focus == Focus::Controls {
            match key.code {
                KeyCode::Right | KeyCode::Down => {
                    self.control_focus = (self.control_focus + 1) % 6;
                    return true;
                }
                KeyCode::Left => {
                    self.control_focus = (self.control_focus + 5) % 6;
                    return true;
                }
                KeyCode::Up => {
                    self.focus_contents();
                    return true;
                }
                KeyCode::Tab if self.control_focus < 5 => {
                    self.control_focus += 1;
                    return true;
                }
                KeyCode::Tab => {
                    self.focus_sources();
                    return true;
                }
                KeyCode::BackTab if self.control_focus > 0 => {
                    self.control_focus -= 1;
                    return true;
                }
                KeyCode::BackTab => {
                    self.focus_contents();
                    return true;
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    match self.control_focus {
                        0 => self.confirm_batch(),
                        1 => self.selected_scripts.clear(),
                        2 => self.stop_on_error = !self.stop_on_error,
                        3 => self.parent(),
                        4 => {
                            if let Some(url) = self.current.clone() {
                                self.action(Action::Open(url));
                            }
                        }
                        _ => return false,
                    }
                    return true;
                }
                _ => {}
            }
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Browsing);
        match mode {
            Mode::Browsing => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return false,
                KeyCode::Tab => {
                    if self.focus == Focus::Sources {
                        self.focus = if self.active_source() == Source::Local {
                            Focus::Filter
                        } else {
                            Focus::Location
                        };
                    } else {
                        self.focus = Focus::Controls;
                        self.control_focus = 0;
                    }
                }
                KeyCode::BackTab => {
                    if self.focus == Focus::Sources {
                        self.focus = Focus::Controls;
                        self.control_focus = 5;
                    } else {
                        self.focus = Focus::Filter;
                    }
                }
                KeyCode::Left if self.focus == Focus::Sources => self.move_source(-1),
                KeyCode::Right if self.focus == Focus::Sources => self.move_source(1),
                KeyCode::Enter | KeyCode::Char(' ') if self.focus == Focus::Sources => {
                    self.choose_source()
                }
                KeyCode::Down | KeyCode::Char('j') if self.focus == Focus::Sources => {
                    self.focus_contents()
                }
                KeyCode::Up | KeyCode::Char('k') if self.focus == Focus::Sources => {}
                KeyCode::Up | KeyCode::Char('k') if self.state.selected().unwrap_or(0) == 0 => {
                    self.focus_sources()
                }
                KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
                KeyCode::Down
                    if self
                        .state
                        .selected()
                        .is_some_and(|i| i + 1 == self.entries.len()) =>
                {
                    self.focus = Focus::Controls;
                    self.control_focus = 0;
                }
                KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
                KeyCode::Enter | KeyCode::Right => self.select(),
                KeyCode::Char(' ') => self.toggle_script(),
                KeyCode::Char('x') => self.confirm_batch(),
                KeyCode::Char('i') => self.icons = !self.icons,
                KeyCode::Char('t') => self.toggle_filter(),
                KeyCode::PageUp => {
                    self.description_scroll = self.description_scroll.saturating_sub(3)
                }
                KeyCode::PageDown => {
                    self.description_scroll = self.description_scroll.saturating_add(3)
                }
                KeyCode::Char('c') => self.selected_scripts.clear(),
                KeyCode::Char('e') => self.stop_on_error = !self.stop_on_error,
                KeyCode::Backspace | KeyCode::Left => self.parent(),
                KeyCode::Char('r') => {
                    if let Some(url) = self.current.clone() {
                        self.action(Action::Open(url));
                    }
                }
                KeyCode::Char('o') => self.edit_location(),
                KeyCode::Char('2') => self.select_source(Source::Http),
                KeyCode::Char('1') => self.select_source(Source::Local),
                KeyCode::Char('3') => self.select_source(Source::Github),
                _ => {}
            },
            Mode::Url => match self.auth_key(key) {
                Some(true) => match if self.input_source == Source::Github {
                    github_url(&self.input.text)
                } else {
                    normalize_url(&self.input.text)
                } {
                    Ok(url) => {
                        self.message.clear();
                        self.action(Action::OpenRoot(url));
                    }
                    Err(e) => {
                        self.message = e;
                        self.auth_focus = 0;
                        self.mode = Mode::Url;
                    }
                },
                Some(false) => {
                    if self.current.is_some() {
                        self.focus_sources();
                        self.mode = Mode::Browsing;
                    } else {
                        return false;
                    }
                }
                None => {
                    self.message.clear();
                    self.mode = Mode::Url;
                }
            },
            Mode::Username(action) => match self.auth_key(key) {
                Some(true) => {
                    let username = self.input.take();
                    self.auth_focus = 0;
                    self.mode = Mode::Password(action, username);
                }
                Some(false) => self.cancel_auth(),
                None => self.mode = Mode::Username(action),
            },
            Mode::Password(action, username) => match self.auth_key(key) {
                Some(true) => {
                    let password = self.input.take();
                    let scope = match &action {
                        Action::Open(url) | Action::OpenRoot(url) => url.clone(),
                        Action::Run(entry) | Action::RunBatch(entry) => {
                            entry.url.join("./").expect("file URL has a parent")
                        }
                    };
                    self.repo.authenticate(scope, username, password);
                    self.action(action);
                    self.load_descriptions();
                }
                Some(false) => self.cancel_auth(),
                None => self.mode = Mode::Password(action, username),
            },
            Mode::Confirm(entry) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Char('o' | 'O' | 'y' | 'Y') => self.action(Action::Run(entry)),
                KeyCode::Enter | KeyCode::Char(' ') if self.dialog_focus == 0 => {
                    self.action(Action::Run(entry))
                }
                KeyCode::Enter | KeyCode::Char(' ') => {}
                KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Tab
                | KeyCode::BackTab => {
                    self.dialog_focus = 1 - self.dialog_focus;
                    self.mode = Mode::Confirm(entry);
                }
                _ => self.mode = Mode::Confirm(entry),
            },
            Mode::ConfirmBatch => match key.code {
                KeyCode::Char('o' | 'O' | 'y' | 'Y') => self.start_batch(),
                KeyCode::Enter | KeyCode::Char(' ') if self.dialog_focus == 0 => self.start_batch(),
                KeyCode::Enter | KeyCode::Char(' ') if self.dialog_focus == 1 => {}
                KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('e') => {
                    self.stop_on_error = !self.stop_on_error;
                    self.mode = Mode::ConfirmBatch;
                }
                KeyCode::Right | KeyCode::Tab => {
                    self.dialog_focus = (self.dialog_focus + 1) % 3;
                    self.mode = Mode::ConfirmBatch;
                }
                KeyCode::Left | KeyCode::BackTab => {
                    self.dialog_focus = (self.dialog_focus + 2) % 3;
                    self.mode = Mode::ConfirmBatch;
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.batch_scroll =
                        (self.batch_scroll + 1).min(self.selected_scripts.len().saturating_sub(1));
                    self.mode = Mode::ConfirmBatch;
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.batch_scroll = self.batch_scroll.saturating_sub(1);
                    self.mode = Mode::ConfirmBatch;
                }
                KeyCode::Esc => {}
                _ => self.mode = Mode::ConfirmBatch,
            },
            Mode::Message => {
                self.mode =
                    if matches!(key.code, KeyCode::Enter | KeyCode::Esc | KeyCode::Char(' ')) {
                        if self.current.is_some() {
                            Mode::Browsing
                        } else {
                            Mode::Url
                        }
                    } else {
                        Mode::Message
                    };
            }
        }
        true
    }
}
