//! The page template, shared by every language.

use crate::content::{Content, Footer, Guide, Licenses, Privacy};

pub(crate) const REPO: &str = "https://github.com/Sentrix-Group/srsendd";
/// The page of the latest release, where the downloads are.
pub(crate) const LATEST: &str = "https://github.com/Sentrix-Group/srsendd/releases/latest";

/// Where questions go. Shown as text and as a `mailto:` link.
pub const EMAIL: &str = "hello@sentrixgroup.id";

/// Where the contact form posts to. Named in the policy of the home page.
pub const CONTACT: &str = "https://contact.srsendd.com";

/// The screens of the Android app, in the order of the content files. They
/// are files in `assets/web/screens`.
pub const SCREENS: [&str; 4] = [
    "android-home",
    "android-incoming",
    "android-receiving",
    "android-done",
];

/// Where the site is published. Canonical links, language alternates, the
/// sitemap and social previews need full URLs; the pages themselves link
/// relatively.
pub const SITE: &str = "https://srsendd.com/";

/// The picture shown when a page is shared, 1200 by 630.
pub const SOCIAL_IMAGE: &str = "assets/social-2.png";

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

/// Which page a head belongs to. Only the home page has the contact form and
/// may reach its address, and only while the form is switched on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Home { form: bool },
    Text,
}

/// `root` leads back to the site root, `sub` is the page below a language directory.
fn head(lang: Lang, kind: Kind, root: &str, sub: &str, title: &str, description: &str) -> String {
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
    let script = match kind {
        Kind::Home { .. } => format!(
            "<link rel=\"alternate\" type=\"application/atom+xml\" href=\"{SITE}feed.xml\">\n<script src=\"{root}assets/site.js\" defer></script>\n{}",
            about_json(&url, description)
        ),
        Kind::Text => String::new(),
    };
    let connect = match kind {
        Kind::Home { form: true } => format!("'self' {CONTACT}"),
        _ => "'self'".to_string(),
    };
    format!(
        r#"<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src {connect}; base-uri 'none'; form-action 'none'">
<script src="{root}assets/lang-init.js"></script>
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="canonical" href="{url}">
<link rel="icon" href="{root}favicon.ico" sizes="48x48">
<link rel="icon" href="{root}assets/favicon-32.png" sizes="32x32" type="image/png">
<link rel="icon" href="{root}assets/favicon-96.png" sizes="96x96" type="image/png">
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
<link rel="preload" href="{root}assets/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin>
<script src="{root}assets/theme-init.js"></script>
<link rel="stylesheet" href="{root}assets/site.css">
<script type="module" src="{root}assets/boot.js"></script>
{script}</head>"#,
        title = esc(title),
        description = esc(description),
    )
}

/// What srsendd is, for search engines: data, which no policy has to allow.
fn about_json(url: &str, description: &str) -> String {
    let about = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": "srsendd",
        "url": url,
        "description": description,
        "applicationCategory": "UtilitiesApplication",
        "operatingSystem": "Android, Linux, macOS, Windows, Web",
        "offers": { "@type": "Offer", "price": "0", "priceCurrency": "USD" },
        "license": [format!("{REPO}/blob/main/LICENSE-MIT"), format!("{REPO}/blob/main/LICENSE-APACHE")],
        "sameAs": [REPO, "https://crates.io/crates/srsendd"],
        "publisher": {
            "@type": "Organization",
            "name": "Sentrix Group",
            "legalName": "PT Sentrix Teknologi Digital",
            "url": "https://sentrixgroup.id/",
            "email": "hello@sentrixgroup.id",
        },
    });
    let mut data = ld_json(&about);
    // The name of the whole site. Google reads it only at the root.
    if url == SITE {
        data.push_str(&ld_json(&serde_json::json!({
            "@context": "https://schema.org",
            "@type": "WebSite",
            "name": "srsendd",
            "url": SITE,
        })));
    }
    data
}

fn ld_json(data: &serde_json::Value) -> String {
    // "<" as an escape, so that no text can end the element.
    let json = data.to_string().replace('<', "\\u003c");
    format!("<script type=\"application/ld+json\">{json}</script>\n")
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

/// A picture from `assets/web` with what the page adds to it: a class that
/// the style sheet moves it by, and its name in the language of the page. The
/// name replaces the one in the file (its `<title>` or its `aria-label`).
fn picture(name: &str, class: &str, label: &str) -> String {
    let mut out = svg(name);
    if !class.is_empty() {
        let at = out
            .find("class=\"")
            .unwrap_or_else(|| panic!("assets/web/{name}.svg: no class on the picture"));
        out.insert_str(at + "class=\"".len(), &format!("{class} "));
    }
    let named = |out: &str, open: &str, close: &str| -> Option<(usize, usize)> {
        let tag = out.find(open)?;
        let start = tag + out[tag..].find(if open.ends_with('"') { '"' } else { '>' })? + 1;
        let end = start + out[start..].find(close)?;
        Some((start, end))
    };
    let (start, end) = named(&out, "<title", "</title>")
        .or_else(|| named(&out, "aria-label=\"", "\""))
        .unwrap_or_else(|| panic!("assets/web/{name}.svg: no name to translate"));
    out.replace_range(start..end, &esc(label));
    out
}

/// Width and height of a PNG in `assets/web`, read from its header.
pub fn png_size(name: &str) -> (u32, u32) {
    let path = crate::web_dir().join("../assets/web").join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("assets/web/{name}: {e}"));
    assert!(
        bytes.len() > 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "assets/web/{name} is not a PNG"
    );
    let number =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    (number(16), number(20))
}

/// A screenshot with its caption.
fn shot(root: &str, file: &str, s: &crate::content::Screen) -> String {
    let (width, height) = png_size(&format!("screens/{file}.png"));
    format!(
        "<figure><img src=\"{root}assets/web/screens/{file}.png\" alt=\"{}\" width=\"{width}\" height=\"{height}\" loading=\"lazy\"><figcaption>{}</figcaption></figure>\n",
        esc(&s.alt),
        esc(&s.caption)
    )
}

/// A text for a link: everything but letters, digits and `-_.~/` is escaped.
fn enc(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The version the site offers. pages.yml sets the newest published release:
/// the version in `Cargo.toml` is on main before its release is out.
pub(crate) fn version() -> String {
    std::env::var("SITE_RELEASE").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string())
}

/// The file of the Android app in the release of [`version`].
pub fn apk_url() -> String {
    let version = version();
    format!("{REPO}/releases/download/v{version}/srsendd-{version}-android.apk")
}

/// The logo and the name, the links of the page if it has any, and the
/// language menu. The same on the home page, the privacy page and the licences.
fn header(root: &str, home: &str, links: &str, label: &str, menu: &str) -> String {
    format!(
        "<header class=\"w\" id=\"top\">\n<nav aria-label=\"{}\"><a class=\"logo\" href=\"{home}\"><img src=\"{root}assets/web/icons/logo.svg\" width=\"26\" height=\"26\" alt=\"\">srsendd</a>{links}{menu}</nav>\n</header>\n",
        esc(label)
    )
}

fn hero(lang: Lang, c: &Content) -> String {
    let h = &c.hero;
    let facts: String = c
        .facts
        .iter()
        .map(|f| {
            format!(
                "<div><b>{}</b><span>{}</span></div>\n",
                esc(&f.value),
                esc(&f.text)
            )
        })
        .collect();
    format!(
        "<div class=\"w hero\">\n{light}\n{dark}\n<h1>{title}</h1>\n<p class=\"lead\">{lead}</p>\n<div class=\"acts\"><a class=\"btn\" href=\"#devices\">{choose}</a><a class=\"btn line\" href=\"{root}{dir}app/\">{app}</a></div>\n</div>\n<div class=\"w\">\n<div class=\"facts\">\n{facts}</div>\n</div>\n",
        light = picture("pictures/banner-light", "art-banner", &h.banner),
        dark = picture("pictures/banner-dark", "art-banner", &h.banner),
        title = esc(&h.title),
        lead = esc(&h.lead),
        choose = esc(&h.choose),
        app = esc(&h.app),
        root = lang.root(),
        dir = lang.dir(),
    )
}

fn bullets(items: &[String]) -> String {
    let items: String = items
        .iter()
        .map(|i| format!("<li>{}</li>", esc(i)))
        .collect();
    format!("<ul>{items}</ul>\n")
}

/// Five devices. Each box is a tab and its panel changes in place. With no
/// script the boxes stay away and every panel shows.
fn devices(lang: Lang, c: &Content) -> String {
    let d = &c.devices;
    let root = lang.root();
    let app = format!("{root}{}app/", lang.dir());
    let boxes: String = [
        ("android", &d.android.name, &d.android.note, false),
        ("web", &d.web.name, &d.web.note, false),
        ("terminal", &d.terminal.name, &d.terminal.note, false),
        ("ios", &d.ios.name, &d.soon, true),
        ("windows", &d.windows.name, &d.soon, true),
    ]
    .iter()
    .enumerate()
    .map(|(i, (id, name, note, soon))| {
        format!(
            "<button type=\"button\" role=\"tab\" id=\"t-{id}\" aria-controls=\"p-{id}\" aria-selected=\"{}\" tabindex=\"{}\" class=\"box{}\"><span class=\"tape\"></span>{}<b>{}</b><small>{}</small></button>\n",
            i == 0,
            if i == 0 { "0" } else { "-1" },
            if *soon { " soon" } else { "" },
            svg(&format!("icons/device-{id}")),
            esc(name),
            esc(note)
        )
    })
    .collect();
    let a = &d.android;
    let screens: String = a
        .screens
        .iter()
        .zip(SCREENS)
        .map(|(s, file)| shot(root, file, s))
        .collect();
    let android = format!(
        "<div class=\"panel\" id=\"p-android\">\n<div class=\"info\"><h3>{}</h3><p>{}</p>{}<div class=\"get\"><a class=\"btn\" href=\"{}\">{}</a><div class=\"qr\"><img src=\"{root}assets/qr-apk.svg\" width=\"132\" height=\"132\" alt=\"{}\"><p><b>{}</b>{}</p></div></div></div>\n<div class=\"phones\">\n{screens}</div>\n</div>\n",
        esc(&a.title),
        esc(&a.text),
        bullets(&a.items),
        apk_url(),
        esc(&a.download),
        esc(&a.qr_alt),
        esc(&a.scan),
        esc(&a.scan_note),
    );
    let w = &d.web;
    let web_shot = crate::content::Screen {
        caption: w.caption.clone(),
        alt: w.alt.clone(),
    };
    let web = format!(
        "<div class=\"panel\" id=\"p-web\">\n<div class=\"info\"><h3>{}</h3><p>{}</p>{}<a class=\"btn\" href=\"{app}\">{}</a></div>\n{}</div>\n",
        esc(&w.title),
        esc(&w.text),
        bullets(&w.items),
        esc(&w.open),
        shot(root, "web-send", &web_shot),
    );
    let t = &d.terminal;
    let shots: String = t
        .shots
        .iter()
        .zip(["terminal-sending", "terminal-sent"])
        .map(|(s, file)| shot(root, file, s))
        .collect();
    let terminal = format!(
        "<div class=\"panel\" id=\"p-terminal\">\n<div class=\"info\"><h3>{}</h3><p>{}</p>{}<a class=\"btn\" href=\"{LATEST}\">{}</a><div class=\"cmd\"><b>{}</b><code>curl -fsSL {LATEST}/download/install.sh | sh</code><b>{}</b><code>irm {LATEST}/download/install.ps1 | iex</code></div></div>\n<div class=\"two\">\n{shots}</div>\n</div>\n",
        esc(&t.title),
        esc(&t.text),
        bullets(&t.items),
        esc(&t.download),
        esc(&t.unix),
        esc(&t.windows),
    );
    let ios = format!(
        "<div class=\"panel\" id=\"p-ios\">\n<div class=\"info\"><h3>{}</h3><p>{}</p><a class=\"btn\" href=\"{app}\">{}</a></div>\n<div class=\"wait\">{}</div>\n</div>\n",
        esc(&d.ios.title),
        esc(&d.ios.text),
        esc(&d.ios.open),
        svg("icons/device-ios"),
    );
    let windows = format!(
        "<div class=\"panel\" id=\"p-windows\">\n<div class=\"info\"><h3>{}</h3><p>{}</p><a class=\"btn\" href=\"#p-terminal\" data-go=\"terminal\">{}</a></div>\n<div class=\"wait\">{}</div>\n</div>\n",
        esc(&d.windows.title),
        esc(&d.windows.text),
        esc(&d.windows.see),
        svg("icons/device-windows"),
    );
    format!(
        "<section id=\"devices\">\n<div class=\"w\" data-tabs>\n<h2>{}</h2>\n<p class=\"lead\">{}</p>\n<div class=\"boxes\" role=\"tablist\" aria-label=\"{}\" hidden>\n{boxes}</div>\n{android}{web}{terminal}{ios}{windows}</div>\n</section>\n",
        esc(&d.title),
        esc(&d.lead),
        esc(&d.label),
    )
}

/// The recording. It is the file of the README, 960 by 615.
fn film(lang: Lang, c: &Content) -> String {
    format!(
        "<section class=\"film\">\n<div class=\"w\">\n<h2>{}</h2>\n<p class=\"lead\">{}</p>\n<img src=\"{}assets/demo.gif\" width=\"960\" height=\"615\" loading=\"lazy\" alt=\"{}\">\n</div>\n</section>\n",
        esc(&c.film.title),
        esc(&c.film.lead),
        lang.root(),
        esc(&c.film.alt),
    )
}

fn steps(c: &Content) -> String {
    let items: String = c
        .steps
        .items
        .iter()
        .zip(["pick", "scan", "receive"])
        .map(|(s, file)| {
            format!(
                "<li>{}<h3>{}</h3><p>{}</p></li>\n",
                picture(&format!("pictures/step-{file}"), "", &s.alt),
                esc(&s.title),
                esc(&s.text)
            )
        })
        .collect();
    format!(
        "<section id=\"how\">\n<div class=\"w\">\n<h2>{}</h2>\n<ol class=\"steps\">\n{items}</ol>\n</div>\n</section>\n",
        esc(&c.steps.title)
    )
}

fn paths(lang: Lang, c: &Content) -> String {
    let p = &c.paths;
    let last = p.notes.len().saturating_sub(1);
    let notes: String = p
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            // The last note is about a relay of your own, and leads to how.
            let link = if i == last {
                format!(
                    " <a href=\"{REPO}/blob/main/deploy/relay/README.md\">{}</a>",
                    esc(&p.how)
                )
            } else {
                String::new()
            };
            format!("<p><b>{}</b>{}{link}</p>\n", esc(&n.title), esc(&n.text))
        })
        .collect();
    let code = lang.code();
    format!(
        "<section class=\"path\" id=\"relay\">\n<div class=\"w\">\n<h2>{}</h2>\n<p class=\"lead\">{}</p>\n{}\n{}\n<div class=\"note\">\n{notes}</div>\n</div>\n</section>\n",
        esc(&p.title),
        esc(&p.lead),
        picture(&format!("pictures/path-light-{code}"), "art-path", &p.alt),
        picture(&format!("pictures/path-dark-{code}"), "art-path", &p.alt),
    )
}

fn why(c: &Content) -> String {
    let items: String = c
        .why
        .items
        .iter()
        .map(|i| {
            format!(
                "<li><h3>{}</h3><p>{}</p></li>\n",
                esc(&i.title),
                esc(&i.text)
            )
        })
        .collect();
    format!(
        "<section class=\"tight\" id=\"why\">\n<div class=\"w\">\n<h2>{}</h2>\n<ul class=\"why\">\n{items}</ul>\n</div>\n</section>\n",
        esc(&c.why.title)
    )
}

fn faq(c: &Content) -> String {
    let items: String = c
        .faq
        .items
        .iter()
        .map(|i| {
            format!(
                "<details><summary>{}</summary><p>{}</p></details>\n",
                esc(&i.q),
                esc(&i.a)
            )
        })
        .collect();
    format!(
        "<section id=\"faq\" class=\"tight\">\n<div class=\"w\">\n<h2>{}</h2>\n<div class=\"faq\">\n{items}</div>\n</div>\n</section>\n",
        esc(&c.faq.title)
    )
}

/// The names, the address and the name of the security file become links.
fn about(c: &Content) -> String {
    let text: String = c
        .about
        .text
        .iter()
        .map(|t| {
            let t = esc(t)
                .replace(
                    "Sentrix Group",
                    "<a href=\"https://sentrixgroup.id/\">Sentrix Group</a>",
                )
                .replace(
                    "Satya Kwik Pianto",
                    "<a href=\"https://satyakwok.dev/\">Satya Kwik Pianto</a>",
                )
                .replace(EMAIL, &format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>"))
                .replace(
                    "SECURITY.md",
                    &format!("<a href=\"{REPO}/blob/main/SECURITY.md\">SECURITY.md</a>"),
                );
            format!("<p>{t}</p>\n")
        })
        .collect();
    format!(
        "<section class=\"tight\" id=\"about\">\n<div class=\"w\">\n<h2>{}</h2>\n<div class=\"about\">\n{text}</div>\n</div>\n</section>\n",
        esc(&c.about.title)
    )
}

/// The message form. It needs the script, so it is hidden until the script
/// runs; without one, or while it is switched off, the mail address stands
/// in its place.
fn form(lang: Lang, c: &Content) -> String {
    let f = &c.form;
    let mail = format!("<a href=\"mailto:{EMAIL}\">{EMAIL}</a>");
    if !f.on {
        return format!(
            "<section id=\"contact\">\n<div class=\"w\">\n<div><h2>{}</h2></div>\n<div>\n<p class=\"mail-plain\">{}</p>\n</div>\n</div>\n</section>\n",
            esc(&f.title),
            esc(&f.mail).replace(EMAIL, &mail)
        );
    }
    let picks: String = [
        ("question", &f.question),
        ("idea", &f.idea),
        ("problem", &f.problem),
        ("help", &f.help),
    ]
    .iter()
    .enumerate()
    .map(|(i, (value, label))| {
        format!(
            "<label class=\"pick\"><input type=\"radio\" name=\"topic\" value=\"{value}\"{}><span>{}</span></label>",
            if i == 0 { " checked" } else { "" },
            esc(label)
        )
    })
    .collect();
    format!(
        r#"<section id="contact">
<div class="w">
<div><h2>{title}</h2><p class="lead">{lead}</p></div>
<div>
<p class="mail-plain">{plain}</p>
<form class="mail" novalidate hidden data-to="{CONTACT}" data-language="{code}" data-mail="{EMAIL}" data-empty="{empty}" data-bad="{bad}" data-wait="{wait}" data-ok="{ok}" data-failed="{failed}" data-busy="{busy}">
<fieldset aria-label="{topic}">{picks}</fieldset>
<label class="f">{message}<textarea name="message" maxlength="4000" required></textarea></label>
<label class="f"><span>{email} <small>{email_note}</small></span><input type="email" name="email" maxlength="200" autocomplete="email"></label>
<input class="hp" name="website" tabindex="-1" autocomplete="off" aria-hidden="true">
<p class="pv">{note} <a href="{root}{dir}privacy/">{privacy}</a></p>
<button class="btn">{send}</button>
<p class="st" role="status"></p>
</form>
</div>
</div>
</section>
"#,
        title = esc(&f.title),
        lead = esc(&f.lead),
        plain = esc(&f.mail).replace(EMAIL, &mail),
        code = lang.code(),
        empty = esc(&f.empty),
        bad = esc(&f.bad),
        wait = esc(&f.wait),
        ok = esc(&f.ok),
        failed = esc(&f.failed),
        busy = esc(&f.busy),
        topic = esc(&f.topic),
        message = esc(&f.message),
        email = esc(&f.email),
        email_note = esc(&f.email_note),
        note = esc(&f.note),
        root = lang.root(),
        dir = lang.dir(),
        privacy = esc(&f.privacy),
        send = esc(&f.send),
    )
}

/// The gold band: seven ways to pass srsendd on. All but the copy button are
/// links that work with no script. The script adds the copy before Instagram
/// and TikTok open, and the share sheet of the device to "other apps".
fn help(lang: Lang, c: &Content) -> String {
    let h = &c.help;
    let url = format!("{SITE}{}", lang.dir());
    let both = enc(&format!("{}: {url}", h.share));
    let out = |href: String, label: &str, icon: &str, more: &str| {
        format!(
            "<a href=\"{href}\" target=\"_blank\" rel=\"noopener\" aria-label=\"{l}\" title=\"{l}\"{more}>{}</a>",
            svg(&format!("icons/{icon}")),
            l = esc(label)
        )
    };
    // Mail where the device has no share sheet.
    let more = format!(
        "<a href=\"mailto:?subject=srsendd&amp;body={both}\" aria-label=\"{l}\" title=\"{l}\" data-more>{}</a>",
        svg("icons/more"),
        l = esc(&h.more)
    );
    format!(
        "<section class=\"help\" id=\"help\">\n<div class=\"w\">\n<div><h2>{title}</h2><p>{text}</p></div>\n<div>\n<div class=\"share\" data-url=\"{url}\" data-text=\"{share}\" data-done=\"{done}\" data-paste=\"{paste}\"><button type=\"button\" aria-label=\"{copy}\" title=\"{copy}\" data-copy hidden>{copy_icon}</button>{whatsapp}{instagram}{tiktok}{x}{more}{star}</div>\n<p class=\"said\" aria-live=\"polite\"></p>\n</div>\n</div>\n</section>\n",
        title = esc(&h.title),
        text = esc(&h.text),
        share = esc(&h.share),
        done = esc(&h.copied),
        paste = esc(&h.paste),
        copy = esc(&h.copy),
        copy_icon = svg("icons/copy"),
        whatsapp = out(
            format!("https://wa.me/?text={both}"),
            "WhatsApp",
            "whatsapp",
            ""
        ),
        instagram = out(
            "https://www.instagram.com/".to_string(),
            "Instagram",
            "instagram",
            " data-copy"
        ),
        tiktok = out(
            "https://www.tiktok.com/".to_string(),
            "TikTok",
            "tiktok",
            " data-copy"
        ),
        x = out(
            format!(
                "https://x.com/intent/post?text={}&amp;url={}",
                enc(&format!("{}:", h.share)),
                enc(&url)
            ),
            "X",
            "x",
            ""
        ),
        star = out(REPO.to_string(), &h.star, "star", ""),
    )
}

/// The footer of the home page, the privacy page and the licences: the large
/// name, four columns of links, and one last row with the theme switch.
fn footer(root: &str, lang: Lang, c: &Content) -> String {
    let f = &c.footer;
    let dir = lang.dir();
    let link = |href: String, text: &str| format!("<a href=\"{href}\">{}</a>", esc(text));
    let column = |head: &str, items: String| format!("<div><b>{}</b>{items}</div>\n", esc(head));
    let columns = [
        column(
            &f.product,
            [
                link(format!("{root}{dir}app/"), &f.web_app),
                link(LATEST.to_string(), &f.download),
                link(format!("{REPO}/releases/tag/nightly"), &f.nightly),
                link(format!("{REPO}/blob/main/CHANGELOG.md"), &f.changelog),
            ]
            .concat(),
        ),
        column(
            &f.guides,
            c.guides
                .pages
                .iter()
                .map(|g| link(format!("{root}{dir}guide/{}/", g.slug), &g.name))
                .collect(),
        ),
        column(
            &f.project,
            [
                link(REPO.to_string(), &f.github),
                link(format!("{REPO}/discussions"), &f.discussions),
                link(format!("{REPO}/blob/main/deploy/relay/README.md"), &f.relay),
                link(format!("{REPO}/blob/main/SECURITY.md"), &f.security),
            ]
            .concat(),
        ),
        column(
            &f.legal,
            [
                link(format!("{root}{dir}privacy/"), &f.privacy),
                link(format!("{root}{dir}licenses/"), &f.licenses),
                format!("<span>{}</span>", esc(&f.license)),
            ]
            .concat(),
        ),
        column(&f.contact, link(format!("mailto:{EMAIL}"), EMAIL)),
    ]
    .concat();
    let themes: String = [
        ("system", &f.system),
        ("light", &f.light),
        ("dark", &f.dark),
    ]
    .iter()
    .map(|(value, label)| {
        format!(
            "<button type=\"button\" data-theme-value=\"{value}\" aria-label=\"{l}\" title=\"{l}\" aria-pressed=\"{}\">{}</button>",
            *value == "system",
            svg(&format!("icons/theme-{value}")),
            l = esc(label)
        )
    })
    .collect();
    format!(
        "<footer>\n<div class=\"w\">\n{wordmark}\n<div class=\"cols\">\n{columns}</div>\n<div class=\"end\"><img src=\"{root}assets/web/icons/sentrix-group.svg\" width=\"23\" height=\"22\" alt=\"\"><a href=\"https://sentrixgroup.id/\">{line}</a><div class=\"built\"><span>{built}</span><a href=\"https://iroh.computer/\">{iroh}</a><a href=\"{reliakit_url}\">{reliakit}reliakit</a></div><div class=\"switch\" role=\"group\" aria-label=\"{theme}\" data-theme-switch hidden>{themes}</div></div>\n</div>\n</footer>\n",
        wordmark = svg("pictures/wordmark"),
        line = esc(&f.line),
        built = esc(&f.built_with),
        iroh = svg("icons/iroh"),
        reliakit_url = esc(&f.reliakit_url),
        reliakit = svg("icons/reliakit"),
        theme = esc(&f.theme),
    )
}

/// Renders the home page of one language.
pub fn page(lang: Lang, c: &Content) -> String {
    let n = &c.nav;
    let links: String = [
        ("#devices", &n.devices),
        ("#how", &n.how),
        ("#relay", &n.relay),
        ("#faq", &n.faq),
    ]
    .iter()
    .map(|(href, text)| format!("<a class=\"m\" href=\"{href}\">{}</a>", esc(text)))
    .collect::<String>()
        + &format!(
            "<a class=\"m\" href=\"{REPO}\">{}</a>",
            esc(&c.footer.github)
        );
    let menu = lang_menu(lang, &format!("{}{}", lang.root(), lang.other().dir()));
    format!(
        r##"<!doctype html>
<html lang="{code}">
{head}
<body>
<a class="skip" href="#main">{skip}</a>
{header}<main id="main">
{hero}{devices}{film}{steps}{paths}{why}{faq}{about}{form}{help}</main>
{footer}</body>
</html>
"##,
        code = lang.code(),
        head = head(
            lang,
            Kind::Home { form: c.form.on },
            lang.root(),
            "",
            &c.meta.title,
            &c.meta.description
        ),
        skip = esc(&n.skip),
        header = header(lang.root(), "#top", &links, &n.label, &menu),
        hero = hero(lang, c),
        devices = devices(lang, c),
        film = film(lang, c),
        steps = steps(c),
        paths = paths(lang, c),
        why = why(c),
        faq = faq(c),
        about = about(c),
        form = form(lang, c),
        help = help(lang, c),
        footer = footer(lang.root(), lang, c),
    )
}

/// One guide page, at `guide/<slug>/`. A button goes to the web app, the
/// latest release or the Android file.
pub fn guide(lang: Lang, c: &Content, g: &Guide) -> String {
    let root = format!("../../{}", lang.root());
    let dir = lang.dir();
    let sub = format!("guide/{}/", g.slug);
    let list = |tag: &str, items: &[String]| {
        let items: String = items
            .iter()
            .map(|i| format!("<li>{}</li>\n", esc(i)))
            .collect();
        format!("<{tag}>\n{items}</{tag}>\n")
    };
    let mut body = String::new();
    for b in &g.blocks {
        if let Some(h) = &b.h {
            body.push_str(&format!("<h2>{}</h2>\n", esc(h)));
        }
        if let Some(p) = &b.p {
            body.push_str(&format!("<p>{}</p>\n", esc(p)));
        }
        if let Some(steps) = &b.steps {
            body.push_str(&list("ol", steps));
        }
        if let Some(items) = &b.items {
            body.push_str(&list("ul", items));
        }
        if let Some(rows) = &b.table {
            body.push_str("<table>\n");
            for (n, row) in rows.iter().enumerate() {
                let cell = if n == 0 { "th" } else { "td" };
                let cells: String = row
                    .iter()
                    .map(|t| format!("<{cell}>{}</{cell}>", esc(t)))
                    .collect();
                body.push_str(&format!("<tr>{cells}</tr>\n"));
            }
            body.push_str("</table>\n");
        }
    }
    let buttons: String = g
        .buttons
        .iter()
        .enumerate()
        .map(|(n, b)| {
            let href = match b.to.as_str() {
                "app" => format!("{root}{dir}app/"),
                "latest" => LATEST.to_string(),
                "apk" => apk_url(),
                other => panic!("guide {}: no button target {other}", g.slug),
            };
            let class = if n == 0 { "btn" } else { "btn line" };
            format!("<a class=\"{class}\" href=\"{href}\">{}</a>", esc(&b.text))
        })
        .collect();
    let more: String = c
        .guides
        .pages
        .iter()
        .filter(|o| o.slug != g.slug)
        .map(|o| {
            format!(
                "<li><a href=\"{root}{dir}guide/{}/\">{}</a></li>\n",
                o.slug,
                esc(&o.heading)
            )
        })
        .collect();
    format!(
        r##"<!doctype html>
<html lang="{code}">
{head}
<body>
<a class="skip" href="#main">{skip}</a>
{header}<main id="main" class="w prose">
<h1>{title}</h1>
{body}<p class="go">{buttons}</p>
<h2>{more_title}</h2>
<ul>
{more}</ul>
</main>
{footer}</body>
</html>
"##,
        code = lang.code(),
        head = head(lang, Kind::Text, &root, &sub, &g.title, &g.description),
        skip = esc(&c.nav.skip),
        header = header(
            &root,
            &format!("{root}{dir}"),
            "",
            &c.nav.label,
            &lang_menu(lang, &format!("{root}{}{sub}", lang.other().dir()))
        ),
        title = esc(&g.heading),
        more_title = esc(&c.guides.more),
        footer = footer(&root, lang, c),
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

/// Renders the privacy page of one language, one level below its home page.
pub fn privacy(lang: Lang, c: &Content, p: &Privacy) -> String {
    let root = format!("../{}", lang.root());
    let other = lang.other();
    let sections: String = p
        .sections
        .iter()
        .filter(|s| c.form.on || s.form != Some(true))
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
{header}<main id="main" class="w prose">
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
            Kind::Text,
            &root,
            "privacy/",
            &format!("{} · srsendd", p.title),
            &p.description
        ),
        skip = esc(&c.nav.skip),
        dir = lang.dir(),
        header = header(
            &root,
            &format!("{root}{}", lang.dir()),
            "",
            &c.nav.label,
            &lang_menu(lang, &format!("{root}{}privacy/", other.dir()))
        ),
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
{header}<main id="main" class="w prose">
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
            Kind::Text,
            &root,
            "licenses/",
            &format!("{} · srsendd", l.title),
            &l.description
        ),
        skip = esc(&c.nav.skip),
        dir = lang.dir(),
        header = header(
            &root,
            &format!("{root}{}", lang.dir()),
            "",
            &c.nav.label,
            &lang_menu(lang, &format!("{root}{}licenses/", other.dir()))
        ),
        title = esc(&l.title),
        back = esc(&l.back),
        packages = esc(&l.packages),
        search = esc(&l.search),
        none = esc(&l.none),
        footer = footer(&root, lang, c),
    )
}
