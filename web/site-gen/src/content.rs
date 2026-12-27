//! The copy of one language. Unknown or missing keys are errors.

use serde::Deserialize;

macro_rules! tables {
    ($($name:ident { $($field:ident: $ty:ty),+ $(,)? })+) => {$(
        /// One table of a content file.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(missing_docs)]
        pub struct $name { $(pub $field: $ty),+ }
    )+};
}

tables! {
    App { meta: Meta, page: AppPage, msg: std::collections::BTreeMap<String, String> }
    AppPage {
        skip: String, title: String, title_receive: String, back: String, about: String, language: String, tabs_label: String,
        note: String, send: String, store: String, receive: String, ssh: String, soon: String,
        noscript: String,
        fast_title: String, fast_text: String, fast_android: String, fast_other: String,
        help_title: String, help_slow: String, help_safe: String, help_relay: String,
    }
    Privacy {
        title: String, description: String, updated: String, back: String, intro: String,
        contact: String, sections: Vec<Section>,
    }
    Section { title: String, text: Vec<String>, items: Vec<String>, form: Option<bool> }
    Licenses {
        title: String, description: String, intro: Vec<String>, back: String,
        search: String, packages: String, no_file: String, repository: String,
        text_of: String, to_list: String, none: String,
    }
    LicenceIndex { packages: Vec<Package> }
    Package { name: String, version: String, license: String, repository: String, text: String }
    Content {
        meta: Meta, nav: Nav, hero: Hero, facts: Vec<Fact>, devices: Devices, film: Film,
        steps: Steps, paths: Paths, why: Why, faq: Faq, about: About, form: Form, help: Help,
        footer: Footer, guides: Guides,
    }
    Meta { title: String, description: String }
    Nav { label: String, skip: String, devices: String, how: String, relay: String, faq: String }
    Hero { banner: String, title: String, lead: String, choose: String, app: String }
    Fact { value: String, text: String }
    Devices {
        title: String, lead: String, label: String, soon: String, android: Android, web: Web,
        terminal: Terminal, ios: Ios, windows: Windows,
    }
    Android {
        name: String, note: String, title: String, text: String, items: Vec<String>,
        download: String, qr_alt: String, scan: String, scan_note: String, screens: Vec<Screen>,
    }
    Screen { caption: String, alt: String }
    Web {
        name: String, note: String, title: String, text: String, items: Vec<String>, open: String,
        caption: String, alt: String,
    }
    Terminal {
        name: String, note: String, title: String, text: String, items: Vec<String>,
        download: String, unix: String, windows: String, shots: Vec<Screen>,
    }
    Ios { name: String, title: String, text: String, open: String }
    Windows { name: String, title: String, text: String, see: String }
    Film { title: String, lead: String, alt: String }
    Steps { title: String, items: Vec<Step> }
    Step { title: String, text: String, alt: String }
    Paths { title: String, lead: String, alt: String, how: String, notes: Vec<Item> }
    Item { title: String, text: String }
    Why { title: String, items: Vec<Item> }
    Faq { title: String, items: Vec<FaqItem> }
    FaqItem { q: String, a: String }
    About { title: String, text: Vec<String> }
    Form {
        on: bool, title: String, lead: String, topic: String, question: String, idea: String,
        problem: String, help: String, message: String, email: String, email_note: String,
        note: String, privacy: String, send: String, empty: String, bad: String, wait: String,
        ok: String, failed: String, busy: String, mail: String,
    }
    Help {
        title: String, text: String, share: String, copy: String, copied: String, paste: String,
        more: String, star: String,
    }
    Footer { privacy: String, licenses: String,
        line: String, group: String, github: String, license: String, theme: String, system: String,
        built_with: String, reliakit_url: String,
        light: String, dark: String,
        nightly: String, changelog: String, contact: String,
        product: String, project: String, legal: String, web_app: String, download: String,
        relay: String, security: String, discussions: String, guides: String,
    }
    Guides { more: String, pages: Vec<Guide> }
    Guide {
        slug: String, name: String, title: String, description: String, heading: String,
        buttons: Vec<Button>, blocks: Vec<Block>,
    }
    Button { text: String, to: String }
    Block {
        h: Option<String>, p: Option<String>, steps: Option<Vec<String>>,
        items: Option<Vec<String>>, table: Option<Vec<Vec<String>>>,
    }
}
