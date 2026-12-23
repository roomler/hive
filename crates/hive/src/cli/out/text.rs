//! Text as the command line prints it: printable, in columns, within 80 columns.
//!
//! **Every line fits 80 columns.** A render lays its text out for [`WIDTH`], whatever the width of
//! the terminal: a table leaves out a column that no row fills, then the columns that give way
//! ([`Table::give_way`]), then gives up columns from its names, cut with [`CUT`], and a line that
//! still does not fit is cut at the last column. No line ends with a space, and every line ends with a
//! line feed alone, on every system.
//!
//! A width is counted in the columns of a terminal, where a wide character takes two and a
//! combining mark none. The one home of that count and of the cut is the terminal cockpit's,
//! `hive_tui::draw::layout`, and [`width_of`] and [`cut`] are calls of it, in the `usize` of a
//! text in place of the `u16` of a screen.

use std::borrow::Cow;

use hive_tui::draw::layout;

use super::{Mark, Style};

/// The width that every text is laid out for.
pub const WIDTH: usize = 80;

/// The mark of a cell that was cut.
pub const CUT: char = '~';

/// The fewest columns that a column which shrinks is cut to, its mark included.
pub const SHRINK_LEAST: usize = 4;

/// Whether `character` would move a terminal or not be seen: a control character, a character of
/// format (the marks of direction, the invisible joiners and spaces, the mark of byte order, the
/// tags), one that Unicode lets a program leave out of sight, as the selectors of a variant, a
/// filler that is drawn as a blank, or a separator of lines or paragraphs. The same set as the
/// terminal cockpit's (`hive_tui::page::needs::plain`), so that a person reads the same words of an
/// item wherever they answer it.
pub fn moves(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{00ad}'
                | '\u{034f}'
                | '\u{0600}'..='\u{0605}'
                | '\u{061c}'
                | '\u{06dd}'
                | '\u{070f}'
                | '\u{0890}'..='\u{0891}'
                | '\u{08e2}'
                | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// `text` with every character that [`moves`] written as its escape, as `\u{1b}`.
pub fn printable(text: &str) -> Cow<'_, str> {
    if !text.chars().any(moves) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        if moves(character) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
        } else {
            out.push(character);
        }
    }
    Cow::Owned(out)
}

/// The columns that `text` takes on a terminal, as the cockpit counts them
/// ([`layout::width_of`]): a wide character takes two, a combining mark none.
pub fn width_of(text: &str) -> usize {
    usize::from(layout::width_of(text))
}

/// `text` within `most` columns: whole where it fits, else cut at a column, never inside a
/// character, with [`CUT`] in its last column. The start that stays is the cockpit's
/// ([`layout::start_of`]): a wide character that would stand across the end is left out, and a
/// blank takes its column, so that the cell is `most` columns wide.
pub fn cut(text: &str, most: usize) -> Cow<'_, str> {
    if width_of(text) <= most {
        return Cow::Borrowed(text);
    }
    let Some(room) = most.checked_sub(1) else {
        return Cow::Owned(String::new());
    };
    let kept = layout::start_of(text, u16::try_from(room).unwrap_or(u16::MAX));
    let mut cell = String::with_capacity(most + 4);
    cell.push_str(kept);
    cell.extend(std::iter::repeat_n(
        ' ',
        room.saturating_sub(width_of(kept)),
    ));
    cell.push(CUT);
    Cow::Owned(cell)
}

/// How a column is aligned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    /// To the left: names.
    Left,
    /// To the right: figures.
    Right,
}

/// One column of a table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Column {
    /// Its head, or `""` for a table without heads.
    pub head: &'static str,
    /// How it is aligned.
    pub align: Align,
    /// Whether it gives up columns, cut, when the table is wider than [`WIDTH`]. Names shrink,
    /// figures never do.
    pub shrinks: bool,
}

/// A table of text: columns two spaces apart, the first with a space before it, no line ending
/// with a space, and at most [`WIDTH`] columns.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<String>>,
    /// The marks of cells, by the place of their row and of their column.
    marks: Vec<(usize, usize, Mark)>,
    /// The columns that are left out, in this order, where the table does not fit.
    gives_way: Vec<usize>,
}

impl Table {
    /// A table of these columns.
    pub fn new(columns: &[Column]) -> Self {
        Self {
            columns: columns.to_vec(),
            rows: Vec::new(),
            marks: Vec::new(),
            gives_way: Vec::new(),
        }
    }

    /// Leaves out these columns, in this order, where the widest cells do not fit, before a
    /// column that shrinks is cut: a figure that is least needed gives way to a whole name.
    pub fn give_way(&mut self, columns: &[usize]) {
        self.gives_way = columns.to_vec();
    }

    /// Adds a row: one cell for each column, each printable already. A missing cell is empty, and
    /// a cell past the last column is left out.
    pub fn row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }

    /// Marks the cell of the last row in the column `column`, which a style that colours colours.
    pub fn mark(&mut self, column: usize, mark: Mark) {
        if let Some(row) = self.rows.len().checked_sub(1) {
            self.marks.push((row, column, mark));
        }
    }

    /// Whether the table has no row.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The text of the table within `width` columns, a line for its heads where a column has one,
    /// then a line for each row. Where the widest cells do not fit, the columns that shrink give
    /// up columns, the widest first and down to [`SHRINK_LEAST`], and their cells are cut; a line
    /// that still does not fit is cut at its last column.
    pub fn render(&self, width: usize) -> String {
        self.render_in(width, Style::PLAIN)
    }

    /// [`Table::render`], with the marked cells coloured where `style` colours. The colour is
    /// added once a line is laid out, so that it takes no column, and a line that had to be cut at
    /// its last column is written plain.
    pub fn render_in(&self, width: usize, style: Style) -> String {
        // A column that no row fills is left out, with its head, so that it takes no room; then
        // the columns that give way, in their order, while the widest cells do not fit.
        let mut kept: Vec<usize> = (0..self.columns.len())
            .filter(|at| {
                self.rows.is_empty()
                    || self
                        .rows
                        .iter()
                        .any(|row| row.get(*at).is_some_and(|cell| !cell.is_empty()))
            })
            .collect();
        let natural = |at: usize| {
            self.rows
                .iter()
                .filter_map(|row| row.get(at))
                .map(|cell| width_of(cell))
                .chain([width_of(self.columns[at].head)])
                .max()
                .unwrap_or(0)
        };
        let wide = |kept: &[usize]| {
            1 + kept.iter().map(|at| natural(*at)).sum::<usize>() + 2 * kept.len().saturating_sub(1)
        };
        for column in &self.gives_way {
            if wide(&kept) <= width {
                break;
            }
            kept.retain(|at| at != column);
        }
        if kept.len() < self.columns.len() {
            let columns: Vec<Column> = kept.iter().map(|at| self.columns[*at]).collect();
            let mut table = Self::new(&columns);
            for row in &self.rows {
                table.row(
                    kept.iter()
                        .map(|at| row.get(*at).cloned().unwrap_or_default())
                        .collect(),
                );
            }
            table.marks = self
                .marks
                .iter()
                .filter_map(|(row, column, mark)| {
                    let column = kept.iter().position(|at| at == column)?;
                    Some((*row, column, *mark))
                })
                .collect();
            return table.render_in(width, style);
        }
        let heads: Option<Vec<String>> = self
            .columns
            .iter()
            .any(|column| !column.head.is_empty())
            .then(|| {
                self.columns
                    .iter()
                    .map(|column| column.head.to_owned())
                    .collect()
            });
        let first_row = usize::from(heads.is_some());
        let lines: Vec<&[String]> = heads
            .iter()
            .map(Vec::as_slice)
            .chain(self.rows.iter().map(Vec::as_slice))
            .collect();
        let mut widths: Vec<usize> = self
            .columns
            .iter()
            .enumerate()
            .map(|(at, _)| {
                lines
                    .iter()
                    .filter_map(|cells| cells.get(at))
                    .map(|cell| width_of(cell))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let total = |widths: &[usize]| {
            1 + widths.iter().sum::<usize>() + 2 * widths.len().saturating_sub(1)
        };
        while total(&widths) > width {
            let widest = self
                .columns
                .iter()
                .zip(&widths)
                .enumerate()
                .filter(|(_, (column, wide))| column.shrinks && **wide > SHRINK_LEAST)
                .max_by_key(|(at, (_, wide))| (**wide, usize::MAX - at))
                .map(|(at, _)| at);
            let Some(at) = widest else {
                break;
            };
            widths[at] -= 1;
        }
        let mut text = String::new();
        for (index, cells) in lines.iter().enumerate() {
            let row = index.checked_sub(first_row);
            let mut line = String::new();
            let mut shown = String::new();
            for (at, (column, wide)) in self.columns.iter().zip(&widths).enumerate() {
                let cell = cells.get(at).map_or("", String::as_str);
                let cell = cut(cell, *wide);
                let pad = " ".repeat(wide.saturating_sub(width_of(&cell)));
                let mark = row.and_then(|row| {
                    self.marks
                        .iter()
                        .find(|(marked, column, _)| *marked == row && *column == at)
                        .map(|(.., mark)| *mark)
                });
                let painted = match mark {
                    Some(mark) if !cell.is_empty() => style.marked(mark, &cell),
                    _ => cell.clone().into_owned(),
                };
                let gap = if at == 0 { " " } else { "  " };
                line.push_str(gap);
                shown.push_str(gap);
                match column.align {
                    Align::Left => {
                        line.push_str(&cell);
                        line.push_str(&pad);
                        shown.push_str(&painted);
                        shown.push_str(&pad);
                    }
                    Align::Right => {
                        line.push_str(&pad);
                        line.push_str(&cell);
                        shown.push_str(&pad);
                        shown.push_str(&painted);
                    }
                }
            }
            let line = line.trim_end();
            if width_of(line) <= width {
                text.push_str(shown.trim_end());
            } else {
                text.push_str(cut(line, width).trim_end());
            }
            text.push('\n');
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_printable_text_holds_nothing_that_moves_a_terminal() {
        let text = "a\u{1b}[2Jb\u{202e}c\u{2028}d";
        let shown = printable(text);
        assert!(!shown.chars().any(moves), "{shown}");
        assert_eq!(shown, "a\\u{1b}[2Jb\\u{202e}c\\u{2028}d");
    }

    #[test]
    fn the_set_that_is_shown_as_escapes_is_the_one_of_the_terminal_cockpit() {
        // The cockpit draws in columns, so it escapes some more beside a letter: what takes no
        // column and joins no letter, the vowels and the ends of Hangul and the caret of Devanagari.
        let mut more: Vec<(u32, u32)> = Vec::new();
        for character in '\0'..=char::MAX {
            let text = format!("a{character}b");
            let cockpit = hive_tui::page::needs::plain(&text);
            if moves(character) {
                assert_eq!(cockpit, printable(&text), "{character:?}");
            } else if cockpit != text {
                let code = u32::from(character);
                match more.last_mut() {
                    Some((_, last)) if *last + 1 == code => *last = code,
                    _ => more.push((code, code)),
                }
            }
        }
        let more: Vec<String> = more
            .iter()
            .map(|(first, last)| format!("{first:x}-{last:x}"))
            .collect();
        assert_eq!(more, ["1161-11ff", "a8fa-a8fa", "d7b0-d7c6", "d7cb-d7fb"]);
    }

    #[test]
    fn a_wide_name_is_counted_in_columns_and_cut_at_one() {
        assert_eq!(width_of("会議"), 4);
        assert_eq!(width_of("e\u{301}"), 1, "a combining mark takes no column");
        assert_eq!(cut("会議室", 5), "会議~");
        assert_eq!(
            cut("会議室", 4),
            "会 ~",
            "a wide character is never cut in half"
        );
        assert_eq!(cut("export-214", 6), "expor~");
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("abc", 0), "");
    }

    #[test]
    fn a_column_that_gives_way_is_left_out_before_a_name_is_cut_and_an_empty_one_always() {
        let name = Column {
            head: "name",
            align: Align::Left,
            shrinks: true,
        };
        let figure = Column {
            head: "n",
            align: Align::Right,
            shrinks: false,
        };
        let mut table = Table::new(&[name, figure, figure, figure]);
        table.row(vec![
            "a-name-of-twenty-two".to_owned(),
            "1".to_owned(),
            String::new(),
            "3".to_owned(),
        ]);
        table.give_way(&[3]);
        assert_eq!(
            table.render(30),
            " name                  n  n\n a-name-of-twenty-two  1  3\n",
            "the empty column is left out, and the one that gives way stays where all fits"
        );
        assert_eq!(
            table.render(24),
            " name                  n\n a-name-of-twenty-two  1\n",
            "the column that gives way is left out before the name is cut"
        );
        assert_eq!(
            table.render(20),
            " name              n\n a-name-of-twent~  1\n",
            "and the name is cut after it"
        );
    }

    #[test]
    fn a_table_gives_up_columns_from_its_names_and_keeps_its_figures() {
        let mut table = Table::new(&[
            Column {
                head: "run",
                align: Align::Left,
                shrinks: true,
            },
            Column {
                head: "cost",
                align: Align::Right,
                shrinks: false,
            },
        ]);
        table.row(vec![
            "a-very-long-name-of-a-run".to_owned(),
            "$18.40".to_owned(),
        ]);
        table.row(vec!["ep-7".to_owned(), "$0.51".to_owned()]);
        let spaces = |n: usize| " ".repeat(n);
        assert_eq!(
            table.render(80),
            format!(
                " run{}cost\n a-very-long-name-of-a-run  $18.40\n ep-7{}$0.51\n",
                spaces(26),
                spaces(24)
            )
        );
        assert_eq!(
            table.render(20),
            format!(
                " run{}cost\n a-very-lon~  $18.40\n ep-7{}$0.51\n",
                spaces(12),
                spaces(10)
            ),
            "the name gives up columns, the figure none"
        );
    }

    /// A cell as a render may give it: a name, a figure, wide characters, combining marks.
    fn a_cell() -> impl Strategy<Value = String> {
        prop_oneof![
            "[a-z0-9/._-]{0,40}",
            "\\$[0-9]{1,6}\\.[0-9]{2}( \\+[0-9] unpriced)?",
            "[\u{4e00}-\u{4e20}\u{ac00}-\u{ac10}a-z\u{301}]{0,30}",
            "\\PC{0,24}".prop_map(|text| printable(&text).into_owned()),
        ]
    }

    fn a_column() -> impl Strategy<Value = Column> {
        (
            any::<bool>(),
            any::<bool>(),
            proptest::sample::select(vec!["", "run", "cost", "project of the run", "#"]),
        )
            .prop_map(|(right, shrinks, head)| Column {
                head,
                align: if right { Align::Right } else { Align::Left },
                shrinks,
            })
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn no_line_of_any_render_passes_80_columns(
            columns in proptest::collection::vec(a_column(), 1..9),
            rows in proptest::collection::vec(proptest::collection::vec(a_cell(), 0..10), 0..6),
        ) {
            let mut table = Table::new(&columns);
            for row in rows {
                table.row(row);
            }
            let text = table.render(WIDTH);
            prop_assert!(text.is_empty() || text.ends_with('\n'));
            for line in text.split_terminator('\n') {
                prop_assert!(width_of(line) <= WIDTH, "{} columns: {:?}", width_of(line), line);
                prop_assert_eq!(line.trim_end(), line, "no line ends with a space");
                prop_assert!(!line.contains('\r'));
            }
        }
    }
}
