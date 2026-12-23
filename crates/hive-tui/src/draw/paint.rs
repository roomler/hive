//! The cells of a frame: a pen that writes text cut to its room, and the borders of the panels.

use ratatui::buffer::{Buffer, CellDiffOption};

use super::colour::{Depth, Ink, style};
use super::layout::{cut, most_width_of, width_of};

/// The mark of the cells of a text that some terminal may draw wider than ratatui counts it. They go to
/// the terminal in one go ([`crate::term::whole`]).
pub const TOGETHER: CellDiffOption = CellDiffOption::AlwaysUpdate;

/// A piece of a line, with its ink.
pub type Piece = (String, Ink);

/// What writes the cells of one frame.
pub struct Pen<'b> {
    buffer: &'b mut Buffer,
    depth: Depth,
    /// Whether some cell of the buffer is marked as one of a text that is written in one go.
    marked: bool,
}

impl<'b> Pen<'b> {
    /// A pen on this buffer, at this depth of colour.
    pub fn new(buffer: &'b mut Buffer, depth: Depth) -> Self {
        Self {
            buffer,
            depth,
            marked: false,
        }
    }

    /// The columns of the buffer.
    pub fn width(&self) -> u16 {
        self.buffer.area.width
    }

    /// Writes `text` at `(x, y)` in `ink`, cut to `room` columns, and gives the column after it. Where some
    /// terminal may draw it wider, its cells are marked ([`TOGETHER`]).
    pub fn text(&mut self, x: u16, y: u16, room: u16, text: &str, ink: Ink) -> u16 {
        if room == 0 || y >= self.buffer.area.height || x >= self.buffer.area.width {
            return x;
        }
        let text = cut(text, room);
        let (end, _) =
            self.buffer
                .set_stringn(x, y, &text, usize::from(room), style(ink, self.depth));
        let together = most_width_of(&text) != width_of(&text);
        if together || self.marked {
            self.marked = true;
            let mark = if together {
                TOGETHER
            } else {
                CellDiffOption::None
            };
            for at in x..end {
                self.buffer[(at, y)].set_diff_option(mark);
            }
        }
        end
    }

    /// Writes the pieces one after the other from `(x, y)` within `room` columns: a piece that
    /// does not fit is cut, and those after it are left out.
    pub fn line(&mut self, x: u16, y: u16, room: u16, pieces: &[Piece]) {
        let mut at = x;
        let end = x.saturating_add(room);
        for (text, ink) in pieces {
            let left = end.saturating_sub(at);
            if left == 0 {
                break;
            }
            let wide = width_of(text);
            at = self.text(at, y, left, text, *ink);
            if wide > left {
                break;
            }
        }
    }

    /// Marks the cells from `(x, y)` over `room` columns in `ink`, keeping what they hold.
    pub fn ink(&mut self, x: u16, y: u16, room: u16, ink: Ink) {
        let area = ratatui::layout::Rect::new(x, y, room, 1).intersection(self.buffer.area);
        self.buffer.set_style(area, style(ink, self.depth));
    }

    /// Blanks the cells of a rectangle.
    pub fn clear(&mut self, x: u16, y: u16, width: u16, height: u16) {
        let blank = " ".repeat(usize::from(width));
        for row in y..y.saturating_add(height) {
            self.text(x, row, width, &blank, Ink::Text);
        }
    }

    /// A border across `width` columns from `x`: `+- TITLE ------+`, or `+------+` with no title.
    pub fn border(&mut self, x: u16, y: u16, width: u16, title: Option<&str>) {
        if width < 2 {
            return;
        }
        let inner = width - 2;
        let title = title.map(|title| cut(title, inner.saturating_sub(3)));
        self.text(x, y, 1, "+", Ink::Dim);
        self.text(x + 1, y, inner, &"-".repeat(usize::from(inner)), Ink::Dim);
        if let Some(title) = title {
            // The title stands strong between blanks, after one dash.
            let room = inner.saturating_sub(1);
            let end = self.text(x + 2, y, room, &format!(" {title} "), Ink::Strong);
            // No dash stands where a terminal may draw the end of the title.
            let more = most_width_of(&title) - width_of(&title);
            let room = (x + width - 1).saturating_sub(end).min(more);
            self.text(end, y, room, &" ".repeat(usize::from(room)), Ink::Text);
        }
        self.text(x + width - 1, y, 1, "+", Ink::Dim);
    }

    /// The side borders of a row: `|` at each column given.
    pub fn sides(&mut self, y: u16, columns: &[u16]) {
        for x in columns {
            self.text(*x, y, 1, "|", Ink::Dim);
        }
    }
}
