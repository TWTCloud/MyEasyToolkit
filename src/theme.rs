//! Colors and glyphs. Only the 16 named ANSI colors are used, so the interface follows the
//! light or dark theme of the terminal; attributes alone must be enough without color.
use crate::script::Shell;
use ratatui::{
    style::{Color, Modifier, Style},
    symbols::border,
};
use std::{
    ffi::{OsStr, OsString},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyphs {
    Symbols,
    Emoji,
    Ascii,
    Nerd,
}

#[derive(Clone, Copy, Debug)]
struct Palette {
    accent: Color,
    selection: Color,
    matched: Color,
}

impl Palette {
    fn named(name: Option<&str>) -> Self {
        match name {
            Some("blue") => Self {
                accent: Color::LightBlue,
                selection: Color::LightCyan,
                matched: Color::Yellow,
            },
            Some("amber") => Self {
                accent: Color::Yellow,
                selection: Color::LightMagenta,
                matched: Color::LightCyan,
            },
            _ => Self {
                accent: Color::Cyan,
                selection: Color::Magenta,
                matched: Color::Yellow,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub color: bool,
    pub glyphs: Glyphs,
    pub compact: bool,
    palette: Palette,
    preferred_glyphs: Glyphs,
}

impl Theme {
    pub fn from_env() -> Self {
        Self::from_variables(|name| std::env::var_os(name))
    }

    pub fn from_variables(variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let ascii = variable("MYEASYTOOLKIT_ASCII").is_some()
            || variable("TERM").is_some_and(|value| value == "dumb");
        let preferred_glyphs = if ascii {
            Glyphs::Ascii
        } else if variable("MYEASYTOOLKIT_GLYPHS").is_some_and(|value| value == "nerd") {
            Glyphs::Nerd
        } else {
            Glyphs::Symbols
        };
        let name = variable("MYEASYTOOLKIT_THEME");
        Self {
            color: !ascii && variable("NO_COLOR").is_none_or(|value| value.is_empty()),
            glyphs: preferred_glyphs,
            compact: variable("MYEASYTOOLKIT_COMPACT").is_some_and(|value| value == "1"),
            palette: Palette::named(name.as_deref().and_then(OsStr::to_str)),
            preferred_glyphs,
        }
    }

    pub fn next_glyphs(&mut self) {
        if self.preferred_glyphs == Glyphs::Ascii {
            return;
        }
        self.glyphs = match self.glyphs {
            Glyphs::Symbols => Glyphs::Emoji,
            Glyphs::Emoji => Glyphs::Ascii,
            Glyphs::Ascii => self.preferred_glyphs,
            Glyphs::Nerd => Glyphs::Symbols,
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
        self.paint(self.palette.accent, Modifier::BOLD)
    }
    pub fn folder(self) -> Style {
        self.accent()
    }
    pub fn script(self) -> Style {
        self.paint(Color::Green, Modifier::empty())
    }
    pub fn checked(self) -> Style {
        self.paint(self.palette.selection, Modifier::BOLD)
    }
    pub fn matched(self) -> Style {
        self.paint(self.palette.matched, Modifier::BOLD | Modifier::UNDERLINED)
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
        self.paint(self.palette.accent, Modifier::empty())
    }
    pub fn string(self) -> Style {
        self.paint(Color::Green, Modifier::empty())
    }
    pub fn keyword(self) -> Style {
        self.checked()
    }
    pub fn variable(self) -> Style {
        self.paint(self.palette.matched, Modifier::empty())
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
            Glyphs::Nerd => "\u{f07b}", // nf-fa-folder
        }
    }
    pub fn parent_glyph(self) -> &'static str {
        match self.glyphs {
            Glyphs::Symbols => "◂",
            Glyphs::Emoji => "📂",
            Glyphs::Ascii => "<",
            Glyphs::Nerd => "\u{f07c}", // nf-fa-folder_open
        }
    }
    /// Scripts are marked with the prompt of their shell.
    pub fn file_glyph(self, shell: Option<Shell>) -> &'static str {
        match (self.glyphs, shell) {
            (Glyphs::Emoji, Some(_)) => "📜",
            (Glyphs::Emoji, None) => "📄",
            (Glyphs::Nerd, Some(Shell::Bash)) => "\u{f120}", // nf-fa-terminal
            (Glyphs::Nerd, Some(Shell::PowerShell)) => "\u{ebc7}", // nf-cod-terminal_powershell
            (Glyphs::Nerd, None) => "\u{f15b}",              // nf-fa-file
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::width;

    fn with_variables(values: &[(&str, &str)]) -> Theme {
        Theme::from_variables(|name| {
            values
                .iter()
                .find_map(|&(key, value)| (name == key).then(|| value.into()))
        })
    }

    #[test]
    fn explicit_ascii_takes_priority_over_font_and_palette_settings() {
        for ascii in [("MYEASYTOOLKIT_ASCII", "1"), ("TERM", "dumb")] {
            let mut theme = with_variables(&[
                ascii,
                ("MYEASYTOOLKIT_GLYPHS", "nerd"),
                ("MYEASYTOOLKIT_THEME", "blue"),
                ("MYEASYTOOLKIT_COMPACT", "1"),
            ]);
            assert!(!theme.color);
            assert!(theme.compact);
            assert_eq!(theme.glyphs, Glyphs::Ascii);
            theme.next_glyphs();
            assert_eq!(theme.glyphs, Glyphs::Ascii);
            assert_eq!(theme.accent().fg, None);
        }
    }

    #[test]
    fn no_color_clears_the_palette_but_allows_the_selected_glyphs() {
        let theme = with_variables(&[
            ("NO_COLOR", "1"),
            ("MYEASYTOOLKIT_THEME", "amber"),
            ("MYEASYTOOLKIT_GLYPHS", "nerd"),
        ]);
        assert_eq!(theme.glyphs, Glyphs::Nerd);
        for style in [
            theme.accent(),
            theme.checked(),
            theme.matched(),
            theme.error(),
        ] {
            assert_eq!(style.fg, None);
        }
        assert!(theme.focused().add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn nerd_glyphs_use_one_cell_for_each_kind() {
        let theme = with_variables(&[("MYEASYTOOLKIT_GLYPHS", "nerd")]);
        assert_eq!(theme.glyph_width(), 1);
        for glyph in [
            theme.folder_glyph(),
            theme.parent_glyph(),
            theme.file_glyph(Some(Shell::Bash)),
            theme.file_glyph(Some(Shell::PowerShell)),
            theme.file_glyph(None),
        ] {
            assert_eq!(width(glyph), 1);
        }
    }
}
