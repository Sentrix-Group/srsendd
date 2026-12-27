//! The logo as files for the repository: SVGs and a PNG for the brand folder and the
//! vector drawables of the Android app. Everything comes from [`art::LOGO`],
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
