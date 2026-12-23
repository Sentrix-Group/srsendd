//! A drawing surface of terminal cells that also takes half-cell pixels, the way
//! the approved design draws: text on the cell grid, parcels and devices as
//! pixels two to a cell (an upper half block with two colours).
//!
//! The drawings are the design's: the logo, the wordmark letters, the parcel,
//! the laptop and the phone are the same pixels as in art.rs and the Android
//! sprites.

use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

pub const BG: u32 = 0x0B0B0B;
pub const TX: u32 = 0xF5F5F5;
pub const MU: u32 = 0x98A1AB;
pub const GR: u32 = 0x3FB950;
pub const OR: u32 = 0xF0A35E;
pub const RD: u32 = 0xFF7B72;
pub const DIM: u32 = 0x34343A;
pub const OUT: u32 = 0xB9B3A8;
pub const GO: u32 = 0xD4B483;
pub const GL: u32 = 0xECDCC0;
pub const GD: u32 = 0xA88A5A;
pub const GP: u32 = 0x8F7448;
pub const TR: u32 = 0xE9D8B8;
const PLAIN_DIM: u32 = 0x5A5A60;
const PLAIN_MU: u32 = 0xB8B8B8;

/// The five parcel tones: top, front, side, tape, label.
pub type Tones = [u32; 5];
pub const BR: Tones = [GL, GO, GD, 0xF6EEDF, GP];

/// The logo: x, y, colour.
pub const LOGO: [(i32, i32, u32); 9] = [
    (2, 0, GL),
    (3, 1, GO),
    (0, 2, GP),
    (1, 2, GO),
    (2, 2, GO),
    (3, 2, GL),
    (4, 2, GO),
    (3, 3, GO),
    (2, 4, GP),
];

/// How colours reach the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    True,
    Indexed,
}

#[derive(Clone, Copy, Default)]
struct Cell {
    top: Option<u32>,
    bottom: Option<u32>,
    text: Option<(char, u32, bool, Option<u32>)>,
}

/// What one frame is drawn on. `color` false is the plain screen of the design:
/// no pictures, greys and white, highlights reversed.
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub color: bool,
    pub depth: Depth,
    cells: Vec<Cell>,
}

fn rgb(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The nearest colour of the 256 colour palette, for terminals without truecolor.
pub fn indexed(c: u32) -> Color {
    let (r, g, b) = (
        ((c >> 16) & 255) as i32,
        ((c >> 8) & 255) as i32,
        (c & 255) as i32,
    );
    let level = |v: i32| -> (i32, i32) {
        // The six levels of the colour cube: 0, 95, 135, 175, 215, 255.
        let steps = [0, 95, 135, 175, 215, 255];
        let mut best = (0, i32::MAX);
        for (i, s) in steps.iter().enumerate() {
            let d = (v - s).abs();
            if d < best.1 {
                best = (i as i32, d);
            }
        }
        (best.0, steps[best.0 as usize])
    };
    let (ri, rv) = level(r);
    let (gi, gv) = level(g);
    let (bi, bv) = level(b);
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let cube_err = (r - rv).pow(2) + (g - gv).pow(2) + (b - bv).pow(2);
    // The 24 greys: 8, 18, ... 238.
    let avg = (r + g + b) / 3;
    let gi2 = ((avg - 8 + 5) / 10).clamp(0, 23);
    let gv2 = 8 + 10 * gi2;
    let grey_err = (r - gv2).pow(2) + (g - gv2).pow(2) + (b - gv2).pow(2);
    if grey_err < cube_err {
        Color::Indexed(232 + gi2 as u8)
    } else {
        Color::Indexed(cube as u8)
    }
}

impl Surface {
    pub fn new(w: i32, h: i32, color: bool, depth: Depth) -> Self {
        Self {
            w,
            h,
            color,
            depth,
            cells: vec![Cell::default(); (w * h).max(0) as usize],
        }
    }

    fn at(&mut self, x: i32, y: i32) -> Option<&mut Cell> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h)
            .then(|| &mut self.cells[(y * self.w + x) as usize])
    }

    /// The colour as it is shown: with colour off, everything is grey or white.
    fn col(&self, c: u32) -> u32 {
        if self.color {
            c
        } else if c == DIM {
            PLAIN_DIM
        } else if c == MU {
            PLAIN_MU
        } else {
            TX
        }
    }

    /// Text, one cell a character, cut at the right edge. Characters that
    /// would act on the terminal are replaced.
    pub fn put(&mut self, x: i32, y: i32, s: &str, c: u32, bold: bool, bg: Option<u32>) {
        let (c, bg) = if let (false, Some(_)) = (self.color, bg) {
            (BG, Some(TX))
        } else {
            (self.col(c), bg)
        };
        let mut at = x;
        for ch in s.chars() {
            let ch = if ch.is_control() { '\u{FFFD}' } else { ch };
            // Wide characters take two cells, combining marks none.
            let width = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if width == 0 {
                continue;
            }
            // A wide character that would stick out of the right edge is not drawn.
            let ch = if width == 2 && at + 1 >= self.w {
                ' '
            } else {
                ch
            };
            if let Some(cell) = self.at(at, y) {
                cell.text = Some((ch, c, bold, bg));
            }
            if width == 2
                && ch != ' '
                && let Some(cell) = self.at(at + 1, y)
            {
                cell.text = Some(('\0', c, bold, bg));
            }
            at += width as i32;
        }
    }

    pub fn right(&mut self, x: i32, y: i32, s: &str, c: u32, bold: bool) {
        let width: usize = s
            .chars()
            .map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0))
            .sum();
        self.put(x - width as i32, y, s, c, bold, None);
    }

    pub fn px(&mut self, x: i32, y: i32, c: u32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h * 2 {
            return;
        }
        if let Some(cell) = self.at(x, y / 2) {
            if y % 2 == 0 {
                cell.top = Some(c);
            } else {
                cell.bottom = Some(c);
            }
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for j in 0..h {
            for i in 0..w {
                self.px(x + i, y + j, c);
            }
        }
    }

    /// A thin line across the middle of a row.
    pub fn rule(&mut self, x: i32, y: i32, n: i32) {
        let c = self.col(DIM);
        for i in 0..n {
            if let Some(cell) = self.at(x + i, y) {
                cell.text = Some(('─', c, false, None));
            }
        }
    }

    /// A sprite from the design, only with colour.
    pub fn spr(&mut self, sprite: &[(i32, i32, i32, u32)], x: i32, y: i32) {
        if self.color {
            for &(a, b, w, c) in sprite {
                self.rect(x + a, y + b, w, 1, c);
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // the design's parcel has this many knobs
    pub fn parcel(
        &mut self,
        x: i32,
        b: i32,
        w: i32,
        h: i32,
        d: i32,
        t: Tones,
        tape: bool,
        label: bool,
    ) {
        let e = b - h - 1;
        let r = x + w + 1;
        let m = x + (w >> 1);
        self.rect(x + d + 1, e - d - 1, w, 1, OUT);
        for k in 1..=d {
            self.px(x + k, e - k, OUT);
            self.rect(x + k + 1, e - k, w, 1, t[0]);
            if tape {
                self.rect(m + k, e - k, 2, 1, t[3]);
            }
            self.px(r + k, e - k, OUT);
        }
        for k in 1..d {
            for q in (e - k + 1)..(b - k) {
                self.px(r + k, q, t[2]);
            }
        }
        for k in 1..=d {
            self.px(r + k, b - k, OUT);
        }
        for q in (e - d)..(b - d) {
            self.px(r + d, q, OUT);
        }
        self.rect(x, e, w + 2, h + 2, OUT);
        self.rect(x + 1, e + 1, w, h, t[1]);
        if tape {
            self.rect(m, e + 1, 2, h, t[3]);
        }
        if label {
            self.rect(x + 2, e + 3, 3, 1, t[4]);
            self.rect(x + 2, e + 5, 4, 1, t[4]);
        }
    }

    /// The parcel in flight, with its speed lines.
    pub fn flying(&mut self, x: f64, y: i32, min: i32) {
        if !self.color {
            return;
        }
        let x = x.round() as i32;
        for (a, b, w, c) in [
            (0, 5, 4, TR),
            (5, 3, 3, TR),
            (8, 3, 1, GO),
            (10, 3, 3, GO),
            (5, 5, 3, TR),
            (8, 5, 1, GO),
            (10, 5, 3, GO),
        ] {
            for i in 0..w {
                if x + a + i >= min {
                    self.px(x + a + i, y + b, c);
                }
            }
        }
        if x + 14 >= min {
            self.parcel(x + 14, y + 6, 5, 3, 1, BR, false, false);
        }
    }

    pub fn bmp(&mut self, rows: &[&str], x: i32, y: i32, c: u32) {
        for (j, q) in rows.iter().enumerate() {
            for (i, v) in q.chars().enumerate() {
                if v == '#' {
                    self.px(x + i as i32, y + j as i32, c);
                }
            }
        }
    }

    /// "srsendd" in the pixel letters of the design.
    pub fn word(&mut self, x: i32, y: i32) {
        const S: [&str; 7] = [
            ".....", ".....", ".####", "#....", ".###.", "....#", "####.",
        ];
        const R: [&str; 7] = [
            ".....", ".....", "#.##.", "##..#", "#....", "#....", "#....",
        ];
        const E: [&str; 7] = [
            ".....", ".....", ".###.", "#...#", "#####", "#....", ".###.",
        ];
        const N: [&str; 7] = [
            ".....", ".....", "#.##.", "##..#", "#...#", "#...#", "#...#",
        ];
        const D: [&str; 7] = [
            "....#", "....#", ".##.#", "#..##", "#...#", "#...#", ".####",
        ];
        for (i, c) in "srsendd".chars().enumerate() {
            let g = match c {
                's' => &S,
                'r' => &R,
                'e' => &E,
                'n' => &N,
                _ => &D,
            };
            self.bmp(g, x + i as i32 * 6, y, GO);
        }
    }

    pub fn relay(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x, y, w, h, OUT);
        self.rect(x + 1, y + 1, w - 2, h - 2, 0x2B2B2E);
        let m = x + (w >> 1) - 3;
        self.bmp(
            &[
                "..###..", ".#...#.", ".#...#.", "#######", "###.###", "###.###", "#######",
            ],
            m,
            y + 3,
            GO,
        );
        self.rect(x + 2, y + h - 5, 3, 2, GR);
        self.rect(x + 6, y + h - 5, w - 8, 2, 0x4A4A4F);
    }

    pub fn laptop(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x + 4, y, w, h, OUT);
        self.rect(x + 5, y + 1, w - 2, h - 2, 0x2B2B2E);
        self.rect(x + 6, y + 2, w - 4, h - 4, BG);
        self.rect(x, y + h, w + 8, 5, OUT);
        self.rect(x + 1, y + h + 1, w + 6, 3, 0x2B2B2E);
        self.rect(x + (w >> 1), y + h + 1, 8, 1, GD);
        let (lx, ly) = (
            x + if w < 15 { 7 } else { 8 },
            y + if w < 15 { 2 } else { 4 },
        );
        for (a, b, l) in [(0, 0, 1), (0, 1, 2), (0, 2, 1)] {
            self.rect(lx + a, ly + b, l, 1, GO);
        }
    }

    pub fn phone(&mut self, x: i32, y: i32, w: i32, h: i32, done: bool) {
        self.rect(x + 1, y, w - 2, h, OUT);
        self.rect(x, y + 1, w, h - 2, OUT);
        self.rect(x + 1, y + 1, w - 2, h - 2, 0x2B2B2E);
        self.rect(x + 2, y + 3, w - 4, h - 6, BG);
        self.rect(x + (w >> 1) - 2, y + 1, 4, 1, GD);
        self.rect(
            x + (w >> 1) - 2,
            y + h - 6,
            4,
            2,
            if done { GR } else { DIM },
        );
    }

    /// Paints a whole area in the background colour, so that what is round the
    /// drawing is not the terminal's own colour. Nothing without colour.
    pub fn ground(&self, buf: &mut Buffer, area: Rect) {
        if !self.color {
            return;
        }
        let back = match self.depth {
            Depth::True => rgb(BG),
            Depth::Indexed => indexed(BG),
        };
        for y in area.y..area.y.saturating_add(area.height) {
            for x in area.x..area.x.saturating_add(area.width) {
                buf[(x, y)]
                    .set_char(' ')
                    .set_style(Style::default().bg(back));
            }
        }
    }

    /// Writes the surface into the frame buffer, cell by cell.
    pub fn flush(&self, buf: &mut Buffer, area: Rect) {
        if !self.color {
            return self.flush_plain(buf, area);
        }
        let colour = |c: u32| match self.depth {
            Depth::True => rgb(c),
            Depth::Indexed => indexed(c),
        };
        for y in 0..self.h.min(area.height as i32) {
            for x in 0..self.w.min(area.width as i32) {
                let cell = self.cells[(y * self.w + x) as usize];
                let out = &mut buf[(area.x + x as u16, area.y + y as u16)];
                let ground = |c: Option<u32>| colour(c.unwrap_or(BG));
                if let Some((ch, fg, bold, bg)) = cell.text {
                    // Text over a picture keeps the upper colour behind it.
                    let back = bg.or(cell.top).or(cell.bottom);
                    let mut style = Style::default()
                        .fg(colour(fg))
                        .bg(back.map_or(colour(BG), colour));
                    if bold {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if ch == '\0' {
                        out.set_diff_option(CellDiffOption::Skip);
                    } else {
                        out.set_char(ch).set_style(style);
                    }
                } else if cell.top.is_some() || cell.bottom.is_some() {
                    out.set_char('▀').set_style(
                        Style::default()
                            .fg(ground(cell.top))
                            .bg(ground(cell.bottom)),
                    );
                } else {
                    out.set_char(' ').set_style(Style::default().bg(colour(BG)));
                }
            }
        }
    }

    /// Without colour: no colour codes at all. Highlights are reversed, dim text
    /// is dim, and a picture (only the QR code is drawn without colour) becomes
    /// block glyphs with light as the terminal's own text colour.
    fn flush_plain(&self, buf: &mut Buffer, area: Rect) {
        let light = |c: Option<u32>| {
            c.is_some_and(|c| ((c >> 16) & 255) + ((c >> 8) & 255) + (c & 255) > 3 * 128)
        };
        for y in 0..self.h.min(area.height as i32) {
            for x in 0..self.w.min(area.width as i32) {
                let cell = self.cells[(y * self.w + x) as usize];
                let out = &mut buf[(area.x + x as u16, area.y + y as u16)];
                out.reset();
                if let Some((ch, fg, bold, bg)) = cell.text {
                    let mut style = Style::default();
                    if bold {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if bg.is_some() {
                        style = style.add_modifier(Modifier::REVERSED);
                    }
                    if fg == PLAIN_DIM || fg == PLAIN_MU {
                        style = style.add_modifier(Modifier::DIM);
                    }
                    if ch == '\0' {
                        out.set_diff_option(CellDiffOption::Skip);
                    } else {
                        out.set_char(ch).set_style(style);
                    }
                } else if cell.top.is_some() || cell.bottom.is_some() {
                    out.set_char(match (light(cell.top), light(cell.bottom)) {
                        (true, true) => '█',
                        (true, false) => '▀',
                        (false, true) => '▄',
                        (false, false) => ' ',
                    });
                }
            }
        }
    }
}
