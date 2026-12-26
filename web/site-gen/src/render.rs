//! The page template, shared by every language.

use crate::art::{self, Icon};
use crate::content::{Content, Footer, Licenses, Privacy};

const REPO: &str = "https://github.com/Sentrix-Group/srsendd";
/// The page of the latest release, where the downloads are.
const LATEST: &str = "https://github.com/Sentrix-Group/srsendd/releases/latest";

/// Where questions go. Shown as text and as a `mailto:` link.
pub const EMAIL: &str = "hello@sentrixgroup.id";

/// The screens of the Android app, in the order of the content files, 720 by 1465.
pub const SCREENS: [&str; 4] = ["home", "incoming", "receiving", "done"];
const SCREEN_SIZE: (u32, u32) = (720, 1465);

/// Segments of the progress bar in the hero card.
const SEGMENTS: usize = 24;

/// Where the site is published. Canonical links, language alternates, the
/// sitemap and social previews need full URLs; the pages themselves link
/// relatively.
pub const SITE: &str = "https://srsendd.com/";

/// The picture shown when a page is shared, 1200 by 630.
pub const SOCIAL_IMAGE: &str = "assets/og.png";

/// A language the site is published in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// English, at `/`.
    En,
    /// Indonesian, at `/id/`.
    Id,
}

impl Lang {
    /// All languages.
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Id];

    /// The `lang` attribute value.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }

    /// The language's name in itself, which is what the link to it says.
    pub fn native(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Id => "Bahasa Indonesia",
        }
    }

    /// Directory of the page below the site root.
    pub fn dir(self) -> &'static str {
        match self {
            Lang::En => "",
            Lang::Id => "id/",
        }
    }

    /// Relative path from this page back to the site root. The site may be
    /// served below a path, so no link starts with `/`.
    fn root(self) -> &'static str {
        match self {
            Lang::En => "./",
            Lang::Id => "../",
        }
    }

    /// The `og:locale` value.
    pub fn locale(self) -> &'static str {
        match self {
            Lang::En => "en_US",
            Lang::Id => "id_ID",
        }
    }

    fn other(self) -> Lang {
        match self {
            Lang::En => Lang::Id,
            Lang::Id => Lang::En,
        }
    }
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A line icon on a 24 by 24 grid.
fn line_icon(size: u8, path: &str) -> String {
    format!(
        r#"<svg width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{path}</svg>"#
    )
}

/// The chip on whatever is not built yet.
fn soon(c: &Content, on: Option<bool>) -> String {
    if on == Some(true) {
        format!(r#" <span class="soon">{}</span>"#, esc(&c.hero.soon))
    } else {
        String::new()
    }
}

const BAND: &str = r#"<div class="band" aria-hidden="true"></div>"#;

fn heading(title: &str, lead: &str) -> String {
    format!(
        "<h2>{}</h2>\n<p class=\"section-lead mute\">{}</p>\n",
        esc(title),
        esc(lead)
    )
}

/// `root` leads back to the site root, `sub` is the page below a language directory.
fn head(lang: Lang, root: &str, sub: &str, title: &str, description: &str) -> String {
    let alternates: String = Lang::ALL
        .iter()
        .map(|l| {
            format!(
                "<link rel=\"alternate\" hreflang=\"{}\" href=\"{SITE}{}{sub}\">\n",
                l.code(),
                l.dir()
            )
        })
        .collect();
    let url = format!("{SITE}{}{sub}", lang.dir());
    let image = format!("{SITE}{SOCIAL_IMAGE}");
    let locale = lang.locale();
    let other_locale = lang.other().locale();
    format!(
        r#"<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'">
<script src="{root}assets/lang-init.js"></script>
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{url}">
<link rel="icon" href="{root}favicon.ico" sizes="48x48">
<link rel="icon" href="{root}assets/favicon-32.png" sizes="32x32" type="image/png">
<link rel="icon" href="{root}assets/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="{root}assets/apple-touch-icon.png">
{alternates}<link rel="alternate" hreflang="x-default" href="{SITE}{sub}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="srsendd">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{url}">
<meta property="og:locale" content="{locale}">
<meta property="og:locale:alternate" content="{other_locale}">
<meta property="og:image" content="{image}">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="{title}">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{title}">
<meta name="twitter:description" content="{description}">
<meta name="twitter:image" content="{image}">
<meta name="twitter:image:alt" content="{title}">
<link rel="preload" href="{root}assets/fonts/inter-latin.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="{root}assets/fonts/inter-tight-latin.woff2" as="font" type="font/woff2" crossorigin>
<script src="{root}assets/theme-init.js"></script>
<link rel="stylesheet" href="{root}assets/tokens.css">
<link rel="stylesheet" href="{root}assets/site.css">
<link rel="stylesheet" href="{root}assets/footer.css">
<script type="module" src="{root}assets/boot.js"></script>
</head>"#,
        title = esc(title),
        description = esc(description),
    )
}

/// The language switch "ID | EN", in the same order in both languages. The current
/// language is plain bold text; the other one is the only `a[data-lang]` of the page
/// (the scripts find it that way) and carries the full name of its language.
pub fn lang_switch(lang: Lang, href: &str) -> String {
    let other = lang.other();
    let now = format!(
        "<b class=\"lang-now\" lang=\"{}\" aria-current=\"true\">{}</b>",
        lang.code(),
        lang.code().to_uppercase()
    );
    let go = format!(
        "<a class=\"lang-go\" href=\"{href}\" hreflang=\"{c}\" lang=\"{c}\" data-lang=\"{c}\" aria-label=\"{name}\">{label}</a>",
        c = other.code(),
        name = other.native(),
        label = other.code().to_uppercase()
    );
    let (first, second) = match lang {
        Lang::Id => (now, go),
        Lang::En => (go, now),
    };
    format!(
        "<span class=\"lang-switch\">{first}<span class=\"lang-sep\" aria-hidden=\"true\">|</span>{second}</span>"
    )
}

/// A picture of the site that takes its colour from the page or is moved by
/// the stylesheet: read from `assets/web/<name>.svg` and put into the page as it
/// is. Pictures live in files, never in this code. A missing file stops the
/// build and names itself.
pub fn svg(name: &str) -> String {
    let path = crate::web_dir()
        .join("../assets/web")
        .join(format!("{name}.svg"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("assets/web/{name}.svg: {e}"))
        .trim()
        .to_string()
}

/// The language menu: a pill with the code of the current language that opens
/// a list of both, by their own names, English first. It opens without a
/// script. The other language is the only `a[data-lang]` of the page (the
/// scripts find it that way); the current one is text.
pub fn lang_menu(lang: Lang, href: &str) -> String {
    let entry = |l: Lang| {
        if l == lang {
            format!(
                "<li><span class=\"lang-now\" lang=\"{c}\" aria-current=\"true\">{name}</span></li>",
                c = l.code(),
                name = l.native()
            )
        } else {
            format!(
                "<li><a class=\"lang-go\" href=\"{href}\" hreflang=\"{c}\" lang=\"{c}\" data-lang=\"{c}\">{name}</a></li>",
                c = l.code(),
                name = l.native()
            )
        }
    };
    format!(
        "<details class=\"lang-menu\"><summary aria-label=\"{name}\"><span class=\"lang-pill\">{code}{arrow}</span></summary><ul>{en}{id}</ul></details>",
        name = lang.native(),
        code = lang.code().to_uppercase(),
        arrow = svg("icons/chevron-down"),
        en = entry(Lang::En),
        id = entry(Lang::Id),
    )
}

fn header(lang: Lang, c: &Content) -> String {
    let n = &c.nav;
    let other = lang.other();
    let star = line_icon(
        16,
        r#"<path d="M12 2l3 6.5 7 .8-5.2 4.7 1.5 7L12 17.5 5.7 21l1.5-7L2 9.3l7-.8z"/>"#,
    );
    format!(
        r##"<header class="header wide">
<a class="brand" href="#top">{logo}<span>srsendd</span></a>
<button type="button" class="pill pill-line menu-button" popovertarget="menu">{menu_icon}{menu}</button>
<nav class="nav" id="menu" popover aria-label="{label}">
<a href="#how">{how}</a>
<a href="#why">{security}</a>
<a href="#status">{status}</a>
<a href="#faq">{faq}</a>
{switch}
<a class="pill pill-line" href="{REPO}">{star_icon}{star_text}</a>
<a class="pill pill-solid" href="#cli">{download}</a>
</nav>
</header>
"##,
        logo = art::logo().svg_inline(r#"class="brand-logo" aria-hidden="true""#),
        menu_icon = line_icon(16, r#"<path d="M4 7h16M4 12h16M4 17h16"/>"#),
        menu = esc(&n.menu),
        label = esc(&n.label),
        how = esc(&n.how),
        security = esc(&n.security),
        status = esc(&n.status),
        faq = esc(&n.faq),
        switch = lang_switch(lang, &format!("{}{}", lang.root(), other.dir())),
        star_icon = star,
        star_text = esc(&n.star),
        download = esc(&n.download),
    )
}

fn card(c: &Content) -> String {
    let k = &c.card;
    let segments = "<i></i>".repeat(SEGMENTS);
    let states = |a: &str, b: &str, d: &str| {
        format!(
            r#"<span class="on-incoming">{}</span><span class="on-receiving">{}</span><span class="on-received">{}</span>"#,
            esc(a),
            esc(b),
            esc(d)
        )
    };
    format!(
        r#"<figure class="hero-card">
<div class="card" data-card data-state="incoming" data-total-mb="414" role="group" aria-label="{label}">
{BAND}
<div class="card-head"><strong class="stack">{titles}</strong><span class="path">{path}</span></div>
<ul class="files">
<li><span>{folder}</span><span class="size">{folder_size}</span></li>
<li><span>{file}</span><span class="size">{file_size}</span></li>
</ul>
<div class="compare">{pattern}<span>{compare}{chip}</span></div>
<div class="card-foot stack">
<div class="on-incoming ask"><span class="ask-text">{nothing}</span><span class="fake-button">{decline}</span><span class="fake-button fake-solid">{accept}</span></div>
<div class="progress">
<div class="bar" aria-hidden="true">{segments}</div>
<p class="on-receiving count"><span data-mb>0 MB / 414 MB</span><span data-percent>0%</span></p>
<p class="on-received saved">{saved}</p>
</div>
</div>
</div>
<figcaption>{preview}</figcaption>
</figure>
"#,
        label = esc(&k.label),
        titles = states(&k.incoming, &k.receiving, &k.received),
        path = esc(&k.path),
        folder = esc(&k.folder),
        folder_size = esc(&k.folder_size),
        file = esc(&k.file),
        file_size = esc(&k.file_size),
        pattern = art::security_pattern().svg_inline(&format!(
            r#"class="pattern" role="img" aria-label="{}""#,
            esc(&k.pattern)
        )),
        compare = esc(&k.compare),
        nothing = esc(&k.nothing),
        decline = esc(&k.decline),
        accept = esc(&k.accept),
        saved = esc(&k.saved),
        preview = esc(&k.preview),
        chip = soon(c, Some(true)),
    )
}

fn hero(c: &Content) -> String {
    let h = &c.hero;
    let flyers: String = (1..=3)
        .map(|i| format!(r#"<span class="fly fly-{i}"><i></i><b></b></span>"#))
        .collect();
    format!(
        r##"<section id="top" class="hero wide">
<div class="hero-copy">
<h1><span class="h1-first">{before} {logo}</span> <span>{after}</span></h1>
<p class="lead">{lead}</p>
<p class="hero-links"><a class="cta cta-solid" href="app/">{app} <span aria-hidden="true">→</span></a><a class="cta cta-line" href="#how">{how}</a></p>
<p class="hero-note">{note}</p>
<div class="command"><span class="prompt" aria-hidden="true">$</span><code>srsendd send ./photos</code></div>
</div>
{card}</section>
<div class="stage">
<div class="strip" role="img" aria-label="{strip}">{flyers}<span class="fly drop"><i></i><b></b></span><span class="ground"></span></div>
</div>
"##,
        before = esc(&h.title_before),
        logo = art::logo().svg_inline(r#"class="h1-logo" aria-hidden="true""#),
        after = esc(&h.title_after),
        lead = esc(&h.lead),
        app = esc(&h.app),
        note = esc(&h.note),
        how = esc(&h.how),
        card = card(c),
        strip = esc(&h.strip),
    )
}

fn stats(c: &Content) -> String {
    let items: String = c
        .stats
        .iter()
        .map(|s| {
            format!(
                "<li><p class=\"number\">{}</p><p class=\"mute\">{}</p></li>\n",
                esc(&s.value),
                esc(&s.text)
            )
        })
        .collect();
    format!("<ul class=\"stats wide\">\n{items}</ul>\n")
}

/// One measured transfer, under the hero.
fn proof(c: &Content) -> String {
    format!(
        "<p class=\"proof wide\"><strong>{}</strong> <span class=\"mute\">{}</span></p>\n",
        esc(&c.proof.value),
        esc(&c.proof.text)
    )
}

fn android(lang: Lang, c: &Content) -> String {
    let (width, height) = SCREEN_SIZE;
    let screens: String = c
        .android
        .screens
        .iter()
        .zip(SCREENS)
        .map(|(s, file)| {
            format!(
                "<li><figure><img src=\"{}assets/screens/{file}.png\" width=\"{width}\" height=\"{height}\" alt=\"{}\" loading=\"lazy\"><figcaption class=\"mute\">{}</figcaption></figure></li>\n",
                lang.root(),
                esc(&s.alt),
                esc(&s.caption)
            )
        })
        .collect();
    format!(
        "<section id=\"android\" class=\"section wide\">\n<h2>{}</h2>\n<ul class=\"screens\">\n{screens}</ul>\n<p class=\"android-get\"><a class=\"cta cta-solid\" href=\"{LATEST}\">{}</a></p>\n</section>\n",
        esc(&c.android.title),
        esc(&c.android.download)
    )
}

/// The table scrolls inside its own box, so that it never widens the page.
fn compare(c: &Content) -> String {
    let k = &c.compare;
    let columns: String = k
        .columns
        .iter()
        .map(|t| format!("<th scope=\"col\">{}</th>", esc(t)))
        .collect();
    let rows: String = k
        .rows
        .iter()
        .map(|r| {
            // Each cell carries its column's name: a narrow screen shows the row
            // as a card and puts that name before the answer.
            let cells: String = r
                .cells
                .iter()
                .zip(&k.columns)
                .map(|(t, column)| format!("<td data-label=\"{}\">{}</td>", esc(column), esc(t)))
                .collect();
            format!("<tr><th scope=\"row\">{}</th>{cells}</tr>\n", esc(&r.name))
        })
        .collect();
    format!(
        "<section id=\"compare\" class=\"section wide\">\n{}<div class=\"card flat table-card\">{BAND}<div class=\"table-box\" role=\"region\" aria-label=\"{}\" tabindex=\"0\">\n<table>\n<thead><tr><td></td>{columns}</tr></thead>\n<tbody>\n{rows}</tbody>\n</table>\n</div></div>\n<p class=\"after\">{}</p>\n<p class=\"note mute\">{}</p>\n</section>\n",
        heading(&k.title, &k.lead),
        esc(&k.title),
        esc(&k.after),
        esc(&k.small)
    )
}

/// The address and the name of the security file become links.
fn about(c: &Content) -> String {
    let text: String = c
        .about
        .text
        .iter()
        .map(|t| {
            let t = esc(t)
                .replace(EMAIL, &format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>"))
                .replace(
                    "SECURITY.md",
                    &format!("<a href=\"{REPO}/blob/main/SECURITY.md\">SECURITY.md</a>"),
                );
            format!("<p>{t}</p>\n")
        })
        .collect();
    format!(
        "<section id=\"about\" class=\"section wide\">\n<h2>{}</h2>\n<div class=\"makers\">\n{text}</div>\n</section>\n",
        esc(&c.about.title)
    )
}

fn how(c: &Content) -> String {
    let cards: String = c
        .how
        .cards
        .iter()
        .map(|k| {
            format!(
                "<li class=\"card\">{BAND}<div class=\"card-body\"><h3>{}{}</h3><p class=\"mute\">{}</p><p class=\"tag\">{}</p></div></li>\n",
                esc(&k.title),
                soon(c, k.soon),
                esc(&k.text),
                esc(&k.tag)
            )
        })
        .collect();
    format!(
        "<section id=\"how\" class=\"section wide\">\n{}<ul class=\"cards\">\n{cards}</ul>\n</section>\n",
        heading(&c.how.title, &c.how.lead)
    )
}

fn why(c: &Content) -> String {
    let items: String = c
        .why
        .items
        .iter()
        .zip(Icon::ALL)
        .map(|(item, icon)| {
            // A linked title stretches its link over the whole item.
            let (class, title) = match &item.doc {
                Some(doc) => (
                    " class=\"linked\"",
                    format!(
                        "<a href=\"{REPO}/blob/main/{}\">{}</a>",
                        esc(doc),
                        esc(&item.title)
                    ),
                ),
                None => ("", esc(&item.title)),
            };
            format!(
                "<li{class}><span class=\"tile\">{}</span><div><h3>{title}{}</h3><p class=\"mute\">{}</p></div></li>\n",
                icon.canvas("currentColor").svg_inline(r#"aria-hidden="true""#),
                soon(c, item.soon),
                esc(&item.text)
            )
        })
        .collect();
    format!(
        "<section id=\"why\" class=\"section wide\">\n{}<ul class=\"features\">\n{items}</ul>\n</section>\n",
        heading(&c.why.title, &c.why.lead)
    )
}

fn cli(c: &Content) -> String {
    let t = &c.cli;
    let panels = [
        (
            "cargo",
            &t.cargo,
            "$ cargo install --locked --git https://github.com/Sentrix-Group/srsendd srsendd"
                .to_string(),
        ),
        (
            "download",
            &t.download,
            format!("{}\n{}", t.download_platforms, t.download_from),
        ),
        (
            "termux",
            &t.termux,
            format!(
                "{}\n$ srsendd recv <ticket> --out ~/storage/downloads",
                t.termux_comment
            ),
        ),
    ];
    let tabs: String = panels
        .iter()
        .enumerate()
        .map(|(i, (id, label, _))| {
            format!(
                r#"<button type="button" role="tab" id="tab-{id}" aria-controls="panel-{id}" aria-selected="{}">{}</button>"#,
                i == 0,
                esc(label)
            )
        })
        .collect();
    let panels: String = panels
        .iter()
        .map(|(id, label, code)| {
            format!(
                "<div class=\"panel\" id=\"panel-{id}\"><p class=\"panel-label\">{}</p><pre class=\"code\" tabindex=\"0\"><code>{}</code></pre></div>\n",
                esc(label),
                esc(code)
            )
        })
        .collect();
    format!(
        r#"<section id="cli" class="section wide split">
<div class="split-copy">
<h2>{title}</h2>
<p class="section-lead mute">{lead}</p>
<div data-tabs>
<div class="tablist" role="tablist" aria-label="{tabs_label}" hidden>{tabs}</div>
{panels}</div>
<p class="dl-label">{dl_label}</p>
<p class="downloads">{downloads}</p>
<p class="note mute">{note}</p>
</div>
<div class="terminal">
{BAND}
<pre tabindex="0" aria-label="{terminal_label}"><span class="dim">{sender}</span>
<span class="dim">$</span> srsendd send ./photos
Files    3
Size     412 MB
Ticket
<span class="gold">endpointabc…</span>
Waiting for a receiver.

<span class="dim">{receiver}</span>
<span class="dim">$</span> srsendd recv <span class="gold">endpointabc…</span>
Accept? [y/N] y
100%  direct
<span class="ok">RECEIVED  3 files, 412 MB</span>
<span class="ok">VERIFIED  BLAKE3 matches</span></pre>
</div>
</section>
"#,
        title = esc(&t.title),
        lead = esc(&t.lead),
        tabs_label = esc(&t.tabs_label),
        note = esc(&t.note),
        dl_label = esc(&t.dl_label),
        downloads = downloads(t),
        terminal_label = esc(&t.terminal_label),
        sender = esc(&t.sender),
        receiver = esc(&t.receiver),
    )
}

/// Buttons to the files of the latest release. The app's file name has the version in
/// it, so it goes to the release page.
fn downloads(t: &crate::content::Cli) -> String {
    let files = [
        (
            &t.dl_windows,
            format!("{LATEST}/download/srsendd-x86_64-pc-windows-msvc.zip"),
        ),
        (
            &t.dl_linux,
            format!("{LATEST}/download/srsendd-x86_64-unknown-linux-musl.tar.gz"),
        ),
        (
            &t.dl_linux_arm,
            format!("{LATEST}/download/srsendd-aarch64-unknown-linux-musl.tar.gz"),
        ),
        (&t.dl_android, LATEST.to_string()),
        (&t.dl_all, LATEST.to_string()),
    ];
    files
        .iter()
        .map(|(label, href)| {
            format!(
                r#"<a class="cta cta-line" href="{href}" rel="noopener">{}</a>"#,
                esc(label)
            )
        })
        .collect()
}

fn status(c: &Content) -> String {
    let cards: String = c
        .status
        .cards
        .iter()
        .map(|k| {
            format!(
                "<li class=\"card flat\">{BAND}<div class=\"card-body\"><h3>{}</h3><p class=\"mute\">{}</p></div></li>\n",
                esc(&k.label),
                esc(&k.text)
            )
        })
        .collect();
    format!(
        "<section id=\"status\" class=\"section wide\">\n{}<ul class=\"cards status\">\n{cards}</ul>\n</section>\n",
        heading(&c.status.title, &c.status.lead)
    )
}

fn faq(c: &Content) -> String {
    let items: String = c
        .faq
        .items
        .iter()
        .map(|i| {
            format!(
                "<details><summary>{}<span class=\"chev\" aria-hidden=\"true\">+</span></summary><p class=\"mute\">{}</p></details>\n",
                esc(&i.q),
                esc(&i.a)
            )
        })
        .collect();
    format!(
        "<section id=\"faq\" class=\"section wide\">\n<h2>{}</h2>\n<div class=\"faq\">\n{items}</div>\n</section>\n",
        esc(&c.faq.title)
    )
}

fn footer(root: &str, lang: Lang, c: &Content) -> String {
    let f = &c.footer;
    let themes: String = [
        ("system", &f.system, r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>"#),
        ("light", &f.light, r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#),
        ("dark", &f.dark, r#"<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>"#),
    ]
    .iter()
    .map(|(value, label, path)| {
        format!(
            r#"<button type="button" data-theme-value="{value}" aria-label="{l}" title="{l}" aria-pressed="{}">{}</button>"#,
            *value == "system",
            line_icon(14, path),
            l = esc(label)
        )
    })
    .collect();
    let bar = footer_bar(root, lang, f, &themes);
    format!(
        r#"<div class="outro">
<div class="wide">{wordmark}</div>
{bar}</div>
"#,
        wordmark = art::wordmark().svg_inline(r#"class="giant" aria-hidden="true""#),
    )
}

/// The footer of an app page: one row, so that the tool stays the page.
pub fn app_footer(root: &str, lang: Lang, f: &Footer) -> String {
    let dir = lang.dir();
    format!(
        r#"<footer class="app-footer">
<p><a class="group" href="https://sentrixgroup.id/" aria-label="{group}"><img src="{root}assets/sentrix-group-dark.svg" width="19" height="18" alt=""></a>{line}</p>
<ul><li><a href="https://github.com/Sentrix-Group/srsendd">GitHub</a></li><li><a href="{root}{dir}privacy/">{privacy}</a></li><li><a href="{root}{dir}licenses/">{licenses}</a></li><li><a href="mailto:hello@sentrixgroup.id">hello@sentrixgroup.id</a></li></ul>
</footer>
"#,
        group = esc(&f.group),
        line = esc(&f.line),
        privacy = esc(&f.privacy),
        licenses = esc(&f.licenses),
    )
}

/// Four groups of links, each link on its own line, and one bottom row.
fn footer_bar(root: &str, lang: Lang, f: &Footer, themes: &str) -> String {
    let dir = lang.dir();
    let link =
        |href: String, text: &str| format!("<li><a href=\"{href}\">{}</a></li>\n", esc(text));
    let group = |head: &str, items: String| {
        format!(
            "<div class=\"footer-group\">\n<p class=\"footer-head\">{}</p>\n<ul>\n{items}</ul>\n</div>\n",
            esc(head)
        )
    };
    let product = [
        link(format!("{root}{dir}app/"), &f.web_app),
        link(format!("{REPO}/releases/latest"), &f.download),
        format!(
            "<li><a href=\"{REPO}/releases/tag/nightly\">{}</a> ({})</li>\n",
            esc(&f.nightly),
            esc(&f.nightly_note)
        ),
        link(format!("{REPO}/blob/main/CHANGELOG.md"), &f.changelog),
    ]
    .concat();
    let project = [
        link(REPO.to_string(), &f.github),
        link(format!("{REPO}/blob/main/deploy/relay/README.md"), &f.relay),
        link(format!("{REPO}/blob/main/SECURITY.md"), &f.security),
    ]
    .concat();
    let legal = [
        link(format!("{root}{dir}privacy/"), &f.privacy),
        link(format!("{root}{dir}licenses/"), &f.licenses),
        format!("<li>{}</li>\n", esc(&f.license)),
    ]
    .concat();
    // On the app pages the address may break after the "@" only, so a phone
    // never cuts it before ".id". The other pages keep their footer as it is.
    let contact = if themes.is_empty() {
        format!(
            "<li><a href=\"mailto:{EMAIL}\"><span class=\"mail\">{}</span></a></li>\n",
            esc(EMAIL).replacen('@', "@<wbr>", 1)
        )
    } else {
        link(format!("mailto:{EMAIL}"), EMAIL)
    };
    let groups = [
        group(&f.product, product),
        group(&f.project, project),
        group(&f.legal, legal),
        group(&f.contact, contact),
    ]
    .concat();
    let switch = if themes.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"switch\" role=\"group\" aria-label=\"{}\" data-theme-switch hidden>{themes}</div>\n",
            esc(&f.theme)
        )
    };
    format!(
        r#"<footer class="footer">
<div class="footer-inner">
<div class="footer-groups">
{groups}</div>
<div class="footer-bottom">
<div class="footer-made">
<p class="footer-mark"><a class="group" href="https://sentrixgroup.id/" aria-label="{group_name}"><img src="{root}assets/sentrix-group-dark.svg" width="23" height="22" alt=""></a>{line}</p>
<p class="built">{built_with} <a href="https://github.com/n0-computer/iroh">iroh</a> {built_and} <a href="{reliakit_url}">reliakit</a></p>
</div>
{switch}</div>
</div>
</footer>
"#,
        group_name = esc(&f.group),
        line = esc(&f.line),
        built_with = esc(&f.built_with),
        built_and = esc(&f.built_and),
        reliakit_url = esc(&f.reliakit_url),
    )
}

/// Renders the whole page for one language.
pub fn page(lang: Lang, c: &Content) -> String {
    format!(
        r##"<!doctype html>
<html lang="{code}">
{head}
<body>
<a class="skip" href="#main">{skip}</a>
<div class="intro">
{header}{hero}</div>
<main id="main">
{proof}{stats}{how}{android}{why}{compare}{cli}{status}{faq}{about}</main>
{footer}</body>
</html>
"##,
        code = lang.code(),
        head = head(lang, lang.root(), "", &c.meta.title, &c.meta.description),
        skip = esc(&c.nav.skip),
        header = header(lang, c),
        hero = hero(c),
        proof = proof(c),
        stats = stats(c),
        how = how(c),
        android = android(lang, c),
        why = why(c),
        compare = compare(c),
        cli = cli(c),
        status = status(c),
        faq = faq(c),
        about = about(c),
        footer = footer(lang.root(), lang, c),
    )
}

/// Renders the privacy page of one language, one level below its home page.
pub fn privacy(lang: Lang, c: &Content, p: &Privacy) -> String {
    let root = format!("../{}", lang.root());
    let other = lang.other();
    let sections: String = p
        .sections
        .iter()
        .map(|s| {
            let text: String = s
                .text
                .iter()
                .map(|t| format!("<p>{}</p>\n", esc(t)))
                .collect();
            let items: String = s
                .items
                .iter()
                .map(|i| format!("<li>{}</li>\n", esc(i)))
                .collect();
            let list = if items.is_empty() {
                items
            } else {
                format!("<ul>\n{items}</ul>\n")
            };
            format!("<h2>{}</h2>\n{text}{list}", esc(&s.title))
        })
        .collect();
    format!(
        r##"<!doctype html>
<html lang="{code}">
{head}
<body>
<a class="skip" href="#main">{skip}</a>
<header class="header wide">
<a class="brand" href="{root}{dir}">{logo}<span>srsendd</span></a>
{switch}
</header>
<main id="main" class="wide prose">
<h1>{title}</h1>
<p class="mute">{updated}</p>
<p>{intro} <a href="mailto:{contact}">{contact}</a></p>
{sections}<p><a href="{root}{dir}">{back}</a></p>
</main>
{footer}</body>
</html>
"##,
        code = lang.code(),
        head = head(
            lang,
            &root,
            "privacy/",
            &format!("{} · srsendd", p.title),
            &p.description
        ),
        skip = esc(&c.nav.skip),
        dir = lang.dir(),
        logo = art::logo().svg_inline(r#"class="brand-logo" aria-hidden="true""#),
        switch = lang_switch(lang, &format!("{root}{}privacy/", other.dir())),
        title = esc(&p.title),
        updated = esc(&p.updated),
        intro = esc(&p.intro),
        contact = esc(&p.contact),
        back = esc(&p.back),
        footer = footer(&root, lang, c),
    )
}

/// Renders the page of third party licences of one language: the packages as
/// a list, and under it every licence text once. A name in the list leads to
/// its text. The notice around the list is translated; the texts are not.
///
/// It works without a script: the style sheet shows the one text that was
/// asked for. `licenses.js` only adds the search.
pub fn licenses(lang: Lang, c: &Content, l: &Licenses, list: &crate::LicenceList) -> String {
    let root = format!("../{}", lang.root());
    let other = lang.other();
    let intro: String = l
        .intro
        .iter()
        .map(|t| format!("<p>{}</p>\n", esc(t)))
        .collect();
    let id = |file: &str| format!("text-{}", file.trim_end_matches(".txt"));
    let mut rows = String::new();
    for p in &list.packages {
        let name = if p.text.is_empty() {
            format!("<span class=\"licence-name\">{}</span>", esc(&p.name))
        } else {
            format!(
                "<a class=\"licence-name\" href=\"#{}\">{}</a>",
                id(&p.text),
                esc(&p.name)
            )
        };
        let note = if p.text.is_empty() {
            format!(" <span class=\"licence-note\">{}</span>", esc(&l.no_file))
        } else {
            String::new()
        };
        let source = if p.repository.starts_with("https://") {
            format!(
                " <a class=\"licence-source\" href=\"{}\" rel=\"noopener noreferrer\">{}</a>",
                esc(&p.repository),
                esc(&l.repository)
            )
        } else {
            String::new()
        };
        rows.push_str(&format!(
            "<li lang=\"en\">{name} <span class=\"licence-version\">{version}</span> <span class=\"licence-kind\">{kind}</span>{note}{source}</li>\n",
            version = esc(&p.version),
            kind = esc(&p.license),
        ));
    }
    let mut texts = String::new();
    for (file, text) in &list.texts {
        let users: Vec<String> = list
            .packages
            .iter()
            .filter(|p| &p.text == file)
            .map(|p| esc(format!("{} {}", p.name, p.version).trim()))
            .collect();
        texts.push_str(&format!(
            "<section class=\"licence-text\" id=\"{id}\">\n<h2>{of} <span lang=\"en\">{users}</span></h2>\n<p><a href=\"#packages\">{to_list}</a></p>\n<pre class=\"licenses\" lang=\"en\" tabindex=\"0\">{text}</pre>\n</section>\n",
            id = id(file),
            of = esc(&l.text_of),
            users = users.join(", "),
            to_list = esc(&l.to_list),
            text = esc(text),
        ));
    }
    format!(
        r##"<!doctype html>
<html lang="{code}">
{head}
<body>
<a class="skip" href="#main">{skip}</a>
<header class="header wide">
<a class="brand" href="{root}{dir}">{logo}<span>srsendd</span></a>
{switch}
</header>
<main id="main" class="wide prose">
<h1>{title}</h1>
{intro}<p><a href="{root}{dir}">{back}</a></p>
<h2 id="packages">{packages}</h2>
<p class="licence-search" hidden><label for="licence-search">{search}</label> <input id="licence-search" type="search" autocomplete="off" spellcheck="false"></p>
<p class="licence-none" id="licence-none" hidden>{none}</p>
<ul class="licence-list" id="licence-list">
{rows}</ul>
{texts}</main>
{footer}<script src="{root}assets/licenses.js"></script>
</body>
</html>
"##,
        code = lang.code(),
        head = head(
            lang,
            &root,
            "licenses/",
            &format!("{} · srsendd", l.title),
            &l.description
        ),
        skip = esc(&c.nav.skip),
        dir = lang.dir(),
        logo = art::logo().svg_inline(r#"class="brand-logo" aria-hidden="true""#),
        switch = lang_switch(lang, &format!("{root}{}licenses/", other.dir())),
        title = esc(&l.title),
        back = esc(&l.back),
        packages = esc(&l.packages),
        search = esc(&l.search),
        none = esc(&l.none),
        footer = footer(&root, lang, c),
    )
}
