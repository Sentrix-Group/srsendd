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
    }
    for l in Lang::ALL {
        for route in app::ROUTES {
            let html = app::page(l, &load_app(l).unwrap(), &load(l).unwrap().footer, route);
            files.push((format!("{}{route}/index.html", l.dir()), html));
        }
    }
    for (from, to) in ASSETS {
        if !to.ends_with(".woff2") && !to.ends_with(".txt") && !to.ends_with(".png") {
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
            let allowed = [
                "github.com/Sentrix-Group/srsendd",
                "sentrixgroup.id",
                // The footer credits the two projects srsendd is built with.
                "github.com/n0-computer/iroh",
                "reliakit.satyakwok.dev",
                "srsendd.com",
                // Named in the app pages' connect-src: the relays.
                "relay-jkt.sentrixgroup.id",
                "relay.sentrixgroup.id",
            ]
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
        assert!(text.contains(&format!("<p class=\"built\">{} <a href=\"https://github.com/n0-computer/iroh\">iroh</a> {} <a href=\"{}>reliakit</a></p>", want.0, if id { "dan" } else { "and" }, want.1)), "{name}");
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
        .chain(SCREENS.map(|s| format!("assets/screens/{s}.png")));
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
    let sitemap = site_gen::sitemap();
    for page in [
        "https://srsendd.com/",
        "https://srsendd.com/id/",
        "https://srsendd.com/privacy/",
        "https://srsendd.com/id/privacy/",
        "https://srsendd.com/app/",
        "https://srsendd.com/id/app/",
        "https://srsendd.com/licenses/",
        "https://srsendd.com/id/licenses/",
    ] {
        assert!(sitemap.contains(&format!("<loc>{page}</loc>")), "{page}");
    }
    assert_eq!(sitemap.matches("<url>").count(), 8);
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
    for i in 0..count {
        let entry = &ico[6 + 16 * i..22 + 16 * i];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let at = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        assert_eq!(&ico[at..at + 8], b"\x89PNG\r\n\x1a\n");
        assert!(at + size <= ico.len());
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
    for (path, expected) in site_gen::brand::files() {
        let actual = fs::read_to_string(root.join(&path))
            .unwrap_or_else(|_| panic!("{path} is missing: run `cargo run -p site-gen -- brand`"));
        assert_eq!(
            actual, expected,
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
    let sitemap = site_gen::sitemap();
    assert!(sitemap.contains("/licenses/") && sitemap.contains("/id/licenses/"));
}

#[test]
fn the_main_hero_button_opens_the_web_app_and_how_it_works_is_second() {
    for (lang, label, href, download, note, get, faq) in [
        (
            Lang::En,
            "Open the web app",
            "app/",
            "Download",
            "The web app runs in your browser. It needs internet and is slower, up to 2 MB per second.",
            "Download for Android",
            "The web app is the exception: it always needs internet.",
        ),
        (
            Lang::Id,
            "Buka aplikasi web",
            "app/",
            "Unduh",
            "Aplikasi web jalan di browser. Butuh internet dan lebih lambat, sampai 2 MB per detik.",
            "Unduh untuk Android",
            "Kecuali aplikasi web, yang selalu butuh internet.",
        ),
    ] {
        let html = page(lang, &load(lang).unwrap());
        let links = html
            .split("<p class=\"hero-links\">")
            .nth(1)
            .and_then(|rest| rest.split("</p>").next())
            .expect("hero links");
        let first = links.find("href=\"").expect("first link");
        let second = links[first + 1..].find("href=\"").expect("second link") + first + 1;
        assert!(
            links[first..].starts_with(&format!("href=\"{href}\"")),
            "{}: {}",
            lang.code(),
            &links[first..first + 30]
        );
        assert!(links[..second].contains(label), "{}", lang.code());
        assert!(links[second..].contains("#how"), "{}", lang.code());
        // The web app is offered once, in the hero. The nav button leads to
        // the downloads, and the note and the command follow the hero buttons.
        assert_eq!(
            html.matches(&format!("{label} <span aria-hidden")).count()
                + html.matches(&format!(">{label}</a>")).count(),
            1,
            "{}",
            lang.code()
        );
        assert!(
            html.contains(&format!(
                "<a class=\"pill pill-solid\" href=\"#cli\">{download}</a>"
            )),
            "{}",
            lang.code()
        );
        assert!(html.contains("<section id=\"cli\""));
        // The note says what the web app needs, and the question about internet too.
        assert!(
            html.contains(&format!("<p class=\"hero-note\">{note}")),
            "{}",
            lang.code()
        );
        assert!(html.contains(&format!("{faq}</p>")), "{}", lang.code());
        // The Android section has a way to get the app: the page of the latest release.
        let android = html
            .split("<section id=\"android\"")
            .nth(1)
            .and_then(|rest| rest.split("</section>").next())
            .expect("the Android section");
        assert!(
            android.contains(&format!(
                "href=\"https://github.com/Sentrix-Group/srsendd/releases/latest\">{get}</a>"
            )),
            "{}",
            lang.code()
        );
        let at = |needle: &str| html.find(needle).expect(needle);
        assert!(
            at("class=\"hero-links\"") < at("class=\"hero-note\"")
                && at("class=\"hero-note\"") < at("class=\"command\"")
        );
    }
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
fn the_language_switch_is_id_then_en_on_every_page_with_one_link() {
    for (url, html) in every_page() {
        assert_eq!(
            html.matches("data-lang=").count(),
            1,
            "{url}: one a[data-lang]"
        );
        let here = if url.starts_with("/id/") { "id" } else { "en" };
        // The app pages have the menu: a pill with the code of the language,
        // and both languages by name, English first. The other pages get it
        // with the new home page.
        if url.contains("/app/") || url.contains("/r/") {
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
            continue;
        }
        let switch = html
            .split("<span class=\"lang-switch\">")
            .nth(1)
            .and_then(|rest| rest.split("</span></span>").next())
            .unwrap_or_else(|| panic!("{url}: no switch"));
        let id = switch
            .find(">ID<")
            .unwrap_or_else(|| panic!("{url}: no ID"));
        let en = switch
            .find(">EN<")
            .unwrap_or_else(|| panic!("{url}: no EN"));
        assert!(id < en, "{url}: ID comes first in both languages");
        let (now, go, name) = if here == "id" {
            ("ID", "EN", "English")
        } else {
            ("EN", "ID", "Bahasa Indonesia")
        };
        assert!(
            switch.contains(&format!("lang=\"{here}\" aria-current=\"true\">{now}</b>")),
            "{url}: the current language is bold text with aria-current"
        );
        assert!(
            switch.contains(&format!("aria-label=\"{name}\">{go}</a>"))
                && switch.contains(&format!("hreflang=\"{}\"", go.to_lowercase())),
            "{url}: the link names the other language"
        );
        assert!(!html.contains("Bahasa Indonesia</a>") && !html.contains(">English</a>"));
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

/// The landing page offers the files of the latest release, in both languages, and no
/// text still says that nothing is released.
#[test]
fn the_landing_page_has_the_download_buttons_and_no_text_says_not_released() {
    let latest = "https://github.com/Sentrix-Group/srsendd/releases/latest";
    for l in Lang::ALL {
        let html = page(l, &load(l).unwrap());
        for file in [
            "srsendd-x86_64-pc-windows-msvc.zip",
            "srsendd-x86_64-unknown-linux-musl.tar.gz",
            "srsendd-aarch64-unknown-linux-musl.tar.gz",
        ] {
            let link = format!(r#"href="{latest}/download/{file}" rel="noopener""#);
            assert!(html.contains(&link), "{}: no link to {file}", l.code());
        }
        // The app's file name carries the version, so its button goes to the release page.
        assert!(
            html.contains(&format!(
                r#"class="cta cta-line" href="{latest}" rel="noopener""#
            )),
            "{}: no link to the release page",
            l.code()
        );
        assert!(
            html.contains(&format!("{latest}/download/install.sh")),
            "{}",
            l.code()
        );
        assert!(
            html.contains(&format!("{latest}/download/install.ps1")),
            "{}",
            l.code()
        );
        // No claim that there is no release, and no install command that does not exist.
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
        // Mac users are sent to the web app.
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

#[test]
fn the_four_screens_are_shown_with_their_real_size_a_caption_and_alt_text() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        assert_eq!(c.android.screens.len(), SCREENS.len());
        let html = page(l, &c);
        let part = section(&html, "android");
        let tags = images(part);
        assert_eq!(tags.len(), SCREENS.len(), "{}", l.code());
        assert_eq!(part.matches("<figcaption").count(), SCREENS.len());
        for ((tag, name), screen) in tags.iter().zip(SCREENS).zip(&c.android.screens) {
            let tag = format!(" {tag}");
            assert!(values(&tag, "src")[0].ends_with(&format!("assets/screens/{name}.png")));
            assert!(
                values(&tag, "alt")[0].len() > 20,
                "{name}: the alt text says what is shown"
            );
            assert!(!screen.caption.is_empty());
            // The PNG header: width and height are the two numbers after "IHDR".
            let bytes = fs::read(web_dir().join(format!("static/screens/{name}.png"))).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{name}");
            let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(values(&tag, "width")[0], number(16).to_string(), "{name}");
            assert_eq!(values(&tag, "height")[0], number(20).to_string(), "{name}");
        }
    }
}

#[test]
fn the_comparison_scrolls_inside_its_own_box_and_links_to_no_other_product() {
    let css = fs::read_to_string(web_dir().join("static/site.css")).unwrap();
    assert!(css.contains(".table-box { overflow-x: auto; }"));
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let part = section(&html, "compare");
        // One table, and it is inside the box that scrolls.
        assert_eq!(html.matches("<table").count(), 1, "{}", l.code());
        let boxed = part.split("<div class=\"table-box\"").nth(1).unwrap();
        assert!(boxed.contains("<table>") && boxed.contains("tabindex=\"0\""));
        assert!(boxed.find("</table>").unwrap() < boxed.find("</div>").unwrap());
        assert!(
            !part.contains("<a "),
            "{}: a link in the comparison",
            l.code()
        );
        assert_eq!(c.compare.rows.len(), 4);
        assert_eq!(c.compare.rows[3].name, "srsendd");
        for row in &c.compare.rows {
            assert_eq!(row.cells.len(), c.compare.columns.len(), "{}", row.name);
        }
    }
    // No address of another product anywhere on the site.
    for (name, text) in output() {
        let text = text.to_lowercase();
        for host in [
            "localsend.org",
            "whatsapp.com",
            "android.com",
            "google.com",
            "schollz",
        ] {
            assert!(!text.contains(host), "{name}: {host}");
        }
    }
}

#[test]
fn the_new_parts_are_on_the_page_in_both_languages() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        assert!(html.contains(&format!(
            "<p class=\"proof wide\"><strong>{}</strong>",
            c.proof.value
        )));
        let proof = html.find("class=\"proof wide\"").unwrap();
        assert!(
            html.find("id=\"top\"").unwrap() < proof && proof < html.find("id=\"how\"").unwrap()
        );
        // The four questions that were there stay first, in their order.
        assert_eq!(c.faq.items.len(), 14, "{}", l.code());
        assert_eq!(html.matches("<details>").count(), 14);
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
        let about = section(&html, "about");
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
        assert!(
            html.contains("assets/footer.css\">"),
            "{url}: no footer.css"
        );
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
        let heads = if id {
            ["Produk", "Proyek", "Legal", "Kontak"]
        } else {
            ["Product", "Project", "Legal", "Contact"]
        };
        let found: Vec<&str> = footer
            .split("<p class=\"footer-head\">")
            .skip(1)
            .map(|rest| rest.split("</p>").next().unwrap())
            .collect();
        assert_eq!(found, heads, "{url}");
        let groups: Vec<&str> = footer
            .split("<div class=\"footer-group\">")
            .skip(1)
            .collect();
        let items = |group: &str| -> Vec<String> {
            let list = group.split("</ul>").next().unwrap();
            list.split("<li>")
                .skip(1)
                .map(|i| i.split("</li>").next().unwrap().to_string())
                .collect()
        };
        let texts = if id {
            (
                [
                    "Aplikasi web",
                    "Unduh",
                    "Build nightly",
                    "Catatan perubahan",
                ],
                "untuk uji coba, bisa rusak",
                ["GitHub", "Relay sendiri", "Keamanan"],
                ["Privasi", "Lisensi open source"],
                "MIT atau Apache-2.0",
            )
        } else {
            (
                ["Web app", "Download", "Nightly builds", "Changelog"],
                "for testing, may be broken",
                ["GitHub", "Run your own relay", "Security"],
                ["Privacy", "Open source licences"],
                "MIT or Apache-2.0",
            )
        };
        let product = items(groups[0]);
        assert_eq!(product.len(), 4, "{url}");
        assert!(
            product[0].contains(&format!("app/\">{}</a>", texts.0[0])),
            "{url}"
        );
        assert_eq!(
            product[1],
            format!("<a href=\"{repo}/releases/latest\">{}</a>", texts.0[1])
        );
        assert_eq!(
            product[2],
            format!(
                "<a href=\"{repo}/releases/tag/nightly\">{}</a> ({})",
                texts.0[2], texts.1
            )
        );
        assert_eq!(
            product[3],
            format!(
                "<a href=\"{repo}/blob/main/CHANGELOG.md\">{}</a>",
                texts.0[3]
            )
        );
        assert_eq!(
            items(groups[1]),
            [
                format!("<a href=\"{repo}\">{}</a>", texts.2[0]),
                format!(
                    "<a href=\"{repo}/blob/main/deploy/relay/README.md\">{}</a>",
                    texts.2[1]
                ),
                format!(
                    "<a href=\"{repo}/blob/main/SECURITY.md\">{}</a>",
                    texts.2[2]
                ),
            ],
            "{url}"
        );
        let legal = items(groups[2]);
        assert_eq!(legal.len(), 3, "{url}");
        assert!(
            legal[0].ends_with(&format!("privacy/\">{}</a>", texts.3[0])),
            "{url}"
        );
        assert!(
            legal[1].ends_with(&format!("licenses/\">{}</a>", texts.3[1])),
            "{url}"
        );
        assert_eq!(legal[2], texts.4, "{url}");
        assert_eq!(
            items(groups[3]),
            // On the app pages the address breaks after the "@" or not at all.
            [if url.contains("/app/") || url.contains("/r/") {
                format!(
                    "<a href=\"mailto:{EMAIL}\"><span class=\"mail\">{}</span></a>",
                    EMAIL.replacen('@', "@<wbr>", 1)
                )
            } else {
                format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>")
            }],
            "{url}"
        );
        // One link a line: no list item holds two links.
        for group in &groups {
            for item in items(group) {
                assert!(item.matches("<a ").count() <= 1, "{url}: {item}");
            }
        }
        // The bottom row: the mark and the year, the credits under it, the switch last.
        let bottom = footer
            .split("<div class=\"footer-bottom\">")
            .nth(1)
            .unwrap();
        let mark = bottom.find("sentrix-group-dark.svg").unwrap();
        let line = bottom.find("© 2026 Sentrix Group").unwrap();
        let built = bottom.find("<p class=\"built\">").unwrap();
        assert!(mark < line && line < built, "{url}");
        assert!(
            bottom.contains("https://github.com/n0-computer/iroh")
                && bottom.contains(">reliakit</a>")
        );
        // The app has one theme; every other page has the switch, after the credits.
        let app = url.contains("/app/") || url.contains("/r/");
        match bottom.find("data-theme-switch") {
            Some(at) => assert!(!app && at > built, "{url}"),
            None => assert!(app, "{url}: no theme switch"),
        }
    }
    assert_eq!(seen, 10);
    let css = fs::read_to_string(web_dir().join("static/footer.css")).unwrap();
    assert!(css.contains(
        ".footer-groups { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));"
    ));
    assert!(css.contains("  .footer-groups { grid-template-columns: repeat(4, minmax(0, 1fr)); }"));
}

/// What is released carries no "soon"; what is not built keeps it.
#[test]
fn soon_is_only_on_what_is_not_built_yet() {
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let chip = format!("<span class=\"soon\">{}</span>", c.hero.soon);
        // The command line and the app are released.
        assert!(
            html.contains("<code>srsendd send ./photos</code></div>"),
            "{}",
            l.code()
        );
        assert!(html.contains(&format!("<figcaption>{}</figcaption>", c.card.preview)));
        // Comparing the security pattern, and short codes, are not built.
        assert!(html.contains(&format!("{} {chip}</span></div>", c.card.compare)));
        let short_codes = &c.why.items[1];
        assert_eq!(short_codes.soon, Some(true));
        assert!(html.contains(&format!("{} {chip}</h3>", short_codes.title)));
        assert_eq!(html.matches("class=\"soon\"").count(), 2, "{}", l.code());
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

/// On a narrow screen each row of the comparison is a card, so every cell names its column.
#[test]
fn the_comparison_cells_name_their_column_for_the_narrow_cards() {
    let css = fs::read_to_string(web_dir().join("static/site.css")).unwrap();
    assert!(css.contains("@media (max-width: 37.5em) {\n  .table-box table { min-width: 0; }"));
    assert!(css.contains(".table-box td::before { content: attr(data-label);"));
    for l in Lang::ALL {
        let c = load(l).unwrap();
        let html = page(l, &c);
        let part = section(&html, "compare");
        for row in &c.compare.rows {
            for (cell, column) in row.cells.iter().zip(&c.compare.columns) {
                assert!(
                    part.contains(&format!("<td data-label=\"{column}\">{cell}</td>")),
                    "{}: {} / {column}",
                    l.code(),
                    row.name
                );
            }
        }
        assert_eq!(part.matches("<td data-label=").count(), 16);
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
    // The other pages keep their footer: its own width, and no rule for the address.
    let footer = fs::read_to_string(web_dir().join("static/footer.css")).unwrap();
    assert!(footer.contains(".footer-inner { width: 100%; max-width: 1200px;"));
    assert!(!footer.contains(".mail"));
}
