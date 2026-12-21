//! Generates the srsendd website from `web/content` into a directory.

pub mod art;
pub mod content;
pub mod pixels;
pub mod render;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use content::{Content, Privacy};
use render::Lang;

/// The `web/` directory of this repository.
pub fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Files copied unchanged: source below `web/`, destination below the output.
pub const ASSETS: &[(&str, &str)] = &[
    ("vendor/sentrix-ui/tokens.css", "assets/tokens.css"),
    ("static/site.css", "assets/site.css"),
    ("static/brand/sentrix-group.svg", "assets/sentrix-group.svg"),
    (
        "static/brand/sentrix-group-dark.svg",
        "assets/sentrix-group-dark.svg",
    ),
    ("static/theme-init.js", "assets/theme-init.js"),
    ("static/boot.js", "assets/boot.js"),
    (
        "static/fonts/inter-latin.woff2",
        "assets/fonts/inter-latin.woff2",
    ),
    ("static/fonts/inter-OFL.txt", "assets/fonts/inter-OFL.txt"),
    (
        "static/fonts/inter-tight-latin.woff2",
        "assets/fonts/inter-tight-latin.woff2",
    ),
    (
        "static/fonts/inter-tight-OFL.txt",
        "assets/fonts/inter-tight-OFL.txt",
    ),
    (
        "static/fonts/jetbrains-mono-latin.woff2",
        "assets/fonts/jetbrains-mono-latin.woff2",
    ),
    (
        "static/fonts/jetbrains-mono-OFL.txt",
        "assets/fonts/jetbrains-mono-OFL.txt",
    ),
];

/// Loads the copy of one language.
pub fn load(lang: Lang) -> Result<Content, Box<dyn Error>> {
    let path = web_dir()
        .join("content")
        .join(format!("{}.toml", lang.code()));
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

/// Loads the privacy text of one language.
pub fn load_privacy(lang: Lang) -> Result<Privacy, Box<dyn Error>> {
    let path = web_dir()
        .join("content")
        .join(format!("privacy.{}.toml", lang.code()));
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

/// Writes the pages, pictures and static files into `out`.
pub fn generate(out: &Path) -> Result<(), Box<dyn Error>> {
    for lang in Lang::ALL {
        let dir = out.join(lang.dir());
        fs::create_dir_all(&dir)?;
        let content = load(lang)?;
        fs::write(dir.join("index.html"), render::page(lang, &content))?;
        fs::create_dir_all(dir.join("privacy"))?;
        let privacy = render::privacy(lang, &content, &load_privacy(lang)?);
        fs::write(dir.join("privacy/index.html"), privacy)?;
    }
    fs::create_dir_all(out.join("assets/fonts"))?;
    for (name, bytes) in art::files()? {
        fs::write(out.join("assets").join(name), bytes)?;
    }
    for (from, to) in ASSETS {
        fs::copy(web_dir().join(from), out.join(to))?;
    }
    Ok(())
}
