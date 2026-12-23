//! A grid of coloured cells, written out as a small SVG or PNG.
//!
//! Every graphic on the site is drawn here from code. Anything that looks
//! random comes from [`hash`], so the same seed gives the same picture.

use std::collections::BTreeMap;
use std::fmt::Write;

/// A deterministic value for one cell.
pub fn hash(col: u32, row: u32, seed: u32) -> u32 {
    let mut h = col.wrapping_mul(0x9e37_79b1)
        ^ row.wrapping_mul(0x85eb_ca77)
        ^ seed.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// A `#rrggbb` colour.
pub type Color = &'static str;

/// A rectangle of cells. Empty cells are transparent.
pub struct Canvas {
    width: i32,
    height: i32,
    cells: Vec<Option<Color>>,
}

impl Canvas {
    /// An empty canvas.
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            cells: vec![None; (width * height) as usize],
        }
    }

    /// Paints one cell. Cells outside the canvas are dropped.
    pub fn set(&mut self, x: i32, y: i32, color: Color) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            self.cells[(y * self.width + x) as usize] = Some(color);
        }
    }

    /// Paints the cells `from..=to` of one row.
    pub fn row(&mut self, y: i32, from: i32, to: i32, color: Color) {
        for x in from..=to {
            self.set(x, y, color);
        }
    }

    /// The colour of a cell, or `None` where nothing is drawn.
    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        self.cells[(y * self.width + x) as usize]
    }

    /// One `<path>` per colour. Each horizontal run of a colour is one
    /// rectangle of the path, which is much smaller than one `<rect>` each.
    fn paths(&self) -> String {
        let mut by_color: BTreeMap<Color, String> = BTreeMap::new();
        for y in 0..self.height {
            let mut x = 0;
            while x < self.width {
                let Some(color) = self.get(x, y) else {
                    x += 1;
                    continue;
                };
                let start = x;
                while x < self.width && self.get(x, y) == Some(color) {
                    x += 1;
                }
                let run = x - start;
                let _ = write!(
                    by_color.entry(color).or_default(),
                    "M{start} {y}h{run}v1h-{run}z"
                );
            }
        }
        by_color
            .iter()
            .map(|(color, d)| format!(r#"<path fill="{color}" d="{d}"/>"#))
            .collect()
    }

    /// A standalone SVG file with `scale` pixels per cell.
    pub fn svg_file(&self, scale: i32) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{}" height="{}" shape-rendering="crispEdges">{}</svg>"#,
            self.width * scale,
            self.height * scale,
            self.paths(),
            w = self.width,
            h = self.height,
        )
    }

    /// An SVG element for use inside a page. `attrs` carries the class and the
    /// accessibility attributes.
    pub fn svg_inline(&self, attrs: &str) -> String {
        format!(
            r#"<svg {attrs} viewBox="0 0 {} {}" shape-rendering="crispEdges">{}</svg>"#,
            self.width,
            self.height,
            self.paths(),
        )
    }

    /// An RGBA PNG: every cell is a square of `scale` pixels, `margin` pixels
    /// from each edge. No smoothing.
    pub fn png(
        &self,
        scale: u32,
        margin: u32,
        background: Option<Color>,
    ) -> Result<Vec<u8>, png::EncodingError> {
        let width = self.width as u32 * scale + 2 * margin;
        let height = self.height as u32 * scale + 2 * margin;
        let mut raw = Vec::new();
        for py in 0..height {
            for px in 0..width {
                let cell = (px >= margin && py >= margin)
                    .then(|| ((px - margin) / scale, (py - margin) / scale))
                    .filter(|&(x, y)| x < self.width as u32 && y < self.height as u32)
                    .and_then(|(x, y)| self.get(x as i32, y as i32));
                match cell.or(background) {
                    Some(color) => {
                        let v = u32::from_str_radix(&color[1..], 16).unwrap_or(0);
                        raw.extend([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
                    }
                    None => raw.extend([0; 4]),
                }
            }
        }
        encode_png(width, height, &raw)
    }
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgba)?;
    Ok(out)
}
