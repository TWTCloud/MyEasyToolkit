//! Colors and glyphs. Only the 16 named ANSI colors are used, so the interface follows the
//! light or dark theme of the terminal; attributes alone must be enough without color.
use crate::script::Shell;
use ratatui::{
    style::{Color, Modifier, Style},
    symbols::border,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyphs {
    Symbols,
    Emoji,
    Ascii,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub color: bool,
    pub glyphs: Glyphs,
}

impl Theme {
    pub fn from_env() -> Self {
        let ascii = std::env::var_os("MYEASYTOOLKIT_ASCII").is_some()
            || std::env::var("TERM").as_deref() == Ok("dumb");
        Self {
            color: !ascii && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty()),
            glyphs: if ascii {
                Glyphs::Ascii
            } else {
                Glyphs::Symbols
            },
        }
    }

    pub fn next_glyphs(&mut self) {
        self.glyphs = match self.glyphs {
            Glyphs::Symbols => Glyphs::Emoji,
            Glyphs::Emoji => Glyphs::Ascii,
            Glyphs::Ascii => Glyphs::Symbols,
        };
    }

    fn ascii(self) -> bool {
        self.glyphs == Glyphs::Ascii
    }

    fn paint(self, color: Color, modifier: Modifier) -> Style {
        let style = Style::new().add_modifier(modifier);
        if self.color {
            style.fg(color)
        } else {
            style
        }
    }

    pub fn strong(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }
    pub fn dim(self) -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }
    pub fn accent(self) -> Style {
        self.paint(Color::Cyan, Modifier::BOLD)
    }
    pub fn folder(self) -> Style {
        self.paint(Color::Cyan, Modifier::BOLD)
    }
    pub fn script(self) -> Style {
        self.paint(Color::Green, Modifier::empty())
    }
    pub fn checked(self) -> Style {
        self.paint(Color::Magenta, Modifier::BOLD)
    }
    pub fn matched(self) -> Style {
        self.paint(Color::Yellow, Modifier::BOLD | Modifier::UNDERLINED)
    }
    pub fn success(self) -> Style {
        self.paint(Color::Green, Modifier::BOLD)
    }
    pub fn warning(self) -> Style {
        self.paint(Color::Yellow, Modifier::BOLD)
    }
    pub fn error(self) -> Style {
        self.paint(Color::Red, Modifier::BOLD)
    }
    pub fn comment(self) -> Style {
        self.paint(Color::Cyan, Modifier::empty())
    }
    pub fn string(self) -> Style {
        self.paint(Color::Green, Modifier::empty())
    }
    pub fn keyword(self) -> Style {
        self.paint(Color::Magenta, Modifier::BOLD)
    }
    pub fn variable(self) -> Style {
        self.paint(Color::Yellow, Modifier::empty())
    }
    /// Reverse video is the only highlight that stays readable on every palette.
    pub fn focused(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    pub fn folder_glyph(self) -> &'static str {
        match self.glyphs {
            Glyphs::Symbols => "▸",
            Glyphs::Emoji => "📁",
            Glyphs::Ascii => "+",
        }
    }
    pub fn parent_glyph(self) -> &'static str {
        match self.glyphs {
            Glyphs::Symbols => "◂",
            Glyphs::Emoji => "📂",
            Glyphs::Ascii => "<",
        }
    }
    /// Scripts are marked with the prompt of their shell.
    pub fn file_glyph(self, shell: Option<Shell>) -> &'static str {
        match (self.glyphs, shell) {
            (Glyphs::Emoji, Some(_)) => "📜",
            (Glyphs::Emoji, None) => "📄",
            (_, Some(Shell::Bash)) => "$",
            (_, Some(Shell::PowerShell)) => ">",
            (Glyphs::Symbols, None) => "·",
            (Glyphs::Ascii, None) => "-",
        }
    }
    pub fn glyph_width(self) -> usize {
        if self.glyphs == Glyphs::Emoji {
            2
        } else {
            1
        }
    }
    pub fn success_glyph(self) -> &'static str {
        if self.ascii() {
            "+"
        } else {
            "✓"
        }
    }
    pub fn failure_glyph(self) -> &'static str {
        if self.ascii() {
            "x"
        } else {
            "✗"
        }
    }
    pub fn crumb_separator(self) -> &'static str {
        if self.ascii() {
            " > "
        } else {
            " › "
        }
    }
    pub fn spinner(self, elapsed: Duration) -> &'static str {
        let frames: &[&str] = if self.ascii() {
            &["|", "/", "-", "\\"]
        } else {
            &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
        };
        frames[(elapsed.as_millis() / 100) as usize % frames.len()]
    }
    pub fn border(self) -> border::Set<'static> {
        if self.ascii() {
            border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            }
        } else {
            border::ROUNDED
        }
    }
    pub fn junction(self) -> &'static str {
        if self.ascii() {
            "+"
        } else {
            "┬"
        }
    }
    pub fn scroll_thumb(self) -> &'static str {
        if self.ascii() {
            "#"
        } else {
            "█"
        }
    }
}
