//! The addresses other devices reach this Mac at, read anew each time they are asked for, so a new
//! Wi-Fi or a tailnet that came up shows at once; and whether this Mac's firewall lets them.

use janus_base::lang::Lang;
use janus_base::process::StartAsync;
use nix::net::if_::InterfaceFlags;
use std::net::{IpAddr, Ipv6Addr};
use std::time::Duration;

/// The network an address is on, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Network {
    /// Wi-Fi or a cable: home, the office.
    Lan,
    /// The person's tailnet.
    Tailscale,
    /// Another private network this Mac joined through a tunnel.
    Vpn,
}

impl Network {
    /// Its name as the person reads it.
    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Network::Lan => l.pick("局域网", "Local network"),
            Network::Tailscale => "Tailscale",
            Network::Vpn => "VPN",
        }
    }
}

/// One address of this Mac, as it goes into a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub network: Network,
    /// `192.168.1.8`, `[fd00::1]`, or the Mac's name on the tailnet.
    pub host: String,
}

/// The networks `found` (an interface's name and one of its addresses) are on, each with the
/// addresses worth a link: IPv4, and IPv6 only where a network has no IPv4. The interfaces of
/// virtual machines and of Internet sharing (`bridge…`, `vmenet…`) are left out: Janus answers there
/// too, but nobody would know such an address for their own.
fn worth_a_link(found: impl IntoIterator<Item = (String, IpAddr)>) -> Vec<(Network, IpAddr)> {
    let mut all: Vec<(Network, IpAddr)> = vec![];
    for (interface, ip) in found {
        let Some(network) = network_of(&interface, ip) else { continue };
        if !all.contains(&(network, ip)) {
            all.push((network, ip));
        }
    }
    let four = |n: Network| all.iter().any(|(m, ip)| *m == n && ip.is_ipv4());
    // Each network's IPv6 address is one of several that change by themselves; one is enough.
    let mut six: Vec<Network> = vec![];
    let mut out: Vec<(Network, IpAddr)> = vec![];
    for (network, ip) in &all {
        if ip.is_ipv6() {
            if four(*network) || six.contains(network) {
                continue;
            }
            six.push(*network);
        }
        out.push((*network, *ip));
    }
    out.sort_by_key(|(network, _)| *network);
    out
}

/// The network `ip` of `interface` is on; none for one no other device can use.
fn network_of(interface: &str, ip: IpAddr) -> Option<Network> {
    let self_given = match ip {
        IpAddr::V4(v4) => v4.is_link_local(),
        // A link-local address needs the name of the interface it is on, which a link cannot carry.
        IpAddr::V6(v6) => v6.is_unicast_link_local(),
    };
    if self_given || ip.is_loopback() || ip.is_unspecified() {
        return None;
    }
    if interface.starts_with("en") {
        Some(Network::Lan)
    } else if interface.starts_with("utun") || interface.starts_with("feth") {
        Some(if on_a_tailnet(ip) { Network::Tailscale } else { Network::Vpn })
    } else {
        None
    }
}

/// Tailscale's own ranges: `100.64.0.0/10` and `fd7a:115c:a1e0::/48`.
fn on_a_tailnet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64,
        IpAddr::V6(v6) => v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// `ip` as the host of a link.
fn host(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

/// This Mac's addresses for other devices, the local network's first; on the tailnet its name there
/// too, when it has one.
pub async fn addresses() -> Vec<Address> {
    let found = nix::ifaddrs::getifaddrs().into_iter().flatten().filter_map(|i| {
        let up = i.flags.contains(InterfaceFlags::IFF_UP | InterfaceFlags::IFF_RUNNING);
        let at = i.address.filter(|_| up)?;
        let four = at.as_sockaddr_in().map(|a| IpAddr::V4(a.ip()));
        let ip = four.or_else(|| at.as_sockaddr_in6().map(|a| IpAddr::V6(Ipv6Addr::from(a.ip().octets()))))?;
        Some((i.interface_name, ip))
    });
    let mut out = vec![];
    for (network, ip) in worth_a_link(found) {
        if network == Network::Tailscale
            && let Some(name) = tailnet_name(ip).await
        {
            out.push(Address { network, host: name });
        }
        out.push(Address { network, host: host(ip) });
    }
    out
}

/// What the system's own program `args` prints, given a second.
async fn asked(args: &[&str]) -> Option<String> {
    let mut ask = tokio::process::Command::new(args[0]);
    ask.args(&args[1..]).kill_on_drop(true);
    let said = tokio::time::timeout(Duration::from_secs(1), ask.start_output()).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&said.stdout).into_owned())
}

/// Whether macOS's firewall keeps every connection from the network from this program: the person
/// once answered no when it asked, or has it let nothing in. What cannot be read is no.
pub async fn firewall_blocks_janus() -> bool {
    const FIREWALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";
    let Ok(janus) = std::env::current_exe().and_then(std::fs::canonicalize) else { return false };
    let said = async |args: &[&str]| asked(&[&[FIREWALL], args].concat()).await.unwrap_or_default();
    let on = said(&["--getglobalstate"]).await;
    let all = said(&["--getblockall"]).await;
    let app = said(&["--getappblocked", &janus.to_string_lossy()]).await;
    blocks(&on, &all, &app)
}

/// The three answers of `socketfilterfw`: whether it is on, blocks everything, and blocks the program.
fn blocks(on: &str, all: &str, app: &str) -> bool {
    on.contains("is enabled") && (all.contains("set to enabled") || app.trim_end().ends_with("is blocked."))
}

/// The name this Mac has on the tailnet (`my-mac.tail1234.ts.net`), as the system resolves `ip`:
/// Tailscale answers for its own addresses where its names are in use.
async fn tailnet_name(ip: IpAddr) -> Option<String> {
    name_in(&asked(&["/usr/bin/dscacheutil", "-q", "host", "-a", "ip_address", &ip.to_string()]).await?)
}

/// The tailnet name in what `dscacheutil` printed (`name: my-mac.tail1234.ts.net`).
fn name_in(said: &str) -> Option<String> {
    let name = said.lines().find_map(|l| l.strip_prefix("name:"))?.trim().trim_end_matches('.');
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'));
    (plain && name.ends_with(".ts.net")).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(found: &[(&str, &str)]) -> Vec<(Network, String)> {
        let found = found.iter().map(|(i, ip)| (i.to_string(), ip.parse().unwrap()));
        worth_a_link(found).into_iter().map(|(n, ip)| (n, host(ip))).collect()
    }

    /// The local network's IPv4 address and the tailnet's, not what only this Mac or a virtual
    /// machine on it can use, nor the IPv6 ones beside an IPv4 one.
    #[test]
    fn the_addresses_another_device_can_use() {
        let mac = [
            ("lo0", "127.0.0.1"),
            ("lo0", "::1"),
            ("utun4", "100.83.160.125"),
            ("utun4", "fd7a:115c:a1e0::1"),
            ("en0", "fe80::1"),
            ("en0", "192.168.8.163"),
            ("en0", "2408:8207::1"),
            ("en7", "10.1.2.3"),
            ("bridge100", "192.168.64.1"),
            ("awdl0", "fe80::2"),
            ("utun6", "10.8.0.2"),
        ];
        let expected = [
            (Network::Lan, "192.168.8.163"),
            (Network::Lan, "10.1.2.3"),
            (Network::Tailscale, "100.83.160.125"),
            (Network::Vpn, "10.8.0.2"),
        ];
        assert_eq!(links(&mac), expected.map(|(n, h)| (n, h.to_string())));
    }

    /// A network with IPv6 alone has a link too, one of the addresses the system gave it.
    #[test]
    fn ipv6_where_there_is_no_ipv4() {
        let mac = [("en0", "fe80::1"), ("en0", "2408:8207::1"), ("en0", "2408:8207::2"), ("en0", "169.254.3.4")];
        assert_eq!(links(&mac), [(Network::Lan, "[2408:8207::1]".to_string())]);
        assert_eq!(links(&[("lo0", "127.0.0.1"), ("en0", "169.254.3.4")]), [], "not on any network");
        // An address of the carrier's on Wi-Fi is in Tailscale's range without being on a tailnet.
        assert_eq!(links(&[("en0", "100.64.0.9")]), [(Network::Lan, "100.64.0.9".to_string())]);
    }

    /// As macOS 27 words them; anything else is not taken for a block.
    #[test]
    fn the_firewall_blocks_janus_only_when_it_says_so() {
        let (on, off) = ("Firewall is enabled. (State = 1)\n", "Firewall is disabled. (State = 0)\n");
        let (some, all) =
            ("Firewall has block all state set to disabled.\n", "Firewall has block all state set to enabled.\n");
        let blocked = "Incoming connection to /Applications/Janus.app/Contents/MacOS/janus-server is blocked.\n";
        let permitted = "Incoming connection to /Applications/Janus.app/Contents/MacOS/janus-server is permitted.\n";
        assert!(blocks(on, some, blocked) && blocks(on, all, permitted));
        assert!(!blocks(on, some, permitted) && !blocks(off, all, blocked) && !blocks("", "", ""));
    }

    #[test]
    fn the_name_on_the_tailnet() {
        let said = "name: my-mac.tail1234.ts.net\nalias: 125.160.83.100.in-addr.arpa\nip_address: 100.83.160.125\n\n";
        assert_eq!(name_in(said).as_deref(), Some("my-mac.tail1234.ts.net"));
        assert_eq!(name_in("name: router.example\nip_address: 100.83.160.125\n"), None, "another resolver's name");
        assert_eq!(name_in(""), None);
    }
}
