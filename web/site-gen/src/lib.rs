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
    ("static/site.css", "assets/site.css"),
    ("static/brand/sentrix-group.svg", "assets/sentrix-group.svg"),
    (
        "static/brand/sentrix-group-dark.svg",
        "assets/sentrix-group-dark.svg",
    ),
    ("static/og.png", "assets/og.png"),
    // The recording is the one of the README: one file, no second copy.
    ("../assets/readme/demo.gif", "assets/demo.gif"),
    ("static/theme-init.js", "assets/theme-init.js"),
    ("static/lang-init.js", "assets/lang-init.js"),
    ("static/boot.js", "assets/boot.js"),
    ("static/site.js", "assets/site.js"),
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
        for guide in &content.guides.pages {
            let to = dir.join("guide").join(&guide.slug);
            fs::create_dir_all(&to)?;
            fs::write(to.join("index.html"), render::guide(lang, &content, guide))?;
        }
        fs::create_dir_all(dir.join("privacy"))?;
        let privacy = render::privacy(lang, &content, &load_privacy(lang)?);
        fs::write(dir.join("privacy/index.html"), privacy)?;
        fs::create_dir_all(dir.join("licenses"))?;
        let licences = render::licenses(lang, &content, &load_licenses(lang)?, &licence_list()?);
        fs::write(dir.join("licenses/index.html"), licences)?;
    }
    fs::create_dir_all(out.join("assets/fonts"))?;
    for name in pictures()? {
        let to = out.join("assets/web").join(&name);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::copy(web_dir().join("../assets/web").join(&name), to)?;
    }
    fs::write(out.join("assets/qr-apk.svg"), qr(&render::apk_url())?)?;
    for (name, bytes) in art::files()? {
        fs::write(out.join("assets").join(name), bytes)?;
    }
    for (from, to) in ASSETS {
        fs::copy(web_dir().join(from), out.join(to))?;
    }
    // Browsers ask for /favicon.ico whatever the pages say.
    fs::copy(out.join("assets/favicon.ico"), out.join("favicon.ico"))?;
    fs::write(out.join("robots.txt"), robots())?;
    fs::write(out.join("sitemap.xml"), sitemap()?)?;
    // Android asks for this file before it lets the app open a link by itself.
    fs::create_dir_all(out.join(".well-known"))?;
    fs::write(out.join(".well-known/assetlinks.json"), asset_links())?;
    Ok(())
}

/// The Android apps that may open `https://srsendd.com/r/` links, each with
/// the SHA-256 of the certificate its published APK is signed with. The
/// numbers are public: they are read from the APKs of the release and of the
/// nightly build, and they are what Android compares an installed app with.
pub const ANDROID_APPS: [(&str, &str); 2] = [
    (
        "id.sentrixgroup.srsendd",
        "23:0F:7D:3C:FE:82:56:CF:01:2B:EC:85:18:15:E9:11:A9:0B:32:84:98:84:61:FF:C7:02:63:B5:08:1B:64:C4",
    ),
    (
        "id.sentrixgroup.srsendd.nightly",
        "09:A8:04:2F:25:3D:75:A0:4F:78:A9:81:FC:78:99:E5:2B:A0:D2:74:6B:94:96:E9:67:D8:7D:51:96:DC:AB:FE",
    ),
];

/// `/.well-known/assetlinks.json`: the statement that the apps of
/// [`ANDROID_APPS`] belong to this site.
pub fn asset_links() -> String {
    let list: Vec<serde_json::Value> = ANDROID_APPS
        .iter()
        .map(|(package, fingerprint)| {
            serde_json::json!({
                "relation": ["delegate_permission/common.handle_all_urls"],
                "target": {
                    "namespace": "android_app",
                    "package_name": package,
                    "sha256_cert_fingerprints": [fingerprint],
                },
            })
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".to_string());
    text.push('\n');
    text
}

/// Every file below `assets/web`, as a path from there, in a fixed order.
/// The icons, pictures and screenshots of the site are files; the generator
/// copies them and draws none.
pub fn pictures() -> Result<Vec<String>, Box<dyn Error>> {
    let root = web_dir().join("../assets/web");
    let mut names = Vec::new();
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let name = format!("{folder}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                folders.push(format!("{name}/"));
            } else {
                names.push(name);
            }
        }
    }
    names.sort();
    Ok(names)
}

/// A QR code of an address as an SVG file: dark squares on white, with the
/// quiet border a camera needs. Made here, so that it always leads to the file
/// of this version.
pub fn qr(address: &str) -> Result<String, Box<dyn Error>> {
    use qrcode::{Color, QrCode};
    let code =
        QrCode::new(address.as_bytes()).map_err(|e| format!("no QR code for {address}: {e}"))?;
    let side = code.width();
    let border = 4;
    let full = side + 2 * border;
    let colors = code.to_colors();
    let mut squares = String::new();
    for y in 0..side {
        // One rectangle for each run of dark squares in a row.
        let mut x = 0;
        while x < side {
            if colors[y * side + x] != Color::Dark {
                x += 1;
                continue;
            }
            let start = x;
            while x < side && colors[y * side + x] == Color::Dark {
                x += 1;
            }
            squares.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"1\"/>",
                start + border,
                y + border,
                x - start
            ));
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {full} {full}\" shape-rendering=\"crispEdges\"><rect width=\"{full}\" height=\"{full}\" fill=\"#fff\"/><g fill=\"#0b0b0b\">{squares}</g></svg>\n"
    ))
}

/// What crawlers may do, and where the sitemap is.
pub fn robots() -> String {
    format!(
        "User-agent: *\nAllow: /\n\nSitemap: {}sitemap.xml\n",
        render::SITE
    )
}

/// Every page in every language, each with its alternates.
pub fn sitemap() -> Result<String, Box<dyn Error>> {
    let mut subs: Vec<String> = ["", "app/", "privacy/", "licenses/"]
        .map(String::from)
        .to_vec();
    for guide in load(Lang::En)?.guides.pages {
        subs.push(format!("guide/{}/", guide.slug));
    }
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n",
    );
    for sub in subs {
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
    Ok(xml)
}
