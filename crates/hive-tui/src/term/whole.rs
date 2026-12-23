//! The rows that are written whole, since terminals do not agree on the width of their letters.
//!
//! ratatui writes the cells that changed, and each stretch of them at its own column. On a terminal that
//! draws a Greek or a Cyrillic letter in two columns such a stretch lands on the letters before it: of
//! two words with a blank between them, which did not change, the second covers the end of the first. A
//! question would then take an answer to a command of which a word is missing on the screen.
//!
//! So [`crate::draw::paint::Pen`] marks the cells of each text with such letters, and a row that holds
//! some is taken from ratatui here ([`Whole::take`]). Where it changed, it is blanked and written again
//! ([`write`](fn@write)): each marked text in one go from its first letter to its last, and what stands
//! behind it, as a border, at its own column after it. On a terminal that draws every letter in the
//! columns that ratatui counts, the row looks as ratatui would have written it.

use ratatui::backend::Backend;
use ratatui::buffer::{Buffer, Cell, CellDiffOption, CellWidth as _};
use ratatui::layout::Rect;

use crate::draw::layout::most_width_of;
use crate::draw::paint::TOGETHER;

/// What stands in the last column for a letter that a terminal may draw in two: it would go on in the
/// next row.
const NO_ROOM: &str = "~";

/// The rows with marked cells, as they stand on the terminal.
#[derive(Default)]
pub struct Whole {
    area: Rect,
    rows: Vec<Option<Vec<Cell>>>,
}

impl Whole {
    /// Takes the rows with marked cells from `buffer`, so that ratatui writes nothing of them, and gives
    /// those that changed since the last frame, each with its place. A row that has no such cell any more
    /// is written by ratatui with every cell, since each of them was taken from it before.
    pub fn take(&mut self, buffer: &mut Buffer) -> Vec<(u16, Vec<Cell>)> {
        if self.area != buffer.area {
            // A new size begins with an empty screen.
            self.area = buffer.area;
            self.rows = vec![None; usize::from(buffer.area.height)];
        }
        let width = usize::from(buffer.area.width).max(1);
        let mut changed = Vec::new();
        let rows = buffer.content.chunks_mut(width).zip(&mut self.rows);
        for (y, (cells, last)) in (buffer.area.y..).zip(rows) {
            if cells.iter().all(|cell| cell.diff_option != TOGETHER) {
                *last = None;
                continue;
            }
            if last.as_deref() != Some(&*cells) {
                *last = Some(cells.to_vec());
                changed.push((y, cells.to_vec()));
            }
            for cell in cells {
                cell.set_diff_option(CellDiffOption::Skip);
            }
        }
        changed
    }
}

/// Cells that are written one right after the other.
struct Stretch {
    /// The column of the first.
    x: u16,
    cells: Vec<Cell>,
    /// Whether they are marked, and so of one text.
    together: bool,
    /// The column after the last on a terminal that gives each letter the most columns.
    most: u16,
}

/// The stretches of a row that are not blank, from left to right, so that each covers what a text before it
/// put into its columns. None goes past the last column of any terminal: what has no room there begins
/// again at its own column.
fn stretches(cells: &[Cell]) -> Vec<Stretch> {
    let width = u16::try_from(cells.len()).unwrap_or(u16::MAX);
    let mut all: Vec<Stretch> = Vec::new();
    let (mut x, mut goes_on) = (0, false);
    while let Some(cell) = cells.get(usize::from(x)) {
        let together = cell.diff_option == TOGETHER;
        let takes = cell.symbol().cell_width().max(1);
        let most = if together {
            most_width_of(cell.symbol()).max(1)
        } else {
            takes
        };
        let blank = cell.symbol() == " ";
        let last = all
            .last_mut()
            .filter(|last| goes_on && last.together == together);
        match last {
            Some(last) if last.most + most <= width && (together || !blank) => {
                last.cells.push(cell.clone());
                last.most += most;
                // A letter of two columns is followed by the column after them, not by the next one.
                goes_on = together || takes == 1;
            }
            _ if blank => goes_on = false,
            _ => {
                let mut cell = cell.clone();
                if x + most > width {
                    cell.set_symbol(NO_ROOM);
                }
                all.push(Stretch {
                    x,
                    cells: vec![cell],
                    together,
                    most: x + most,
                });
                goes_on = together || takes == 1;
            }
        }
        x += takes;
    }
    all
}

/// Writes the row `y` with these cells: first blank, in the style of each cell, and then what stands in it.
pub fn write<B: Backend>(backend: &mut B, y: u16, cells: &[Cell]) -> Result<(), B::Error> {
    let mut blanks = cells.to_vec();
    for blank in &mut blanks {
        blank.set_symbol(" ");
    }
    backend.draw((0..).zip(&blanks).map(|(x, cell)| (x, y, cell)))?;
    for stretch in stretches(cells) {
        // The backend goes to the column of a cell that does not follow the last one, so each cell here
        // counts as the next.
        let cells = (stretch.x..).zip(&stretch.cells);
        backend.draw(cells.map(|(x, cell)| (x, y, cell)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
