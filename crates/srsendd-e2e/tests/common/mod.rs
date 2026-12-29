//! Runs the real binary, and a scripted peer that can misbehave.

#![allow(dead_code, missing_docs)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, TransportAddr};
use srsendd_proto::hash::{self, Root};
use srsendd_proto::limits::{ALPN, CHUNK, VERSION};
use srsendd_proto::msg::{self, Control, DataHeader, Ext, Item};

// Windows needs more than 120 s for the 10,500 small files of the folder test.
const WAIT: Duration = Duration::from_secs(240);

/// The `srsendd` binary of this build profile, built once.
pub fn bin() -> &'static Path {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let test = std::env::current_exe().unwrap();
        // Somewhere below target/<profile>; the depth differs between Cargo versions.
        let profile = test
            .ancestors()
            .find(|p| p.ends_with("debug") || p.ends_with("release"))
            .expect("test binary outside a target directory");
        let mut build = Command::new(env!("CARGO"));
        build.args(["build", "--locked", "-p", "srsendd", "--target-dir"]);
        build.arg(profile.parent().unwrap());
        if profile.ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().unwrap().success(), "cannot build srsendd");
        profile.join(format!("srsendd{}", std::env::consts::EXE_SUFFIX))
    })
}

/// A directory of its own, removed at the end of a passing test.
pub struct Sandbox(pub PathBuf);

impl Sandbox {
    pub fn new(tag: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "srsendd-e2e-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The partial file of `name` below `dir`: its name carries a hash, so it is
    /// looked up. Without one, the path a partial file would never have.
    pub fn part(&self, dir: &str, name: &str) -> PathBuf {
        let prefix = format!("{name}.");
        std::fs::read_dir(self.path(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".srsendd.part"))
            })
            .unwrap_or_else(|| self.path(&format!("{dir}/{name}.srsendd.part")))
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes a file of `len` bytes that do not repeat in any chunk.
    pub fn file(&self, name: &str, len: usize) -> PathBuf {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, noise(len)).unwrap();
        path
    }

    pub fn command(&self) -> Command {
        let mut c = Command::new(bin());
        c.args(["--relay", "off"])
            .env("SRSENDD_DATA_DIR", self.path("data"));
        c
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

pub fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// A running child. Killed on drop, so a failed assertion leaks nothing.
pub struct Running {
    pub child: Child,
    pub stdin: Option<ChildStdin>,
    output: Arc<Mutex<String>>,
}

impl Running {
    pub fn start(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = Arc::new(Mutex::new(String::new()));
        let pipes: [Box<dyn Read + Send>; 2] = [
            Box::new(child.stdout.take().unwrap()),
            Box::new(child.stderr.take().unwrap()),
        ];
        for mut pipe in pipes {
            let output = output.clone();
            std::thread::spawn(move || {
                let mut buf = [0; 4096];
                while let Ok(n) = pipe.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                    output.lock().unwrap().push_str(&text);
                }
            });
        }
        Self {
            stdin: child.stdin.take(),
            child,
            output,
        }
    }

    pub fn output(&self) -> String {
        self.output.lock().unwrap().clone()
    }

    pub fn wait_for(&self, needle: &str) -> String {
        let start = Instant::now();
        loop {
            let out = self.output();
            if out.contains(needle) {
                return out;
            }
            assert!(start.elapsed() < WAIT, "no {needle:?} in:\n{out}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn answer(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    /// Exit code and everything printed.
    pub fn finish(self) -> (i32, String) {
        self.finish_within(WAIT)
    }

    /// Like [`Running::finish`] with another limit, for transfers that take long.
    pub fn finish_within(mut self, limit: Duration) -> (i32, String) {
        self.stdin = None;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(start.elapsed() < limit, "hung:\n{}", self.output());
            std::thread::sleep(Duration::from_millis(20));
        };
        // Let the readers drain the pipes.
        std::thread::sleep(Duration::from_millis(100));
        (status.code().unwrap_or(-1), self.output())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts `srsendd send` and returns it with its ticket.
pub fn sender(sandbox: &Sandbox, args: &[&std::ffi::OsStr]) -> (Running, String) {
    let mut c = sandbox.command();
    c.arg("-v").arg("send").args(args);
    let running = Running::start(c);
    let out = running.wait_for("Waiting for a receiver.");
    let ticket = out.lines().find(|l| l.starts_with("srs2endpoint")).unwrap();
    (running, ticket.to_string())
}

pub fn receiver(sandbox: &Sandbox, ticket: &str, extra: &[&str]) -> Running {
    let mut c = sandbox.command();
    c.args(extra)
        .arg("recv")
        .arg(ticket)
        .arg("--out")
        .arg(sandbox.path("out"));
    Running::start(c)
}

/// The value of an integer field in the first JSON line of an event.
pub fn number(output: &str, event: &str, field: &str) -> Option<u64> {
    let line = output
        .lines()
        .find(|l| l.contains(&format!("\"event\":\"{event}\"")))?;
    let rest = line.split(&format!("\"{field}\":")).nth(1)?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// A sender written for the tests, speaking the protocol by hand.
pub struct Peer {
    endpoint: Endpoint,
    pub ticket: String,
}

/// One accepted session of a [`Peer`].
pub struct Session {
    pub conn: Connection,
    tx: SendStream,
    rx: RecvStream,
}

impl Peer {
    pub async fn new() -> Self {
        Self::speaking(ALPN).await
    }

    /// A peer that only speaks this ALPN.
    pub async fn speaking(alpn: &[u8]) -> Self {
        Self::build(alpn, None).await
    }

    /// A peer that takes no more than `window` bytes on a stream before it
    /// reads some: one that never reads fills it at once.
    pub async fn stingy(window: u32) -> Self {
        Self::build(ALPN, Some(window)).await
    }

    async fn build(alpn: &[u8], window: Option<u32>) -> Self {
        let mut builder = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .alpns(vec![alpn.to_vec()]);
        if let Some(window) = window {
            let transport = iroh::endpoint::QuicTransportConfig::builder()
                .stream_receive_window(window.into())
                .build();
            builder = builder.transport_config(transport);
        }
        let endpoint = builder.bind().await.unwrap();
        while endpoint.addr().ip_addrs().next().is_none() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let addr = endpoint.addr();
        let ticket = srsendd_proto::ticket::encode(&srsendd_proto::ticket::Address {
            id: *addr.id.as_bytes(),
            addrs: addr.ip_addrs().copied().collect(),
            relays: Vec::new(),
        });
        Self { endpoint, ticket }
    }

    /// Handles every incoming handshake in the background and keeps none.
    pub fn handshakes_only(&self) {
        let endpoint = self.endpoint.clone();
        tokio::spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                let _ = incoming.await;
            }
        });
    }

    /// Accepts a receiver and exchanges `Hello`.
    pub async fn accept(&self) -> Session {
        self.accept_as(VERSION).await
    }

    /// Like [`Peer::accept`], and the `Hello` announces progress messages, as
    /// a current sender does. Returns whether the receiver announced them.
    pub async fn accept_announcing(&self) -> (Session, bool) {
        let conn = self.endpoint.accept().await.unwrap().await.unwrap();
        let (tx, rx) = conn.accept_bi().await.unwrap();
        let mut session = Session { conn, tx, rx };
        let Some(Control::Hello { ext, .. }) = session.read().await else {
            panic!("no Hello");
        };
        session
            .send(&Control::Hello {
                version: VERSION,
                ext: Ext::from([(msg::hello::PROGRESS, vec![1])]),
            })
            .await;
        (session, ext.contains_key(&msg::hello::PROGRESS))
    }

    /// Like [`Peer::accept`], and the `Hello` carries these bytes as the name
    /// of the device. Returns the bytes the receiver sent as its name.
    pub async fn accept_named(&self, name: &[u8]) -> (Session, Option<Vec<u8>>) {
        let conn = self.endpoint.accept().await.unwrap().await.unwrap();
        let (tx, rx) = conn.accept_bi().await.unwrap();
        let mut session = Session { conn, tx, rx };
        let Some(Control::Hello { ext, .. }) = session.read().await else {
            panic!("no Hello");
        };
        session
            .send(&Control::Hello {
                version: VERSION,
                ext: Ext::from([(msg::hello::NAME, name.to_vec())]),
            })
            .await;
        (session, ext.get(&msg::hello::NAME).cloned())
    }

    /// Accepts a receiver and greets it with this protocol version.
    pub async fn accept_as(&self, version: u32) -> Session {
        let conn = self.endpoint.accept().await.unwrap().await.unwrap();
        let (tx, rx) = conn.accept_bi().await.unwrap();
        let mut session = Session { conn, tx, rx };
        assert!(matches!(session.read().await, Some(Control::Hello { .. })));
        session
            .send(&Control::Hello {
                version,
                ext: Ext::new(),
            })
            .await;
        session
    }
}

/// A receiver written for the tests: dials the sender in `ticket` and greets
/// it, announcing progress messages if asked to. The endpoint is returned so
/// that it stays open.
pub async fn dial(ticket: &str, announce: bool) -> (Endpoint, Session) {
    let ext = if announce {
        Ext::from([(msg::hello::PROGRESS, vec![1])])
    } else {
        Ext::new()
    };
    dial_with(ticket, ext).await
}

/// [`dial`] with a greeting that carries these extensions.
pub async fn dial_with(ticket: &str, ext: Ext) -> (Endpoint, Session) {
    let Ok(srsendd_proto::ticket::Parsed::Current(address)) = srsendd_proto::ticket::parse(ticket)
    else {
        panic!("not a version 2 ticket");
    };
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .unwrap();
    let addr = EndpointAddr::from_parts(
        EndpointId::from_bytes(&address.id).unwrap(),
        address.addrs.iter().map(|a| TransportAddr::Ip(*a)),
    );
    let conn = endpoint.connect(addr, ALPN).await.unwrap();
    let (tx, rx) = conn.open_bi().await.unwrap();
    let mut session = Session { conn, tx, rx };
    session
        .send(&Control::Hello {
            version: VERSION,
            ext,
        })
        .await;
    (endpoint, session)
}

impl Session {
    /// Reads `Hello` and the offer, accepts it and takes the data stream.
    /// Returns what the sender announced in its `Hello`.
    pub async fn accept_all(&mut self) -> (bool, RecvStream) {
        let Some(Control::Hello { ext, .. }) = self.read().await else {
            panic!("no Hello");
        };
        assert!(matches!(self.read().await, Some(Control::Offer { .. })));
        assert!(matches!(self.read().await, Some(Control::Items { .. })));
        self.send(&Control::Accept { ext: Ext::new() }).await;
        let stream = self.conn.accept_uni().await.unwrap();
        (ext.contains_key(&msg::hello::PROGRESS), stream)
    }

    pub async fn send(&mut self, message: &Control) {
        let frame = msg::encode_frame(message).unwrap();
        let _ = self.tx.write_all(&frame).await;
    }

    /// Sends bytes as a frame payload, valid or not.
    pub async fn send_raw(&mut self, payload: &[u8]) {
        let _ = self
            .tx
            .write_all(&(payload.len() as u32).to_le_bytes())
            .await;
        let _ = self.tx.write_all(payload).await;
    }

    pub async fn read(&mut self) -> Option<Control> {
        let mut header = [0; 4];
        self.rx.read_exact(&mut header).await.ok()?;
        let mut payload = vec![0; msg::frame_len(header).unwrap()];
        self.rx.read_exact(&mut payload).await.ok()?;
        Some(msg::decode(&payload).unwrap())
    }

    pub async fn offer(&mut self, items: Vec<Item>) {
        let total_bytes = items.iter().map(Item::size).sum();
        self.send(&Control::Offer {
            count: items.len() as u32,
            total_bytes,
            ext: Ext::new(),
        })
        .await;
        self.send(&Control::Items {
            items,
            ext: Ext::new(),
        })
        .await;
    }

    /// Reads until `Accept` and returns the first chunk wanted of item 0.
    pub async fn accepted(&mut self) -> u64 {
        let mut next = 0;
        loop {
            match self.read().await.expect("no Accept") {
                Control::Resume { have, .. } => next = have[0].next_chunk,
                Control::Accept { .. } => return next,
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    /// Sends `count` chunks of one file from `start`, without ending it.
    pub async fn chunks(&mut self, data: &[u8], start: usize, count: usize) -> SendStream {
        let mut stream = self.conn.open_uni().await.unwrap();
        let header = DataHeader {
            item: 0,
            start_chunk: start as u64,
        };
        stream.write_all(&header.encode()).await.unwrap();
        for chunk in data.chunks(CHUNK).skip(start).take(count) {
            stream.write_all(chunk).await.unwrap();
            stream.write_all(&hash::chunk(chunk)).await.unwrap();
        }
        stream
    }

    /// Ends the file and the data stream, then waits for `Complete`.
    pub async fn complete(&mut self, data: &[u8], mut stream: SendStream) {
        let mut root = Root::new();
        data.chunks(CHUNK).for_each(|c| root.push(&hash::chunk(c)));
        stream.write_all(&root.finish()).await.unwrap();
        let end = DataHeader {
            item: DataHeader::END,
            start_chunk: 0,
        };
        stream.write_all(&end.encode()).await.unwrap();
        stream.finish().unwrap();
        assert!(matches!(self.read().await, Some(Control::Complete { .. })));
        self.conn.close(0u32.into(), b"");
    }
}

pub fn file_item(path: &str, size: u64) -> Item {
    Item::File {
        path: path.to_string(),
        size,
        mtime: 0,
        ext: Ext::new(),
    }
}
