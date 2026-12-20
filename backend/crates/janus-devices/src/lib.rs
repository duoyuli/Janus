//! Who may ask Janus anything (`Devices`): the app on this Mac, which carries the local token, and
//! the browsers and phones the person paired with Janus; and the switch that lets phones on the
//! local network reach it, with the listener it turns on (`lan`). The app on this Mac needs no
//! pairing: it is the client every other one is paired from. A device is paired with a one-time code the app shows (a QR code); claiming the code gives
//! the device a token in a cookie, and every request it makes carries that token. Janus keeps only
//! the token's SHA-256, in an owner-only file per device, so neither the database nor a backup of
//! it holds anything a request could be made with. Every request passes `guard::guard` first;
//! the pairing routes and the switch are `api`.

pub mod api;
pub mod guard;
pub mod lan;
pub mod testkit;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::tr;
use janus_base::util::{hex, now_ms, random_bytes};
use janus_kernel::{Change, Kernel};
use janus_store::AppSetting;
use janus_store::ConfigKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::sync::{Arc, Mutex};

/// The cookie that carries a paired device's token.
pub const COOKIE: &str = "janus_device";
/// How long a pairing code stays good.
pub const CODE_TTL_MS: i64 = 5 * 60_000;
/// Wrong claims tolerated before every open code is voided and a new one has to be shown.
pub const MAX_FAILURES: u32 = 5;

/// How phone access is set up, built by the composition root from the settings.
pub struct DevicesConfig {
    /// The one address phone access listens on; every interface without (`lan`).
    pub lan_host: Option<IpAddr>,
}
/// Codes open at once; showing one more drops the oldest.
const MAX_CODES: usize = 8;
/// How often a device's last use is written down; in between it is kept in memory.
const SEEN_EVERY_MS: i64 = 10 * 60_000;
/// The letters a code is made of: no `0`/`o`, `1`/`l`/`i`, so it can be typed from a screen.
const CODE_LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
/// 10 letters of 31: about 50 bits, and at most `MAX_FAILURES` guesses per shown code.
const CODE_LEN: usize = 10;

/// One paired device, as clients see it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen_at: i64,
}

/// A device's file: what clients see and the hash of its token.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceFile {
    #[serde(flatten)]
    device: Device,
    token_sha256: String,
}

#[derive(Default)]
struct Inner {
    /// Read from the files on first use.
    loaded: bool,
    /// Paired devices by the hash of their token.
    devices: HashMap<String, DeviceFile>,
    /// Open pairing codes and when each expires.
    codes: Vec<(String, i64)>,
    /// Wrong claims since a code was last shown.
    failures: u32,
    /// The local token, once read or made (`local_token`).
    local: Option<String>,
}

/// What the listener on the local network serves: the service's routes as they answer there, built
/// anew each time it starts; none once the service is gone.
pub type LanService = Box<dyn Fn() -> Option<axum::Router> + Send + Sync>;

/// Who may ask Janus, and what Janus holds about paired devices while it runs; `epoch` moves on
/// each revocation and each turn of the network switch, so open streams can check whether they may
/// go on.
pub struct Devices {
    k: Arc<Kernel>,
    cfg: DevicesConfig,
    inner: Mutex<Inner>,
    epoch: tokio::sync::watch::Sender<u64>,
    /// The network listener, while it runs (`lan`).
    lan: Mutex<LanListener>,
    /// What the network listener serves, from the composition root.
    serve_lan: LanService,
}

/// The listener on the local network, as `lan` keeps it.
#[derive(Default)]
pub enum LanListener {
    /// Not listening: the switch is off.
    #[default]
    Off,
    /// Listening; `stop` tells it to stop and close its connections.
    Listening { stop: tokio::sync::watch::Sender<bool> },
    /// Not listening though the switch is on: why it could not start (the port taken on the
    /// network side) or why it stopped, as the system said it.
    Failed(std::io::Error),
}

/// Whether phones on the local network may reach Janus: one row; none means off.
#[derive(Serialize, Deserialize, Default)]
struct PhoneAccess {
    enabled: bool,
}

impl AppSetting for PhoneAccess {
    const KIND: ConfigKind = ConfigKind::PhoneAccess;
}

/// Why a claim was refused.
#[derive(Debug, PartialEq)]
pub enum ClaimRefused {
    /// The body is not a claim.
    Invalid(String),
    /// The code is wrong, used or old, or too many wrong ones voided it.
    BadCode,
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Which network an address is on, as phone access sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    /// The person's tailnet: `100.64.0.0/10` and `fd7a:115c:a1e0::/48`, on a `utun` interface.
    Tailscale,
    /// A private network: home or office (`10/8`, `172.16/12`, `192.168/16`, link-local, IPv6
    /// unique-local and link-local).
    Lan,
    /// This Mac itself.
    Local,
}

/// The network `ip` is on; none for a public address, which phone access neither lists nor
/// answers (the person reaches Janus from outside only through their tailnet).
pub fn network_of(ip: IpAddr) -> Option<Network> {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            if a == 100 && (b & 0xc0) == 64 {
                Some(Network::Tailscale)
            } else if v4.is_loopback() {
                Some(Network::Local)
            } else if v4.is_private() || v4.is_link_local() {
                Some(Network::Lan)
            } else {
                None
            }
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            if s[..3] == [0xfd7a, 0x115c, 0xa1e0] {
                Some(Network::Tailscale)
            } else if v6.is_loopback() {
                Some(Network::Local)
            } else if (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 {
                Some(Network::Lan)
            } else {
                None
            }
        }
    }
}

/// This Mac's addresses on the local network and on the tailnet, the tailnet's first. They are
/// found the way packets would leave: connecting a UDP socket sends nothing, it only asks the
/// system which address it would use. Asked anew each time, so a new Wi-Fi or a tailnet that came
/// up shows at once.
pub fn lan_addresses() -> Vec<(IpAddr, Network)> {
    let probes: [IpAddr; 7] = [
        // Tailscale's own service addresses, reached over its interface.
        Ipv4Addr::new(100, 100, 100, 100).into(),
        Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, 0x53).into(),
        Ipv4Addr::new(192, 168, 255, 255).into(),
        Ipv4Addr::new(10, 255, 255, 255).into(),
        Ipv4Addr::new(172, 31, 255, 255).into(),
        Ipv4Addr::new(169, 254, 255, 255).into(),
        Ipv4Addr::new(8, 8, 8, 8).into(),
    ];
    let mut out: Vec<(IpAddr, Network)> = vec![];
    for p in probes {
        let unspecified: IpAddr = if p.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
        let Ok(s) = UdpSocket::bind((unspecified, 0)) else { continue };
        if s.connect((p, 9)).is_err() {
            continue;
        }
        let Ok(a) = s.local_addr() else { continue };
        let ip = a.ip();
        match network_of(ip) {
            Some(n @ (Network::Tailscale | Network::Lan)) if !out.iter().any(|(seen, _)| *seen == ip) => {
                out.push((ip, n))
            }
            _ => {}
        }
    }
    out.sort_by_key(|(ip, n)| (*n, ip.is_ipv6()));
    out
}

/// Where a client reaches Janus, and on which network.
#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub url: String,
    pub network: Network,
}

impl Devices {
    /// No device read yet (they are read on first use) and the listener off; `serve_lan` is what
    /// the listener serves once the switch turns it on.
    pub fn new(k: Arc<Kernel>, cfg: DevicesConfig, serve_lan: LanService) -> Arc<Devices> {
        Arc::new(Devices {
            k,
            cfg,
            inner: Mutex::default(),
            epoch: tokio::sync::watch::channel(0).0,
            lan: Mutex::default(),
            serve_lan,
        })
    }

    fn with_devices<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let mut inner = self.inner.lock().unwrap();
        if !inner.loaded {
            inner.loaded = true;
            let dir = self.k.cfg.layout.devices();
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let read = std::fs::read_to_string(entry.path()).ok();
                match read.and_then(|t| serde_json::from_str::<DeviceFile>(&t).ok()) {
                    Some(d) => {
                        inner.devices.insert(d.token_sha256.clone(), d);
                    }
                    None => janus_base::config::log(format!("读不懂设备文件 {}", entry.path().display())),
                }
            }
        }
        f(&mut inner)
    }

    /// The token this Mac's own programs (the app, the `janus` command) send in
    /// `Authorization: Bearer`, read from `Layout::local_token`, or made and written there when
    /// there is none yet. It stays the same across restarts, so a client that read it once keeps
    /// working.
    // @project-doc docs/operations/20261206-security_network.md#local_token
    pub fn local_token(&self) -> Result<String> {
        if let Some(t) = self.with_devices(|inner| inner.local.clone()) {
            return Ok(t);
        }
        let file = self.k.cfg.layout.local_token();
        let read = std::fs::read_to_string(&file).unwrap_or_default().trim().to_string();
        let token = if read.len() == 64 && read.bytes().all(|b| b.is_ascii_hexdigit()) {
            read
        } else {
            let made = hex(&random_bytes::<32>().context("无法生成本机令牌")?);
            janus_base::util::write_private(&file, made.as_bytes()).context("写不下本机令牌")?;
            made
        };
        Ok(self.with_devices(|inner| inner.local.get_or_insert(token).clone()))
    }

    fn write_device(&self, d: &DeviceFile) -> Result<()> {
        janus_base::util::write_private(
            &self.k.cfg.layout.device(&d.device.id),
            serde_json::to_string_pretty(d)?.as_bytes(),
        )
    }

    /// A new pairing code, good once for `CODE_TTL_MS`, and the addresses a device can open it at:
    /// the local network's while the switch is on, then this Mac's own.
    pub fn new_pairing(&self) -> Result<Value> {
        let bytes = random_bytes::<CODE_LEN>().context("无法配对设备")?;
        let code: String = bytes.iter().map(|b| CODE_LETTERS[*b as usize % CODE_LETTERS.len()] as char).collect();
        let expires = now_ms() + CODE_TTL_MS;
        self.with_devices(|inner| {
            let now = now_ms();
            inner.codes.retain(|(_, e)| *e > now);
            if inner.codes.len() >= MAX_CODES {
                inner.codes.remove(0);
            }
            inner.codes.push((code.clone(), expires));
            inner.failures = 0;
        });
        let links: Vec<Link> =
            self.links().into_iter().map(|l| Link { url: format!("{}/pair/{code}", l.url), ..l }).collect();
        let urls: Vec<&str> = links.iter().map(|l| l.url.as_str()).collect();
        Ok(json!({ "code": code, "expiresAt": expires, "urls": urls, "links": links }))
    }

    /// Where clients reach Janus: while the listener runs, each tailnet address, then each local
    /// network address; last this Mac's own.
    pub fn links(&self) -> Vec<Link> {
        let port = self.port();
        let mut out = vec![];
        if self.lan_listening() {
            out.extend(
                lan_addresses().into_iter().map(|(ip, network)| Link {
                    url: format!("http://{}", std::net::SocketAddr::new(ip, port)),
                    network,
                }),
            );
        }
        out.push(Link { url: format!("http://127.0.0.1:{port}"), network: Network::Local });
        out
    }

    /// The port Janus listens on, on this Mac and (with the switch on) on the network.
    pub fn port(&self) -> u16 {
        self.k.cfg.addr.rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(7878)
    }

    /// Pair a device with `code`: a new device and the token its requests carry from now on.
    // @project-doc docs/operations/20261206-security_network.md#paired_devices
    pub fn claim_device(&self, body: &Value) -> Result<(Device, String), ClaimRefused> {
        let code = body["code"].as_str().map(str::trim).unwrap_or("");
        if code.is_empty() {
            return Err(ClaimRefused::Invalid("缺少配对码 code".into()));
        }
        let name: String = body["name"].as_str().map(str::trim).unwrap_or("").chars().take(60).collect();
        let name = if name.is_empty() { "浏览器".to_string() } else { name };
        let now = now_ms();
        let good = self.with_devices(|inner| {
            inner.codes.retain(|(_, e)| *e > now);
            match inner.codes.iter().position(|(c, _)| c == code) {
                Some(i) => {
                    inner.codes.remove(i);
                    true
                }
                None => {
                    inner.failures += 1;
                    if inner.failures >= MAX_FAILURES {
                        // Too many guesses: no open code is worth keeping.
                        inner.codes.clear();
                    }
                    false
                }
            }
        });
        if !good {
            return Err(ClaimRefused::BadCode);
        }
        let token = random_bytes::<32>()
            .context("无法配对设备")
            .map(|b| hex(&b))
            .map_err(|e| ClaimRefused::Invalid(format!("{e:#}")))?;
        let device = Device { id: janus_base::util::new_id("d"), name, created_at: now, last_seen_at: now };
        let file = DeviceFile { device: device.clone(), token_sha256: hash(&token) };
        self.write_device(&file).map_err(|e| ClaimRefused::Invalid(format!("保存设备失败：{e:#}")))?;
        self.with_devices(|inner| inner.devices.insert(file.token_sha256.clone(), file));
        let _ = self.k.changes.send(Change::Devices);
        Ok((device, token))
    }

    /// The device `token` belongs to, now marked as seen; none for a token that is not one.
    pub fn device_by_token(&self, token: &str) -> Option<Device> {
        if token.is_empty() {
            return None;
        }
        let now = now_ms();
        let (device, write) = self.with_devices(|inner| {
            let d = inner.devices.get_mut(&hash(token))?;
            let write = (now - d.device.last_seen_at >= SEEN_EVERY_MS).then(|| d.clone());
            d.device.last_seen_at = now;
            Some((d.device.clone(), write))
        })?;
        if let Some(mut d) = write {
            d.device.last_seen_at = now;
            if let Err(err) = self.write_device(&d) {
                janus_base::config::log(format!("记不下设备 {} 的使用时间：{err:#}", d.device.id));
            }
        }
        Some(device)
    }

    /// Whether device `id` is still paired.
    pub fn device_paired(&self, id: &str) -> bool {
        self.with_devices(|inner| inner.devices.values().any(|d| d.device.id == id))
    }

    /// Every paired device, the first paired first.
    pub fn list(&self) -> Vec<Device> {
        let mut out: Vec<Device> =
            self.with_devices(|inner| inner.devices.values().map(|d| d.device.clone()).collect());
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        out
    }

    /// Unpair device `id`: its token stops working at once, and its open streams end.
    /// `false` when there is no such device. Its file goes first: a device let go in memory
    /// whose file stayed would be paired again at the next start.
    pub fn revoke_device(&self, id: &str) -> Result<bool> {
        if !self.with_devices(|inner| inner.devices.values().any(|d| d.device.id == id)) {
            return Ok(false);
        }
        std::fs::remove_file(self.k.cfg.layout.device(id)).or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        })?;
        self.with_devices(|inner| inner.devices.retain(|_, d| d.device.id != id));
        self.epoch.send_modify(|e| *e += 1);
        let _ = self.k.changes.send(Change::Devices);
        Ok(true)
    }

    /// Whether the person let phones on the local network reach Janus.
    pub fn lan_enabled(&self) -> bool {
        self.k.db.app_setting_or_default::<PhoneAccess>().enabled
    }

    /// Whether the listener on the local network runs now.
    pub fn lan_listening(&self) -> bool {
        matches!(*self.lan.lock().unwrap(), LanListener::Listening { .. })
    }

    /// The listener that `stopped` tells to stop ended on its own, with `why`: unless the switch
    /// turned it off or a newer one runs, it is written down as failed, and the app stops
    /// offering its links.
    pub fn lan_ended(&self, stopped: &tokio::sync::watch::Receiver<bool>, why: std::io::Error) {
        {
            let mut lan = self.lan.lock().unwrap();
            if !matches!(&*lan, LanListener::Listening { stop } if stop.subscribe().same_channel(stopped)) {
                return;
            }
            *lan = LanListener::Failed(why);
        }
        self.epoch.send_modify(|e| *e += 1);
        let _ = self.k.changes.send(Change::Devices);
    }

    /// Keep the switch; the caller starts or stops the listener (`Devices::apply_lan`).
    pub fn save_phone_access(&self, body: &Value) -> Result<()> {
        let enabled = body["enabled"].as_bool().context("enabled 必须是 true 或 false")?;
        self.k.db.put_app_setting(&PhoneAccess { enabled }, now_ms())?;
        Ok(())
    }

    /// The switch, whether the listener runs, why it does not, and where it is reached.
    pub fn phone_access(&self, l: Lang) -> Value {
        let problem = match &*self.lan.lock().unwrap() {
            LanListener::Failed(e) => Some(lan_problem(e, self.port(), l)),
            _ => None,
        };
        let links = self.links();
        let urls: Vec<&str> = links.iter().map(|l| l.url.as_str()).collect();
        json!({
            "enabled": self.lan_enabled(),
            "listening": self.lan_listening(),
            "port": self.port(),
            "urls": urls,
            "links": links,
            "problem": problem,
        })
    }
}

/// Why phones cannot reach Janus: the port held by something else on the network side, or what
/// the system said.
fn lan_problem(e: &std::io::Error, port: u16, l: Lang) -> Problem {
    let raw = e.to_string();
    if e.kind() == std::io::ErrorKind::AddrInUse {
        return Problem::user(
            tr!(l, "端口 {port} 在局域网上被别的程序占着", "Port {port} is taken on the local network by another app"),
            tr!(
                l,
                "退出占用这个端口的程序，再把开关关掉重新打开。",
                "Quit the app holding the port, then turn the switch off and on again."
            ),
        )
        .detail(&raw);
    }
    Problem::unknown(
        tr!(l, "没能在局域网上监听端口 {port}", "Couldn't listen on port {port} on the local network"),
        &raw,
        l,
    )
}
