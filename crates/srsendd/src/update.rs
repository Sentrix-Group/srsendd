//! Asks GitHub which release is the newest. Only when the person asks for it:
//! nothing here runs by itself, and nothing is installed.

use std::time::Duration;

/// GitHub answers this address with a redirect to the newest release.
const LATEST: &str = "https://github.com/Sentrix-Group/srsendd/releases/latest";

/// How long the whole question may take.
const LIMIT: Duration = Duration::from_secs(10);

/// The version of this program.
pub const MINE: &str = env!("CARGO_PKG_VERSION");

/// What to run to get the newest release.
pub const INSTALL: &str = if cfg!(windows) {
    "irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex"
} else {
    "curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh"
};

/// Where the notes of a release are.
pub fn notes(version: &str) -> String {
    format!("What is new: https://github.com/Sentrix-Group/srsendd/releases/tag/v{version}")
}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// This version is the newest, or newer than the newest release.
    Current,
    /// A newer release, with its version.
    Newer(String),
}

/// The three numbers of a version. What follows them is ignored.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.trim_start_matches('v').splitn(3, '.');
    let mut next = || {
        let part = parts.next()?;
        let digits = part
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(part.len());
        part[..digits].parse().ok()
    };
    Some([next()?, next()?, next()?])
}

/// The version in the address of a release, `.../releases/tag/v0.1.2`.
fn version_in(location: &str) -> Option<&str> {
    let tag = location.rsplit_once("/releases/tag/")?.1;
    let version = tag.strip_prefix('v')?;
    numbers(version).map(|_| version)
}

/// Compares the release at `location` with the version `mine`.
fn compare(location: &str, mine: &str) -> Option<Found> {
    let latest = version_in(location)?;
    Some(if numbers(latest)? > numbers(mine)? {
        Found::Newer(latest.to_string())
    } else {
        Found::Current
    })
}

async fn ask(url: &str) -> Result<Found, String> {
    // The TLS library wants to be told once which cryptography to use. This
    // is the one the network library already brings.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("srsendd")
        .build()
        .map_err(|e| format!("cannot start the check: {e}"))?;
    let answer =
        client.head(url).send().await.map_err(|_| {
            "could not reach github.com. Check the internet connection.".to_string()
        })?;
    answer
        .headers()
        .get("location")
        .and_then(|l| l.to_str().ok())
        .and_then(|l| compare(l, MINE))
        .ok_or_else(|| "github.com did not say which release is the newest.".to_string())
}

async fn check_at(url: &str) -> Result<Found, String> {
    match tokio::time::timeout(LIMIT, ask(url)).await {
        Ok(found) => found,
        Err(_) => Err("github.com did not answer in 10 seconds.".to_string()),
    }
}

/// Asks GitHub once. The error is a sentence for the person.
pub async fn check() -> Result<Found, String> {
    check_at(LATEST).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn the_notes_are_at_the_tag_of_the_release() {
        assert_eq!(
            notes("0.2.0"),
            "What is new: https://github.com/Sentrix-Group/srsendd/releases/tag/v0.2.0"
        );
    }

    #[test]
    fn a_release_address_is_compared_with_this_version() {
        let at = |v: &str| format!("https://github.com/Sentrix-Group/srsendd/releases/tag/{v}");
        assert_eq!(
            compare(&at("v0.1.2"), "0.1.1"),
            Some(Found::Newer("0.1.2".into()))
        );
        assert_eq!(
            compare(&at("v0.10.0"), "0.9.9"),
            Some(Found::Newer("0.10.0".into()))
        );
        assert_eq!(compare(&at("v0.1.1"), "0.1.1"), Some(Found::Current));
        assert_eq!(compare(&at("v0.1.0"), "0.1.1"), Some(Found::Current));
        // Not a release address, or not a version: no answer, never "newer".
        assert_eq!(compare(&at("nightly"), "0.1.1"), None);
        assert_eq!(compare("https://github.com/login", "0.1.1"), None);
        assert_eq!(compare(&at("v1.x.0"), "0.1.1"), None);
    }

    /// A server on this machine that answers one request with `answer`.
    async fn server(answer: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/latest", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request).await;
            let _ = stream.write_all(answer.as_bytes()).await;
        });
        url
    }

    #[tokio::test]
    async fn the_redirect_is_read_and_not_followed() {
        let url = server(
            "HTTP/1.1 302 Found\r\nLocation: https://github.com/Sentrix-Group/srsendd/releases/tag/v999.0.0\r\nContent-Length: 0\r\n\r\n",
        )
        .await;
        assert_eq!(check_at(&url).await, Ok(Found::Newer("999.0.0".into())));
    }

    #[tokio::test]
    async fn no_redirect_and_no_server_are_told_in_words() {
        let url = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
        assert!(check_at(&url).await.unwrap_err().contains("did not say"));
        // Nobody listens on this port.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/latest", listener.local_addr().unwrap());
        drop(listener);
        assert!(
            check_at(&url)
                .await
                .unwrap_err()
                .contains("could not reach")
        );
    }
}
