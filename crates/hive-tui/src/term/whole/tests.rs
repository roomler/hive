//! What stands on a terminal that draws a letter past ASCII in one column, and on one that draws it in
//! two, after the bytes that the cockpit writes.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;

use proptest::prelude::*;
#[cfg(unix)]
use ratatui::backend::CrosstermBackend;
use ratatui::backend::{ClearType, WindowSize};
use ratatui::layout::{Position, Size};
use ratatui::{TerminalOptions, Viewport};

use super::*;
use crate::draw::colour::{Depth, Ink};
use crate::draw::layout::{most_start_of, width_of};
use crate::draw::paint::Pen;
use crate::draw::tests::sample_page;
use crate::draw::{Screen as _, Shown, text};
use crate::extend::{Panel, PanelStep};
use crate::term::Terminal;
use crate::view::keys::Key;
use crate::view::{Overlay, View};

const WIDTH: u16 = 80;
const HEIGHT: u16 = 24;

/// What was written and not read yet.
#[derive(Clone, Default)]
struct Out(Rc<RefCell<Vec<u8>>>);

impl Write for Out {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Out {
    fn read(&self) -> String {
        String::from_utf8(self.0.take()).unwrap()
    }
}

/// Writes the letters of the cells and their places as the backend of crossterm does, which a test below
/// holds. That one calls the console of Windows in the place of a sequence where it finds none that reads
/// them, as in a test. The styles are left out.
#[derive(Clone, Default)]
struct Letters(Out);

impl Backend for Letters {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let mut next = None;
        for (x, y, cell) in content {
            if next != Some((x, y)) {
                write!(self.0, "\u{1b}[{};{}H", y + 1, x + 1)?;
            }
            next = Some((x + 1, y));
            write!(self.0, "{}", cell.symbol())?;
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(Position::ORIGIN)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, _: P) -> io::Result<()> {
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn clear_region(&mut self, _: ClearType) -> io::Result<()> {
        Ok(())
    }

    fn size(&self) -> io::Result<Size> {
        Ok(Size::new(WIDTH, HEIGHT))
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let pixels = Size::new(0, 0);
        Ok(WindowSize {
            columns_rows: self.size()?,
            pixels,
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The right half of a letter of two columns.
const HALF: char = '\0';

/// A terminal that draws the letters past ASCII that ratatui counts as one column in `wide` columns.
struct Model {
    wide: usize,
    cells: Vec<Vec<char>>,
}

impl Model {
    fn new(wide: usize, width: u16, height: u16) -> Self {
        let row = vec![' '; usize::from(width)];
        let cells = vec![row; usize::from(height)];
        Self { wide, cells }
    }

    /// Reads what was written. No letter may stand past the last column, where a terminal would go on in
    /// the next row.
    fn reads(&mut self, written: &str) {
        let (mut x, mut y) = (0, 0);
        let mut rest = written.chars();
        while let Some(letter) = rest.next() {
            if letter == '\u{1b}' {
                assert_eq!(rest.next(), Some('['));
                let place: String = rest.by_ref().take_while(|letter| *letter != 'H').collect();
                let (row, column) = place.split_once(';').expect("a row and a column");
                let at = |number: &str| number.parse::<usize>().expect("a number") - 1;
                (x, y) = (at(column), at(row));
                continue;
            }
            let takes = if letter.is_ascii() {
                1
            } else {
                usize::from(width_of(letter.encode_utf8(&mut [0; 4]))).max(self.wide)
            };
            let row = &mut self.cells[y];
            assert!(x + takes <= row.len(), "{letter:?} goes on in the next row");
            if row[x] == HALF {
                row[x - 1] = ' ';
            }
            row[x] = letter;
            if takes == 2 {
                row[x + 1] = HALF;
            }
            x += takes;
            if row.get(x) == Some(&HALF) {
                row[x] = ' ';
            }
        }
    }

    /// The row `y` as a person reads it.
    fn row(&self, y: usize) -> String {
        let row: String = self.cells[y].iter().filter(|cell| **cell != HALF).collect();
        row.trim_end().to_owned()
    }
}

/// A panel with this title and these lines, each cut to the start of it that no terminal cuts.
struct Lines(String, Vec<String>);

impl Lines {
    fn cut(&self, width: u16) -> impl Iterator<Item = &str> {
        let cut = move |line: &'_ String| -> usize { most_start_of(line, width).trim_end().len() };
        self.1.iter().map(move |line| &line[..cut(line)])
    }
}

impl Panel for Lines {
    fn title(&self) -> String {
        self.0.clone()
    }

    fn lines(&self, width: u16) -> Vec<String> {
        self.cut(width).map(str::to_owned).collect()
    }

    fn on_key(&mut self, _: Key) -> PanelStep {
        PanelStep::Close
    }
}

/// Words and blanks, some of whose letters terminals draw in different widths.
fn words(most: usize) -> impl Strategy<Value = String> {
    let parts = [
        "a",
        "rm -rf",
        " ",
        "  ",
        "\u{436}",
        "\u{434}\u{43e}\u{43c}",
        "\u{e9}",
        "\u{b0}",
        "\u{6f22}",
    ];
    proptest::collection::vec(proptest::sample::select(parts.to_vec()), 1..most)
        .prop_map(|parts| parts.concat().trim().to_owned())
}

/// The frames of a cockpit one after the other: with no panel, or with one of this title and these lines.
fn frames() -> impl Strategy<Value = Vec<Option<(String, Vec<String>)>>> {
    let panel = (words(12), proptest::collection::vec(words(60), 1..8));
    proptest::collection::vec(proptest::option::weighted(0.8, panel), 1..6)
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// Every line of a panel stands whole on both terminals, whatever stood there before, with the border
    /// at its own column. What no such letter stands in is the same on both, and on the one that draws
    /// them in one column nothing differs from the frame.
    #[test]
    fn every_word_of_a_panel_is_in_sight_however_wide_a_terminal_draws_its_letters(frames in frames()) {
        let mut page = sample_page();
        page.needs_you[0].who = "\u{436}\u{443}\u{43a} \u{e9}".repeat(3);
        let letters = Letters::default();
        let area = Rect::new(0, 0, WIDTH, HEIGHT);
        let viewport = Viewport::Fixed(area);
        let mut terminal = Terminal {
            inner: ratatui::Terminal::with_options(letters.clone(), TerminalOptions { viewport }).unwrap(),
            depth: Depth::Plain,
            whole: Whole::default(),
        };
        let mut models = [1, 2].map(|wide| Model::new(wide, WIDTH, HEIGHT));
        for frame in frames {
            let mut view = View::new();
            let lines = frame.map(|(title, lines)| (format!("ask {title}").trim().to_owned(), lines));
            if let Some((title, lines)) = &lines {
                view.overlay = Some(Overlay::Panel(Box::new(Lines(title.clone(), lines.clone()))));
            }
            let shown = Shown { page: Some(&page), view: &view, trouble: None, outcome: None, extensions: &[] };
            terminal.draw(&shown).unwrap();
            let written = letters.0.read();
            for model in &mut models {
                model.reads(&written);
            }
            let whole = text(&shown, WIDTH, HEIGHT);
            let rows: Vec<&str> = whole.lines().collect();
            for (y, row) in rows.iter().enumerate() {
                prop_assert_eq!(&models[0].row(y), row);
                if row.is_ascii() {
                    prop_assert_eq!(&models[1].row(y), row, "nothing of the frame before is left");
                }
            }
            if let Some((title, lines)) = lines {
                let first = rows.iter().position(|row| row.contains("- ask")).expect("the title");
                prop_assert!(models[1].row(first).contains(&title), "{}", models[1].row(first));
                let panel = Lines(title, lines);
                for (y, line) in (first + 1..).zip(panel.cut(WIDTH - 10)) {
                    prop_assert!(models[1].row(y).contains(line), "{line:?} in {:?}", models[1].row(y));
                    for border in [2, usize::from(WIDTH) - 3] {
                        prop_assert_eq!(models[1].cells[y][border], '|', "{}", models[1].row(y));
                    }
                }
            }
            // A frame in which nothing changed writes nothing.
            terminal.draw(&shown).unwrap();
            prop_assert_eq!(letters.0.read(), "");
        }
    }

    /// A text that ends at any column, the last one among them, goes on in no other row, and what stands
    /// behind it is at its own column.
    #[test]
    fn no_letter_goes_past_the_last_column(words in words(12), x in 0..11_u16, border in proptest::bool::ANY) {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 1));
        let mut pen = Pen::new(&mut buffer, Depth::Plain);
        let end = if border { 11 } else { 12 };
        pen.text(x, 0, end - x, &words, Ink::Text);
        if border {
            pen.text(11, 0, 1, "|", Ink::Dim);
        }
        let mut letters = Letters::default();
        for (y, cells) in Whole::default().take(&mut buffer) {
            write(&mut letters, y, &cells).unwrap();
        }
        let written = letters.0.read();
        for wide in [1, 2] {
            let mut model = Model::new(wide, 12, 1);
            model.reads(&written);
            if border && !written.is_empty() {
                prop_assert_eq!(model.cells[0][11], '|');
            }
        }
    }
}

#[test]
fn a_row_is_given_where_it_changed_or_the_window_did_and_not_once_its_letters_are_gone() {
    let mut whole = Whole::default();
    let mut given = |height: u16, clears: bool| {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 12, height));
        let mut pen = Pen::new(&mut buffer, Depth::Plain);
        pen.text(0, 1, 12, "\u{436}\u{443}\u{43a}", Ink::Text);
        if clears {
            pen.clear(0, 0, 12, height);
        }
        let rows = whole.take(&mut buffer);
        rows.into_iter().map(|(y, _)| y).collect::<Vec<_>>()
    };
    assert_eq!(given(2, false), [1]);
    assert!(given(2, false).is_empty());
    // A window of another size begins empty.
    assert_eq!(given(3, false), [1]);
    // What is written over such a text takes its marks away, and the row is that of ratatui again.
    assert!(given(3, true).is_empty());
    assert_eq!(given(3, false), [1]);
}

/// [`Letters`] writes what the backend of the cockpit writes, but for the styles.
#[cfg(unix)]
#[test]
fn the_letters_and_places_are_those_of_crossterm() {
    let cells = ["a", "\u{436}", "\u{6f22}", "|"].map(Cell::new);
    let places = [
        (0, 0),
        (1, 0),
        (2, 0),
        (4, 0),
        (5, 0),
        (5, 1),
        (6, 1),
        (0, 2),
    ];
    let content = || places.iter().zip(cells.iter().cycle());
    let content = || content().map(|((x, y), cell)| (*x, *y, cell));
    let (mut letters, out) = (Letters::default(), Out::default());
    letters.draw(content()).unwrap();
    CrosstermBackend::new(out.clone()).draw(content()).unwrap();
    // What sets a style ends with `m`.
    let written = out.read();
    let mut parts = written.split('\u{1b}');
    let mut plain = parts.next().unwrap().to_owned();
    for part in parts {
        match part.split_once('m') {
            Some((style, rest)) if !style.contains('H') => plain += rest,
            _ => plain = plain + "\u{1b}" + part,
        }
    }
    assert_eq!(plain, letters.0.read());
}
