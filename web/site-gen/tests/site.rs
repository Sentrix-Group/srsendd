//! Checks on the generated site.

use std::collections::BTreeSet;
use std::fs;

use site_gen::render::{EMAIL, Lang, SCREENS, licenses, page, privacy};
use site_gen::{
    ASSETS, app, art, generate, licence_list, load, load_app, load_licenses, load_privacy, web_dir,
};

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

fn app_keys(lang: Lang) -> BTreeSet<String> {
    let text =
        fs::read_to_string(web_dir().join(format!("content/app.{}.toml", lang.code()))).unwrap();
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
        let c = load(l).unwrap();
        for g in &c.guides.pages {
            let name = format!("{}guide/{}/index.html", l.dir(), g.slug);
            files.push((name, site_gen::render::guide(l, &c, g)));
        }
    }
    for l in Lang::ALL {
        for route in app::ROUTES {
            let html = app::page(l, &load_app(l).unwrap(), &load(l).unwrap().footer, route);
            files.push((format!("{}{route}/index.html", l.dir()), html));
        }
    }
    for (from, to) in ASSETS {
        if !to.ends_with(".woff2")
            && !to.ends_with(".txt")
            && !to.ends_with(".png")
            && !to.ends_with(".gif")
        {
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
    // The pictures of the site that are text.
    for name in site_gen::pictures().unwrap() {
        if name.ends_with(".svg") {
            let text = fs::read_to_string(web_dir().join("../assets/web").join(&name)).unwrap();
            files.push((format!("assets/web/{name}"), text));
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
            if url.starts_with("www.w3.org/2000/svg\"") || url.starts_with("www.w3.org/2005/Atom\"")
            {
                continue;
            }
            let allowed = [
                "github.com/Sentrix-Group/srsendd",
                "sentrixgroup.id",
                // The footer credits the two projects srsendd is built with.
                "github.com/n0-computer/iroh",
                "reliakit.satyakwok.dev",
                "iroh.computer",
                // The maintainer, named in the about text.
                "satyakwok.dev",
                // Where the share buttons lead, and nowhere else.
                "wa.me/?text=",
                "www.instagram.com",
                "www.tiktok.com",
                "x.com/intent/post",
                // The contact form of the home page posts here.
                "contact.srsendd.com",
                "srsendd.com",
                // The vocabulary of the data about the app: a name, not a request.
                "schema.org",
                // In that data only: where the program is published.
                "crates.io/crates/srsendd",
                // Named in the app pages' connect-src: the relays.
                "relay-jkt.sentrixgroup.id",
                "relay.sentrixgroup.id",
            ]
            .iter()
            .any(|ok| {
                url.strip_prefix(ok).is_some_and(|rest| {
                    rest.starts_with(['/', '"', '\'', ' ', ')', '<', '?', ';'])
                        || rest.is_empty()
                        || ok.ends_with('=')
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
fn the_footer_credits_iroh_and_reliakit_in_each_language() {
    let pages = [
        "index.html",
        "id/index.html",
        "privacy/index.html",
        "id/privacy/index.html",
    ];
    let mut seen = 0;
    for (name, text) in output()
        .into_iter()
        .filter(|(n, _)| pages.contains(&n.as_str()))
    {
        seen += 1;
        let id = name.starts_with("id/");
        let want = if id {
            ("Dibangun dengan", "https://reliakit.satyakwok.dev/id/\"")
        } else {
            ("Built with", "https://reliakit.satyakwok.dev/\"")
        };
        // The words, then the two projects, each a link with its own mark.
        let built = text
            .split("<div class=\"built\">")
            .nth(1)
            .and_then(|rest| rest.split("</div>").next())
            .unwrap_or_else(|| panic!("{name}: no credits"));
        assert!(
            built.starts_with(&format!(
                "<span>{}</span><a href=\"https://iroh.computer/\"><svg ",
                want.0
            )),
            "{name}: {built:.80}"
        );
        assert!(built.contains("aria-label=\"iroh\""), "{name}");
        assert!(
            built.contains(&format!("<a href=\"{}><svg ", want.1))
                && built.ends_with("</svg>reliakit</a>"),
            "{name}"
        );
    }
    assert_eq!(seen, 4);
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
        )
        .chain(SCREENS.map(|s| format!("assets/web/screens/{s}.png")))
        .chain([
            "assets/qr-apk.svg".to_string(),
            "assets/site.css".to_string(),
        ]);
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

#[test]
fn pages_carry_canonical_alternates_and_social_tags() {
    use site_gen::render::{SITE, SOCIAL_IMAGE};
    for (sub, privacy) in [("", false), ("privacy/", true)] {
        for lang in Lang::ALL {
            let c = load(lang).unwrap();
            let html = if privacy {
                site_gen::render::privacy(lang, &c, &load_privacy(lang).unwrap())
            } else {
                page(lang, &c)
            };
            let url = format!("{SITE}{}{sub}", lang.dir());
            for needle in [
                format!("<link rel=\"canonical\" href=\"{url}\">"),
                format!("<meta property=\"og:url\" content=\"{url}\">"),
                format!("<meta property=\"og:image\" content=\"{SITE}{SOCIAL_IMAGE}\">"),
                format!("<meta name=\"twitter:image\" content=\"{SITE}{SOCIAL_IMAGE}\">"),
                "<meta name=\"twitter:card\" content=\"summary_large_image\">".to_string(),
                "<meta property=\"og:image:width\" content=\"1200\">".to_string(),
                "<meta property=\"og:image:height\" content=\"630\">".to_string(),
                format!("<link rel=\"alternate\" hreflang=\"x-default\" href=\"{SITE}{sub}\">"),
            ] {
                assert!(html.contains(&needle), "{url}: {needle}");
            }
            for other in Lang::ALL {
                let alternate = format!(
                    "<link rel=\"alternate\" hreflang=\"{}\" href=\"{SITE}{}{sub}\">",
                    other.code(),
                    other.dir()
                );
                assert!(html.contains(&alternate), "{url}: {alternate}");
            }
            assert!(
                html.contains("rel=\"preload\""),
                "{url}: fonts are not preloaded"
            );
        }
    }
}

#[test]
fn the_social_image_is_1200_by_630() {
    let bytes = fs::read(web_dir().join("static/og.png")).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!((width, height), (1200, 630));
}

#[test]
fn the_sitemap_lists_every_page_and_robots_points_to_it() {
    let sitemap = site_gen::sitemap().unwrap();
    for page in [
        "https://srsendd.com/",
        "https://srsendd.com/id/",
        "https://srsendd.com/privacy/",
        "https://srsendd.com/id/privacy/",
        "https://srsendd.com/app/",
        "https://srsendd.com/id/app/",
        "https://srsendd.com/licenses/",
        "https://srsendd.com/id/licenses/",
        "https://srsendd.com/guide/phone-to-laptop/",
        "https://srsendd.com/id/guide/large-files/",
        "https://srsendd.com/guide/airdrop-alternative/",
        "https://srsendd.com/id/guide/without-internet/",
    ] {
        assert!(sitemap.contains(&format!("<loc>{page}</loc>")), "{page}");
    }
    assert_eq!(sitemap.matches("<url>").count(), 16);
    assert!(sitemap.contains("hreflang=\"x-default\""));
    let robots = site_gen::robots();
    assert!(robots.contains("Sitemap: https://srsendd.com/sitemap.xml"));
    assert!(!robots.contains("Disallow"));
}

#[test]
fn the_favicon_is_a_valid_ico() {
    let (_, ico) = art::files()
        .unwrap()
        .into_iter()
        .find(|(name, _)| *name == "favicon.ico")
        .unwrap();
    assert_eq!(&ico[..4], [0, 0, 1, 0]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert_eq!(count, 2);
    // Width and height of a PNG, from its header.
    let side = |png: &[u8]| {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let n = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (n(16), n(20))
    };
    for (i, want) in [32, 48].into_iter().enumerate() {
        let entry = &ico[6 + 16 * i..22 + 16 * i];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let at = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        assert!(at + size <= ico.len());
        assert_eq!((entry[0] as u32, entry[1] as u32), (want, want));
        assert_eq!(side(&ico[at..]), (want, want));
    }
    let files = art::files().unwrap();
    for (name, want) in [("favicon-32.png", 32), ("favicon-96.png", 96)] {
        let (_, png) = files.iter().find(|(n, _)| *n == name).unwrap();
        assert_eq!(side(png), (want, want), "{name}");
    }
    // What the pages say is what the files hold.
    for (url, html) in every_page() {
        if !url.contains("/app/") && !url.contains("/r/") {
            assert!(html.contains("favicon.ico\" sizes=\"48x48\">"), "{url}");
        }
        assert!(
            html.contains("assets/favicon-96.png\" sizes=\"96x96\" type=\"image/png\">"),
            "{url}"
        );
    }
}

#[test]
fn both_languages_of_the_app_have_the_same_keys() {
    assert_eq!(app_keys(Lang::En), app_keys(Lang::Id));
}

/// Every string the app script asks for exists, in both languages.
#[test]
fn the_app_script_only_asks_for_strings_that_exist() {
    let script: String = ["app.js", "ui.js", "send.js"]
        .iter()
        .map(|f| fs::read_to_string(web_dir().join("static").join(f)).unwrap())
        .collect();
    let mut asked = BTreeSet::new();
    for piece in script.split("T(\"").skip(1) {
        asked.insert(piece.split('"').next().unwrap().to_string());
    }
    assert!(asked.len() > 20, "{asked:?}");
    for lang in Lang::ALL {
        let copy = load_app(lang).unwrap();
        for key in &asked {
            assert!(copy.msg.contains_key(key), "{}: {key}", lang.code());
        }
        for key in copy.msg.keys() {
            assert!(asked.contains(key), "{}: {key} is never used", lang.code());
        }
    }
}

#[test]
fn app_pages_have_a_strict_policy_and_no_inline_code() {
    for lang in Lang::ALL {
        for route in app::ROUTES {
            let html = app::page(
                lang,
                &load_app(lang).unwrap(),
                &load(lang).unwrap().footer,
                route,
            );
            let policy = app::policy();
            assert!(html.contains(&format!("content=\"{policy}\"")));
            for needle in [
                "default-src 'none'",
                "script-src 'self' 'wasm-unsafe-eval'",
                "worker-src 'self'",
                "connect-src 'self' https://relay-jkt.sentrixgroup.id wss://relay-jkt.sentrixgroup.id https://relay.sentrixgroup.id wss://relay.sentrixgroup.id;",
            ] {
                assert!(policy.contains(needle), "{needle}");
            }
            // No other source of anything, and nothing allowed to run inline.
            assert!(!policy.contains("unsafe-inline"));
            assert!(!policy.contains(" *"));
            assert!(!html.contains("style=\""));
            // The only script element with content is data.
            for piece in html.split("<script").skip(1) {
                let head = piece.split('>').next().unwrap();
                assert!(
                    head.contains("src=") || head.contains("application/json"),
                    "{head}"
                );
            }
            assert!(html.contains("<html lang=\""));
            assert_eq!(html.contains("name=\"robots\""), route == "r");
        }
    }
}

#[test]
fn the_app_script_never_sends_the_ticket_anywhere() {
    let script: String = ["app.js", "ui.js", "send.js"]
        .iter()
        .map(|f| fs::read_to_string(web_dir().join("static").join(f)).unwrap())
        .collect();
    for banned in [
        "fetch(",
        "XMLHttpRequest",
        "sendBeacon",
        "localStorage",
        "sessionStorage",
        "document.cookie",
    ] {
        assert!(!script.contains(banned), "{banned}");
    }
    // The fragment is removed from the address bar before the ticket is used.
    let removed = script.find("history.replaceState").unwrap();
    let used = script.find("connect(fromLink)").unwrap();
    assert!(removed < used);
}

#[test]
fn the_logo_files_match_the_logo_in_art_rs() {
    // The Android drawables and the brand SVGs are written from LOGO. If this
    // fails, run `cargo run -p site-gen -- brand` and commit the result.
    let root = web_dir().join("..");
    let logo = art::LOGO;
    assert_eq!(logo.len(), 9);
    assert!(
        logo.iter()
            .all(|&(x, y, _)| (0..5).contains(&x) && (0..5).contains(&y))
    );
    for (path, expected) in site_gen::brand::files().unwrap() {
        let actual = fs::read(root.join(&path))
            .unwrap_or_else(|_| panic!("{path} is missing: run `cargo run -p site-gen -- brand`"));
        assert!(
            actual == expected,
            "{path} differs from LOGO: run `cargo run -p site-gen -- brand`"
        );
    }
}

/// The list is shown as written: not run through the text checks of the other
/// pages (the licence texts say "phase", use dashes and name other sites).
#[test]
fn the_licence_page_lists_the_crates_in_both_languages_and_is_linked() {
    let list = licence_list().unwrap();
    // What the wasm build really contains, with the licence texts in their own words.
    let all: String = list.texts.values().cloned().collect();
    for needle in [
        "Apache License",
        "Permission is hereby granted",
        "SIL OPEN FONT LICENSE",
    ] {
        assert!(all.contains(needle), "{needle}");
    }
    for name in ["iroh", "JetBrains Mono (font)", "srsendd"] {
        assert!(list.packages.iter().any(|p| p.name == name), "{name}");
    }
    // Every text that the index names is there, and no package is listed twice.
    let mut seen = std::collections::BTreeSet::new();
    for p in &list.packages {
        assert!(seen.insert((&p.name, &p.version)), "{} twice", p.name);
        assert!(
            p.text.is_empty() || list.texts.contains_key(&p.text),
            "{}",
            p.name
        );
    }
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let notes = load_licenses(l).unwrap();
        let html = licenses(l, &c, &notes, &list);
        assert!(
            html.contains(&format!("<h1>{}</h1>", notes.title)),
            "{html:.200}"
        );
        assert!(html.contains("<pre class=\"licenses\" lang=\"en\" tabindex=\"0\">"));
        assert!(html.contains("Apache License"));
        // One row for each package, and each text once. A name that has a
        // text is a link to it, so the page works with no script.
        assert_eq!(
            html.matches("<li lang=\"en\">").count(),
            list.packages.len()
        );
        assert_eq!(
            html.matches("<section class=\"licence-text\"").count(),
            list.texts.len()
        );
        for p in &list.packages {
            if p.text.is_empty() {
                continue;
            }
            let id = format!("text-{}", p.text.trim_end_matches(".txt"));
            assert!(html.contains(&format!("href=\"#{id}\">")), "{}", p.name);
            assert!(html.contains(&format!("id=\"{id}\"")), "{}", p.name);
        }
        // The search field is hidden until the script shows it.
        assert!(html.contains("<p class=\"licence-search\" hidden>"));
        assert!(html.contains("assets/licenses.js\"></script>"));
        // Linked from the footer of the home page and of the privacy page, and from the app.
        let home = page(l, &c);
        assert!(
            home.contains(&format!("licenses/\">{}</a>", c.footer.licenses)),
            "{} home",
            l.code()
        );
        let privacy_page = privacy(l, &c, &load_privacy(l).unwrap());
        assert!(privacy_page.contains(&format!("licenses/\">{}</a>", c.footer.licenses)));
        let app_copy = load_app(l).unwrap();
        for route in app::ROUTES {
            let html = app::page(l, &app_copy, &load(l).unwrap().footer, route);
            // Once, in the footer: the line above it is gone.
            assert_eq!(
                html.matches(&format!("licenses/\">{}</a>", c.footer.licenses))
                    .count(),
                1,
                "{route}"
            );
        }
        // The words around the list carry no dash that reads as machine text.
        for line in notes.intro.iter().chain([
            &notes.title,
            &notes.description,
            &notes.back,
            &notes.search,
            &notes.packages,
            &notes.no_file,
            &notes.repository,
            &notes.text_of,
            &notes.to_list,
            &notes.none,
        ]) {
            assert!(
                !line.contains('\u{2014}') && !line.contains('\u{2013}'),
                "{line}"
            );
            assert!(!line.to_lowercase().contains("phase"));
        }
    }
    let dir = std::env::temp_dir().join(format!("site-licences-{}", std::process::id()));
    generate(&dir).unwrap();
    for sub in ["licenses/index.html", "id/licenses/index.html"] {
        assert!(dir.join(sub).exists(), "{sub}");
    }
    let sitemap = site_gen::sitemap().unwrap();
    assert!(sitemap.contains("/licenses/") && sitemap.contains("/id/licenses/"));
}

/// The hero offers the devices first and the web app second. The Android
/// panel has the file of this version, and the question about internet still
/// says what the web app needs.
#[test]
fn the_hero_leads_to_the_devices_and_to_the_web_app() {
    let version = env!("CARGO_PKG_VERSION");
    for (lang, choose, open, get, faq) in [
        (
            Lang::En,
            "Choose your device",
            "Open the web app",
            "Download the APK",
            "The web app is the exception: it always needs internet.",
        ),
        (
            Lang::Id,
            "Pilih perangkat Anda",
            "Buka aplikasi web",
            "Unduh APK",
            "Aplikasi web selalu butuh internet.",
        ),
    ] {
        let html = page(lang, &load(lang).unwrap());
        let links = html
            .split("<div class=\"acts\">")
            .nth(1)
            .and_then(|rest| rest.split("</div>").next())
            .expect("hero buttons");
        let app = if lang == Lang::Id {
            "../id/app/"
        } else {
            "./app/"
        };
        assert_eq!(
            links,
            format!(
                "<a class=\"btn\" href=\"#devices\">{choose}</a><a class=\"btn line\" href=\"{app}\">{open}</a>"
            ),
            "{}",
            lang.code()
        );
        assert!(html.contains("<section id=\"devices\">"));
        // One title, and it is the hero's.
        assert_eq!(html.matches("<h1>").count(), 1);
        assert!(html.find("<h1>").unwrap() < html.find("class=\"acts\"").unwrap());
        assert!(html.contains(&format!("{faq}</p>")), "{}", lang.code());
        // The Android panel: the file of this version, as a button and as a code to scan.
        let android = panel(&html, "android");
        assert!(
            android.contains(&format!(
                "<a class=\"btn\" href=\"https://github.com/Sentrix-Group/srsendd/releases/download/v{version}/srsendd-{version}-android.apk\">{get}</a>"
            )),
            "{}",
            lang.code()
        );
        assert!(android.contains("assets/qr-apk.svg\" width=\"132\" height=\"132\" alt=\""));
    }
    // The code is made here from the same address, and is the same each time.
    let code = site_gen::qr(&site_gen::render::apk_url()).unwrap();
    assert_eq!(code, site_gen::qr(&site_gen::render::apk_url()).unwrap());
    assert!(code.starts_with("<svg ") && code.matches("<rect ").count() > 100);
    assert_ne!(code, site_gen::qr("https://srsendd.com/").unwrap());
}

/// One panel of the device boxes, by the name of its device.
fn panel<'a>(html: &'a str, device: &str) -> &'a str {
    let start = html
        .find(&format!("<div class=\"panel\" id=\"p-{device}\">"))
        .unwrap_or_else(|| panic!("no panel for {device}"));
    let rest = &html[start + 10..];
    let end = rest
        .find("<div class=\"panel\"")
        .or_else(|| rest.find("</section>"))
        .unwrap();
    &html[start..start + 10 + end]
}

#[test]
fn nothing_calls_the_browser_app_planned_or_soon() {
    for l in Lang::ALL {
        let html = page(l, &load(l).unwrap()).to_lowercase();
        for stale in [
            "web receiver",
            "browser</p>\n<p class=\"soon",
            "preview of the planned",
            "yang direncanakan",
        ] {
            assert!(!html.contains(stale), "{}: {stale}", l.code());
        }
    }
}

#[test]
fn app_pages_have_link_preview_tags_and_the_fragment_stays_in_the_browser() {
    for l in Lang::ALL {
        let app = load_app(l).unwrap();
        for route in app::ROUTES {
            let html = app::page(l, &app, &load(l).unwrap().footer, route);
            for tag in [
                "property=\"og:title\"",
                "property=\"og:description\"",
                "property=\"og:image\" content=\"https://srsendd.com/assets/og-app.png\"",
                "property=\"og:image:width\" content=\"1200\"",
                "property=\"og:image:height\" content=\"630\"",
                "name=\"twitter:card\" content=\"summary_large_image\"",
            ] {
                assert!(html.contains(tag), "{} {route}: {tag}", l.code());
            }
            // The address of the preview is the canonical page, never one with a fragment.
            let og_url = html
                .split("property=\"og:url\" content=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            assert!(
                og_url.starts_with("https://srsendd.com/") && !og_url.contains('#'),
                "{og_url}"
            );
            assert_eq!(
                html.contains("name=\"robots\" content=\"noindex\""),
                route == "r",
                "{route}"
            );
            assert!(html.contains("name=\"referrer\" content=\"no-referrer\""));
            assert!(html.contains("Sentrix Group"), "the credit");
        }
    }
}

#[test]
fn the_app_preview_image_is_1200_by_630_and_made_here() {
    let (_, bytes) = art::files()
        .unwrap()
        .into_iter()
        .find(|(n, _)| *n == "og-app.png")
        .expect("og-app.png");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!((width, height), (1200, 630));
}

#[test]
fn the_language_script_is_first_in_every_head() {
    for lang in [Lang::En, Lang::Id] {
        let html = page(lang, &load(lang).unwrap());
        let script = html.find("assets/lang-init.js").expect("language script");
        // After the policy, before any other script, and not deferred.
        assert!(html.find("Content-Security-Policy").unwrap() < script);
        assert!(
            script < html.find("theme-init.js").unwrap() && script < html.find("boot.js").unwrap()
        );
        assert!(
            !html[script - 40..script + 60].contains("defer")
                && !html[script - 40..script + 60].contains("module")
        );
        // hreflang alternates stay.
        assert!(
            html.contains("rel=\"alternate\" hreflang=\"en\"")
                && html.contains("rel=\"alternate\" hreflang=\"id\"")
        );
    }
}

/// Every page of the site in both languages, as (URL path, HTML).
fn every_page() -> Vec<(String, String)> {
    let mut pages = Vec::new();
    for l in Lang::ALL {
        let c = load(l).unwrap();
        pages.push((format!("/{}", l.dir()), page(l, &c)));
        pages.push((
            format!("/{}privacy/", l.dir()),
            privacy(l, &c, &load_privacy(l).unwrap()),
        ));
        pages.push((
            format!("/{}licenses/", l.dir()),
            licenses(l, &c, &load_licenses(l).unwrap(), &licence_list().unwrap()),
        ));
        for g in &c.guides.pages {
            let url = format!("/{}guide/{}/", l.dir(), g.slug);
            pages.push((url, site_gen::render::guide(l, &c, g)));
        }
        let copy = load_app(l).unwrap();
        for route in app::ROUTES {
            pages.push((
                format!("/{}{route}/", l.dir()),
                app::page(l, &copy, &load(l).unwrap().footer, route),
            ));
        }
    }
    pages
}

#[test]
fn the_language_menu_is_the_same_on_every_page_with_one_link() {
    for (url, html) in every_page() {
        assert_eq!(
            html.matches("data-lang=").count(),
            1,
            "{url}: one a[data-lang]"
        );
        let here = if url.starts_with("/id/") { "id" } else { "en" };
        // The menu: a pill with the code of the language, and both languages by
        // name, English first. It is the same on every page.
        {
            assert!(!html.contains("lang-switch"), "{url}");
            let menu = html
                .split("<details class=\"lang-menu\">")
                .nth(1)
                .and_then(|rest| rest.split("</details>").next())
                .unwrap_or_else(|| panic!("{url}: no menu"));
            let (now, other) = if here == "id" {
                ("Bahasa Indonesia", "en")
            } else {
                ("English", "id")
            };
            assert!(
                menu.starts_with(&format!(
                    "<summary aria-label=\"{now}\"><span class=\"lang-pill\">{}<svg ",
                    here.to_uppercase()
                )),
                "{url}: the pill shows the code of this language"
            );
            let list = menu.split("</summary>").nth(1).unwrap();
            let entries: Vec<&str> = list
                .split("<li>")
                .skip(1)
                .map(|e| e.split("</li>").next().unwrap())
                .collect();
            assert_eq!(entries.len(), 2, "{url}");
            assert!(
                entries[0].ends_with(">English</a>") || entries[0].ends_with(">English</span>"),
                "{url}: English comes first in both languages"
            );
            let (current, link) = if here == "en" {
                (entries[0], entries[1])
            } else {
                (entries[1], entries[0])
            };
            assert_eq!(
                current,
                format!(
                    "<span class=\"lang-now\" lang=\"{here}\" aria-current=\"true\">{now}</span>"
                ),
                "{url}: the current language is text with aria-current"
            );
            let name = if other == "en" {
                "English"
            } else {
                "Bahasa Indonesia"
            };
            assert!(
                link.starts_with("<a class=\"lang-go\" href=\"")
                    && link.ends_with(&format!(
                        "\" hreflang=\"{other}\" lang=\"{other}\" data-lang=\"{other}\">{name}</a>"
                    )),
                "{url}: the link names the other language: {link}"
            );
        }
    }
}

/// The path a reference reaches from a page, or `None` for references that leave the site.
fn resolve(page: &str, reference: &str) -> Option<String> {
    let site = "https://srsendd.com";
    let reference = reference.trim();
    let absolute = if let Some(rest) = reference.strip_prefix(site) {
        rest.to_string()
    } else if reference.contains(':') || reference.starts_with("//") {
        return None; // https:, mailto:, data: and the like
    } else if reference.starts_with('/') {
        reference.to_string()
    } else {
        // The page is a folder with an index.html: its directory is its own URL.
        let dir = page.trim_end_matches(|c| c != '/');
        format!("{dir}{reference}")
    };
    let absolute = absolute.split(['?', '#']).next().unwrap().to_string();
    let mut out: Vec<&str> = Vec::new();
    for part in absolute.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    let mut path = format!("/{}", out.join("/"));
    if absolute.ends_with('/') || absolute.is_empty() || out.is_empty() {
        if !path.ends_with('/') {
            path.push('/');
        }
        path.push_str("index.html");
    }
    Some(path)
}

/// Each value of `attribute="..."` in a page.
fn values<'a>(html: &'a str, attribute: &str) -> Vec<&'a str> {
    let key = format!("{attribute}=\"");
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find(&key) {
        let before = rest[..at].chars().last();
        let after = &rest[at + key.len()..];
        let end = after.find('"').unwrap();
        if before.is_some_and(char::is_whitespace) {
            out.push(&after[..end]);
        }
        rest = &after[end..];
    }
    out
}

#[test]
fn every_internal_link_and_source_of_every_page_reaches_a_file_that_exists() {
    let dir = std::env::temp_dir().join(format!("site-links-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    generate(&dir).unwrap();
    let mut checked = 0;
    for (url, html) in every_page() {
        for attribute in ["href", "src", "content"] {
            for value in values(&html, attribute) {
                // `content` also holds plain words: only the site's own addresses count.
                if attribute == "content" && !value.starts_with("https://srsendd.com/") {
                    continue;
                }
                if let Some(id) = value.strip_prefix('#') {
                    assert!(
                        html.contains(&format!("id=\"{id}\"")),
                        "{url}: #{id} is not on the page"
                    );
                    checked += 1;
                    continue;
                }
                let Some(target) = resolve(&url, value) else {
                    continue;
                };
                assert!(
                    dir.join(target.trim_start_matches('/')).is_file(),
                    "{url}: {attribute}=\"{value}\" reaches {target}, which the site does not have"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 200, "only {checked} references were looked at");
}

/// The home page offers what is released, in both languages: the install
/// commands and the page of the latest release, and no text still says that
/// nothing is released.
#[test]
fn the_home_page_has_the_downloads_and_no_text_says_not_released() {
    let latest = "https://github.com/Sentrix-Group/srsendd/releases/latest";
    for l in Lang::ALL {
        let html = page(l, &load(l).unwrap());
        let terminal = panel(&html, "terminal");
        assert!(
            terminal.contains(&format!("<a class=\"btn\" href=\"{latest}\">")),
            "{}: no link to the release page",
            l.code()
        );
        assert!(
            terminal.contains(&format!(
                "<code>curl -fsSL {latest}/download/install.sh | sh</code>"
            )),
            "{}",
            l.code()
        );
        assert!(
            terminal.contains(&format!(
                "<code>irm {latest}/download/install.ps1 | iex</code>"
            )),
            "{}",
            l.code()
        );
        // The footer has the release page and the nightly builds.
        assert!(html.contains(&format!("<a href=\"{latest}\">")));
        assert!(html.contains("/releases/tag/nightly\">"));
        for stale in [
            "Not released",
            "not released",
            "no release yet",
            "Belum dirilis",
            "belum dirilis",
            "cargo install srsendd<",
            "cargo install srsendd\n",
        ] {
            assert!(!html.contains(stale), "{}: still says {stale:?}", l.code());
        }
        assert!(html.contains("macOS"), "{}", l.code());
    }
}

/// The part of a page from one marker up to the next `</section>`.
fn section<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!("<section id=\"{id}\""))
        .unwrap_or_else(|| panic!("no section #{id}"));
    let end = html[start..].find("</section>").unwrap();
    &html[start..start + end]
}

/// Each `<img ...>` tag of a page.
fn images(html: &str) -> Vec<&str> {
    html.split("<img ")
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap())
        .collect()
}

#[test]
fn every_image_comes_from_the_site_and_has_its_size_and_alt_text() {
    let mut seen = 0;
    for (url, html) in every_page() {
        assert!(!html.contains("style=\""), "{url}: inline style");
        assert!(!html.contains("<script>"), "{url}: inline script");
        assert!(!html.contains("<style"), "{url}: inline style sheet");
        for tag in images(&html) {
            seen += 1;
            let tag = format!(" {tag}");
            let src = values(&tag, "src");
            assert_eq!(src.len(), 1, "{url}: {tag}");
            assert!(
                !src[0].contains(':') && !src[0].starts_with("//"),
                "{url}: {} is not from the site",
                src[0]
            );
            for attribute in ["width", "height", "alt"] {
                assert_eq!(
                    values(&tag, attribute).len(),
                    1,
                    "{url}: no {attribute} in {tag}"
                );
            }
        }
    }
    assert!(seen >= 8, "only {seen} images");
}

/// Every screenshot is a file in `assets/web/screens`, shown with its real
/// size, a caption and an alt text that says what is on it.
#[test]
fn the_screens_are_shown_with_their_real_size_a_caption_and_alt_text() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        assert_eq!(c.devices.android.screens.len(), SCREENS.len());
        assert_eq!(c.devices.terminal.shots.len(), 2);
        let html = page(l, &c);
        let mut seen = 0;
        for (device, files) in [
            ("android", SCREENS.to_vec()),
            ("web", vec!["web-send"]),
            ("terminal", vec!["terminal-sending", "terminal-sent"]),
        ] {
            let part = panel(&html, device);
            let tags: Vec<&str> = images(part)
                .into_iter()
                .filter(|t| t.contains("/screens/"))
                .collect();
            assert_eq!(tags.len(), files.len(), "{}: {device}", l.code());
            assert_eq!(part.matches("<figcaption>").count(), files.len());
            assert!(!part.contains("<figcaption></figcaption>"));
            for (tag, name) in tags.iter().zip(files) {
                seen += 1;
                let tag = format!(" {tag}");
                assert!(
                    values(&tag, "src")[0].ends_with(&format!("assets/web/screens/{name}.png"))
                );
                assert!(
                    values(&tag, "alt")[0].len() > 20,
                    "{name}: the alt text says what is shown"
                );
                assert_eq!(values(&tag, "loading"), ["lazy"], "{name}");
                // The PNG header: width and height are the two numbers after "IHDR".
                let bytes =
                    fs::read(web_dir().join(format!("../assets/web/screens/{name}.png"))).unwrap();
                assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{name}");
                let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
                assert_eq!(values(&tag, "width")[0], number(16).to_string(), "{name}");
                assert_eq!(values(&tag, "height")[0], number(20).to_string(), "{name}");
            }
        }
        assert_eq!(seen, 7);
        // The old place of the screenshots is gone.
        assert!(!web_dir().join("static/screens").exists());
    }
}

/// The parts of the home page, top to bottom, in both languages. The
/// comparison with other tools and the status part are gone.
#[test]
fn the_parts_of_the_home_page_are_there_in_order() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{}: no {needle}", l.code()))
        };
        let order = [
            "<header class=\"w\" id=\"top\">",
            "<main id=\"main\">",
            "<div class=\"w hero\">",
            "<div class=\"facts\">",
            "<section id=\"devices\">",
            "<section class=\"film\">",
            "<section id=\"how\">",
            "<section class=\"path\" id=\"relay\">",
            "<section class=\"tight\" id=\"why\">",
            "<section id=\"faq\" class=\"tight\">",
            "<section class=\"tight\" id=\"about\">",
            "<section id=\"contact\">",
            "<section class=\"help\" id=\"help\">",
            "</main>",
            "<footer>",
        ];
        for pair in order.windows(2) {
            assert!(
                at(pair[0]) < at(pair[1]),
                "{}: {} is not before {}",
                l.code(),
                pair[0],
                pair[1]
            );
        }
        for gone in [
            "<table",
            "id=\"compare\"",
            "id=\"status\"",
            "class=\"terminal\"",
            "data-card",
        ] {
            assert!(!html.contains(gone), "{}: {gone} is still there", l.code());
        }
        // Three facts, three steps, three notes on the paths, four reasons.
        assert_eq!(c.facts.len(), 3);
        for f in &c.facts {
            assert!(html.contains(&format!(
                "<div><b>{}</b><span>{}</span></div>",
                f.value, f.text
            )));
        }
        assert_eq!(c.steps.items.len(), 3);
        assert_eq!(section(&html, "how").matches("<li><svg ").count(), 3);
        assert_eq!(c.paths.notes.len(), 3);
        assert_eq!(c.why.items.len(), 4);
        // The recording is the file of the README, with its size, loaded late.
        assert!(
            html.contains("assets/demo.gif\" width=\"960\" height=\"615\" loading=\"lazy\" alt=\"")
        );
        let gif = fs::read(web_dir().join("../assets/readme/demo.gif")).unwrap();
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!(u16::from_le_bytes([gif[6], gif[7]]), 960);
        assert_eq!(u16::from_le_bytes([gif[8], gif[9]]), 615);
        // The four questions that were there stay first, in their order.
        assert_eq!(c.faq.items.len(), 14, "{}", l.code());
        assert_eq!(
            section(&html, "faq").matches("<details><summary>").count(),
            14
        );
        let first = if l == Lang::En {
            [
                "Can I use it today?",
                "Does it need internet?",
                "Is it free?",
                "Where do my files go?",
            ]
        } else {
            [
                "Sudah bisa dipakai?",
                "Perlu internet?",
                "Gratis?",
                "File saya pergi ke mana?",
            ]
        };
        for (item, q) in c.faq.items.iter().zip(first) {
            assert_eq!(item.q, q);
        }
        let start = at("<section class=\"tight\" id=\"about\">");
        let about = &html[start..start + html[start..].find("</section>").unwrap()];
        assert_eq!(about.matches("<p>").count(), 5);
        // What it is comes before who makes it: every point of the short text is there.
        let what = about.split("<p>").nth(1).unwrap();
        let points: [&str; 6] = if l == Lang::Id {
            [
                "dari perangkat ke perangkat",
                "dienkripsi",
                "diperiksa",
                "dilanjutkan",
                "Gratis",
                "tanpa iklan",
            ]
        } else {
            [
                "from device to device",
                "encrypted",
                "checked",
                "continues where it stopped",
                "free",
                "no ads",
            ]
        };
        for point in points {
            assert!(what.contains(point), "{point}");
        }
        for word in [
            " first",
            " only",
            " best",
            "pertama",
            "satu-satunya",
            "terbaik",
        ] {
            assert!(!what.contains(word), "{word}");
        }
        assert!(about.contains("<a href=\"https://sentrixgroup.id/\">Sentrix Group</a>"));
        assert!(about.contains("<a href=\"https://satyakwok.dev/\">Satya Kwik Pianto</a>"));
        assert!(about.contains(&format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>")));
        assert!(about.contains(
            "<a href=\"https://github.com/Sentrix-Group/srsendd/blob/main/SECURITY.md\">SECURITY.md</a>"
        ));
    }
}

/// The same footer on every page, the app pages included: four groups with one
/// link a line, then one bottom row.
#[test]
fn every_page_has_the_grouped_footer_with_one_link_a_line() {
    let repo = "https://github.com/Sentrix-Group/srsendd";
    let mut seen = 0;
    for (url, html) in every_page() {
        seen += 1;
        assert_eq!(html.matches("<footer").count(), 1, "{url}: one footer");
        assert!(!html.contains("footer.css"), "{url}: the old footer sheet");
        let footer = html.split("<footer").nth(1).unwrap();
        let footer = footer.split("</footer>").next().unwrap();
        let id = url.starts_with("/id/");
        // The app pages: one row, so that the tool stays the page. The mark of
        // the group and its line, then four links, one in each item.
        if url.contains("/app/") || url.contains("/r/") {
            assert!(footer.starts_with(" class=\"app-footer\">"), "{url}");
            assert!(!footer.contains("footer-group"), "{url}");
            let mark = footer.find("sentrix-group-dark.svg").unwrap();
            let list = footer.find("<ul>").unwrap();
            let line = footer[..list].split("</a>").nth(1).unwrap();
            assert!(
                mark < list && line.contains("Sentrix Group"),
                "{url}: {line}"
            );
            let links: Vec<&str> = footer[list..]
                .split("<li>")
                .skip(1)
                .map(|i| i.split("</li>").next().unwrap())
                .collect();
            let (privacy, licences) = if id {
                ("Privasi", "Lisensi open source")
            } else {
                ("Privacy", "Open source licences")
            };
            assert_eq!(links.len(), 4, "{url}");
            assert_eq!(links[0], format!("<a href=\"{repo}\">GitHub</a>"), "{url}");
            assert!(
                links[1].starts_with("<a href=\"")
                    && links[1].ends_with(&format!("privacy/\">{privacy}</a>")),
                "{url}: {}",
                links[1]
            );
            assert!(
                links[2].starts_with("<a href=\"")
                    && links[2].ends_with(&format!("licenses/\">{licences}</a>")),
                "{url}: {}",
                links[2]
            );
            assert_eq!(
                links[3],
                format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>"),
                "{url}"
            );
            for link in &links {
                assert_eq!(link.matches("<a ").count(), 1, "{url}: {link}");
            }
            continue;
        }
        // Every other page: the large name, four columns with one link a line,
        // and one last row with the mark, the credits and the theme switch.
        assert!(
            footer.contains(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"giant\" aria-hidden=\"true\""
            ),
            "{url}"
        );
        let columns: Vec<&str> = footer
            .split("<div class=\"cols\">")
            .nth(1)
            .and_then(|rest| rest.split("<div class=\"end\">").next())
            .unwrap_or_else(|| panic!("{url}: no columns"))
            .split("<div><b>")
            .skip(1)
            .collect();
        let texts = if id {
            (
                ["Produk", "Panduan", "Proyek", "Legal", "Kontak"],
                [
                    "Aplikasi web",
                    "Unduh",
                    "Build nightly",
                    "Catatan perubahan",
                ],
                ["GitHub", "Forum diskusi", "Relay sendiri", "Keamanan"],
                ["Privasi", "Lisensi open source"],
                "MIT atau Apache-2.0",
            )
        } else {
            (
                ["Product", "Guides", "Project", "Legal", "Contact"],
                ["Web app", "Download", "Nightly builds", "Changelog"],
                ["GitHub", "Discussions", "Run your own relay", "Security"],
                ["Privacy", "Open source licences"],
                "MIT or Apache-2.0",
            )
        };
        assert_eq!(columns.len(), 5, "{url}");
        let items = |column: &str| -> Vec<String> {
            let body = column.split("</b>").nth(1).unwrap();
            let body = body.split("</div>").next().unwrap();
            body.split_inclusive("</a>")
                .flat_map(|piece| piece.split_inclusive("</span>"))
                .map(str::to_string)
                .filter(|piece| !piece.is_empty())
                .collect()
        };
        // The guides: four links, each to its page in the language of this one.
        let guides = items(columns[1]);
        assert_eq!(guides.len(), 4, "{url}");
        let dir = if id { "id/" } else { "" };
        for (link, slug) in guides.iter().zip([
            "phone-to-laptop",
            "large-files",
            "airdrop-alternative",
            "without-internet",
        ]) {
            assert!(link.contains(&format!("{dir}guide/{slug}/\">")), "{url}");
        }
        for (column, head) in columns.iter().zip(texts.0) {
            assert!(column.starts_with(&format!("{head}</b>")), "{url}: {head}");
        }
        let product = items(columns[0]);
        assert_eq!(product.len(), 4, "{url}");
        assert!(
            product[0].starts_with("<a href=\"")
                && product[0].ends_with(&format!("app/\">{}</a>", texts.1[0])),
            "{url}"
        );
        assert_eq!(
            product[1..],
            [
                format!("<a href=\"{repo}/releases/latest\">{}</a>", texts.1[1]),
                format!("<a href=\"{repo}/releases/tag/nightly\">{}</a>", texts.1[2]),
                format!(
                    "<a href=\"{repo}/blob/main/CHANGELOG.md\">{}</a>",
                    texts.1[3]
                ),
            ],
            "{url}"
        );
        assert_eq!(
            items(columns[2]),
            [
                format!("<a href=\"{repo}\">{}</a>", texts.2[0]),
                format!("<a href=\"{repo}/discussions\">{}</a>", texts.2[1]),
                format!(
                    "<a href=\"{repo}/blob/main/deploy/relay/README.md\">{}</a>",
                    texts.2[2]
                ),
                format!(
                    "<a href=\"{repo}/blob/main/SECURITY.md\">{}</a>",
                    texts.2[3]
                ),
            ],
            "{url}"
        );
        let legal = items(columns[3]);
        assert_eq!(legal.len(), 3, "{url}");
        assert!(
            legal[0].ends_with(&format!("privacy/\">{}</a>", texts.3[0])),
            "{url}"
        );
        assert!(
            legal[1].ends_with(&format!("licenses/\">{}</a>", texts.3[1])),
            "{url}"
        );
        assert_eq!(legal[2], format!("<span>{}</span>", texts.4), "{url}");
        assert_eq!(
            items(columns[4]),
            [format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>")],
            "{url}"
        );
        // One link a line: every link of a column is its own block.
        for column in &columns {
            for item in items(column) {
                assert!(item.matches("<a ").count() <= 1, "{url}: {item}");
            }
        }
        // The last row: the mark and the year, the credits, the switch last.
        let end = footer.split("<div class=\"end\">").nth(1).unwrap();
        let mark = end.find("assets/web/icons/sentrix-group.svg").unwrap();
        let line = end.find("© 2026 Sentrix Group").unwrap();
        let built = end.find("<div class=\"built\">").unwrap();
        let switch = end
            .find("data-theme-switch hidden>")
            .unwrap_or_else(|| panic!("{url}: no theme switch"));
        assert!(mark < line && line < built && built < switch, "{url}");
        // Three themes, each a button with its name and its picture from a file.
        let buttons = &end[switch..];
        for (value, name) in [
            ("system", if id { "Ikuti sistem" } else { "System" }),
            ("light", if id { "Terang" } else { "Light" }),
            ("dark", if id { "Gelap" } else { "Dark" }),
        ] {
            assert!(
                buttons.contains(&format!(
                    "<button type=\"button\" data-theme-value=\"{value}\" aria-label=\"{name}\" title=\"{name}\" aria-pressed=\"{}\"><svg ",
                    value == "system"
                )),
                "{url}: {value}"
            );
        }
    }
    assert_eq!(seen, 18);
    let css = fs::read_to_string(web_dir().join("static/site.css")).unwrap();
    // Five columns on a wide screen, two on a phone, and each link a block.
    assert!(css.contains(".cols{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));"));
    assert!(css.contains("  .cols{grid-template-columns:repeat(2,minmax(0,1fr));margin-top:40px}"));
    assert!(css.contains(".cols a,.cols span{display:block;padding-block:7px;"));
}

/// What is released carries no "soon"; what is not built keeps it.
#[test]
fn soon_is_only_on_what_is_not_built_yet() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let soon = &c.devices.soon;
        // The iPhone app and the Windows app with a window are not built: their
        // boxes say so, and so do the titles of their panels.
        let boxes = html
            .split("role=\"tablist\"")
            .nth(1)
            .and_then(|rest| rest.split("<div class=\"panel\"").next())
            .unwrap();
        let said: Vec<&str> = boxes
            .split("<button ")
            .skip(1)
            .filter(|b| b.contains(&format!("<small>{soon}</small>")))
            .map(|b| {
                b.split("id=\"t-")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
            })
            .collect();
        assert_eq!(said, ["ios", "windows"], "{}", l.code());
        assert_eq!(boxes.matches("class=\"box soon\"").count(), 2);
        assert_eq!(boxes.matches("class=\"box\"").count(), 3);
        for device in ["ios", "windows"] {
            let title = panel(&html, device).split("<h3>").nth(1).unwrap();
            assert!(
                title
                    .split("</h3>")
                    .next()
                    .unwrap()
                    .ends_with(soon.as_str())
            );
        }
        // What is released carries no "soon": Android, the web app, the terminal.
        for device in ["android", "web", "terminal"] {
            let part = panel(&html, device).to_lowercase();
            assert!(!part.contains(soon.as_str()), "{}: {device}", l.code());
        }
        // In the app, storing files and SSH are not built.
        let copy = load_app(l).unwrap();
        let app_page = app::page(l, &copy, &c.footer, "app");
        assert_eq!(app_page.matches("aria-disabled=\"true\"").count(), 2);
        assert_eq!(
            app_page
                .matches(&format!("<span class=\"tag\">{}</span>", copy.page.soon))
                .count(),
            2
        );
    }
}

#[test]
fn nothing_says_that_srsendd_is_the_first_or_the_only_one() {
    for (name, text) in output() {
        if !name.ends_with(".html") {
            continue;
        }
        let text = text.to_lowercase();
        for claim in [
            "the first tool",
            "the first app",
            "the only tool",
            "the only app",
            "the only one",
            "satu-satunya alat",
            "satu-satunya aplikasi",
            "alat pertama",
            "aplikasi pertama",
        ] {
            assert!(!text.contains(claim), "{name}: {claim:?}");
        }
    }
}

/// The app page says what it does: the tabs that work come first, the heading
/// and the title of the browser tab name the side that is open, and nothing of
/// the footer stands a second time above it.
#[test]
fn the_app_page_is_tidy() {
    for l in Lang::ALL {
        let copy = load_app(l).unwrap();
        let p = &copy.page;
        for route in app::ROUTES {
            let html = app::page(l, &copy, &load(l).unwrap().footer, route);
            let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle}"));
            let order = [
                at("data-tab=\"send\""),
                at("data-tab=\"receive\""),
                at(&format!(">{}<span class=\"tag\">", p.store)),
                at(&format!(">{}<span class=\"tag\">", p.ssh)),
            ];
            assert!(order.windows(2).all(|w| w[0] < w[1]), "{route}: {order:?}");
            let heading = if route == "r" {
                &p.title_receive
            } else {
                &p.title
            };
            assert!(
                html.contains(&format!(
                    "<h1 id=\"heading\" data-send=\"{}\" data-receive=\"{}\">{heading}</h1>",
                    p.title, p.title_receive
                )),
                "{route}"
            );
            assert!(
                html.contains(&format!(
                    "<title>{} · srsendd</title>",
                    heading.trim_end_matches('.')
                )),
                "{route}"
            );
            assert!(html.contains(&format!("<p class=\"foot\">{}</p>", p.note)));
            // Under the tool: the app, and what people ask, each a card with its heading.
            let cards = html.split("<div class=\"cards\">").nth(1).unwrap();
            let cards = cards.split("<footer").next().unwrap();
            assert_eq!(
                cards.matches("<section class=\"card\">").count(),
                2,
                "{route}"
            );
            let fast = at(&format!("<h2>{}</h2>", p.fast_title));
            let help = at(&format!("<h2>{}</h2>", p.help_title));
            assert!(at("<p class=\"foot\">") < fast && fast < help, "{route}");
            for text in [
                &p.fast_android,
                &p.fast_other,
                &p.help_slow,
                &p.help_safe,
                &p.help_relay,
            ] {
                assert!(cards.contains(&format!(">{text}</a>")), "{route}: {text}");
            }
            assert_eq!(
                html.matches("<footer class=\"app-footer\">").count(),
                1,
                "{route}"
            );
            assert!(!html.contains("foot made"), "{route}");
            assert_eq!(html.matches("sentrix-group-dark.svg").count(), 1, "{route}");
        }
        assert!(p.title.ends_with('.') && p.title_receive.ends_with('.'));
        // The line under the choose buttons takes its numbers from the code.
        let limits = &copy.msg["limits"];
        assert!(
            limits.contains("{size}") && limits.contains("{count}"),
            "{limits}"
        );
        assert!(!limits.chars().any(|c| c.is_ascii_digit()), "{limits}");
    }
    let send = fs::read_to_string(web_dir().join("static/send.js")).unwrap();
    assert!(send.contains("const MAX_SIZE_TEXT = `${MAX_BYTES / 1024 ** 3} GiB`;"));
    assert!(send.contains("T(\"limits\", { size: MAX_SIZE_TEXT, count: MAX_ITEMS_TEXT })"));
    assert!(send.contains("T(\"too_big\", { max: MAX_SIZE_TEXT })"));
    assert!(send.contains("T(\"too_many\", { max: MAX_ITEMS_TEXT })"));
    assert!(!send.contains("\"5 GiB\""));
    let css = fs::read_to_string(web_dir().join("static/app.css")).unwrap();
    // Choosing files is one large button that is there on a phone too. Only
    // its words about dropping wait for a mouse.
    assert!(css.contains("\n.drop { display: flex;"));
    assert!(css.contains("min-height: 128px;"));
    assert!(css.contains("\n.drop-or { display: none;"));
    assert!(
        css.contains("@media (hover: hover) and (pointer: fine) { .drop-or { display: block; } }")
    );
    assert!(!css.contains("{ .drop { display: block; } }"));
    // The one row footer lines up with the app: the same width and the same edges.
    let width = |rule: &str| -> String {
        let line = css
            .lines()
            .find(|l| l.starts_with(rule))
            .unwrap_or_else(|| panic!("{rule}"));
        let at = line.find("max-width: ").unwrap() + "max-width: ".len();
        line[at..].split(';').next().unwrap().to_string()
    };
    assert_eq!(width(".app {"), "860px");
    assert_eq!(width(".app-footer {"), width(".app {"));
    assert!(
        css.contains(".app-footer li a { display: flex; align-items: center; min-height: 44px;")
    );
    assert!(
        !css.contains(".footer "),
        "a rule for the old footer is left"
    );
    // The headings: the words closer together, as in the design.
    assert!(css.contains("word-spacing: -0.22em; }\n.card h2 { word-spacing: -0.15em; }"));
    // The sheet of the old footer is gone: the other pages have theirs in site.css.
    assert!(!web_dir().join("static/footer.css").exists());
}

/// The message form is switched off in the content: no page has a form or
/// names the contact address, and the mail address stands on the home page.
/// Switched on, it posts to the contact address, which the home page alone
/// may reach.
#[test]
fn the_message_form_follows_its_switch() {
    let to = "https://contact.srsendd.com";
    for (url, html) in every_page() {
        assert!(!html.contains("contact.srsendd.com"), "{url}");
        assert!(!html.contains("<form"), "{url}");
    }
    for l in Lang::ALL {
        let mut c = load(l).unwrap();
        assert!(!c.form.on);
        let off = page(l, &c);
        assert!(
            section(&off, "contact").contains(&format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>"))
        );
        let p = load_privacy(l).unwrap();
        let about_form = &p
            .sections
            .iter()
            .find(|s| s.form == Some(true))
            .unwrap()
            .title;
        assert!(!privacy(l, &c, &p).contains(&format!("<h2>{about_form}</h2>")));
        c.form.on = true;
        assert!(privacy(l, &c, &p).contains(&format!("<h2>{about_form}</h2>")));
        let html = page(l, &c);
        // As strict as before, with the one address added.
        assert!(html.contains(&format!(
            "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self' {to}; base-uri 'none'; form-action 'none'"
        )));
        let part = section(&html, "contact");
        let form = part.split("<form ").nth(1).unwrap();
        let open = form.split('>').next().unwrap();
        // Hidden until the script is there, and it never posts by itself.
        assert!(
            open.starts_with("class=\"mail\" novalidate hidden "),
            "{open}"
        );
        assert!(open.contains(&format!("data-to=\"{to}\"")));
        assert!(open.contains(&format!("data-language=\"{}\"", l.code())));
        assert!(!open.contains("action="));
        for (key, text) in [
            ("empty", &c.form.empty),
            ("bad", &c.form.bad),
            ("wait", &c.form.wait),
            ("ok", &c.form.ok),
            ("failed", &c.form.failed),
            ("busy", &c.form.busy),
        ] {
            assert!(open.contains(&format!("data-{key}=\"{text}\"")), "{key}");
            assert!(!text.is_empty());
        }
        // A failure names the address to write to instead.
        assert!(c.form.failed.contains(EMAIL) && c.form.mail.contains(EMAIL));
        let topics: Vec<&str> = values(form, "value");
        assert_eq!(topics, ["question", "idea", "problem", "help"]);
        assert_eq!(form.matches("type=\"radio\" name=\"topic\"").count(), 4);
        assert_eq!(form.matches(" checked>").count(), 1);
        assert!(
            form.contains("<textarea name=\"message\" maxlength=\"4000\" required></textarea>")
        );
        assert!(form.contains(
            "<input type=\"email\" name=\"email\" maxlength=\"200\" autocomplete=\"email\">"
        ));
        assert!(form.contains(
            "<input class=\"hp\" name=\"website\" tabindex=\"-1\" autocomplete=\"off\" aria-hidden=\"true\">"
        ));
        assert!(form.contains("<p class=\"st\" role=\"status\"></p>"));
        assert!(form.contains(&format!("privacy/\">{}</a>", c.form.privacy)));
        // With no script: the address, as a link, before the form.
        let plain = part.find("<p class=\"mail-plain\">").expect("the address");
        assert!(plain < part.find("<form ").unwrap());
        assert!(
            part[plain..].contains(&format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>")),
            "{}",
            l.code()
        );
    }
    let script = fs::read_to_string(web_dir().join("static/site.js")).unwrap();
    // The five fields go out as JSON. The form is cleared after a success and
    // nowhere else, and too many messages get their own answer.
    for field in ["topic:", "message:", "email:", "website:", "lang:"] {
        assert!(script.contains(field), "{field}");
    }
    assert!(
        script.contains("fetch(words.to, {")
            && script.contains("\"content-type\": \"application/json\"")
    );
    assert_eq!(script.matches("form.reset()").count(), 1);
    let reset = script.find("form.reset()").unwrap();
    assert!(script[..reset].ends_with("if (status >= 200 && status < 300) {\n        "));
    assert!(script.contains("status === 429"));
    assert!(!script.contains("innerHTML"));
}

/// The seven share buttons. All but the copy button are plain links, so they
/// work with no script; each carries the address of the page in its language.
#[test]
fn the_share_buttons_are_plain_links() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let start = html.find("<div class=\"share\"").unwrap();
        let share = &html[start..start + html[start..].find("</div>").unwrap()];
        let site = format!("https://srsendd.com/{}", l.dir());
        assert!(share.contains(&format!(
            "data-url=\"{site}\" data-text=\"{}\"",
            c.help.share
        )));
        let names: Vec<&str> = values(share, "aria-label");
        assert_eq!(
            names,
            [
                c.help.copy.as_str(),
                "WhatsApp",
                "Instagram",
                "TikTok",
                "X",
                c.help.more.as_str(),
                c.help.star.as_str()
            ],
            "{}",
            l.code()
        );
        // One button, which only the script can serve: hidden until then.
        assert_eq!(share.matches("<button ").count(), 1);
        assert!(share.contains("data-copy hidden><svg "));
        assert_eq!(share.matches("<a href=\"").count(), 6);
        let address = site.replace(':', "%3A");
        let hrefs: Vec<&str> = values(share, "href");
        assert!(hrefs[0].starts_with("https://wa.me/?text=") && hrefs[0].ends_with(&address));
        assert_eq!(hrefs[1], "https://www.instagram.com/");
        assert_eq!(hrefs[2], "https://www.tiktok.com/");
        assert!(
            hrefs[3].starts_with("https://x.com/intent/post?text=")
                && hrefs[3].ends_with(&format!("&amp;url={address}"))
        );
        assert!(
            hrefs[4].starts_with("mailto:?subject=srsendd&amp;body=")
                && hrefs[4].ends_with(&address)
        );
        assert_eq!(hrefs[5], "https://github.com/Sentrix-Group/srsendd");
        for href in &hrefs {
            assert!(!href.contains(' ') && !href.contains(','), "{href}");
        }
        // Every picture of a button is there, and the page says what happened.
        assert_eq!(share.matches("<svg ").count(), 7);
        assert!(html.contains("<p class=\"said\" aria-live=\"polite\"></p>"));
    }
}

/// The device boxes are tabs. With no script the boxes stay hidden and all
/// five panels show; nothing in the page hides a panel.
#[test]
fn the_device_boxes_are_tabs_and_every_panel_shows_without_a_script() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let part = section(&html, "devices");
        assert!(part.contains("<div class=\"w\" data-tabs>"));
        let list = part.split("<div class=\"boxes\" ").nth(1).unwrap();
        assert!(list.starts_with(&format!(
            "role=\"tablist\" aria-label=\"{}\" hidden>",
            c.devices.label
        )));
        let devices = ["android", "web", "terminal", "ios", "windows"];
        let tabs: Vec<&str> = list.split("<button ").skip(1).take(5).collect();
        assert_eq!(part.matches("role=\"tab\"").count(), 5);
        for (i, (tab, device)) in tabs.iter().zip(devices).enumerate() {
            assert!(
                tab.starts_with(&format!(
                    "type=\"button\" role=\"tab\" id=\"t-{device}\" aria-controls=\"p-{device}\" aria-selected=\"{}\" tabindex=\"{}\"",
                    i == 0,
                    if i == 0 { 0 } else { -1 }
                )),
                "{tab:.120}"
            );
            // Its picture is in the box, from its file.
            assert!(tab.contains("<svg ") && tab.contains("<b>"));
            let panel = panel(&html, device);
            assert!(panel.contains("<h3>") && !panel.starts_with("<div class=\"panel\" hidden"));
        }
        assert_eq!(part.matches("<div class=\"panel\" id=\"p-").count(), 5);
        // The button to the terminal is a link to its panel when there is no script.
        assert!(panel(&html, "windows").contains("href=\"#p-terminal\" data-go=\"terminal\""));
    }
    let module = fs::read_to_string(web_dir().join("site-wasm/src/lib.rs")).unwrap();
    for key in [
        "ArrowRight",
        "ArrowLeft",
        "[data-tabs] [role=tab]",
        "[data-tabs] .panel",
    ] {
        assert!(module.contains(key), "{key}");
    }
}

/// No picture lives in code: no SVG path, no `data:` picture and no encoded
/// file in the generator, the scripts, the style sheets or the texts. The
/// pictures are files in `assets/web`. The logo code is older and stays: it
/// also writes the drawables of the Android app.
#[test]
fn no_picture_is_drawn_in_code() {
    let older = ["art.rs", "pixels.rs", "brand.rs"];
    let mut seen = 0;
    for dir in ["site-gen/src", "site-wasm/src", "static", "content"] {
        for entry in fs::read_dir(web_dir().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let kind = name.rsplit('.').next().unwrap();
            if !["rs", "js", "css", "toml"].contains(&kind) || older.contains(&name.as_str()) {
                continue;
            }
            seen += 1;
            let text = fs::read_to_string(&path).unwrap();
            for drawn in [
                "<path",
                "<circle",
                "<polygon",
                "<polyline",
                " d=\"M",
                " d=\\\"M",
                "data:image",
                "base64",
            ] {
                assert!(!text.contains(drawn), "{dir}/{name} holds {drawn:?}");
            }
        }
    }
    assert!(seen > 20, "only {seen} files were read");
    // Every picture the pages use is a file, and a missing one stops the build by name.
    let missing = std::panic::catch_unwind(|| site_gen::render::svg("icons/none"));
    let message = missing.expect_err("a missing picture must stop the build");
    let message = message
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.starts_with("assets/web/icons/none.svg: "),
        "{message}"
    );
    let files = site_gen::pictures().unwrap();
    assert!(files.len() >= 37, "{} files in assets/web", files.len());
    for l in Lang::ALL {
        let html = page(l, &load(l).unwrap());
        // The inline pictures are the files, each with its name in this language.
        let c = load(l).unwrap();
        for label in [&c.hero.banner, &c.paths.alt] {
            assert_eq!(
                html.matches(&format!(">{label}</title>")).count(),
                2,
                "{label}"
            );
        }
        for step in &c.steps.items {
            assert!(
                html.contains(&format!("aria-label=\"{}\"", step.alt)),
                "{}",
                step.alt
            );
        }
        assert!(
            html.contains("<svg class=\"art-banner ban l\"")
                && html.contains("<svg class=\"art-banner ban d\"")
        );
        assert!(
            html.contains("<svg class=\"art-path ban l\"")
                && html.contains("<svg class=\"art-path ban d\"")
        );
    }
    // Motion stops for those who ask, and a picture shows in one theme only.
    let css = fs::read_to_string(web_dir().join("static/site.css")).unwrap();
    assert!(css.contains("@media (prefers-reduced-motion:reduce) {\n  *,*::before,*::after{animation:none!important;transition:none!important}"));
    assert!(css.contains(":root[data-theme=dark] .ban.l{display:none}"));
}

/// Android opens a link in the app by itself only when the site names the app
/// and the certificate it is signed with.
#[test]
fn the_site_names_the_android_apps_that_may_open_its_links() {
    let out = std::env::temp_dir().join(format!("srsendd-site-links-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    site_gen::generate(&out).unwrap();
    let text = fs::read_to_string(out.join(".well-known/assetlinks.json")).unwrap();
    fs::remove_dir_all(&out).unwrap();
    assert_eq!(text, site_gen::asset_links());
    let list: serde_json::Value = serde_json::from_str(&text).unwrap();
    let list = list.as_array().unwrap();
    let names: Vec<&str> = list
        .iter()
        .map(|e| e["target"]["package_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["id.sentrixgroup.srsendd", "id.sentrixgroup.srsendd.nightly"]
    );
    for entry in list {
        assert_eq!(
            entry["relation"],
            serde_json::json!(["delegate_permission/common.handle_all_urls"])
        );
        assert_eq!(entry["target"]["namespace"], "android_app");
        let prints = entry["target"]["sha256_cert_fingerprints"]
            .as_array()
            .unwrap();
        assert_eq!(prints.len(), 1);
        // 32 bytes in capital hex, with a colon between them: the form Android reads.
        let print = prints[0].as_str().unwrap();
        let bytes: Vec<&str> = print.split(':').collect();
        assert_eq!(bytes.len(), 32, "{print}");
        assert!(
            bytes.iter().all(|b| b.len() == 2
                && b.chars()
                    .all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c))),
            "{print}"
        );
    }
    // The nightly certificate is the one the nightly workflow checks every APK against.
    let root = web_dir().join("..");
    let nightly = fs::read_to_string(root.join(".github/workflows/nightly.yml")).unwrap();
    assert!(nightly.contains(&format!(
        "NIGHTLY_CERT_SHA256: \"{}\"",
        site_gen::ANDROID_APPS[1].1
    )));
    // The app asks Android to check, for this host alone: one that redirects cannot be checked.
    let manifest =
        fs::read_to_string(root.join("apps/android/app/src/main/AndroidManifest.xml")).unwrap();
    assert!(manifest.contains("<intent-filter android:autoVerify=\"true\">"));
    assert_eq!(manifest.matches("android:host=").count(), 1);
    assert!(manifest.contains("android:host=\"srsendd.com\""));
    // The page artifact keeps the folder, whose name starts with a dot.
    let pages = fs::read_to_string(root.join(".github/workflows/pages.yml")).unwrap();
    assert!(pages.contains("include-hidden-files: true"));
}

/// On an Android phone the receive page asks first: the app, the nightly app
/// or the browser. The address of an app keeps the ticket in front of the
/// last "#", and the address to fall back to has no ticket.
#[test]
fn the_receive_page_can_hand_a_link_to_the_android_app() {
    let js = fs::read_to_string(web_dir().join("static/app.js")).unwrap();
    assert!(js.contains("`intent://srsendd.com/r/#${ticket}#Intent;scheme=https;package=${name};S.browser_fallback_url=${encodeURIComponent("));
    assert!(js.contains("appAddress(ticket, \"id.sentrixgroup.srsendd\")"));
    assert!(js.contains("appAddress(ticket, \"id.sentrixgroup.srsendd.nightly\")"));
    assert!(
        js.contains("if (fromLink && /\\bAndroid\\b/.test(navigator.userAgent)) choose(fromLink);")
    );
    for l in Lang::ALL {
        let msg = load_app(l).unwrap().msg;
        for key in [
            "open_title",
            "open_note",
            "open_app",
            "open_nightly",
            "open_browser",
        ] {
            assert!(msg.get(key).is_some_and(|v| !v.is_empty()), "{key}");
        }
    }
}

/// Each guide: its own title, description and heading, real lists, a button
/// at the end, links to the other three, and the same page in the other language.
#[test]
fn the_guides_are_whole_in_both_languages() {
    let slugs = [
        "phone-to-laptop",
        "large-files",
        "airdrop-alternative",
        "without-internet",
    ];
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let found: Vec<&str> = c.guides.pages.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(found, slugs);
        for g in &c.guides.pages {
            let html = site_gen::render::guide(l, &c, g);
            let url = format!("https://srsendd.com/{}guide/{}/", l.dir(), g.slug);
            assert!(
                html.contains(&format!("<title>{}</title>", g.title)),
                "{url}"
            );
            assert!(html.contains(&format!("<link rel=\"canonical\" href=\"{url}\">")));
            assert!(html.contains(&format!("<h1>{}</h1>", g.heading)), "{url}");
            assert_eq!(html.matches("<h1>").count(), 1, "{url}");
            assert!(html.contains("<ol>\n<li>"), "{url}: no numbered list");
            assert!(!html.contains('•'), "{url}: a list as text");
            let main = html.split("<main").nth(1).unwrap();
            let main = main.split("</main>").next().unwrap();
            let go = main.split("<p class=\"go\">").nth(1).unwrap();
            let go = go.split("</p>").next().unwrap();
            assert_eq!(
                go.matches("<a class=\"btn").count(),
                g.buttons.len(),
                "{url}"
            );
            for href in values(go, "href") {
                assert!(
                    href.ends_with("app/")
                        || href.ends_with("/releases/latest")
                        || href == site_gen::render::apk_url(),
                    "{url}: {href}"
                );
            }
            for other in slugs.iter().filter(|s| **s != g.slug) {
                assert!(
                    main.contains(&format!("guide/{other}/\">")),
                    "{url}: {other}"
                );
            }
            assert!(!main.contains(&format!("guide/{}/\">", g.slug)), "{url}");
        }
    }
    // The table is as wide as the page and may break its words.
    let css = fs::read_to_string(web_dir().join("static/site.css")).unwrap();
    assert!(css.contains(".prose table{width:100%;border-collapse:collapse;table-layout:fixed;"));
}

/// The home page says what srsendd is in a form search engines read: true
/// facts only, no ratings. The other pages carry none.
#[test]
fn the_home_page_describes_the_app_for_search_engines() {
    for (url, html) in every_page() {
        let blocks: Vec<&str> = html
            .split("<script type=\"application/ld+json\">")
            .skip(1)
            .map(|b| b.split("</script>").next().unwrap())
            .collect();
        if url != "/" && url != "/id/" {
            assert!(blocks.is_empty(), "{url}");
            continue;
        }
        // The name of the site belongs to the root only.
        assert_eq!(blocks.len(), if url == "/" { 2 } else { 1 }, "{url}");
        if let Some(site) = blocks.get(1) {
            let site: serde_json::Value = serde_json::from_str(site).unwrap();
            assert_eq!(site["@type"], "WebSite");
            assert_eq!(site["name"], "srsendd");
            assert_eq!(site["url"], "https://srsendd.com/");
        }
        let about: serde_json::Value = serde_json::from_str(blocks[0]).unwrap();
        assert_eq!(about["@type"], "SoftwareApplication");
        assert_eq!(about["name"], "srsendd");
        assert_eq!(about["url"], format!("https://srsendd.com{url}"));
        assert_eq!(about["offers"]["price"], "0");
        assert_eq!(
            about["operatingSystem"],
            "Android, Linux, macOS, Windows, Web"
        );
        assert_eq!(
            about["sameAs"],
            serde_json::json!([
                "https://github.com/Sentrix-Group/srsendd",
                "https://crates.io/crates/srsendd"
            ])
        );
        assert_eq!(
            about["publisher"],
            serde_json::json!({
                "@type": "Organization",
                "name": "Sentrix Group",
                "legalName": "PT Sentrix Teknologi Digital",
                "url": "https://sentrixgroup.id/",
                "email": "hello@sentrixgroup.id",
            })
        );
        assert_eq!(about["license"].as_array().unwrap().len(), 2);
        assert!(about.get("aggregateRating").is_none() && about.get("review").is_none());
        // Data is no script: the policy still allows no inline code.
        assert!(!html.contains("unsafe-inline"), "{url}");
    }
    // Every public page is in the sitemap; a link to receive is not one.
    let sitemap = site_gen::sitemap().unwrap();
    for (url, html) in every_page() {
        let listed = sitemap.contains(&format!("<loc>https://srsendd.com{url}</loc>"));
        let hidden = html.contains("name=\"robots\" content=\"noindex\"");
        assert_eq!(listed, !hidden, "{url}");
        assert_eq!(hidden, url.ends_with("/r/"), "{url}");
    }
}

/// The files for programs: the list of pages, the feed of releases and the key.
#[test]
fn the_site_has_its_page_list_its_feed_and_its_key() {
    let llms = site_gen::llms().unwrap();
    let c = load(Lang::En).unwrap();
    assert!(llms.starts_with(&format!("# srsendd\n\n> {}\n", c.meta.description)));
    for g in &c.guides.pages {
        let line = format!("- [{}](https://srsendd.com/guide/{}/): ", g.heading, g.slug);
        assert!(llms.contains(&line), "{}", g.slug);
    }
    assert!(!llms.contains("/r/"));
    for head in ["## Pages", "## Guides", "## Project"] {
        assert!(llms.contains(head), "{head}");
    }

    let feed = site_gen::feed().unwrap();
    for version in ["0.1.0", "0.1.1", "0.2.0"] {
        assert!(feed.contains(&format!("<title>srsendd {version}</title>")));
        assert!(feed.contains(&format!("/releases/tag/v{version}\"/>")));
    }
    assert!(!feed.contains("Unreleased"));
    assert!(feed.contains("<updated>2026-12-24T00:00:00Z</updated>"));
    // Well formed: every tag closes in order, and no text holds a bare "&" or "<".
    let mut open = Vec::new();
    for piece in feed.split('<').skip(2) {
        let (tag, text) = piece.split_once('>').unwrap();
        assert!(!text.contains('&') || text.contains("&amp;") || text.contains("&lt;"));
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name.to_string()), "{tag}");
        } else if !tag.ends_with('/') {
            open.push(tag.split(' ').next().unwrap().to_string());
        }
    }
    assert!(open.is_empty(), "{open:?}");

    let key = site_gen::INDEXNOW_KEY;
    assert!(key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()));
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("build-key");
    let _ = fs::remove_dir_all(&out);
    generate(&out).unwrap();
    assert_eq!(
        fs::read_to_string(out.join(format!("{key}.txt"))).unwrap(),
        key
    );
    assert!(out.join("llms.txt").exists() && out.join("feed.xml").exists());
    // The social picture has a new address; the old ones still give the same file.
    for old in ["assets/social.png", "assets/og.png"] {
        assert_eq!(
            fs::read(out.join(old)).unwrap(),
            fs::read(out.join(site_gen::render::SOCIAL_IMAGE)).unwrap()
        );
    }
    // The home pages name the feed.
    for l in Lang::ALL {
        let home = fs::read_to_string(out.join(l.dir()).join("index.html")).unwrap();
        assert!(home.contains(
            "<link rel=\"alternate\" type=\"application/atom+xml\" href=\"https://srsendd.com/feed.xml\">"
        ));
    }
}
