//! One transfer, one receiver.
//!
//! A receiver has a new network identity every time it starts, so the sender
//! cannot tell a receiver that comes back from another device by its identity.
//! The receiver therefore keeps a random token for the transfer it is working
//! on, on disk from the moment the offer is accepted, and sends it in its
//! greeting. The
//! sender gives the transfer to the first token that accepts. Anyone else is
//! turned away before the offer is sent, so a second device never learns what
//! is being sent.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use srsendd_proto::hash::chunk;
use srsendd_proto::msg::CLAIM_LEN;
use tokio::sync::watch;

use crate::error::{Error, failed};

pub(crate) type Token = [u8; CLAIM_LEN];

// ---- the receiver: a token that survives a restart

fn file(data: &Path, out: &Path, sender: &[u8]) -> PathBuf {
    let mut id = out.as_os_str().as_encoded_bytes().to_vec();
    id.push(0);
    id.extend_from_slice(sender);
    let name: String = chunk(&id)[..8].iter().map(|b| format!("{b:02x}")).collect();
    data.join("claims").join(name)
}

/// The token an earlier run of this transfer kept: it was accepted then.
pub(crate) fn load(data: &Path, out: &Path, sender: &[u8]) -> Option<Token> {
    let bytes = std::fs::read(file(data, out, sender)).ok()?;
    Token::try_from(bytes.as_slice()).ok()
}

/// The token for this sender and output folder: read from disk if an earlier run
/// of this transfer kept one, otherwise a new one. Nothing is written here.
pub(crate) fn load_or_new(data: &Path, out: &Path, sender: &[u8]) -> Token {
    if let Some(token) = load(data, out, sender) {
        return token;
    }
    let mut token = Token::default();
    token.copy_from_slice(&iroh::SecretKey::generate().to_bytes()[..CLAIM_LEN]);
    token
}

/// Keeps the token on disk, written whole under another name and then moved:
/// never half a token. Called when the offer is accepted, before the sender is told.
pub(crate) fn save(data: &Path, out: &Path, sender: &[u8], token: &Token) -> Result<(), Error> {
    let path = file(data, out, sender);
    let claims = path.parent().unwrap_or(data);
    std::fs::create_dir_all(claims).map_err(|e| failed("claim", e))?;
    let partial = path.with_extension("tmp");
    // A file left by an older run would keep its old mode.
    let _ = std::fs::remove_file(&partial);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        // Only the owner may read the token or list the folder.
        std::fs::set_permissions(claims, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| failed("claim", e))?;
        open.mode(0o600);
    }
    let mut file = open.open(&partial).map_err(|e| failed("claim", e))?;
    std::io::Write::write_all(&mut file, token).map_err(|e| failed("claim", e))?;
    std::fs::rename(&partial, &path).map_err(|e| failed("claim", e))?;
    Ok(())
}

/// The transfer is over, declined or refused: the next one starts with a new token.
pub(crate) fn forget(data: &Path, out: &Path, sender: &[u8]) {
    let path = file(data, out, sender);
    let _ = std::fs::remove_file(&path);
    // Folders made only for the token go with it, so a refused session leaves
    // nothing behind. `remove_dir` fails, harmlessly, when they hold anything.
    if let Some(claims) = path.parent() {
        let _ = std::fs::remove_dir(claims);
    }
    let _ = std::fs::remove_dir(data);
}

// ---- the sender: who holds the transfer

/// What a new connection finds.
pub(crate) enum Check {
    /// Nobody holds the transfer.
    Free,
    /// The holder is back. Resolves when a newer session of the same holder
    /// takes over, or the sender releases the transfer: this one must end.
    Own(watch::Receiver<u64>),
    /// Someone else holds it.
    Busy,
    /// This token held it and the sender took it back.
    Released,
}

struct Owner {
    token: Token,
    /// Sessions of the holder that are running.
    sessions: u32,
    /// When the last of them ended, while the holder is away.
    left_at: Option<Instant>,
}

struct State {
    owner: Option<Owner>,
    /// Tokens the sender took the transfer back from.
    released: Vec<Token>,
    /// Accepted sessions of receivers that sent no token, such as an old page.
    nameless: u32,
    /// Counts up whenever a running session must end.
    kick: watch::Sender<u64>,
}

pub(crate) struct Claims {
    state: Mutex<State>,
}

impl Claims {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State {
                owner: None,
                released: Vec::new(),
                nameless: 0,
                kick: watch::channel(0).0,
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Decides about a connection from its greeting, before the offer.
    pub(crate) fn check(&self, token: Option<Token>) -> Check {
        let mut s = self.state();
        if token.is_some_and(|t| s.released.contains(&t)) {
            return Check::Released;
        }
        let Some(owner) = &mut s.owner else {
            return Check::Free;
        };
        if token == Some(owner.token) {
            // The holder, back: the older connection of it is over.
            owner.sessions += 1;
            owner.left_at = None;
            let kick = s.kick.clone();
            kick.send_modify(|n| *n += 1);
            return Check::Own(s.kick.subscribe());
        }
        // However long the holder is away: the transfer is never handed to
        // another device. The sender ends it when its wait is over.
        Check::Busy
    }

    /// The receiver accepted: the transfer is its. False when another token
    /// got there first (two receivers that both saw the offer).
    pub(crate) fn bind(
        &self,
        token: Option<Token>,
        own: bool,
    ) -> Result<Option<watch::Receiver<u64>>, ()> {
        let mut s = self.state();
        let Some(token) = token else {
            // Nobody to remember, but the sender can still end this session.
            s.nameless += 1;
            return Ok(Some(s.kick.subscribe()));
        };
        match &s.owner {
            None => {
                s.owner = Some(Owner {
                    token,
                    sessions: 1,
                    left_at: None,
                });
                Ok(Some(s.kick.subscribe()))
            }
            // Already counted by check().
            Some(o) if o.token == token && own => Ok(None),
            Some(o) if o.token == token => {
                if let Some(o) = &mut s.owner {
                    o.sessions += 1;
                    o.left_at = None;
                }
                Ok(Some(s.kick.subscribe()))
            }
            Some(_) => Err(()),
        }
    }

    /// A session of the holder ended.
    pub(crate) fn left(&self, token: Option<Token>) {
        let mut s = self.state();
        if let (Some(owner), Some(token)) = (&mut s.owner, token)
            && owner.token == token
        {
            owner.sessions = owner.sessions.saturating_sub(1);
            if owner.sessions == 0 {
                owner.left_at = Some(Instant::now());
            }
        }
    }

    /// An accepted session of a receiver without a token ended.
    pub(crate) fn nameless_left(&self) {
        let mut s = self.state();
        s.nameless = s.nameless.saturating_sub(1);
    }

    /// The holder declined or finished: nobody holds the transfer any more.
    /// From a device that does not hold it, nothing changes.
    pub(crate) fn end(&self, token: Option<Token>) {
        let mut s = self.state();
        if s.owner.as_ref().is_some_and(|o| Some(o.token) == token) {
            s.owner = None;
        }
    }

    /// Whether a device has accepted the transfer, with a token or without.
    pub(crate) fn taken(&self) -> bool {
        let s = self.state();
        s.owner.is_some() || s.nameless > 0
    }

    /// The sender takes the transfer back at once. The running session of the
    /// holder ends, and the holder is told so if it dials again.
    pub(crate) fn release(&self) -> bool {
        let mut s = self.state();
        let owner = s.owner.take();
        if owner.is_none() && s.nameless == 0 {
            return false;
        }
        if let Some(owner) = owner {
            s.released.push(owner.token);
        }
        s.kick.send_modify(|n| *n += 1);
        true
    }

    /// The token of the device that holds the transfer, while no session of
    /// it is running: it accepted and is away.
    pub(crate) fn away(&self) -> Option<Token> {
        let s = self.state();
        let owner = s.owner.as_ref().filter(|o| o.sessions == 0);
        owner.map(|o| o.token)
    }

    /// Since when the holder is away, if it is.
    pub(crate) fn away_since(&self) -> Option<Instant> {
        let s = self.state();
        s.owner.as_ref().filter(|o| o.sessions == 0)?.left_at
    }

    /// Whether a device holds the transfer.
    pub(crate) fn held(&self) -> bool {
        self.state().owner.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    const A: Token = [1; CLAIM_LEN];
    const B: Token = [2; CLAIM_LEN];

    fn claims() -> Claims {
        Claims::new()
    }

    #[test]
    fn the_first_to_accept_holds_it_and_another_is_turned_away() {
        let c = claims();
        assert!(matches!(c.check(Some(A)), Check::Free));
        assert!(
            matches!(c.check(Some(B)), Check::Free),
            "nothing is held before an accept"
        );
        assert!(c.bind(Some(A), false).is_ok());
        assert!(matches!(c.check(Some(B)), Check::Busy));
        assert!(
            matches!(c.check(None), Check::Busy),
            "an older receiver too"
        );
        assert!(
            c.bind(Some(B), false).is_err(),
            "both saw the offer, A accepted first"
        );
    }

    #[test]
    fn the_holder_comes_back_with_the_same_token_whatever_its_identity() {
        let c = claims();
        c.bind(Some(A), false).unwrap();
        c.left(Some(A));
        assert!(
            matches!(c.check(Some(B)), Check::Busy),
            "gone, but not for long"
        );
        assert!(matches!(c.check(Some(A)), Check::Own(_)));
    }

    #[test]
    fn the_older_session_of_the_holder_is_ended_when_it_comes_back() {
        let c = claims();
        let old = c.bind(Some(A), false).unwrap().unwrap();
        assert!(!old.has_changed().unwrap());
        assert!(matches!(c.check(Some(A)), Check::Own(_)));
        assert!(old.has_changed().unwrap());
    }

    /// H2 of the review: a transfer is never freed for another device by
    /// time alone. The sender ends it instead, see `send.rs`.
    #[test]
    fn a_holder_that_is_away_is_never_replaced_by_another_device() {
        let c = claims();
        assert!(c.away_since().is_none());
        c.bind(Some(A), false).unwrap();
        assert!(c.away_since().is_none(), "it is here");
        c.left(Some(A));
        let since = c.away_since().expect("away");
        std::thread::sleep(Duration::from_millis(80));
        assert!(matches!(c.check(Some(B)), Check::Busy));
        assert!(matches!(c.check(None), Check::Busy));
        assert!(c.held());
        assert_eq!(
            c.away_since(),
            Some(since),
            "a stranger does not reset the time"
        );
        assert!(matches!(c.check(Some(A)), Check::Own(_)));
        assert!(c.away_since().is_none());
    }

    #[test]
    fn a_holder_with_a_session_running_is_not_timed_out() {
        let c = claims();
        c.bind(Some(A), false).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        assert!(matches!(c.check(Some(B)), Check::Busy));
    }

    #[test]
    fn ending_it_frees_it_at_once() {
        let c = claims();
        c.bind(Some(A), false).unwrap();
        // Not by a device that does not hold it.
        c.end(Some(B));
        c.end(None);
        assert!(c.taken());
        assert!(matches!(c.check(Some(B)), Check::Busy));
        c.end(Some(A));
        assert!(!c.taken());
        assert!(matches!(c.check(Some(B)), Check::Free));
    }

    #[test]
    fn releasing_frees_it_ends_the_running_session_and_refuses_the_old_holder() {
        let c = claims();
        let running = c.bind(Some(A), false).unwrap().unwrap();
        assert!(c.release());
        assert!(running.has_changed().unwrap());
        assert!(matches!(c.check(Some(A)), Check::Released));
        assert!(matches!(c.check(Some(B)), Check::Free));
        assert!(!c.release(), "nothing to release twice");
    }

    #[test]
    fn a_receiver_without_a_token_never_holds_anything() {
        let c = claims();
        assert!(c.bind(None, false).unwrap().is_some());
        assert!(!c.held());
        assert!(matches!(c.check(None), Check::Free));
    }

    #[test]
    fn releasing_also_ends_a_session_without_a_token() {
        let c = claims();
        let running = c.bind(None, false).unwrap().unwrap();
        assert!(c.release());
        assert!(running.has_changed().unwrap());
        c.nameless_left();
        assert!(!c.release(), "nobody is left to release");
    }

    #[test]
    fn the_token_is_kept_on_disk_once_saved_until_it_is_forgotten() {
        let dir = std::env::temp_dir().join(format!("srsendd-claim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("out");
        let first = load_or_new(&dir, &out, b"sender");
        assert!(!dir.exists(), "asking for a token writes nothing");
        assert_ne!(
            load_or_new(&dir, &out, b"sender"),
            first,
            "unsaved, it is new each time"
        );
        save(&dir, &out, b"sender", &first).unwrap();
        assert_eq!(
            load_or_new(&dir, &out, b"sender"),
            first,
            "a restart keeps it"
        );
        assert_ne!(load_or_new(&dir, &out, b"other sender"), first);
        assert_ne!(load_or_new(&dir, &dir.join("elsewhere"), b"sender"), first);
        forget(&dir, &out, b"sender");
        assert_ne!(
            load_or_new(&dir, &out, b"sender"),
            first,
            "a new transfer, a new token"
        );
        assert!(!dir.exists(), "forgetting leaves no folder behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_token_and_its_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("srsendd-claim-mode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("out");
        save(&dir, &out, b"sender", &[7; CLAIM_LEN]).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let token = file(&dir, &out, b"sender");
        assert_eq!(mode(&token), 0o600);
        assert_eq!(mode(token.parent().unwrap()), 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
