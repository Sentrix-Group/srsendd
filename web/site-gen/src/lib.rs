//! Generates the srsendd website from `web/content` into a directory.

pub mod app;
pub mod art;
pub mod brand;
pub mod content;
pub mod pixels;
pub mod render;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use content::{App, Content, Licenses, Privacy};
use render::Lang;

/// The `web/` directory of this repository.
pub fn web_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Files copied unchanged: source below `web/`, destination below the output.
pub const ASSETS: &[(&str, &str)] = &[
    ("vendor/sentrix-ui/tokens.css", "assets/tokens.css"),
    ("static/site.css", "assets/site.css"),
    ("static/footer.css", "assets/footer.css"),
    ("static/brand/sentrix-group.svg", "assets/sentrix-group.svg"),
    (
        "static/brand/sentrix-group-dark.svg",
        "assets/sentrix-group-dark.svg",
    ),
    ("static/og.png", "assets/og.png"),
    ("static/screens/home.png", "assets/screens/home.png"),
    ("static/screens/incoming.png", "assets/screens/incoming.png"),
    (
        "static/screens/receiving.png",
        "assets/screens/receiving.png",
    ),
    ("static/screens/done.png", "assets/screens/done.png"),
    ("static/theme-init.js", "assets/theme-init.js"),
    ("static/lang-init.js", "assets/lang-init.js"),
    ("static/boot.js", "assets/boot.js"),
    ("static/licenses.js", "assets/licenses.js"),
    ("static/app.css", "assets/app.css"),
    ("static/app.js", "assets/app.js"),
    ("static/ui.js", "assets/ui.js"),
    ("static/send.js", "assets/send.js"),
    ("static/worker.js", "assets/worker.js"),
    ("static/zip.js", "assets/zip.js"),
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

/// Loads the copy of the web app in one language.
pub fn load_app(lang: Lang) -> Result<App, Box<dyn Error>> {
    let path = web_dir()
        .join("content")
        .join(format!("app.{}.toml", lang.code()));
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

/// Loads the privacy text of one language.
pub fn load_privacy(lang: Lang) -> Result<Privacy, Box<dyn Error>> {
    let path = web_dir()
        .join("content")
        .join(format!("privacy.{}.toml", lang.code()));
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

/// Loads the words around the licence list of one language.
pub fn load_licenses(lang: Lang) -> Result<Licenses, Box<dyn Error>> {
    let path = web_dir()
        .join("content")
        .join(format!("licenses.{}.toml", lang.code()));
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

/// The packages of the website and web app, and every licence text once, by
/// its file name. Written by `apps/android/scripts/licenses.py regenerate`.
/// The texts stay in the language they were written in.
pub struct LicenceList {
    /// The packages, in the order of the index.
    pub packages: Vec<content::Package>,
    /// The texts by file name.
    pub texts: std::collections::BTreeMap<String, String>,
}

/// Loads the licence index and its texts.
pub fn licence_list() -> Result<LicenceList, Box<dyn Error>> {
    let dir = web_dir().join("content/licenses");
    let index: content::LicenceIndex =
        serde_json::from_str(&fs::read_to_string(dir.join("index.json"))?)?;
    let mut texts = std::collections::BTreeMap::new();
    for package in &index.packages {
        if !package.text.is_empty() && !texts.contains_key(&package.text) {
            let text = fs::read_to_string(dir.join("texts").join(&package.text))?;
            texts.insert(package.text.clone(), text);
        }
    }
    Ok(LicenceList {
        packages: index.packages,
        texts,
    })
}

/// Writes the pages, pictures and static files into `out`.
pub fn generate(out: &Path) -> Result<(), Box<dyn Error>> {
    for lang in Lang::ALL {
        let dir = out.join(lang.dir());
        fs::create_dir_all(&dir)?;
        let content = load(lang)?;
        fs::write(dir.join("index.html"), render::page(lang, &content))?;
        let copy = load_app(lang)?;
        for route in app::ROUTES {
            fs::create_dir_all(dir.join(route))?;
            fs::write(
                dir.join(route).join("index.html"),
                app::page(lang, &copy, &content.footer, route),
            )?;
        }
        fs::create_dir_all(dir.join("privacy"))?;
        let privacy = render::privacy(lang, &content, &load_privacy(lang)?);
        fs::write(dir.join("privacy/index.html"), privacy)?;
        fs::create_dir_all(dir.join("licenses"))?;
        let licences = render::licenses(lang, &content, &load_licenses(lang)?, &licence_list()?);
        fs::write(dir.join("licenses/index.html"), licences)?;
    }
    fs::create_dir_all(out.join("assets/fonts"))?;
    fs::create_dir_all(out.join("assets/screens"))?;
    for (name, bytes) in art::files()? {
        fs::write(out.join("assets").join(name), bytes)?;
    }
    for (from, to) in ASSETS {
        fs::copy(web_dir().join(from), out.join(to))?;
    }
    // Browsers ask for /favicon.ico whatever the pages say.
    fs::copy(out.join("assets/favicon.ico"), out.join("favicon.ico"))?;
    fs::write(out.join("robots.txt"), robots())?;
    fs::write(out.join("sitemap.xml"), sitemap())?;
    Ok(())
}

/// What crawlers may do, and where the sitemap is.
pub fn robots() -> String {
    format!(
        "User-agent: *\nAllow: /\n\nSitemap: {}sitemap.xml\n",
        render::SITE
    )
}

/// Every page in every language, each with its alternates.
pub fn sitemap() -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n",
    );
    for sub in ["", "app/", "privacy/", "licenses/"] {
        for lang in Lang::ALL {
            xml.push_str(&format!(
                "<url>\n<loc>{}{}{sub}</loc>\n",
                render::SITE,
                lang.dir()
            ));
            for other in Lang::ALL {
                xml.push_str(&format!(
                    "<xhtml:link rel=\"alternate\" hreflang=\"{}\" href=\"{}{}{sub}\"/>\n",
                    other.code(),
                    render::SITE,
                    other.dir()
                ));
            }
            xml.push_str(&format!(
                "<xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"{}{sub}\"/>\n</url>\n",
                render::SITE
            ));
        }
    }
    xml.push_str("</urlset>\n");
    xml
}
