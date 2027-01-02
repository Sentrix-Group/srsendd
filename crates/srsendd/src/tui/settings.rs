//! What the terminal screen remembers, per user. Only the terminal screen reads
//! it: `send` and `recv` keep their own options.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Where received files go.
    pub dir: PathBuf,
    /// Only look for devices on the same network: no relay.
    pub same_network: bool,
    /// Colours and pictures; off is a plain screen.
    pub color: bool,
    /// What this device calls itself to the other side; none is the kind of
    /// computer, see [`srsendd_core::device_name`].
    pub name: Option<String>,
    /// Clicks and the wheel work. Off gives the terminal its own text selection back.
    pub mouse: bool,
    /// Past transfers are written down, see [`super::history`].
    pub history: bool,
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub(super) fn home() -> Option<PathBuf> {
    var("USERPROFILE").or_else(|| var("HOME"))
}

/// The folder of the settings file.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = var("SRSENDD_CONFIG_DIR") {
        return Some(dir);
    }
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|h| h.join(".config")))
    };
    base.map(|b| b.join("srsendd"))
}

/// The Downloads folder, or the current folder when there is none.
pub fn downloads() -> PathBuf {
    home()
        .map(|h| h.join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dir: downloads(),
            same_network: false,
            color: true,
            name: None,
            mouse: true,
            history: true,
        }
    }
}

const FILE: &str = "tui.conf";

impl Settings {
    /// The name this device gives itself: the chosen one, or the kind of computer.
    pub fn device_name(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| srsendd_core::device_name().to_string())
    }

    pub fn load() -> Self {
        config_dir().map_or_else(Self::default, |d| Self::load_in(&d))
    }

    pub fn load_in(dir: &Path) -> Self {
        let mut s = Self::default();
        let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
            return s;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("dir", v) if !v.is_empty() => s.dir = PathBuf::from(v),
                ("connection", "lan") => s.same_network = true,
                ("connection", "auto") => s.same_network = false,
                ("colors", "off") => s.color = false,
                ("colors", "on") => s.color = true,
                ("name", v) => s.name = srsendd_proto::name::device(v),
                ("mouse", "off") => s.mouse = false,
                ("mouse", "on") => s.mouse = true,
                ("history", "off") => s.history = false,
                ("history", "on") => s.history = true,
                _ => {}
            }
        }
        s
    }

    /// Saves, best effort: a screen that cannot write its settings still works.
    pub fn save_in(&self, dir: &Path) {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let mut text = format!(
            "dir={}\nconnection={}\ncolors={}\nmouse={}\nhistory={}\n",
            self.dir.display(),
            if self.same_network { "lan" } else { "auto" },
            if self.color { "on" } else { "off" },
            if self.mouse { "on" } else { "off" },
            if self.history { "on" } else { "off" },
        );
        if let Some(name) = &self.name {
            text.push_str(&format!("name={name}\n"));
        }
        let part = dir.join(format!("{FILE}.part"));
        if std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join(FILE));
        }
    }
}

/// A folder name as the settings screen shows it: the last part when narrow.
pub fn leaf(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_unknown_lines_are_ignored() {
        let dir = std::env::temp_dir().join(format!("srsendd-tui-settings-{}", std::process::id()));
        let file = dir.join(FILE);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &file,
            "dir=/tmp/x y\nconnection=lan\ncolors=off\nmouse=off\nhistory=off\nnonsense\nfoo=bar\n",
        )
        .unwrap();
        let s = Settings::load_in(&dir);
        assert_eq!(
            s,
            Settings {
                dir: PathBuf::from("/tmp/x y"),
                same_network: true,
                color: false,
                name: None,
                mouse: false,
                history: false,
            }
        );
        // A name is kept, cleaned when it is read, and an empty one is none.
        let mut named = s.clone();
        named.name = Some("The desk".to_string());
        named.save_in(&dir);
        assert_eq!(Settings::load_in(&dir), named);
        std::fs::write(
            dir.join("tui.conf"),
            "dir=/tmp/x y\nname= The\u{202e}  desk \nconnection=lan\ncolors=off\n",
        )
        .unwrap();
        assert_eq!(Settings::load_in(&dir).name.as_deref(), Some("The desk"));
        std::fs::write(dir.join("tui.conf"), "dir=/tmp/x y\nname=\n").unwrap();
        assert_eq!(Settings::load_in(&dir).name, None);
        s.save_in(&dir);
        let mut t = s.clone();
        t.same_network = false;
        t.save_in(&dir);
        assert_eq!(Settings::load_in(&dir), t);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
