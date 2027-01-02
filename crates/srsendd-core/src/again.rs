//! Finding each other again on a local network, see `srsendd_proto::again`.
//!
//! A ticket names the addresses the sender had when it was made. When both
//! devices have moved to another network and no relay can be reached, such as
//! on a hotspot without internet, nothing tells the receiver where the sender
//! is now. So a sender whose receiver accepted and went away announces its
//! addresses over mDNS, under a name only that receiver can work out, and the
//! receiver adds what it hears to its next dial. The key check of the
//! connection, the claim token and the hash of the offer stay what they are:
//! a false answer can only add an address that then does not answer.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use iroh::{Endpoint, EndpointId};
use srsendd_proto::again::{MAX_SAID, SERVICE, key, name, open, seal};
use tokio::sync::{mpsc, watch};

use crate::claim::Token;
use crate::nearby::{Said, mdns, mdns_id};

/// The attribute that holds what the sender says, see `srsendd_proto::again::seal`.
const SAID: &str = "a";
/// mDNS starts afresh this often while a device announces or listens, so
/// that the names other devices say under the service do not pile up.
const RENEW: Duration = Duration::from_secs(60);

fn text(token: &Token, sender: EndpointId) -> String {
    data_encoding::BASE32_NOPAD
        .encode(&name(token, sender.as_bytes()))
        .to_ascii_lowercase()
}

/// A number that is larger each time it is asked for. A count and not the
/// clock: everybody on the network can read it. It starts again with the
/// program, and so does the key it is checked with.
fn next_number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Relaxed).saturating_add(1)
}

/// A sender that announces where it is. Dropping it ends the announcement.
pub(crate) struct Beacon(tokio::task::JoinHandle<()>);

impl Drop for Beacon {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Announces the local addresses of `ep` for the receiver that has `token`.
/// `None` when the local network cannot be used: the transfer goes on without.
pub(crate) fn announce(ep: &Endpoint, token: &Token) -> Option<Beacon> {
    let id = text(token, ep.id());
    let key = key(token, ep.id().as_bytes());
    let sign = move |addrs: &BTreeSet<SocketAddr>| {
        let addrs: Vec<SocketAddr> = addrs.iter().copied().collect();
        BASE64URL_NOPAD.encode(&seal(&key, next_number(), &addrs))
    };
    let said = Said {
        addrs: true,
        name: None,
        signed: Some((SAID, Box::new(sign))),
        renew: Some(RENEW),
    };
    mdns(ep, SERVICE, id, said, mpsc::channel(1).0)
        .ok()
        .map(Beacon)
}

/// What a receiver keeps about its sender from one time of listening to the
/// next: the highest number it has heard, so that nothing older counts again.
#[derive(Debug, Clone, Default)]
pub(crate) struct Newest(Arc<AtomicU64>);

/// A receiver that listens for its sender. Dropping it ends the listening.
pub(crate) struct Ear {
    mdns: tokio::task::JoinHandle<()>,
    task: tokio::task::JoinHandle<()>,
    found: watch::Receiver<Vec<SocketAddr>>,
    /// Answers under the right name that were dropped: no check, a wrong
    /// one, or nothing newer than what is known.
    dropped: Arc<AtomicU64>,
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.mdns.abort();
        self.task.abort();
    }
}

/// The addresses of an answer, if the sender itself said them and they are
/// newer than `newest`. Anybody can answer under the name, so the check is
/// the first thing looked at, and an answer that fails it changes nothing.
fn said_by_sender(
    key: &[u8; 32],
    said: Option<&str>,
    newest: &AtomicU64,
) -> Option<Vec<SocketAddr>> {
    let said = said.filter(|s| s.len() <= MAX_SAID.div_ceil(3) * 4)?;
    let bytes = BASE64URL_NOPAD.decode(said.as_bytes()).ok()?;
    let (number, addrs) = open(key, &bytes)?;
    // An old announcement said again by somebody else is not news.
    (newest.fetch_max(number, Relaxed) < number).then_some(addrs)
}

/// Listens on the networks of `ep` for the sender of the transfer that `token`
/// holds. `None` when the local network cannot be used.
pub(crate) fn listen(
    ep: &Endpoint,
    token: &Token,
    sender: EndpointId,
    newest: &Newest,
) -> Option<Ear> {
    let wanted = text(token, sender);
    let key = key(token, sender.as_bytes());
    let (tx, mut heard) = mpsc::channel(16);
    // Under this endpoint's own id, which is new for every run, and with
    // nothing announced.
    let said = Said {
        renew: Some(RENEW),
        ..Said::default()
    };
    let mdns = mdns(ep, SERVICE, mdns_id(ep.id()), said, tx).ok()?;
    let (told, found) = watch::channel(Vec::new());
    let dropped = Arc::new(AtomicU64::new(0));
    let (count, newest) = (dropped.clone(), newest.0.clone());
    let task = tokio::spawn(async move {
        while let Some((id, peer)) = heard.recv().await {
            // Every other name is dropped here, and nothing is kept of it.
            if id != wanted || peer.is_expiry() {
                continue;
            }
            // The addresses of the answer itself are not read at all: only
            // what the sender sealed counts.
            match said_by_sender(&key, peer.txt_attribute(SAID).flatten(), &newest) {
                Some(addrs) => {
                    told.send_replace(addrs);
                }
                None => {
                    count.fetch_add(1, Relaxed);
                }
            }
        }
    });
    Some(Ear {
        mdns,
        task,
        found,
        dropped,
    })
}

impl Ear {
    /// Where the sender said it is. What is taken here is no news afterwards.
    pub(crate) fn heard(&mut self) -> Vec<SocketAddr> {
        self.found.borrow_and_update().clone()
    }

    /// Returns when the sender says where it is now.
    pub(crate) async fn news(&mut self) {
        if self.found.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    /// How many answers under the sender's name were dropped.
    pub(crate) fn dropped(&self) -> u64 {
        self.dropped.load(Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use iroh::{EndpointAddr, TransportAddr};

    use super::*;
    use crate::endpoint::{Network, Relay, Relays};
    use crate::error::Error;
    use crate::event::Event;
    use crate::recv::{ReceiveConfig, receive_on};
    use crate::send::{Content, ContentItem, Opener, SendConfig, send_on};

    #[test]
    fn only_what_the_sender_sealed_counts_and_only_when_it_is_newer() {
        let k = key(&[7; 16], &[9; 32]);
        let at = |n: u16| SocketAddr::from(([192, 0, 2, 1], n));
        let say = |key: &[u8; 32], number, addrs: &[SocketAddr]| {
            BASE64URL_NOPAD.encode(&seal(key, number, addrs))
        };
        let newest = AtomicU64::new(0);
        assert_eq!(
            said_by_sender(&k, Some(&say(&k, 5, &[at(1)])), &newest),
            Some(vec![at(1)])
        );
        // Said again by somebody who heard it, and an older one: no news.
        assert_eq!(
            said_by_sender(&k, Some(&say(&k, 5, &[at(1)])), &newest),
            None
        );
        assert_eq!(
            said_by_sender(&k, Some(&say(&k, 4, &[at(2)])), &newest),
            None
        );
        // No check, a check with another key, not base64, far too long.
        assert_eq!(said_by_sender(&k, None, &newest), None);
        assert_eq!(
            said_by_sender(&k, Some(&say(&[1; 32], 9, &[at(3)])), &newest),
            None
        );
        assert_eq!(said_by_sender(&k, Some("not base64 !"), &newest), None);
        assert_eq!(said_by_sender(&k, Some(&"A".repeat(5000)), &newest), None);
        assert_eq!(
            newest.load(Relaxed),
            5,
            "what failed the check moved nothing"
        );
        assert_eq!(
            said_by_sender(&k, Some(&say(&k, 6, &[at(2)])), &newest),
            Some(vec![at(2)])
        );
    }

    #[test]
    fn the_number_of_an_announcement_only_grows() {
        let mut last = next_number();
        for _ in 0..1000 {
            let next = next_number();
            assert!(next > last);
            last = next;
        }
    }

    /// Somebody who says the sender's name with addresses of its own choice,
    /// two sets in turn, as fast as it can. Returns the task and the handle
    /// that ends the announcement.
    fn flood(name: String, port: u16) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let guard = swarm_discovery::Discoverer::new_interactive(SERVICE.to_string(), name)
                .with_ip_class(swarm_discovery::IpClass::Auto)
                .spawn(&tokio::runtime::Handle::current())
                .unwrap();
            let ours = crate::nearby::local_v4().await;
            for ip in &ours {
                guard.add_interface_v4(*ip);
            }
            let mut here: Vec<std::net::IpAddr> = ours.iter().map(|ip| (*ip).into()).collect();
            here.push(std::net::Ipv4Addr::LOCALHOST.into());
            // Sealed, but with a key the stranger made up: it has no other.
            let forged = |number: u64, addrs: &[std::net::IpAddr]| {
                let addrs: Vec<SocketAddr> =
                    addrs.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
                BASE64URL_NOPAD.encode(&seal(&[0x5a; 32], number, &addrs))
            };
            let mut n = 0u64;
            loop {
                n += 1;
                let set: Vec<std::net::IpAddr> = if n.is_multiple_of(2) {
                    here.clone()
                } else {
                    here.iter().rev().take(1).copied().collect()
                };
                guard.remove_all();
                guard.add(port, set.clone());
                let text = match n % 8 {
                    0 => None,
                    1 => Some("AAAA".to_string()),
                    _ => Some(forged(u64::MAX - n, &set)),
                };
                let _ = guard.set_txt_attribute(SAID.to_string(), text);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    }

    /// H1 of the review, at the ear: a flood of answers under the sender's
    /// name is counted and changes nothing, and what the sender itself says
    /// in the middle of it is heard.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_flood_under_the_senders_name_is_dropped_and_the_sender_is_still_heard() {
        let sender = crate::endpoint::bind(&off(), true, None).await.unwrap();
        let receiver = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let token = [4; 16];
        let newest = Newest::default();
        let mut ear = listen(&receiver, &token, sender.id(), &newest).unwrap();
        let noise = flood(text(&token, sender.id()), 9);
        // Until the flood is seen, and then some more of it. Not a fixed
        // time: a busy machine starts late.
        for _ in 0..100 {
            if ear.dropped() > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(
            ear.heard().is_empty(),
            "a stranger's answer was taken: {:?}",
            ear.heard()
        );
        assert!(ear.dropped() > 0, "no answer of the flood was seen at all");
        let beacon = announce(&sender, &token).unwrap();
        tokio::time::timeout(Duration::from_secs(20), ear.news())
            .await
            .expect("the sender was not heard through the flood");
        let heard = ear.heard();
        let port = sender.bound_sockets()[0].port();
        assert!(
            !heard.is_empty() && heard.iter().all(|a| a.port() != 9),
            "{heard:?}"
        );
        assert!(
            heard.iter().any(|a| a.port() == port),
            "{heard:?} without port {port}"
        );
        // The flood goes on, and is no news.
        let again = tokio::time::timeout(Duration::from_secs(3), ear.news()).await;
        assert!(again.is_err(), "a stranger's answer was news");
        noise.abort();
        drop(beacon);
        sender.close().await;
        receiver.close().await;
    }

    fn off() -> Relays {
        Relays::of(&Relay::Off, Network::default()).unwrap()
    }

    /// A sender of one large file without a relay, its ticket and its events.
    async fn sender(
        file: &Path,
    ) -> (
        tokio::task::JoinHandle<Result<crate::event::Done, Error>>,
        String,
        mpsc::UnboundedReceiver<Event>,
    ) {
        sender_with(file, off(), crate::Hold::new()).await
    }

    async fn sender_with(
        file: &Path,
        relays: Relays,
        hold: crate::Hold,
    ) -> (
        tokio::task::JoinHandle<Result<crate::event::Done, Error>>,
        String,
        mpsc::UnboundedReceiver<Event>,
    ) {
        let content = Content::Paths(vec![file.to_path_buf()]);
        sender_of(content, relays, hold).await
    }

    /// A sender whose file stays behind `latch` until the test opens it.
    async fn sender_behind(
        file: &Path,
        relays: Relays,
        hold: crate::Hold,
        latch: &Latch,
    ) -> (
        tokio::task::JoinHandle<Result<crate::event::Done, Error>>,
        String,
        mpsc::UnboundedReceiver<Event>,
    ) {
        sender_of(latch.content(file), relays, hold).await
    }

    /// Keeps the file of a sender back. The sender asks for its file when a
    /// receiver has accepted and the transfer is that receiver's, and not
    /// before; while the latch is shut no byte of the file leaves. So a test
    /// can stop a receiver that accepted, or hold the sender, and be sure
    /// that the transfer was not over first, however fast the machine is.
    #[derive(Clone)]
    struct Latch {
        shut: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
        asked: Arc<watch::Sender<u32>>,
    }

    impl Latch {
        /// A test that fails before it opens the latch must still end.
        const AT_MOST: Duration = Duration::from_secs(120);

        fn shut() -> Self {
            Self {
                shut: Arc::new((std::sync::Mutex::new(true), std::sync::Condvar::new())),
                asked: Arc::new(watch::channel(0).0),
            }
        }

        /// The file as one item that is opened through this latch.
        fn content(&self, file: &Path) -> Content {
            let (latch, at) = (self.clone(), file.to_path_buf());
            let open = move || {
                latch.asked.send_modify(|asked| *asked += 1);
                let (shut, opened) = &*latch.shut;
                let waits = shut.lock().unwrap();
                drop(opened.wait_timeout_while(waits, Self::AT_MOST, |shut| *shut));
                std::fs::File::open(&at)
            };
            Content::Items(vec![ContentItem::File {
                path: "big.bin".to_string(),
                size: std::fs::metadata(file).unwrap().len(),
                mtime: 0,
                open: Opener::new(open),
            }])
        }

        /// Returns once the sender has asked for its file.
        async fn asked(&self) {
            let mut asked = self.asked.subscribe();
            let taken = asked.wait_for(|asked| *asked > 0);
            let taken = tokio::time::timeout(Duration::from_secs(60), taken);
            assert!(taken.await.is_ok(), "the sender did not ask for its file");
        }

        /// For good: from here on the file is read like any other.
        fn open(&self) {
            let (shut, opened) = &*self.shut;
            *shut.lock().unwrap() = false;
            opened.notify_all();
        }
    }

    async fn sender_of(
        content: Content,
        relays: Relays,
        hold: crate::Hold,
    ) -> (
        tokio::task::JoinHandle<Result<crate::event::Done, Error>>,
        String,
        mpsc::UnboundedReceiver<Event>,
    ) {
        let config = SendConfig {
            release: Default::default(),
            hold,
            content,
            relay: Relay::Off,
            port: None,
            network: Network::default(),
            changes: None,
            name: None,
        };
        let (sink, mut events) = mpsc::unbounded_channel();
        // Kept open by the task: a closed channel would stop the sender.
        let (stop, stopped) = watch::channel(false);
        let done = tokio::spawn(async move {
            let result = send_on(relays, config, sink, stopped).await;
            drop(stop);
            result
        });
        loop {
            if let Event::Ticket { ticket, .. } = events.recv().await.unwrap() {
                return (done, ticket, events);
            }
        }
    }

    fn receiver(
        dir: &Path,
        ticket: String,
    ) -> (
        tokio::task::JoinHandle<Result<crate::event::Done, Error>>,
        mpsc::UnboundedReceiver<Event>,
        watch::Sender<bool>,
    ) {
        let config = ReceiveConfig {
            ticket,
            out: dir.join("out"),
            data: dir.join("data"),
            relay: Relay::Off,
            network: Network::default(),
            changes: None,
            at_ready: None,
            name: None,
        };
        let (sink, events) = mpsc::unbounded_channel();
        let (stop, stopped) = watch::channel(false);
        (
            tokio::spawn(receive_on(off(), config, sink, stopped)),
            events,
            stop,
        )
    }

    /// A folder with a file of `mib` MiB in it.
    fn folder(name: &str, mib: usize) -> (PathBuf, PathBuf) {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("srsendd-again-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("big.bin");
        let mut out = std::fs::File::create(&file).unwrap();
        let block: Vec<u8> = (0..1024 * 1024).map(|i| (i % 251) as u8).collect();
        for n in 0..mib {
            out.write_all(&[n as u8]).unwrap();
            out.write_all(&block).unwrap();
        }
        (dir, file)
    }

    /// The same sender at an address where nothing is, and no relay: what a
    /// ticket is worth after its sender moved to another network.
    fn moved(ticket: &str) -> (String, EndpointId) {
        let id = crate::ticket::decode(ticket).unwrap().id;
        let nowhere = TransportAddr::Ip("127.0.0.1:9".parse().unwrap());
        let ticket = crate::ticket::encode(EndpointAddr::from_parts(id, [nowhere]));
        (ticket, id)
    }

    /// Accepts the offer and stops the receiver once the sender has taken
    /// the yes and waits for this device: it asks for its file then. The
    /// file is behind `latch`, so nothing of it has moved when the receiver
    /// stops. The latch is open afterwards.
    async fn accept_and_stop(dir: &Path, ticket: String, latch: &Latch) {
        let (done, mut events, stop) = receiver(dir, ticket);
        let taken = latch.asked();
        tokio::pin!(taken);
        let mut stopped = false;
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(Event::Offer { reply, .. }) => reply.send(true).unwrap(),
                    Some(_) => {}
                    None => break,
                },
                () = &mut taken, if !stopped => {
                    stopped = true;
                    let _ = stop.send(true);
                }
            }
        }
        let result = done.await.unwrap();
        latch.open();
        assert!(
            matches!(result, Err(Error::Stopped)),
            "it did not end by the stop: {result:?}"
        );
    }

    /// Continues the receive with `ticket` and waits for its end.
    async fn go_on(dir: &Path, ticket: String) -> Result<crate::event::Done, Error> {
        let (done, mut events, _stop) = receiver(dir, ticket);
        tokio::time::timeout(Duration::from_secs(60), async {
            while let Some(event) = events.recv().await {
                if let Event::Offer { reply, .. } = event {
                    reply.send(true).unwrap();
                }
            }
            done.await.unwrap()
        })
        .await
        .unwrap_or_else(|_| Err(Error::Lost("not found again in a minute".to_string())))
    }

    /// The owner's case: a transfer runs, both devices move to a hotspot
    /// without internet, and the ticket's addresses are no longer true. The
    /// receiver hears where its sender is now and gets the rest.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_finds_its_sender_again_at_an_address_the_ticket_does_not_name() {
        let (dir, file) = folder("found", 48);
        let latch = Latch::shut();
        let (sending, ticket, _events) =
            sender_behind(&file, off(), crate::Hold::new(), &latch).await;
        accept_and_stop(&dir, ticket.clone(), &latch).await;
        let (stale, _) = moved(&ticket);
        go_on(&dir, stale)
            .await
            .expect("the sender was not found again");
        sending.await.unwrap().unwrap();
        assert!(std::fs::read(dir.join("out/big.bin")).unwrap() == std::fs::read(&file).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Everything that is announced under the service, by anybody, as the
    /// ports it names.
    fn listening(
        ep: &Endpoint,
    ) -> (
        tokio::task::JoinHandle<()>,
        mpsc::Receiver<crate::nearby::Heard>,
    ) {
        let (tx, rx) = mpsc::channel(256);
        let task = mdns(ep, SERVICE, mdns_id(ep.id()), Said::default(), tx).unwrap();
        (task, rx)
    }

    /// Whether anything announced within `time` names `port`.
    async fn hears(
        heard: &mut mpsc::Receiver<crate::nearby::Heard>,
        port: u16,
        time: Duration,
    ) -> bool {
        tokio::time::timeout(time, async {
            loop {
                let (_, peer) = heard.recv().await.unwrap();
                if peer.addrs().iter().any(|(_, p)| *p == port) {
                    break;
                }
            }
        })
        .await
        .is_ok()
    }

    fn port_of(ticket: &str) -> u16 {
        let addr = crate::ticket::decode(ticket).unwrap();
        addr.ip_addrs().next().unwrap().port()
    }

    /// Nothing is announced before a receiver accepted, also not when one
    /// looked at the offer and went away. Once one accepted and is away, the
    /// sender is heard: so the listening of this test does hear.
    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_is_announced_before_a_receiver_accepted() {
        let (dir, file) = folder("before", 48);
        let latch = Latch::shut();
        let (sending, ticket, _events) =
            sender_behind(&file, off(), crate::Hold::new(), &latch).await;
        let port = port_of(&ticket);
        let other = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let (listener, mut heard) = listening(&other);
        // A receiver that sees the offer, says nothing and goes away.
        let (done, mut events, stop) = receiver(&dir, ticket.clone());
        let offer = loop {
            if let Some(Event::Offer { reply, .. }) = events.recv().await {
                break reply;
            }
        };
        stop.send(true).unwrap();
        let _ = done.await;
        drop(offer);
        assert!(
            !hears(&mut heard, port, Duration::from_secs(8)).await,
            "a sender nobody accepted announced itself"
        );
        // Accepted, and away.
        accept_and_stop(&dir, ticket, &latch).await;
        assert!(
            hears(&mut heard, port, Duration::from_secs(20)).await,
            "a sender whose receiver is away was not heard"
        );
        listener.abort();
        sending.abort();
        other.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H1 of the review. Somebody on the network repeats the announced name
    /// as fast as it can, with two sets of addresses of its own in turn. The
    /// receiver never knocks at any of them, and finds its sender.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stranger_that_floods_the_same_name_is_never_dialled_and_stops_nothing() {
        let (dir, file) = folder("stranger", 48);
        let latch = Latch::shut();
        let (sending, ticket, _events) =
            sender_behind(&file, off(), crate::Hold::new(), &latch).await;
        accept_and_stop(&dir, ticket.clone(), &latch).await;
        let (stale, id) = moved(&ticket);
        let token = crate::claim::load(&dir.join("data"), &dir.join("out"), id.as_bytes()).unwrap();
        let stranger = crate::endpoint::bind(&off(), true, None).await.unwrap();
        let noise = flood(text(&token, id), stranger.bound_sockets()[0].port());
        let knocked = Arc::new(AtomicU64::new(0));
        let door = tokio::spawn({
            let (stranger, knocked) = (stranger.clone(), knocked.clone());
            async move {
                while let Some(incoming) = stranger.accept().await {
                    knocked.fetch_add(1, Relaxed);
                    incoming.ignore();
                }
            }
        });
        // The flood is up before the receiver listens.
        tokio::time::sleep(Duration::from_secs(2)).await;
        go_on(&dir, stale)
            .await
            .expect("the stranger kept the two apart");
        sending.await.unwrap().unwrap();
        assert!(std::fs::read(dir.join("out/big.bin")).unwrap() == std::fs::read(&file).unwrap());
        noise.abort();
        door.abort();
        assert_eq!(
            knocked.load(Relaxed),
            0,
            "the receiver dialled where a stranger said"
        );
        stranger.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A device that connects to the sender, opens the stream of a greeting
    /// and says one byte of it. Returns the connection and the stream.
    async fn silent(
        ep: &Endpoint,
        ticket: &str,
    ) -> Option<(iroh::endpoint::Connection, iroh::endpoint::SendStream)> {
        let addr = crate::ticket::decode(ticket).unwrap();
        let dial = ep.connect(addr, srsendd_proto::limits::ALPN);
        let conn = tokio::time::timeout(Duration::from_secs(10), dial)
            .await
            .ok()?
            .ok()?;
        let (mut tx, _rx) = conn.open_bi().await.ok()?;
        tx.write_all(&[0]).await.ok()?;
        Some((conn, tx))
    }

    /// H2 of the review: a device that connects and does not greet does not
    /// keep its place. The sender lets go of it after the time for a greeting.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_that_connects_and_does_not_greet_is_let_go_of() {
        let (dir, file) = folder("silent", 1);
        let (sending, ticket, _events) = sender(&file).await;
        let stranger = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let (conn, _tx) = silent(&stranger, &ticket).await.expect("no connection");
        let start = std::time::Instant::now();
        tokio::time::timeout(Duration::from_secs(30), conn.closed())
            .await
            .expect("a silent connection was kept");
        assert!(
            start.elapsed() >= Duration::from_secs(10),
            "it had no time to greet"
        );
        sending.abort();
        stranger.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H2 of the review: when the device that accepted stays away for the
    /// whole wait, the transfer ends. A stranger that keeps a silent
    /// connection open, again and again, does not keep the sender going and
    /// never gets the transfer, and nothing is announced any longer.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_transfer_whose_receiver_stays_away_ends_whoever_else_is_connected() {
        let (dir, file) = folder("ends", 48);
        let mut relays = off();
        relays.resume_wait = Some(Duration::from_secs(20));
        let latch = Latch::shut();
        let (sending, ticket, _events) =
            sender_behind(&file, relays, crate::Hold::new(), &latch).await;
        let port = port_of(&ticket);
        let other = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let (listener, mut heard) = listening(&other);
        let stranger = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let holding = tokio::spawn({
            let (stranger, ticket) = (stranger.clone(), ticket.clone());
            async move {
                loop {
                    match silent(&stranger, &ticket).await {
                        Some((conn, _tx)) => drop(conn.closed().await),
                        None => tokio::time::sleep(Duration::from_millis(200)).await,
                    }
                }
            }
        });
        accept_and_stop(&dir, ticket, &latch).await;
        assert!(
            hears(&mut heard, port, Duration::from_secs(15)).await,
            "the sender did not say where it is while its receiver was away"
        );
        let end = tokio::time::timeout(Duration::from_secs(30), sending)
            .await
            .expect("a stranger kept the sender going past its wait")
            .unwrap();
        assert!(
            matches!(&end, Err(Error::Lost(why)) if why.contains("did not come back")),
            "{end:?}"
        );
        // What was said before the end may still be on its way.
        tokio::time::sleep(Duration::from_secs(3)).await;
        while heard.try_recv().is_ok() {}
        assert!(
            !hears(&mut heard, port, Duration::from_secs(4)).await,
            "announced after the transfer ended"
        );
        holding.abort();
        listener.abort();
        stranger.close().await;
        other.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session that the sender itself ends in the middle, here because it
    /// is held, leaves its device away like any other end: the sender says
    /// where it is. Found with the two in network namespaces: without this
    /// a sender that moved was never found again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_session_the_sender_ends_itself_leaves_the_receiver_away() {
        let (dir, file) = folder("going", 48);
        let hold = crate::Hold::new();
        let latch = Latch::shut();
        let (sending, ticket, _events) = sender_behind(&file, off(), hold.clone(), &latch).await;
        let port = port_of(&ticket);
        let (done, mut events, stop) = receiver(&dir, ticket);
        // Accepted, and the sender waits for its file: the session is in
        // the middle, and stays there until the sender ends it.
        let taken = latch.asked();
        tokio::pin!(taken);
        loop {
            tokio::select! {
                event = events.recv() => {
                    if let Event::Offer { reply, .. } = event.unwrap() {
                        reply.send(true).unwrap();
                    }
                }
                () = &mut taken => break,
            }
        }
        let other = crate::endpoint::bind(&off(), false, None).await.unwrap();
        let (listener, mut heard) = listening(&other);
        hold.set(true);
        let said = hears(&mut heard, port, Duration::from_secs(20)).await;
        latch.open();
        assert!(
            said,
            "the sender did not say where it is after it ended the session itself"
        );
        stop.send(true).unwrap();
        let _ = done.await;
        listener.abort();
        sending.abort();
        other.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// N3 of the second review: eight devices that connect and say nothing
    /// have every place, and come back at once when they are let go of. The
    /// device that accepted gets in all the same: the one that was in
    /// longest without greeting makes room for it.
    #[tokio::test(flavor = "multi_thread")]
    async fn eight_silent_devices_do_not_keep_the_returning_receiver_out() {
        let (dir, file) = folder("room", 48);
        let latch = Latch::shut();
        let (sending, ticket, _events) =
            sender_behind(&file, off(), crate::Hold::new(), &latch).await;
        accept_and_stop(&dir, ticket.clone(), &latch).await;
        let mut strangers = Vec::new();
        for _ in 0..8 {
            let ep = crate::endpoint::bind(&off(), false, None).await.unwrap();
            let ticket = ticket.clone();
            strangers.push(tokio::spawn(async move {
                loop {
                    match silent(&ep, &ticket).await {
                        Some((conn, _tx)) => drop(conn.closed().await),
                        None => tokio::time::sleep(Duration::from_millis(200)).await,
                    }
                }
            }));
        }
        // All eight are in.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let start = std::time::Instant::now();
        let (done, mut events, stop) = receiver(&dir, ticket);
        let back = tokio::time::timeout(Duration::from_secs(9), async {
            loop {
                match events.recv().await {
                    Some(Event::Offer { reply, .. }) => reply.send(true).unwrap(),
                    Some(Event::Accepted { .. }) => break,
                    Some(_) => {}
                    None => panic!("the receive ended"),
                }
            }
        })
        .await;
        println!("back in after {:?}", start.elapsed());
        assert!(back.is_ok(), "eight silent devices kept the receiver out");
        stop.send(true).unwrap();
        let _ = done.await;
        for stranger in strangers {
            stranger.abort();
        }
        sending.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_announced_name_is_not_the_id_of_the_sender() {
        let sender = iroh::SecretKey::from_bytes(&[7; 32]).public();
        let name = text(&[3; 16], sender);
        assert_ne!(name, mdns_id(sender));
        assert!(!mdns_id(sender).contains(&name));
        assert_eq!(name, text(&[3; 16], sender));
        assert_ne!(name, text(&[4; 16], sender));
        // One label of a DNS name.
        assert!(name.len() <= 63 && name.bytes().all(|b| b.is_ascii_alphanumeric()));
    }
}
