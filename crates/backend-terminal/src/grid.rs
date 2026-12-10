//! The terminal raster target: a row-major grid of [`Cell`]s, each a glyph plus a
//! semantic [`CellColor`]. [`render_cells`](crate::render_cells) returns one so a
//! host (a ratatui widget, a GUI text view) can place and theme the chart itself;
//! [`CellGrid::to_plain`] / [`CellGrid::to_ansi`] serialize it the way
//! [`render_chart`](crate::render_chart) does.

const ANSI_GREEN: &str = "\u{1b}[32m";
const ANSI_RED: &str = "\u{1b}[31m";
const ANSI_NOTE: &str = "\u{1b}[33m";
const ANSI_RESET: &str = "\u{1b}[0m";

/// What a cell's color means. Hosts map these roles to their own palette; the
/// ANSI output uses green / red / yellow / the terminal default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum CellColor {
    /// No color: the host's default foreground.
    #[default]
    Default,
    /// Up bars, buying, bid liquidity (green in ANSI).
    Up,
    /// Down bars, selling, ask liquidity (red in ANSI).
    Down,
    /// Annotations: a third color so a note never reads as a buy or a sell
    /// (yellow in ANSI).
    Note,
}

impl CellColor {
    /// The ANSI SGR escape that starts this color (`""` for `Default`).
    fn ansi(self) -> &'static str {
        match self {
            CellColor::Up => ANSI_GREEN,
            CellColor::Down => ANSI_RED,
            CellColor::Note => ANSI_NOTE,
            CellColor::Default => "",
        }
    }
}

/// One terminal cell: a glyph and its color role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    /// The glyph.
    pub ch: char,
    /// Its color role.
    pub color: CellColor,
}

/// A `cols × rows` grid of cells, row-major, starting blank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellGrid {
    cols: usize,
    rows: usize,
    cells: Vec<char>,
    colors: Vec<CellColor>,
}

impl CellGrid {
    pub(crate) fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            cells: vec![' '; cols * rows],
            colors: vec![CellColor::Default; cols * rows],
        }
    }

    /// Width in cells.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Height in cells.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The cell at `(col, row)`, or `None` outside the grid.
    pub fn get(&self, col: usize, row: usize) -> Option<Cell> {
        (col < self.cols && row < self.rows).then(|| {
            let i = row * self.cols + col;
            Cell {
                ch: self.cells[i],
                color: self.colors[i],
            }
        })
    }

    /// The cells of row `row`, left to right (empty outside the grid).
    pub fn row(&self, row: usize) -> impl Iterator<Item = Cell> + '_ {
        let cols = if row < self.rows { self.cols } else { 0 };
        (0..cols).map(move |c| {
            self.get(c, row).unwrap_or(Cell {
                ch: ' ',
                color: CellColor::Default,
            })
        })
    }

    /// The glyphs only: rows joined by `\n`, no escapes.
    pub fn to_plain(&self) -> String {
        let mut out = String::with_capacity(self.rows * (self.cols + 1));
        for row in 0..self.rows {
            let start = row * self.cols;
            out.extend(&self.cells[start..start + self.cols]);
            if row + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }

    /// Glyphs with ANSI foreground colors: a run of one color is wrapped in its
    /// escape and a reset; rows are joined by `\n` and never end inside a color.
    pub fn to_ansi(&self) -> String {
        let mut out = String::new();
        for row in 0..self.rows {
            let mut current = CellColor::Default;
            for c in 0..self.cols {
                let i = row * self.cols + c;
                let color = self.colors[i];
                if color != current {
                    if current != CellColor::Default {
                        out.push_str(ANSI_RESET);
                    }
                    out.push_str(color.ansi());
                    current = color;
                }
                out.push(self.cells[i]);
            }
            if current != CellColor::Default {
                out.push_str(ANSI_RESET);
            }
            if row + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }

    /// Write `ch` with `color` at `(col, row)`. Out-of-bounds writes are ignored
    /// so callers never have to bounds-check rounded coordinates.
    pub(crate) fn set_styled(&mut self, col: usize, row: usize, ch: char, color: CellColor) {
        if col < self.cols && row < self.rows {
            let idx = row * self.cols + col;
            self.cells[idx] = ch;
            self.colors[idx] = color;
        }
    }

    /// The glyph at `(col, row)` (a blank outside the grid).
    #[cfg(test)]
    pub(crate) fn char_at(&self, col: usize, row: usize) -> char {
        self.get(col, row).map_or(' ', |c| c.ch)
    }

    /// The color at `(col, row)` (`Default` outside the grid).
    #[cfg(test)]
    pub(crate) fn color_at(&self, col: usize, row: usize) -> CellColor {
        self.get(col, row).map_or(CellColor::Default, |c| c.color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_grid_is_blank_with_correct_dimensions() {
        let g = CellGrid::new(4, 3);
        let rendered = g.to_plain();
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 3);
        for line in lines {
            assert_eq!(line.chars().count(), 4);
            assert!(line.chars().all(|c| c == ' '));
        }
    }

    #[test]
    fn set_then_get_round_trips() {
        let mut g = CellGrid::new(4, 3);
        g.set_styled(2, 1, '█', CellColor::Up);
        assert_eq!(g.char_at(2, 1), '█');
        assert_eq!(g.color_at(2, 1), CellColor::Up);
        assert_eq!(g.char_at(0, 0), ' ');
        assert_eq!(g.color_at(0, 0), CellColor::Default);
    }

    #[test]
    fn public_cells_read_back_with_their_color() {
        let mut g = CellGrid::new(3, 2);
        g.set_styled(1, 0, '▲', CellColor::Up);
        g.set_styled(2, 1, '▼', CellColor::Down);
        assert_eq!((g.cols(), g.rows()), (3, 2));
        assert_eq!(
            g.get(1, 0),
            Some(Cell {
                ch: '▲',
                color: CellColor::Up
            })
        );
        assert_eq!(
            g.get(0, 0),
            Some(Cell {
                ch: ' ',
                color: CellColor::Default
            })
        );
        assert_eq!(g.get(3, 0), None);
        assert_eq!(g.get(0, 2), None);
        let row: Vec<char> = g.row(1).map(|c| c.ch).collect();
        assert_eq!(row, vec![' ', ' ', '▼']);
        assert_eq!(g.row(9).count(), 0);
    }

    #[test]
    fn plain_and_ansi_serialization() {
        let mut g = CellGrid::new(3, 2);
        g.set_styled(0, 0, 'a', CellColor::Up);
        g.set_styled(1, 0, 'b', CellColor::Up);
        g.set_styled(2, 0, 'c', CellColor::Down);
        g.set_styled(0, 1, 'n', CellColor::Note);
        assert_eq!(g.to_plain(), "abc\nn  ");
        assert_eq!(
            g.to_ansi(),
            "\u{1b}[32mab\u{1b}[0m\u{1b}[31mc\u{1b}[0m\n\u{1b}[33mn\u{1b}[0m  "
        );
    }

    #[test]
    fn set_out_of_bounds_is_ignored() {
        let mut g = CellGrid::new(2, 2);
        g.set_styled(99, 99, 'x', CellColor::Down);
        g.set_styled(0, 5, 'y', CellColor::Down);
        assert_eq!(g.char_at(0, 0), ' ');
    }
}
