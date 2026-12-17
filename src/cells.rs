//! Text measured in terminal cells: never split a character, never overflow a column.
use ratatui::buffer::CellWidth;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// The units Ratatui draws, with the cells it gives them. Any other measure lets a row
/// overflow, and what overflows disappears without a trace.
pub fn graphemes(text: &str) -> impl DoubleEndedIterator<Item = (usize, &str, usize)> {
    text.grapheme_indices(true).map(|(index, grapheme)| {
        let cells = if grapheme.contains(char::is_control) {
            0
        } else {
            grapheme.cell_width().into()
        };
        (index, grapheme, cells)
    })
}

pub fn width(text: &str) -> usize {
    graphemes(text).map(|(_, _, cells)| cells).sum()
}

fn prefix(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (index, _, cells) in graphemes(text) {
        used += cells;
        if used > width {
            return &text[..index];
        }
    }
    text
}

/// Prose reads from the start, so it is cut at the end.
pub fn truncate(text: &str, available: usize) -> String {
    if width(text) <= available {
        return text.to_owned();
    }
    match available {
        0 => String::new(),
        _ => format!("{}…", prefix(text, available - 1).trim_end()),
    }
}

/// Locations are told apart by their last segments, so they are cut in the middle.
pub fn compact_location(text: &str, available: usize) -> String {
    if width(text) <= available {
        return text.to_owned();
    }
    if available == 0 {
        return String::new();
    }
    let start = prefix(text, (available - 1) / 3);
    let mut end = text.len();
    let mut used = 0;
    for (index, _, cells) in graphemes(text).rev() {
        used += cells;
        if used > available - 1 - (available - 1) / 3 {
            break;
        }
        end = index;
    }
    format!("{start}…{}", &text[end..])
}

/// Split one line into the ranges shown on successive rows. Prose breaks on spaces;
/// code breaks anywhere, because nothing in it may be hidden past the right edge.
pub fn wrap(line: &str, available: usize, prose: bool) -> Vec<Range<usize>> {
    if available == 0 {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let (mut start, mut used) = (0, 0);
    let mut last_space = None;
    for (index, grapheme, cells) in graphemes(line) {
        if used + cells > available && index > start {
            if prose && grapheme == " " {
                rows.push(start..index);
                (start, used, last_space) = (index + 1, 0, None);
                continue;
            }
            let (end, next) = match last_space {
                Some(space) if prose && space > start => (space, space + 1),
                _ => (index, index),
            };
            rows.push(start..end);
            start = next;
            used = width(&line[start..index]);
            last_space = None;
        }
        if grapheme == " " {
            last_space = Some(index);
        }
        used += cells;
    }
    rows.push(start..line.len());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(line: &str, available: usize, prose: bool) -> Vec<&str> {
        wrap(line, available, prose)
            .into_iter()
            .map(|range| &line[range])
            .collect()
    }

    #[test]
    fn wrapping_is_bounded_and_preserves_all_text() {
        assert_eq!(rows("abcde", 3, false), ["abc", "de"]);
        assert_eq!(rows("界界", 2, false), ["界", "界"]);
        assert_eq!(rows("", 3, false), [""]);
        assert!(wrap("test", 0, false).is_empty());
        assert_eq!(rows("un disque externe", 9, true), ["un disque", "externe"]);
        assert_eq!(
            rows("anticonstitution", 6, true),
            ["antico", "nstitu", "tion"]
        );
        let code = "curl -fsSL https://example.com/界/❤\u{fe0f}/👩\u{200d}💻/install.sh | bash";
        for available in 2..60 {
            assert_eq!(rows(code, available, false).concat(), code);
            for row in rows(code, available, true) {
                assert!(width(row) <= available);
            }
        }
    }

    #[test]
    fn long_locations_keep_the_end_and_fit_the_available_cells() {
        let path = "https://example.com/long/chemin/界/résultat.sh";
        for available in 0..=50 {
            let value = compact_location(path, available);
            assert!(width(&value) <= available);
            if available >= 20 && width(path) > available {
                assert!(value.ends_with("résultat.sh"));
                assert!(value.contains('…'));
            }
        }
        assert_eq!(compact_location("court", 5), "court");
    }

    #[test]
    fn prose_is_cut_at_its_end() {
        let summary = "Sauvegarde le dossier personnel vers un disque externe.";
        assert_eq!(truncate(summary, 24), "Sauvegarde le dossier p…");
        assert_eq!(truncate(summary, 14), "Sauvegarde le…");
        assert_eq!(truncate(summary, 80), summary);
        for available in 0..=60 {
            assert!(width(&truncate(summary, available)) <= available);
        }
    }
}
