//! Drawing helpers shared by the browser and the console. A piece of text that can be clicked
//! carries its target: the zone is the cells it really occupies.
use crate::{
    cells::{graphemes, width},
    keys::Button,
    mouse::{Target, Zones},
    texts::t,
    theme::Theme,
};
use crossterm::event::KeyCode;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    Frame,
};

pub struct Piece {
    pub text: String,
    pub style: Style,
    pub target: Option<Target>,
}

pub fn piece(text: impl Into<String>, style: Style) -> Piece {
    Piece {
        text: text.into(),
        style,
        target: None,
    }
}

impl Piece {
    pub fn on(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }
}

/// Text whose style depends on the position, without parting an accent from its letter.
pub fn styled(text: &str, style: impl Fn(usize) -> Style) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for (index, grapheme, _) in graphemes(text) {
        let style = style(index);
        match pieces.last_mut() {
            Some(last) if last.style == style => last.text.push_str(grapheme),
            _ => pieces.push(piece(grapheme, style)),
        }
    }
    pieces
}

pub fn pieces_width(pieces: &[Piece]) -> usize {
    pieces.iter().map(|piece| width(&piece.text)).sum()
}

pub struct Painter<'a, 'b> {
    pub frame: &'a mut Frame<'b>,
    pub theme: Theme,
    pub zones: Zones,
}

impl<'a, 'b> Painter<'a, 'b> {
    pub fn new(frame: &'a mut Frame<'b>, theme: Theme) -> Self {
        Self {
            frame,
            theme,
            zones: Zones::default(),
        }
    }

    /// Returns what remains of the row.
    pub fn line(&mut self, area: Rect, pieces: Vec<Piece>) -> Rect {
        let area = area.intersection(self.frame.area());
        if area.is_empty() {
            return area;
        }
        let mut x = area.x;
        for piece in pieces {
            let available = usize::from(area.right().saturating_sub(x));
            if available == 0 {
                break;
            }
            let (end, _) =
                self.frame
                    .buffer_mut()
                    .set_stringn(x, area.y, &piece.text, available, piece.style);
            if let Some(target) = piece.target {
                self.zones.add(Rect::new(x, area.y, end - x, 1), target);
            }
            x = end;
        }
        Rect::new(x, area.y, area.right() - x, area.height)
    }

    /// Several pieces that form a single button.
    pub fn group(&mut self, area: Rect, pieces: [Piece; 3], target: Target) -> Rect {
        let rest = self.line(area, pieces.into());
        self.zones.add(
            Rect::new(area.x, area.y, rest.x.saturating_sub(area.x), 1),
            target,
        );
        rest
    }

    /// Left and right parts on one row; the right one leaves when both cannot fit.
    pub fn split_line(&mut self, area: Rect, left: Vec<Piece>, right: Vec<Piece>) {
        let used = pieces_width(&right);
        let room = usize::from(area.width).saturating_sub(pieces_width(&left));
        if used > 0 && used < room {
            let start = area.right() - used as u16;
            self.line(Rect::new(start, area.y, used as u16, area.height), right);
        }
        self.line(area, left);
    }

    pub fn fill(&mut self, area: Rect, style: Style) {
        let area = area.intersection(self.frame.area());
        self.frame.buffer_mut().set_style(area, style);
    }

    pub fn rule(&mut self, area: Rect) {
        let dash = self.theme.border().horizontal_top;
        self.line(
            area,
            vec![piece(
                dash.repeat(usize::from(area.width)),
                self.theme.dim(),
            )],
        );
    }

    /// Everything below stops being visible and clickable.
    pub fn cover(&mut self, area: Rect) {
        let screen = self.frame.area();
        self.frame
            .render_widget(ratatui::widgets::Clear, area.intersection(screen));
        self.zones.add(screen, Target::Shield);
    }

    /// The one notation for a shortcut: the key, then what it does.
    pub fn shortcut(&self, key: &str, label: &str, focused: bool) -> [Piece; 3] {
        let (key_style, label_style) = if focused {
            (self.theme.focused(), self.theme.focused())
        } else {
            (self.theme.accent(), Style::new())
        };
        [
            piece(key, key_style),
            piece(" ", label_style),
            piece(label, label_style),
        ]
    }

    pub fn buttons(&mut self, area: Rect, buttons: &[Button], focused: Option<usize>) {
        let area = area.intersection(self.frame.area());
        for (index, (button, place)) in buttons.iter().zip(place_buttons(area, buttons)).enumerate()
        {
            let (key_style, style) = if focused == Some(index) {
                (self.theme.focused(), self.theme.focused())
            } else if !button.ready {
                (self.theme.dim(), self.theme.dim())
            } else {
                (self.theme.accent(), Style::new())
            };
            let place = place.intersection(area);
            self.line(
                place,
                vec![
                    piece(" ", style),
                    piece(key_label(button.key), key_style),
                    piece(format!(" {} ", button.label), style),
                ],
            );
            self.zones.add(place, Target::Button(index));
        }
    }

    pub fn underline_hovered(&mut self, hover: Option<(u16, u16)>) {
        let Some((x, y)) = hover else { return };
        if let Some((area, target)) = self.zones.at(x, y).cloned() {
            if target.is_button() {
                self.fill(area, Style::new().add_modifier(Modifier::UNDERLINED));
            }
        }
    }
}

/// Buttons follow each other and continue on the next row when the width requires it.
fn place_buttons(area: Rect, buttons: &[Button]) -> Vec<Rect> {
    let (mut x, mut y) = (area.x, area.y);
    buttons
        .iter()
        .map(|button| {
            let cells = (width(&key_label(button.key)) + width(button.label) + 3) as u16;
            if x > area.x && x + cells > area.right() {
                (x, y) = (area.x, y + 1);
            }
            let place = Rect::new(x, y, cells, 1);
            x += cells + 1;
            place
        })
        .collect()
}

pub fn button_rows(available: u16, buttons: &[Button]) -> u16 {
    let area = Rect::new(0, 0, available, 1);
    place_buttons(area, buttons)
        .last()
        .map_or(0, |place| place.y + 1)
}

pub fn key_label(key: KeyCode) -> String {
    (t().key)(key)
}
