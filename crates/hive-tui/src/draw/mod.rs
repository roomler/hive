//! The page laid out on a screen of cells.
//!
//! B16 draws with `ratatui` (a contract change names it in the Cargo workspace): a frame is drawn
//! into a buffer of cells ([`frame`]), and only the cells that changed since the last frame are
//! written to the terminal. The same drawing goes into a buffer of the same size for the snapshots,
//! so a snapshot holds what the terminal shows, cell by cell ([`text`]).
//!
//! The layout keeps to ASCII, as the sketch of `docs/concepts/cockpit.md` does: borders of `+`,
//! `-` and `|`, the branches of `hive tree`, bars of `#` and `-`. Only names may hold other
//! characters, and every width is counted in columns of the terminal, so a wide character is never
//! cut in half ([`layout::cut`]). Under [`NARROWEST`] columns or [`LOWEST`] rows the screen holds
//! one line that says how much it needs.
//!
//! The terminal of the binary draws a frame with [`frame_in`] at the depth of colour of its
//! environment ([`colour::depth`]), as `ratatui::Terminal::draw(|f| frame_in(f, shown, depth))`.

pub mod colour;
pub mod layout;
pub mod paint;
mod panels;

pub use panels::{bar, run_rows};

use std::io;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use colour::Depth;

use crate::cockpit::Outcome;
use crate::extend::Extension;
use crate::page::Page;
use crate::view::View;

/// The fewest columns that the cockpit draws on.
pub const NARROWEST: u16 = 80;

/// The fewest rows that the cockpit draws on.
pub const LOWEST: u16 = 20;

/// What a frame shows.
pub struct Shown<'a> {
    /// The page, where one was loaded.
    pub page: Option<&'a Page>,
    /// The view of the page.
    pub view: &'a View,
    /// What is wrong, where the daemon gave no answer: the head says it, and the page keeps its
    /// last figures.
    pub trouble: Option<&'a str>,
    /// What became of the last call of an extension, until the next key.
    pub outcome: Option<&'a Outcome>,
    /// The extensions, whose keys the key line adds.
    pub extensions: &'a [&'a dyn Extension],
}

/// A screen that a frame is drawn on: the terminal, or a screen of text in a test.
pub trait Screen {
    /// Its size, in columns and rows.
    fn size(&mut self) -> io::Result<(u16, u16)>;

    /// Draws a frame, writing only what changed since the last, and says what of it is on the screen.
    fn draw(&mut self, shown: &Shown<'_>) -> io::Result<Drawn>;
}

/// What a frame holds of what it was asked to show.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Drawn {
    /// Whether the screen is large enough for the page, so that it holds what became of a call.
    pub page: bool,
    /// Whether every line of what is open over the page stands on it whole, or is moved into sight by a
    /// panel that holds back its answers itself ([`crate::extend::Panel::moves`]).
    pub open: bool,
    /// Whether it is the frame with which such a panel has shown all that is to be read before an answer
    /// ([`crate::extend::Panel::drawn`]).
    pub completes: bool,
}

/// The frame at this size as text: one line for each row, with its end trimmed, each ending with
/// LF. This is what a snapshot holds.
pub fn text(shown: &Shown<'_>, width: u16, height: u16) -> String {
    text_drawn(shown, width, height).0
}

/// The frame as [`text`] gives it, and what it holds.
fn text_drawn(shown: &Shown<'_>, width: u16, height: u16) -> (String, Drawn) {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    let drawn = cells(&mut buffer, shown, Depth::Plain);
    let mut text = String::new();
    for y in 0..height {
        let mut line = String::new();
        let mut x = 0;
        while x < width {
            let symbol = buffer[(x, y)].symbol();
            line.push_str(symbol);
            // A wide character stands in the cell where it starts, and the cells it covers hold
            // nothing of their own.
            x += layout::width_of(symbol).max(1);
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    (text, drawn)
}

/// Draws a frame in the sixteen colours: the drawing of the cockpit, on any ratatui backend.
pub fn frame(frame: &mut ratatui::Frame<'_>, shown: &Shown<'_>) {
    frame_in(frame, shown, Depth::Sixteen);
}

/// Draws a frame at a depth of colour, and says what it holds.
pub fn frame_in(frame: &mut ratatui::Frame<'_>, shown: &Shown<'_>, depth: Depth) -> Drawn {
    cells(frame.buffer_mut(), shown, depth)
}

/// Draws what is shown into the cells of a buffer, from its top left corner, and says what they hold.
pub fn cells(buffer: &mut Buffer, shown: &Shown<'_>, depth: Depth) -> Drawn {
    panels::draw(buffer, shown, depth)
}

/// A screen of text, for the tests: it keeps the last frame drawn on it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TextScreen {
    width: u16,
    height: u16,
    last: String,
    frames: u32,
}

impl TextScreen {
    /// A screen of this size, with nothing drawn on it.
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            last: String::new(),
            frames: 0,
        }
    }

    /// The text of the last frame.
    pub fn last(&self) -> &str {
        &self.last
    }

    /// How many frames were drawn.
    pub fn frames(&self) -> u32 {
        self.frames
    }
}

impl Screen for TextScreen {
    fn size(&mut self) -> io::Result<(u16, u16)> {
        Ok((self.width, self.height))
    }

    fn draw(&mut self, shown: &Shown<'_>) -> io::Result<Drawn> {
        let (last, drawn) = text_drawn(shown, self.width, self.height);
        self.last = last;
        self.frames += 1;
        Ok(drawn)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::page::sample;
    use crate::page::zone::Zone;
    use crate::view::View;

    /// The page of the sample at the time of its answers.
    pub(crate) fn sample_page() -> Page {
        let loaded = sample::loaded();
        Page::of(&loaded, loaded.at, &Zone::utc())
    }

    /// The frame of the sample page with nothing selected, as text.
    pub(crate) fn sample_text(width: u16, height: u16) -> String {
        let page = sample_page();
        let view = View::new();
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        text(&shown, width, height)
    }

    #[test]
    fn under_80_columns_the_screen_asks_for_80() {
        for (width, height) in [(79, 40), (80, 19), (40, 10)] {
            let drawn = sample_text(width, height);
            let words: Vec<&str> = drawn.split_whitespace().collect();
            let needs = format!(
                "The cockpit needs 80 columns and 20 rows: this terminal has {width} and {height}."
            );
            assert_eq!(words.join(" "), needs, "{width} by {height}");
            assert_eq!(drawn.lines().count(), usize::from(height));
        }
        let drawn = sample_text(80, 20);
        assert!(
            drawn.starts_with(" HIVE  laptop"),
            "80 by 20 draws the page:\n{drawn}"
        );
    }

    #[test]
    fn a_resize_draws_the_page_at_the_new_width() {
        let page = sample_page();
        let view = View::new();
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        let mut wide = TextScreen::new(120, 30);
        wide.draw(&shown).expect("a screen of text draws");
        let mut narrow = TextScreen::new(90, 24);
        narrow.draw(&shown).expect("a screen of text draws");
        for (screen, width, height) in [(&wide, 120, 30), (&narrow, 90, 24)] {
            let lines: Vec<&str> = screen.last().lines().collect();
            assert_eq!(lines.len(), height);
            let border = lines
                .iter()
                .find(|line| line.starts_with("+- RUNS"))
                .expect("the runs panel has its title");
            assert_eq!(layout::width_of(border), width, "{border:?}");
            assert!(border.ends_with('+'), "{border:?}");
            assert!(
                lines[0].ends_with("Fri 4 Jan  10:00"),
                "the time stands at the right of the head: {:?}",
                lines[0]
            );
            assert_eq!(layout::width_of(lines[0]), width - 1);
        }
        assert_eq!(wide.frames(), 1);
    }

    #[test]
    fn no_color_and_a_dumb_terminal_draw_plain() {
        use colour::{Depth, depth};
        use ratatui::style::Color;
        assert_eq!(depth(Some("1"), Some("xterm-256color")), Depth::Plain);
        assert_eq!(depth(None, Some("dumb")), Depth::Plain);
        assert_eq!(
            depth(Some(""), Some("xterm")),
            Depth::Sixteen,
            "an empty NO_COLOR is unset"
        );
        assert_eq!(depth(None, None), Depth::Sixteen);
        let page = sample_page();
        let view = View::new();
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        let coloured = |depth: Depth| {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 120, 30));
            cells(&mut buffer, &shown, depth);
            buffer
                .content()
                .iter()
                .filter(|cell| cell.fg != Color::Reset || cell.bg != Color::Reset)
                .count()
        };
        assert_eq!(coloured(Depth::Plain), 0, "a plain terminal gets no colour");
        assert!(
            coloured(Depth::Sixteen) > 0,
            "a terminal of sixteen colours gets colour"
        );
    }

    #[test]
    fn a_limit_above_three_quarters_warns_and_above_ninety_five_alarms() {
        use ratatui::style::Color;
        let page = sample_page();
        let view = View::new();
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        let (width, height) = (200, 30);
        let mut buffer = Buffer::empty(Rect::new(0, 0, width, height));
        cells(&mut buffer, &shown, Depth::Sixteen);
        let drawn = text(&shown, width, height);
        // The colour of the first cell of each bar of an account's row.
        let bars = |account: &str| -> Vec<Color> {
            let (y, line) = drawn
                .lines()
                .enumerate()
                .find(|(_, line)| line.starts_with(&format!("| {account} ")))
                .expect("the account has a row of LIMITS");
            line.match_indices('[')
                .map(|(x, _)| {
                    let at = (
                        u16::try_from(x).expect("a column"),
                        u16::try_from(y).expect("a row"),
                    );
                    buffer[at].fg
                })
                .collect()
        };
        assert_eq!(
            bars("a"),
            [Color::Reset, Color::Reset],
            "46% and 70% need no look"
        );
        assert_eq!(
            bars("b"),
            [Color::LightRed, Color::Yellow],
            "96% alarms, 78% warns"
        );
        assert_eq!(
            panels::bar(hive_core::account::Share::per_million(460_000).expect("a share")),
            "[###-----]"
        );
        assert_eq!(panels::bar(hive_core::account::Share::WHOLE), "[########]");
    }
}
