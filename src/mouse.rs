//! Mouse. Zones are recorded while drawing, so a click always matches what is on screen.
use crate::{
    app::{Action, App, Dialog, Focus, Overlay, Report, Sheet},
    keys::{secret_field, Command},
    location::Source,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use url::Url;

const WHEEL_ROWS: isize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Source(Source),
    SavedSources,
    Crumb(Url),
    Search,
    Row(usize),
    Check(usize),
    Scrollbar,
    Preview,
    Command(Command),
    /// A key written on screen: clicking it presses it.
    Key(KeyCode),
    Field,
    DialogRow(usize),
    Button(usize),
    /// Covers what a dialog hides.
    Shield,
}

impl Target {
    /// Targets that act on a single click.
    pub fn is_button(&self) -> bool {
        matches!(
            self,
            Self::Source(_)
                | Self::SavedSources
                | Self::Crumb(_)
                | Self::Command(_)
                | Self::Key(_)
                | Self::Button(_)
                | Self::Check(_)
        )
    }
}

#[derive(Default)]
pub struct Zones(Vec<(Rect, Target)>);

impl Zones {
    pub fn add(&mut self, area: Rect, target: Target) {
        if !area.is_empty() {
            self.0.push((area, target));
        }
    }

    /// The last zone drawn at a position is the one the user sees.
    pub fn at(&self, x: u16, y: u16) -> Option<&(Rect, Target)> {
        self.0
            .iter()
            .rev()
            .find(|(area, _)| area.contains(Position::new(x, y)))
    }

    pub fn actions(&self) -> Vec<Command> {
        self.0
            .iter()
            .filter_map(|(_, target)| match target {
                Target::Command(command) => Some(*command),
                _ => None,
            })
            .collect()
    }

    #[cfg(test)]
    pub fn find(&self, wanted: &Target) -> Option<Rect> {
        self.0
            .iter()
            .rev()
            .find(|(_, target)| target == wanted)
            .map(|(area, _)| *area)
    }
}

impl App {
    pub fn mouse(&mut self, event: MouseEvent) {
        let (x, y) = (event.column, event.row);
        match event.kind {
            MouseEventKind::Moved => self.hover = Some((x, y)),
            MouseEventKind::ScrollDown => self.wheel(x, y, WHEEL_ROWS),
            MouseEventKind::ScrollUp => self.wheel(x, y, -WHEEL_ROWS),
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((area, target)) = self.zones.at(x, y).cloned() {
                    self.notice = None;
                    self.click(target, area, x, y);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => self.drag_list(y),
            MouseEventKind::Up(MouseButton::Left) => self.dragging = false,
            _ => {}
        }
    }

    fn wheel(&mut self, x: u16, y: u16, delta: isize) {
        if self.loading.is_some() {
            return;
        }
        match self.overlays.last_mut() {
            Some(Overlay { dialog, .. }) => match dialog {
                Dialog::Script(Sheet { reader, .. })
                | Dialog::Output { reader, .. }
                | Dialog::Journal(reader)
                | Dialog::Help(reader) => reader.scroll_by(delta),
                Dialog::SavedSources { .. } => self.move_saved_cursor(delta),
                Dialog::Options(editor) if editor.field.is_none() => {
                    editor.cursor = editor
                        .cursor
                        .saturating_add_signed(delta)
                        .min(editor.options.len().saturating_sub(1));
                }
                Dialog::Series { cursor, .. } => {
                    *cursor = cursor
                        .saturating_add_signed(delta)
                        .min(self.selection.len().saturating_sub(1))
                }
                Dialog::Report(Report { steps, cursor }) => {
                    *cursor = cursor
                        .saturating_add_signed(delta)
                        .min(steps.len().saturating_sub(1))
                }
                _ => {}
            },
            None if matches!(self.zones.at(x, y), Some((_, Target::Preview))) => {
                if let Some(preview) = &mut self.preview {
                    preview.reader.scroll_by(delta);
                }
            }
            None => self.scroll_list(delta),
        }
    }

    fn click(&mut self, target: Target, area: Rect, x: u16, y: u16) {
        if self.loading.is_some()
            && !matches!(target, Target::Command(Command::Back) | Target::Button(_))
        {
            return;
        }
        match target {
            Target::Source(source) => {
                self.focus(Focus::List);
                self.choose_source(source);
            }
            Target::SavedSources => {
                self.focus(Focus::List);
                self.command(Command::SavedSources);
            }
            Target::Crumb(url) => self.request(Action::Open(url)),
            Target::Search => {
                self.focus(Focus::Search);
                self.query
                    .click(area.width.into(), (x - area.x).into(), false);
            }
            Target::Check(row) => {
                self.cursor = row;
                self.toggle();
            }
            // A second click opens, so a double click does too, for folders and scripts alike.
            Target::Row(row) if row == self.cursor && self.focus != Focus::Search => {
                self.open_highlighted()
            }
            Target::Row(row) => {
                self.focus(Focus::List);
                self.cursor = row;
            }
            Target::Scrollbar => {
                self.dragging = true;
                self.drag_list(y);
            }
            Target::Command(command) => self.command(command),
            Target::Key(code) => self.key(KeyEvent::new(code, KeyModifiers::NONE)),
            Target::Field => {
                let Some(overlay) = self.overlays.last_mut() else {
                    return;
                };
                let secret = secret_field(&overlay.dialog);
                overlay.button = None;
                if let Some(input) = self.field() {
                    input.click(area.width.into(), (x - area.x).into(), secret);
                }
            }
            Target::DialogRow(row) => {
                let Some(overlay) = self.overlays.last_mut() else {
                    return;
                };
                overlay.button = None;
                match &mut overlay.dialog {
                    Dialog::Options(editor) if editor.field.is_none() => editor.cursor = row,
                    Dialog::SavedSources { cursor }
                    | Dialog::Series { cursor, .. }
                    | Dialog::Report(Report { cursor, .. }) => {
                        if std::mem::replace(cursor, row) == row {
                            self.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                        }
                    }
                    _ => {}
                }
            }
            Target::Button(index) => self.press(index),
            Target::Preview | Target::Shield => {}
        }
    }

    fn drag_list(&mut self, y: u16) {
        let Some((area, _)) = self
            .zones
            .0
            .iter()
            .find(|(_, target)| *target == Target::Scrollbar)
        else {
            return;
        };
        let height = usize::from(area.height.saturating_sub(1)).max(1);
        let position = usize::from(y.clamp(area.y, area.bottom() - 1) - area.y);
        let wanted = position * self.rows.len().saturating_sub(self.page) / height;
        self.scroll_list(wanted as isize - self.offset as isize);
    }
}
