//! Checks on the generated site.

use std::collections::BTreeSet;
use std::fs;

use site_gen::render::{Lang, page, privacy};
use site_gen::{ASSETS, art, generate, load, load_privacy, web_dir};

fn keys(value: &toml::Value, prefix: &str, out: &mut BTreeSet<String>) {
    match value {
        toml::Value::Table(t) => t
            .iter()
            .for_each(|(k, v)| keys(v, &format!("{prefix}.{k}"), out)),
        toml::Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, v)| keys(v, &format!("{prefix}.{i}"), out)),
        _ => {
            out.insert(prefix.to_string());
        }
    }
}

fn content_keys(lang: Lang) -> BTreeSet<String> {
    let text = fs::read_to_string(web_dir().join(format!("content/{}.toml", lang.code()))).unwrap();
    let mut out = BTreeSet::new();
    keys(&toml::Value::Table(text.parse().unwrap()), "", &mut out);
    out
}

/// Every text file that ends up on the site, except the font licenses, which
/// must be shipped as written.
fn output() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = Lang::ALL
        .iter()
        .map(|&l| (format!("{}index.html", l.dir()), page(l, &load(l).unwrap())))
        .collect();
    for l in Lang::ALL {
        let html = privacy(l, &load(l).unwrap(), &load_privacy(l).unwrap());
        files.push((format!("{}privacy/index.html", l.dir()), html));
    }
    for (from, to) in ASSETS {
        if !to.ends_with(".woff2") && !to.ends_with(".txt") {
            files.push((
                to.to_string(),
                fs::read_to_string(web_dir().join(from)).unwrap(),
            ));
        }
    }
    for (name, bytes) in art::files().unwrap() {
        if name.ends_with(".svg") {
            files.push((name.to_string(), String::from_utf8(bytes).unwrap()));
        }
    }
    files
}

#[test]
fn both_languages_have_the_same_keys() {
    assert_eq!(content_keys(Lang::En), content_keys(Lang::Id));
}

#[test]
fn internal_anchors_exist() {
    for lang in Lang::ALL {
        let html = page(lang, &load(lang).unwrap());
        let targets: Vec<&str> = html
            .split("href=\"#")
            .skip(1)
            .map(|s| s.split('"').next().unwrap())
            .collect();
        assert!(!targets.is_empty());
        for id in targets {
            assert!(
                html.contains(&format!("id=\"{id}\"")),
                "{}: missing #{id}",
                lang.code()
            );
        }
    }
}

#[test]
fn the_word_phase_is_absent() {
    for (name, text) in output() {
        assert!(!text.to_lowercase().contains("phase"), "{name}");
    }
}

#[test]
fn only_allowed_external_urls() {
    for (name, text) in output() {
        for (at, _) in text.match_indices("//") {
            let before = &text[..at];
            if !(before.ends_with("http:") || before.ends_with("https:")) {
                continue;
            }
            let url = &text[at + 2..];
            // The XML namespace of a standalone SVG file is a name, not a request.
            if url.starts_with("www.w3.org/2000/svg\"") {
                continue;
            }
            let allowed = ["github.com/Sentrix-Group/srsendd", "sentrixgroup.id"]
                .iter()
                .any(|ok| {
                    url.strip_prefix(ok).is_some_and(|rest| {
                        rest.starts_with(['/', '"', '\'', ' ', ')', '<']) || rest.is_empty()
                    })
                });
            assert!(
                allowed,
                "{name}: {}",
                url.chars().take(60).collect::<String>()
            );
        }
    }
}

#[test]
fn pages_declare_language_and_have_no_inline_script_or_style() {
    for lang in Lang::ALL {
        let html = page(lang, &load(lang).unwrap());
        assert!(html.contains(&format!("<html lang=\"{}\">", lang.code())));
        assert!(
            !html.contains("style=\""),
            "inline style is blocked by the CSP"
        );
        assert!(
            !html.contains("<script>"),
            "inline script is blocked by the CSP"
        );
    }
}

#[test]
fn two_builds_are_byte_identical() {
    let base = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (one, two) = (base.join("build-1"), base.join("build-2"));
    for dir in [&one, &two] {
        let _ = fs::remove_dir_all(dir);
        generate(dir).unwrap();
    }
    let names = art::files()
        .unwrap()
        .into_iter()
        .map(|(name, _)| format!("assets/{name}"))
        .chain(
            [
                "index.html",
                "id/index.html",
                "privacy/index.html",
                "id/privacy/index.html",
            ]
            .map(String::from),
        );
    for name in names {
        assert_eq!(
            fs::read(one.join(&name)).unwrap(),
            fs::read(two.join(&name)).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn privacy_pages_name_the_controller_and_match_in_shape() {
    let shape = |l: Lang| -> Vec<(usize, usize)> {
        let p = load_privacy(l).unwrap();
        assert_eq!(p.contact, "hello@sentrixgroup.id");
        assert!(p.intro.contains("PT Sentrix Teknologi Digital"));
        let page = privacy(l, &load(l).unwrap(), &p);
        assert!(!page.contains("TODO"), "unfinished text");
        p.sections
            .iter()
            .map(|s| (s.text.len(), s.items.len()))
            .collect()
    };
    assert_eq!(shape(Lang::En), shape(Lang::Id));
}
