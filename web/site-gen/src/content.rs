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
    Section { title: String, text: Vec<String>, items: Vec<String> }
    Licenses {
        title: String, description: String, intro: Vec<String>, back: String,
        search: String, packages: String, no_file: String, repository: String,
        text_of: String, to_list: String, none: String,
    }
    LicenceIndex { packages: Vec<Package> }
    Package { name: String, version: String, license: String, repository: String, text: String }
    Content {
        meta: Meta, nav: Nav, hero: Hero, card: Card, proof: Stat, stats: Vec<Stat>, how: How,
        android: Android, why: Why, compare: Compare, cli: Cli, status: Status, faq: Faq,
        about: About, footer: Footer,
    }
    Android { title: String, download: String, screens: Vec<Screen> }
    Screen { caption: String, alt: String }
    Compare {
        title: String, lead: String, columns: Vec<String>, rows: Vec<CompareRow>, after: String,
        small: String,
    }
    CompareRow { name: String, cells: Vec<String> }
    About { title: String, text: Vec<String> }
    Meta { title: String, description: String }
    Nav {
        label: String, skip: String, how: String, security: String, status: String, faq: String,
        language: String, star: String, download: String, menu: String,
    }
    Hero {
        title_before: String, title_after: String, lead: String, soon: String, app: String, note: String, how: String,
        strip: String,
    }
    Card {
        label: String, incoming: String, receiving: String, received: String, path: String,
        folder: String, folder_size: String, file: String, file_size: String, pattern: String,
        compare: String, nothing: String, decline: String, accept: String, saved: String,
        preview: String,
    }
    Stat { value: String, text: String }
    How { title: String, lead: String, cards: Vec<HowCard> }
    HowCard {
        title: String,
        text: String,
        tag: String,
        // Not built yet.
        soon: Option<bool>,
    }
    Why { title: String, lead: String, items: Vec<WhyItem> }
    WhyItem {
        title: String,
        text: String,
        // A file in the repository that the item links to.
        doc: Option<String>,
        soon: Option<bool>,
    }
    Cli {
        title: String, lead: String, tabs_label: String, cargo: String, download: String,
        termux: String, download_platforms: String, download_from: String, termux_comment: String,
        note: String, terminal_label: String, sender: String, receiver: String,
        dl_label: String, dl_windows: String, dl_linux: String, dl_linux_arm: String, dl_android: String, dl_all: String,
    }
    Status { title: String, lead: String, cards: Vec<StatusCard> }
    StatusCard { label: String, text: String }
    Faq { title: String, items: Vec<FaqItem> }
    FaqItem { q: String, a: String }
    Footer { privacy: String, licenses: String,
        line: String, group: String, github: String, license: String, theme: String, system: String,
        built_with: String, built_and: String, reliakit_url: String,
        light: String, dark: String,
        nightly: String, nightly_note: String, changelog: String, contact: String,
        product: String, project: String, legal: String, web_app: String, download: String,
        relay: String, security: String,
    }
}
