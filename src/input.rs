use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Default)]
pub struct Input {
    pub text: String,
    pub cursor: usize,
}

impl Input {
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn take(&mut self) -> String {
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    pub fn insert(&mut self, text: &str) {
        // A field is always one line, including when text is pasted.
        let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
        self.text.insert_str(self.cursor, &filtered);
        self.cursor += filtered.len();
    }

    pub fn key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Left => {
                self.cursor = self.text[..self.cursor]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i);
            }
            KeyCode::Right => {
                if let Some(c) = self.text[self.cursor..].chars().next() {
                    self.cursor += c.len_utf8();
                }
            }
            KeyCode::Home | KeyCode::Char('a') if control => self.cursor = 0,
            KeyCode::End | KeyCode::Char('e') if control => self.cursor = self.text.len(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::Char('u') if control => {
                self.text.drain(..self.cursor);
                self.cursor = 0;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                let previous = self.text[..self.cursor]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i);
                self.text.drain(previous..self.cursor);
                self.cursor = previous;
            }
            KeyCode::Delete if self.cursor < self.text.len() => {
                let len = self.text[self.cursor..]
                    .chars()
                    .next()
                    .expect("cursor is in bounds")
                    .len_utf8();
                self.text.drain(self.cursor..self.cursor + len);
            }
            KeyCode::Char(c) if !control && !key.modifiers.contains(KeyModifiers::ALT) => {
                self.insert(&c.to_string());
            }
            _ => {}
        }
    }

    pub fn click(&mut self, width: usize, column: usize, secret: bool) {
        let (visible, _) = self.visible(width, secret);
        let skipped = if secret {
            self.text
                .chars()
                .count()
                .saturating_sub(visible.chars().count())
        } else {
            self.text.len().saturating_sub(visible.len())
        };
        let start = if secret {
            self.text
                .char_indices()
                .nth(skipped)
                .map_or(self.text.len(), |(i, _)| i)
        } else {
            skipped
        };
        let mut position = 0;
        self.cursor = start;
        for c in self.text[start..].chars() {
            let cell_width = if secret {
                1
            } else {
                UnicodeWidthChar::width(c).unwrap_or(0)
            };
            if position + cell_width > column {
                break;
            }
            position += cell_width;
            self.cursor += c.len_utf8();
        }
    }

    // Keep the caret visible without splitting a Unicode character or exposing passwords.
    pub fn visible(&self, width: usize, secret: bool) -> (String, usize) {
        if width == 0 {
            return (String::new(), 0);
        }
        let before = &self.text[..self.cursor];
        let display = if secret {
            "•".repeat(self.text.chars().count())
        } else {
            self.text.clone()
        };
        let caret = if secret {
            before.chars().count()
        } else {
            UnicodeWidthStr::width(before)
        };
        let mut skipped = 0;
        let mut start = 0;
        for (index, c) in display.char_indices() {
            if caret.saturating_sub(skipped) < width {
                break;
            }
            skipped += UnicodeWidthChar::width(c).unwrap_or(0);
            start = index + c.len_utf8();
        }
        (
            display[start..].to_owned(),
            caret.saturating_sub(skipped).min(width - 1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(input: &mut Input, key: KeyCode) {
        input.key(KeyEvent::new(key, KeyModifiers::NONE));
    }

    #[test]
    fn edits_and_pastes_at_the_cursor_on_unicode_boundaries() {
        let mut input = Input::default();
        input.insert("éxample.ovh");
        for _ in 0..10 {
            press(&mut input, KeyCode::Left);
        }
        press(&mut input, KeyCode::Backspace);
        input.insert("e");
        assert_eq!(input.text, "example.ovh");
        press(&mut input, KeyCode::Delete);
        input.insert("X\nY");
        assert_eq!(input.text, "eXYample.ovh");
        press(&mut input, KeyCode::Home);
        press(&mut input, KeyCode::Backspace);
        press(&mut input, KeyCode::End);
        press(&mut input, KeyCode::Delete);
        assert_eq!(input.text, "eXYample.ovh");
    }

    #[test]
    fn long_fields_scroll_and_passwords_remain_masked() {
        let mut input = Input::default();
        input.insert("abc界é");
        let (visible, caret) = input.visible(4, false);
        assert_eq!(visible, "界é");
        assert_eq!(caret, 3);
        let (masked, caret) = input.visible(4, true);
        assert_eq!(masked, "•••");
        assert_eq!(caret, 3);
        press(&mut input, KeyCode::Home);
        assert_eq!(input.visible(4, false).1, 0);
    }
}
