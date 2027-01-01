//! Keeping a transfer to the networks a device is on itself.

use std::net::IpAddr;
use std::sync::Arc;

use tokio::sync::watch;

/// A network a device is on itself: an address on it and the length of the
/// prefix, as in `192.168.43.1/24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    prefix: u8,
}

impl Net {
    /// `None` when the prefix is longer than the address, or shorter than 8
    /// bits: no network a device is on itself is that wide, and a prefix of
    /// 0 would make every address in the world its own.
    #[must_use]
    pub fn new(addr: IpAddr, prefix: u8) -> Option<Self> {
        let most = if addr.is_ipv4() { 32 } else { 128 };
        (8..=most)
            .contains(&prefix)
            .then_some(Self { addr, prefix })
    }

    /// Reads `address/prefix`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (addr, prefix) = text.trim().split_once('/')?;
        Self::new(addr.parse().ok()?, prefix.parse().ok()?)
    }

    fn contains(&self, ip: IpAddr) -> bool {
        let bits = u32::from(self.prefix);
        match (self.addr, ip) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

/// Whether a transfer is held, and the networks it is held to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    held: bool,
    nets: Arc<[Net]>,
    /// The front end names networks at all, even when it names none now.
    names: bool,
}

impl Kept {
    pub(crate) fn held(&self) -> bool {
        self.held
    }

    /// Whether `ip`, an address of this device, may be said to others on the
    /// local network: with a front end that names networks only an address
    /// on one of them, so not that of mobile data or a VPN. Any with a front
    /// end that names none, which cannot tell them apart.
    pub(crate) fn says(&self, ip: IpAddr) -> bool {
        !self.names || self.own(ip)
    }

    /// Whether `ip` is on a network the front end named as this device's
    /// own. The one test for it: the dial, the accept and the running
    /// session all ask here. The core cannot tell a Wi-Fi from mobile data
    /// or a VPN, so nothing is its own that the front end did not name.
    pub(crate) fn own(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        self.nets.iter().any(|net| net.contains(ip))
    }
}

impl Kept {
    /// The address of this device on the network that `ip` is on, if the
    /// front end named that network.
    pub(crate) fn ours(&self, ip: IpAddr) -> Option<IpAddr> {
        let ip = ip.to_canonical();
        self.nets
            .iter()
            .find(|net| net.contains(ip))
            .map(|net| net.addr)
    }
}

/// Lets a front end hold a transfer to the networks this device is on itself,
/// without ending it: a phone that fell from Wi-Fi to mobile data and has to
/// ask first. The front end names those networks with [`Hold::networks`]: a
/// Wi-Fi, a hotspot, its own hotspot. While it is held, a transfer uses only
/// a direct path to an address on one of them. No data goes through the
/// relay, over mobile data or through a VPN. A connection on another path is
/// ended the way a lost one is, so nothing that arrived is lost, and the
/// other device is looked for on those networks; [`crate::Event::Far`] says
/// when it is not there. A front end that names no network and holds has a
/// transfer that waits. Cheap to clone; all clones act together.
#[derive(Debug, Clone)]
pub struct Hold(Arc<watch::Sender<Kept>>);

impl Default for Hold {
    fn default() -> Self {
        Self(Arc::new(watch::channel(Kept::default()).0))
    }
}

impl Hold {
    /// A handle for one transfer, not held, with no network named.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Holds the transfer to this device's own networks, or lets it use all.
    pub fn set(&self, held: bool) {
        self.0.send_if_modified(|now| {
            let changed = now.held != held;
            now.held = held;
            changed
        });
    }

    /// Names the networks this device is on itself, now.
    pub fn networks(&self, nets: &[Net]) {
        self.0.send_if_modified(|now| {
            let changed = !now.names || *now.nets != *nets;
            if changed {
                now.nets = nets.into();
                now.names = true;
            }
            changed
        });
    }

    pub(crate) fn watch(&self) -> watch::Receiver<Kept> {
        self.0.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(nets: &[&str]) -> Kept {
        let hold = Hold::new();
        let nets: Vec<Net> = nets.iter().map(|n| Net::parse(n).unwrap()).collect();
        hold.networks(&nets);
        hold.set(true);
        hold.watch().borrow().clone()
    }

    /// M1 of the review: what is private is not therefore this device's own.
    #[test]
    fn only_a_named_network_is_this_devices_own() {
        let k = kept(&["192.168.43.1/24", "fd00:1::1/64"]);
        assert!(k.own("192.168.43.20".parse().unwrap()));
        assert!(
            k.own("::ffff:192.168.43.20".parse().unwrap()),
            "as IPv6 sockets say it"
        );
        assert!(k.own("fd00:1::9".parse().unwrap()));
        // Private, and yet somewhere else: a VPN, mobile data, carrier NAT.
        for far in [
            "10.8.0.2",
            "192.168.44.1",
            "100.64.3.4",
            "172.16.0.9",
            "127.0.0.1",
            "fd00:2::1",
            "fe80::1",
            "203.0.113.5",
        ] {
            assert!(!k.own(far.parse().unwrap()), "{far}");
        }
        assert!(
            !kept(&[]).own("192.168.43.20".parse().unwrap()),
            "nothing named, nothing own"
        );
    }

    /// Second review: a prefix of 0 would make every address own.
    #[test]
    fn a_network_wider_than_eight_bits_is_none() {
        for bad in [
            "0.0.0.0/0",
            "10.0.0.1/7",
            "::/0",
            "fd00::1/7",
            "10.0.0.1/33",
        ] {
            assert!(Net::parse(bad).is_none(), "{bad}");
        }
        assert!(Net::parse("10.0.0.1/8").is_some());
        assert!(Net::parse("fd00::1/8").is_some());
        let hold = Hold::new();
        hold.networks(&[]);
        hold.set(true);
        let k = hold.watch().borrow().clone();
        assert!(!k.own("203.0.113.5".parse().unwrap()));
    }

    /// Second review: with a front end that names networks, only an address
    /// on one of them is said to others.
    #[test]
    fn only_an_address_on_a_named_network_is_said_when_networks_are_named() {
        let mobile: IpAddr = "10.23.4.5".parse().unwrap();
        let wifi: IpAddr = "192.168.43.1".parse().unwrap();
        let none = Hold::new().watch().borrow().clone();
        assert!(
            none.says(mobile) && none.says(wifi),
            "the terminal names none"
        );
        let k = kept(&["192.168.43.1/24"]);
        assert!(k.says(wifi) && !k.says(mobile));
        let hold = Hold::new();
        hold.networks(&[]);
        let k = hold.watch().borrow().clone();
        assert!(!k.says(wifi) && !k.says(mobile), "named, and none now");
    }

    #[test]
    fn the_address_of_this_device_on_a_named_network_is_known() {
        let k = kept(&["192.168.43.1/24"]);
        let ours = k.ours("192.168.43.20".parse().unwrap());
        assert_eq!(ours, Some("192.168.43.1".parse().unwrap()));
        assert_eq!(k.ours("10.8.0.2".parse().unwrap()), None);
    }

    #[test]
    fn a_network_is_read_from_its_text_and_bad_text_is_none() {
        assert!(Net::parse("192.168.1.7/24").is_some());
        assert!(Net::parse(" fe80::1/64 ").is_some());
        for bad in ["192.168.1.7", "192.168.1.7/33", "x/24", "::1/129", ""] {
            assert!(Net::parse(bad).is_none(), "{bad}");
        }
    }
}
