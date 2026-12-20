//! The devices alone: the networks phone access tells apart, where its listener goes, and what
//! a listener that ends on its own leaves. Pairing and the guard over HTTP, as the clients make
//! their requests, are the service's tests (`api/devices_tests.rs`): they ask its other routes.

use crate::{Devices, DevicesConfig, LanListener, Network, network_of};
use std::sync::Arc;

/// Devices over a kernel of their own; the listener serves nothing.
fn devices(name: &str) -> Arc<Devices> {
    let k = janus_kernel::testkit::kernel(name);
    Devices::new(k, DevicesConfig { lan_host: Some(std::net::Ipv6Addr::LOCALHOST.into()) }, Box::new(|| None))
}

/// Phone access answers the tailnet and private networks; a public address is neither listed nor
/// let in.
#[test]
fn networks_are_told_apart() {
    let of = |s: &str| network_of(s.parse().unwrap());
    for ip in ["100.83.160.125", "100.64.0.1", "100.127.255.254", "fd7a:115c:a1e0::e801:a089"] {
        assert_eq!(of(ip), Some(Network::Tailscale), "{ip}");
    }
    for ip in [
        "192.168.1.5",
        "10.0.0.2",
        "172.20.1.1",
        "169.254.1.1",
        "fe80::1",
        "fd00::1",
        "fd7b::1:2",
        "::ffff:192.168.1.5",
    ] {
        assert_eq!(of(ip), Some(Network::Lan), "{ip}");
    }
    for ip in ["127.0.0.1", "::1"] {
        assert_eq!(of(ip), Some(Network::Local), "{ip}");
    }
    for ip in ["8.8.8.8", "100.63.255.255", "100.128.0.1", "2001:4860::8888", "::ffff:8.8.8.8"] {
        assert_eq!(of(ip), None, "{ip}");
    }
}

/// A listener that ends on its own is written back as failed: the app stops offering its links
/// and says why. One the switch stopped, or an older one, changes nothing.
#[test]
fn a_listener_that_ends_on_its_own_stops_offering_its_links() {
    let app = devices("lan-ended");
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (_, older) = tokio::sync::watch::channel(false);
    *app.lan.lock().unwrap() = LanListener::Listening { stop };
    let mut heard = app.k.changes.subscribe();
    app.lan_ended(&older, std::io::Error::other("old"));
    assert!(app.lan_listening(), "an older listener's end changes nothing");
    app.lan_ended(&stopped, std::io::Error::other("网络断了"));
    assert!(!app.lan_listening());
    assert_eq!(app.links().len(), 1, "only this Mac's own");
    let view = app.phone_access(janus_base::lang::Lang::Zh);
    assert_eq!((view["listening"].as_bool(), view["urls"].as_array().map(Vec::len)), (Some(false), Some(1)));
    assert!(view["problem"].to_string().contains("网络断了"), "{view}");
    assert!(matches!(heard.try_recv(), Ok(janus_kernel::Change::Devices)));
}

/// Without an address set, phone access listens on every interface, dual-stack first.
#[test]
fn phone_access_listens_on_every_interface_by_default() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let every: [IpAddr; 2] = [Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()];
    assert_eq!(crate::lan::addrs(None), every);
    assert_eq!(crate::lan::addrs(Some(Ipv6Addr::LOCALHOST.into())), [IpAddr::from(Ipv6Addr::LOCALHOST)]);
}
