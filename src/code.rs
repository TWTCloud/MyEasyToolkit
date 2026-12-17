//! Script contents prepared for reading: nothing the interpreter would run may be hidden.
use crate::{
    cells::{graphemes, width, wrap},
    script::Shell,
};
use std::ops::Range;

/// Stands for characters that would be invisible or would reorder the text around them.
const HIDDEN_MARK: char = '\u{fffd}';

#[derive(Debug, PartialEq, Eq)]
pub struct Code {
    pub bytes: Vec<u8>,
    pub size: u64,
    pub lines: Vec<String>,
    pub hidden_characters: bool,
}

impl Code {
    /// `size` is the real size of the file; `bytes` may hold only its beginning.
    pub fn new(bytes: Vec<u8>, size: u64) -> Self {
        let text = String::from_utf8_lossy(&bytes);
        let mut hidden_characters = false;
        let lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(|line| visible(line, &mut hidden_characters))
            .collect();
        Self {
            size,
            lines,
            hidden_characters,
            bytes,
        }
    }

    pub fn truncated(&self) -> bool {
        self.size > self.bytes.len() as u64
    }
}

/// Longer units exist only to hide something: the widest emoji families stay below.
const MAX_CHARACTERS: usize = 16;
const MAX_CELLS: usize = 8;

fn visible(line: &str, hidden: &mut bool) -> String {
    let mut output = String::with_capacity(line.len());
    for (_, grapheme, cells) in graphemes(line) {
        if grapheme == "\t" {
            output.push_str("    ");
            continue;
        }
        let characters: Vec<char> = grapheme.chars().collect();
        // Ratatui skips what fills no cell, and what does not fit in the row.
        let fits = (1..=MAX_CELLS).contains(&cells) && characters.len() <= MAX_CHARACTERS;
        let shown = |index: usize| {
            let previous = index.checked_sub(1).map(|index| characters[index]);
            is_shown(
                previous,
                characters[index],
                characters.get(index + 1).copied(),
            )
        };
        if fits && (0..characters.len()).all(shown) {
            output.push_str(grapheme);
            continue;
        }
        *hidden = true;
        for c in characters {
            // Once parted from its neighbors, a character must be visible on its own.
            let alone = fits && !c.is_control() && !is_invisible(c) && char_width(c) > 0;
            output.push(if alone { c } else { HIDDEN_MARK });
        }
    }
    output
}

/// Selectors and joiners show nothing by themselves: only an emoji justifies them.
fn is_shown(previous: Option<char>, c: char, next: Option<char>) -> bool {
    match c {
        '\u{fe0e}' | '\u{fe0f}' => previous.is_some_and(|previous| {
            let keycap = previous.is_ascii_digit() || previous == '#' || previous == '*';
            is_emoji(previous) || keycap && next == Some('\u{20e3}')
        }),
        '\u{200d}' => {
            previous.is_some_and(|previous| previous == '\u{fe0f}' || is_emoji(previous))
                && next.is_some_and(is_emoji)
        }
        c => !c.is_control() && !is_invisible(c),
    }
}

fn char_width(c: char) -> usize {
    width(c.encode_utf8(&mut [0; 4]))
}

fn is_emoji(c: char) -> bool {
    let cells = char_width(c);
    !c.is_ascii() && (width(&format!("{c}\u{fe0f}")) > cells || cells == 2 && !c.is_alphanumeric())
}

/// Unicode's default ignorable characters, separators and annotation marks.
fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
        | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
        | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Comment,
    Text,
    Keyword,
    Variable,
}

const BASH_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "in", "function", "select", "return", "exit", "local", "export", "readonly", "set", "source",
];
const POWERSHELL_KEYWORDS: &[&str] = &[
    "if", "else", "elseif", "foreach", "for", "while", "do", "until", "switch", "function",
    "param", "return", "try", "catch", "finally", "throw", "exit", "begin", "process", "end", "in",
];

/// Line by line and deliberately approximate: colors help reading, they never hide anything.
pub fn tokens(line: &str, shell: Shell) -> Vec<(Range<usize>, Token)> {
    let (keywords, escape) = match shell {
        Shell::Bash => (BASH_KEYWORDS, '\\'),
        Shell::PowerShell => (POWERSHELL_KEYWORDS, '`'),
    };
    let mut result: Vec<(Range<usize>, Token)> = Vec::new();
    let mut position = 0;
    while let Some(c) = line[position..].chars().next() {
        let rest = &line[position..];
        let starts_word = line[..position]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || ";|&(){}".contains(c));
        let (length, token) = match c {
            '#' if starts_word => (rest.len(), Token::Comment),
            '\'' => (
                rest[1..].find('\'').map_or(rest.len(), |end| end + 2),
                Token::Text,
            ),
            '"' => (quoted(rest, escape), Token::Text),
            '$' => match variable(rest) {
                1 => (1, Token::Plain),
                length => (length, Token::Variable),
            },
            c if c == escape => (
                c.len_utf8() + rest.chars().nth(1).map_or(0, char::len_utf8),
                Token::Plain,
            ),
            c if c.is_alphanumeric() || c == '_' => {
                let length = rest
                    .find(|c: char| !(c.is_alphanumeric() || "_-.".contains(c)))
                    .unwrap_or(rest.len());
                let keyword = starts_word
                    && keywords
                        .iter()
                        .any(|keyword| keyword.eq_ignore_ascii_case(&rest[..length]));
                (
                    length,
                    if keyword {
                        Token::Keyword
                    } else {
                        Token::Plain
                    },
                )
            }
            c => (c.len_utf8(), Token::Plain),
        };
        let range = position..position + length;
        match result.last_mut() {
            Some((last, kind)) if *kind == token => last.end = range.end,
            _ => result.push((range, token)),
        }
        position += length;
    }
    result
}

fn quoted(text: &str, escape: char) -> usize {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == escape {
            escaped = true;
        } else if c == '"' {
            return index + 1;
        }
    }
    text.len()
}

fn variable(text: &str) -> usize {
    if text.starts_with("${") {
        return text.find('}').map_or(text.len(), |end| end + 1);
    }
    let name = text[1..]
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
        .unwrap_or(text.len() - 1);
    if name == 0 && text[1..].starts_with(['?', '@', '#', '*', '!', '$']) {
        return 2;
    }
    name + 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// Text of the author, marked with a bar so that it never passes for code.
    Prose(String),
    /// A numbered line of code.
    Code(usize, String),
    /// Program output, shown as it is.
    Output(String),
}

impl Line {
    pub fn text(&self) -> &str {
        match self {
            Line::Prose(text) | Line::Code(_, text) | Line::Output(text) => text,
        }
    }
}

/// Cells taken by the bar of the prose.
const BAR: usize = 2;

/// The description comes first, then the code, in a single scrolling page.
pub fn page(description: Option<&str>, code: Option<&Code>) -> Vec<Line> {
    let mut lines: Vec<Line> = description
        .into_iter()
        .flat_map(str::lines)
        .map(|line| Line::Prose(line.to_owned()))
        .collect();
    if let Some(code) = code {
        if !lines.is_empty() {
            lines.push(Line::Output(String::new()));
        }
        lines.extend(
            code.lines
                .iter()
                .enumerate()
                .map(|(index, line)| Line::Code(index + 1, line.clone())),
        );
    }
    lines
}

/// A scrolling view. Rows are computed once per width, however long the file is.
#[derive(Default)]
pub struct Reader {
    pub lines: Vec<Line>,
    pub rows: Vec<(usize, Range<usize>)>,
    pub scroll: usize,
    width: usize,
    height: usize,
}

impl Reader {
    pub fn new(lines: Vec<Line>) -> Self {
        Self {
            lines,
            ..Self::default()
        }
    }

    pub fn set_lines(&mut self, lines: Vec<Line>) {
        self.lines = lines;
        self.width = 0;
    }

    pub fn gutter(&self) -> usize {
        match self.lines.last() {
            Some(Line::Code(number, _)) => number.to_string().len().max(2) + 2,
            _ => 0,
        }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if width != self.width {
            let gutter = self.gutter();
            self.width = width;
            self.rows = self
                .lines
                .iter()
                .enumerate()
                .flat_map(|(index, line)| {
                    let (available, prose) = match line {
                        Line::Code(..) => (width.saturating_sub(gutter), false),
                        Line::Prose(_) => (width.saturating_sub(BAR), true),
                        Line::Output(_) => (width, false),
                    };
                    wrap(line.text(), available, prose)
                        .into_iter()
                        .map(move |range| (index, range))
                })
                .collect();
        }
        self.height = height;
        self.scroll_by(0);
    }

    pub fn scroll_by(&mut self, delta: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(delta)
            .min(self.rows.len().saturating_sub(self.height));
    }

    pub fn page_height(&self) -> usize {
        self.height.saturating_sub(1).max(1)
    }

    pub fn overflows(&self) -> bool {
        self.rows.len() > self.height
    }

    pub fn end(&mut self) {
        self.scroll = usize::MAX;
        self.scroll_by(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str, shell: Shell) -> Vec<(&str, Token)> {
        tokens(line, shell)
            .into_iter()
            .map(|(range, token)| (&line[range], token))
            .collect()
    }

    #[test]
    fn every_known_invisible_character_is_reported() {
        for c in "\u{ad}\u{61c}\u{200b}\u{2028}\u{202e}\u{2066}\u{3164}\u{feff}\u{e0041}".chars() {
            let code = Code::new(format!("rm{c} -rf").into_bytes(), 0);
            assert!(code.hidden_characters, "{c:?}");
            assert_eq!(code.lines, ["rm\u{fffd} -rf"], "{c:?}");
        }
        for text in [
            "écho 👩\u{200d}💻 ❤\u{fe0f}\u{200d}🔥 🤷🏻\u{200d}♂\u{fe0f}",
            "echo 界 e\u{301} ℹ\u{fe0f} ✔\u{fe0f} ⚠\u{fe0e} ⭐\u{fe0f} 1\u{fe0f}\u{20e3} 🇫🇷 ©",
            "echo हिन्दी العربية 한국어 ﾊﾟ",
        ] {
            let code = Code::new(text.into(), 0);
            assert!(!code.hidden_characters, "{:?}", code.lines);
            assert_eq!(code.lines, [text]);
        }
    }

    #[test]
    fn selectors_and_joiners_are_reported_outside_emoji() {
        for text in [
            "rm\u{fe0f}",
            "1\u{fe0f}",
            "rm\u{200d} x",
            "👩\u{200d}",
            "👩\u{fe0f}\u{fe0f}",
            "e\u{301}\u{fe0f}",
            "\u{301}",
            "界\u{e0100}",
            "\u{1161}",
            "\u{600}\u{600}a\u{fe00}",
        ] {
            assert!(Code::new(text.into(), 0).hidden_characters, "{text:?}");
        }
        let heavy = format!("e{}", "\u{301}".repeat(60));
        assert!(Code::new(heavy.into(), 0).hidden_characters);
    }

    #[test]
    fn nothing_in_a_prepared_line_can_be_skipped_when_drawn() {
        let characters: Vec<char> = "a 1'\"\t\r\u{0}\u{301}\u{200d}\u{fe0f}\u{fe00}\u{20e3}👩💻❤🏻🇫🇷界ｶﾞ\u{1100}\u{1161}\u{11a8}क\u{94d}ष\u{93f}\u{600}\u{e0041}\u{feff}لا\u{fffd}"
            .chars()
            .collect();
        let mut seed: u64 = 7;
        for _ in 0..20_000 {
            let line: String = (0..12)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    characters[(seed % characters.len() as u64) as usize]
                })
                .collect();
            let code = Code::new(line.clone().into_bytes(), 0);
            // A mark may become the base of the accents that follow it, hence one more cell.
            for shown in &code.lines {
                assert!(
                    graphemes(shown).all(|(_, _, cells)| (1..=MAX_CELLS + 1).contains(&cells)),
                    "{line:?} → {shown:?}"
                );
            }
        }
    }

    #[test]
    fn characters_that_hide_code_are_made_visible() {
        let code = Code::new("\u{feff}echo ok\r\necho \u{202e}a\x1b[2K\tb\n".into(), 30);
        assert_eq!(code.lines, ["echo ok", "echo \u{fffd}a\u{fffd}[2K    b"]);
        assert!(code.hidden_characters);
        assert!(!Code::new("echo « été »\n\tls\n".into(), 18).hidden_characters);
    }

    #[test]
    fn a_partial_read_is_reported() {
        assert!(Code::new(b"echo".to_vec(), 4096).truncated());
        assert!(!Code::new(b"echo".to_vec(), 4).truncated());
    }

    #[test]
    fn tokens_cover_the_line_and_only_real_comments_are_comments() {
        use Token::*;
        assert_eq!(
            kinds("if [ \"$a\" ]; then # ok", Shell::Bash),
            [
                ("if", Keyword),
                (" [ ", Plain),
                ("\"$a\"", Text),
                (" ]; ", Plain),
                ("then", Keyword),
                (" ", Plain),
                ("# ok", Comment)
            ]
        );
        assert_eq!(
            kinds("echo ${nom#x} a#b $?", Shell::Bash),
            [
                ("echo ", Plain),
                ("${nom#x}", Variable),
                (" a#b ", Plain),
                ("$?", Variable)
            ]
        );
        for line in [
            "'", "\"", "$", "\\", "é$", "`", "\"\\", "${", "a 'b", "界#界",
        ] {
            for shell in [Shell::Bash, Shell::PowerShell] {
                let parts: String = kinds(line, shell).iter().map(|(text, _)| *text).collect();
                assert_eq!(parts, line);
            }
        }
    }

    #[test]
    fn the_reader_shows_every_line_and_stops_at_the_end() {
        let code = Code::new(b"echo 1234567890\necho 2".to_vec(), 22);
        let mut reader = Reader::new(page(Some("Une description"), Some(&code)));
        reader.resize(13, 3);
        // Two rows of prose beside their bar, a blank line, then code beside a four-cell gutter.
        assert_eq!(reader.gutter(), 4);
        assert_eq!(reader.rows.len(), 2 + 1 + 2 + 1);
        reader.scroll_by(100);
        assert_eq!(reader.scroll, 3);
        reader.resize(80, 10);
        assert_eq!((reader.rows.len(), reader.scroll), (4, 0));
    }
}
