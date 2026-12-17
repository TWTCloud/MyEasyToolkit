use crate::cells::{self, graphemes};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
        if secret {
            // One bullet per character, whatever its width.
            let count = self.text.chars().count() - visible.chars().count() + column;
            self.cursor = self
                .text
                .char_indices()
                .nth(count)
                .map_or(self.text.len(), |(index, _)| index);
            return;
        }
        self.cursor = self.text.len() - visible.len();
        let mut position = 0;
        for (_, grapheme, cells) in graphemes(&visible) {
            position += cells;
            if position > column {
                break;
            }
            self.cursor += grapheme.len();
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
            cells::width(before)
        };
        let mut skipped = 0;
        let mut start = 0;
        for (index, grapheme, cells) in graphemes(&display) {
            if caret.saturating_sub(skipped) < width {
                break;
            }
            skipped += cells;
            start = index + grapheme.len();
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
