//! The pages of the web app: `app/` (all of it) and `r/` (the page a link opens).
//!
//! Both are the same screen. `r/` keeps the ticket in the URL fragment, which a
//! browser never sends to a server, and is kept out of search results.

use crate::art;
use crate::content::{App, Footer};
use crate::render::{Lang, SITE};

/// The pages below a language directory.
pub const ROUTES: [&str; 2] = ["app", "r"];

/// Relays the page may reach, with the reason: the engine dials the sender
/// through one of them over a WebSocket (`wss`), and measures the latency to
/// each with a plain request to `/ping` (`https`). Keep in step with `OUR_RELAYS` in
/// `crates/srsendd-core/src/endpoint.rs`.
const RELAY_HOSTS: [&str; 2] = ["relay-jkt.sentrixgroup.id", "relay.sentrixgroup.id"];

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The policy of the app pages. Everything is from the same origin except the
/// relays, and `wasm-unsafe-eval` is what lets the engine module compile.
pub fn policy() -> String {
    let relays: String = RELAY_HOSTS
        .iter()
        .map(|h| format!(" https://{h} wss://{h}"))
        .collect();
    format!(
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'{relays}; base-uri 'none'; form-action 'none'"
    )
}

/// The relays the page's sender uses, as a JSON list of URLs.
fn relays_json() -> String {
    let urls: Vec<String> = RELAY_HOSTS
        .iter()
        .map(|h| format!("https://{h}/"))
        .collect();
    serde_json::to_string(&urls).unwrap_or_else(|_| "[]".to_string())
}

/// JSON for the page's own script: the strings of the running screens.
fn strings(app: &App) -> String {
    // `<` is escaped so that no string can close the script element.
    serde_json::to_string(&app.msg)
        .unwrap_or_else(|_| "{}".to_string())
        .replace('<', "\\u003c")
}

/// One page of the app, `route` being one of [`ROUTES`].
pub fn page(lang: Lang, app: &App, footer: &Footer, route: &str) -> String {
    // The page is at `<lang dir>/<route>/index.html`.
    let root = match lang {
        Lang::En => "../",
        Lang::Id => "../../",
    };
    let other = Lang::ALL.into_iter().find(|l| *l != lang).unwrap_or(lang);
    // The link page and the app page are one document for search engines.
    let canonical = format!("{SITE}{}app/", lang.dir());
    let alternates: String = Lang::ALL
        .iter()
        .map(|l| {
            format!(
                "<link rel=\"alternate\" hreflang=\"{}\" href=\"{SITE}{}app/\">\n",
                l.code(),
                l.dir()
            )
        })
        .collect();
    let other_link = format!("{root}{}{route}/", other.dir());
    let p = &app.page;
    let robots = if route == "r" {
        "<meta name=\"robots\" content=\"noindex\">\n"
    } else {
        ""
    };
    // `/app/` opens on sending, a link (`/r/`) on receiving. The heading says
    // which, and the title of the browser tab is the heading without its full stop.
    let heading = if route == "r" {
        &p.title_receive
    } else {
        &p.title
    };
    let tab_title = |text: &str| format!("{} · srsendd", text.trim_end_matches('.'));
    let tab = |label: &str, name: &str, current: bool, soon: bool| {
        let chip = if soon {
            format!(r#"<span class="tag">{}</span>"#, esc(&p.soon))
        } else {
            String::new()
        };
        let state = if current {
            r#" aria-current="page""#
        } else if soon {
            r#" aria-disabled="true""#
        } else {
            ""
        };
        if soon {
            format!(r#"<a class="tab"{state}>{}{chip}</a>"#, esc(label))
        } else {
            format!(
                r#"<button type="button" class="tab" data-tab="{name}"{state}>{}</button>"#,
                esc(label)
            )
        }
    };
    let lang_script = format!("<script src=\"{root}assets/lang-init.js\"></script>\n");
    format!(
        r##"<!doctype html>
<html lang="{code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="{csp}">
{lang_script}
<meta name="referrer" content="no-referrer">
{robots}<title>{tab_title}</title>
<link rel="canonical" href="{canonical}">
{alternates}<link rel="alternate" hreflang="x-default" href="{SITE}app/">
<meta name="description" content="{description}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="srsendd">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{canonical}">
<meta property="og:locale" content="{locale}">
<meta property="og:image" content="{SITE}assets/og-app.png">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="srsendd">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{title}">
<meta name="twitter:description" content="{description}">
<meta name="twitter:image" content="{SITE}assets/og-app.png">
<link rel="icon" href="{root}assets/favicon-32.png" sizes="32x32" type="image/png">
<link rel="icon" href="{root}assets/favicon-96.png" sizes="96x96" type="image/png">
<link rel="icon" href="{root}assets/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="{root}assets/apple-touch-icon.png">
<link rel="preload" href="{root}assets/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{root}assets/app.css">
</head>
<body data-route="{route}">
<a class="skip" href="#screen">{skip}</a>
<div class="app">
<header class="top">
<a class="brand" href="{root}{dir}">{logo}srsendd</a>
<nav aria-label="{back}">
<a class="about" href="{root}{dir}" aria-label="{back}">{about}</a>
{switch}
</nav>
</header>
<h1 id="heading" data-send="{h1_send}" data-receive="{h1_receive}">{h1}</h1>
<nav class="tabs" aria-label="{tabs_label}">
{send}
{receive}
{store}
{ssh}
</nav>
<section class="panel">
<div class="dither" aria-hidden="true"></div>
<div id="screen" tabindex="-1"><noscript>{noscript}</noscript></div>
</section>
<p class="foot">{note}</p>
<div class="cards">
<section class="card"><h2>{fast_title}</h2><p>{fast_text}</p>
<p class="card-links"><a class="button" href="{releases}">{fast_android}</a><a href="{root}{dir}#cli">{fast_other}</a></p></section>
<section class="card"><h2>{help_title}</h2>
<ul><li><a href="{root}{dir}#faq">{help_slow}</a></li><li><a href="{root}{dir}#faq">{help_safe}</a></li><li><a href="{relay_doc}">{help_relay}</a></li></ul></section>
</div>
</div>
{footer}<script type="application/json" id="strings">{json}</script>
<script type="application/json" id="relays">{relays}</script>
<script type="module" src="{root}assets/app.js"></script>
</body>
</html>
"##,
        lang_script = lang_script,
        code = lang.code(),
        locale = lang.locale(),
        csp = policy(),
        title = esc(&app.meta.title),
        description = esc(&app.meta.description),
        skip = esc(&p.skip),
        dir = lang.dir(),
        releases = "https://github.com/Sentrix-Group/srsendd/releases/latest",
        relay_doc = "https://github.com/Sentrix-Group/srsendd/blob/main/deploy/relay/README.md",
        fast_title = esc(&p.fast_title),
        fast_text = esc(&p.fast_text),
        fast_android = esc(&p.fast_android),
        fast_other = esc(&p.fast_other),
        help_title = esc(&p.help_title),
        help_slow = esc(&p.help_slow),
        help_safe = esc(&p.help_safe),
        help_relay = esc(&p.help_relay),
        logo = art::logo().svg_inline(r#"aria-hidden="true""#),
        back = esc(&p.back),
        about = esc(&p.about),
        switch = crate::render::lang_menu(lang, &other_link),
        h1 = esc(heading),
        h1_send = esc(&p.title),
        h1_receive = esc(&p.title_receive),
        tab_title = esc(&tab_title(heading)),
        tabs_label = esc(&p.tabs_label),
        send = tab(&p.send, "send", route == "app", false),
        store = tab(&p.store, "store", false, true),
        receive = tab(&p.receive, "receive", route == "r", false),
        ssh = tab(&p.ssh, "ssh", false, true),
        route = route,
        relays = relays_json(),
        noscript = esc(&p.noscript),
        note = esc(&p.note),
        json = strings(app),
        footer = crate::render::app_footer(root, lang, footer),
    )
}
