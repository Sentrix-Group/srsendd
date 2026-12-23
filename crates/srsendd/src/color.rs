//! Semantic ANSI styling: colour carries meaning and is used sparingly.

/// When to colour human output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum ColorChoice {
    /// Only on a terminal that has not opted out.
    #[default]
    Auto,
    /// Always, except for JSON.
    Always,
    /// Never.
    Never,
}

// Sentrix gold for the title, one muted gray, three status hues.
const ACCENT: &str = "1;38;2;212;180;131";
const MUTED: &str = "38;2;139;148;158";
const GOOD: &str = "1;38;2;63;185;80";
const WARNING: &str = "1;38;2;210;153;34";
const BAD: &str = "1;38;2;248;81;73";

/// When disabled every method returns the text unchanged.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    enabled: bool,
}

impl Palette {
    pub fn resolve(
        choice: ColorChoice,
        terminal: bool,
        no_color: bool,
        term_dumb: bool,
        json: bool,
    ) -> Self {
        let enabled = !json
            && match choice {
                ColorChoice::Always => true,
                ColorChoice::Never => false,
                ColorChoice::Auto => terminal && !no_color && !term_dumb,
            };
        Self { enabled }
    }

    /// Whether colour is on.
    pub fn is_enabled(self) -> bool {
        self.enabled
    }

    fn sgr(self, code: &str, text: &str) -> String {
        if self.enabled {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn title(self, text: &str) -> String {
        self.sgr(ACCENT, text)
    }

    pub fn heading(self, text: &str) -> String {
        self.sgr("1", text)
    }

    pub fn label(self, text: &str) -> String {
        self.sgr(MUTED, text)
    }

    pub fn good(self, text: &str) -> String {
        self.sgr(GOOD, text)
    }

    pub fn warn(self, text: &str) -> String {
        self.sgr(WARNING, text)
    }

    pub fn bad(self, text: &str) -> String {
        self.sgr(BAD, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_rules() {
        let on = |c, tty, no, dumb, json| Palette::resolve(c, tty, no, dumb, json).enabled;
        assert!(on(ColorChoice::Auto, true, false, false, false));
        assert!(!on(ColorChoice::Auto, false, false, false, false));
        assert!(!on(ColorChoice::Auto, true, true, false, false));
        assert!(!on(ColorChoice::Auto, true, false, true, false));
        assert!(on(ColorChoice::Always, false, true, true, false));
        assert!(!on(ColorChoice::Always, true, false, false, true));
        assert!(!on(ColorChoice::Never, true, false, false, false));
    }
}
