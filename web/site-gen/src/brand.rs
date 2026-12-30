//! The logo as files for the repository: SVGs and a PNG for the brand folder and the
//! vector drawables of the Android app, and the icons of srsendd.exe. Everything comes from [`art::LOGO`],
//! the single source of the shape and the colours. `site-gen brand` writes the
//! files; a test fails when the committed ones differ from what this makes.

use crate::art::{self, LOGO};
use crate::pixels::{Canvas, Color};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Where the Android resources live, from the repository root.
const DRAWABLE: &str = "apps/android/app/src/main/res/drawable";

/// Android's colour notation: `#rrggbb` becomes `#ffrrggbb` only when needed, so
/// the file keeps the colour as the web writes it.
fn paths(scale: i32, offset: i32, mono: Option<Color>) -> String {
    let mut by_color: BTreeMap<Color, String> = BTreeMap::new();
    for (x, y, color) in LOGO {
        let color = mono.unwrap_or(color);
        let _ = write!(
            by_color.entry(color).or_default(),
            "M{} {}h{scale}v{scale}h-{scale}z",
            offset + x * scale,
            offset + y * scale
        );
    }
    by_color
        .iter()
        .map(|(color, d)| {
            format!("    <path android:fillColor=\"{color}\" android:pathData=\"{d}\" />\n")
        })
        .collect()
}

fn vector(size: i32, viewport: i32, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Written by `site-gen brand` from LOGO in web/site-gen/src/art.rs. Do not edit. -->\n<vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n    android:width=\"{size}dp\"\n    android:height=\"{size}dp\"\n    android:viewportWidth=\"{viewport}\"\n    android:viewportHeight=\"{viewport}\">\n{body}</vector>\n"
    )
}

/// One picture of an icon as blue, green, red and alpha bytes, row by row from
/// the bottom, as Windows keeps them. `side` is `cell * 5 + pad * 2`.
fn bottom_up(side: i32, cell: i32, pad: i32, background: [u8; 3]) -> Vec<u8> {
    let bgra = |[r, g, b]: [u8; 3]| [b, g, r, 255];
    let mut out = Vec::new();
    for y in (0..side).rev() {
        for x in 0..side {
            let at = ((x - pad).div_euclid(cell), (y - pad).div_euclid(cell));
            let color = LOGO.iter().find(|(lx, ly, _)| (*lx, *ly) == at);
            out.extend(bgra(color.map_or(background, |(_, _, c)| rgb(c))));
        }
    }
    out
}

/// The red, green and blue of `#rrggbb`.
fn rgb(color: Color) -> [u8; 3] {
    let part = |at: usize| {
        color
            .get(at..at + 2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .unwrap_or(0)
    };
    [part(1), part(3), part(5)]
}

/// A Windows icon: the logo on `background` in the sizes Windows asks for. The
/// small ones are plain pictures, which every program can read; 256 is a PNG.
fn ico(background: Color) -> Result<Vec<u8>, png::EncodingError> {
    let mut pictures: Vec<(i32, Vec<u8>)> = Vec::new();
    // Every cell is a whole number of pixels, so none is blurred.
    for (side, cell, pad) in [
        (16_i32, 2, 3),
        (24, 4, 2),
        (32, 4, 6),
        (48, 8, 4),
        (64, 8, 12),
    ] {
        let mut data = Vec::new();
        data.extend(40_i32.to_le_bytes());
        data.extend(side.to_le_bytes());
        // Twice the height: the picture, then its mask.
        data.extend((side * 2).to_le_bytes());
        data.extend(1_u16.to_le_bytes());
        data.extend(32_u16.to_le_bytes());
        data.extend([0; 24]);
        data.extend(bottom_up(side, cell, pad, rgb(background)));
        // The mask, one bit a pixel in rows of whole 32 bits. Nothing is cut out.
        for _ in 0..side * ((side + 31) / 32) {
            data.extend([0; 4]);
        }
        pictures.push((side, data));
    }
    pictures.push((256, art::logo().png(32, 48, Some(background))?));

    let mut out = Vec::new();
    out.extend([0, 0, 1, 0]);
    out.extend((pictures.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pictures.len() as u32;
    for (side, data) in &pictures {
        // A side of 256 is written as 0.
        let side = u8::try_from(*side).unwrap_or(0);
        out.extend([side, side, 0, 0, 1, 0, 32, 0]);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in pictures {
        out.extend(data);
    }
    Ok(out)
}

/// `(path from the repository root, contents)` of every generated file.
pub fn files() -> Result<Vec<(String, Vec<u8>)>, png::EncodingError> {
    let mut mono = Canvas::new(5, 5);
    for (x, y, _) in LOGO {
        mono.set(x, y, "currentColor");
    }
    let sprite = vector(5, 5, &paths(1, 0, None));
    // The status bar icon is a white mask. Six cells across 24 dp is a whole
    // number of pixels at every density, so no cell is blurred.
    let stat = vector(24, 6, &paths(1, 0, Some("#ffffff")));
    // The adaptive icon is 108 dp. The logo is 50 by 50 (10 units a cell) in
    // the middle, inside the 66 dp safe zone.
    let launcher = vector(108, 108, &paths(10, 29, None));
    let launcher_mono = vector(108, 108, &paths(10, 29, Some("#ffffff")));
    let texts = vec![
        (
            "assets/brand/logo.svg".into(),
            format!("{}\n", art::logo().svg_file(64)),
        ),
        (
            "assets/brand/logo-mono.svg".into(),
            format!("{}\n", mono.svg_file(64)),
        ),
        // The name in the letters of the footer, 1640 pixels wide.
        (
            "assets/brand/wordmark.svg".into(),
            format!("{}\n", art::wordmark().svg_file(40)),
        ),
        (format!("{DRAWABLE}/sprite_logo.xml"), sprite),
        (format!("{DRAWABLE}/ic_stat.xml"), stat),
        (format!("{DRAWABLE}/ic_launcher_foreground.xml"), launcher),
        (
            format!("{DRAWABLE}/ic_launcher_monochrome.xml"),
            launcher_mono,
        ),
    ];
    let mut files: Vec<(String, Vec<u8>)> = texts
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect();
    // 512 by 512 on the dark background, for places that want a square picture.
    files.push((
        "assets/brand/logo.png".into(),
        art::logo().png(64, 96, Some("#141414"))?,
    ));
    // The same at 1024 by 1024 with no background.
    files.push((
        "assets/brand/logo-transparent.png".into(),
        art::logo().png(128, 192, None)?,
    ));
    files.push((
        "assets/brand/wordmark.png".into(),
        art::wordmark().png(40, 0, None)?,
    ));
    // srsendd.exe, and the nightly build in the purple of the nightly app.
    files.push(("assets/brand/windows.ico".into(), ico("#141414")?));
    files.push(("assets/brand/windows-nightly.ico".into(), ico("#5a2a82")?));
    Ok(files)
}

/// Writes the files under `root`, the repository root.
pub fn write(root: &std::path::Path) -> std::io::Result<()> {
    for (path, text) in files().map_err(std::io::Error::other)? {
        let target = root.join(path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(target, text)?;
    }
    Ok(())
}
