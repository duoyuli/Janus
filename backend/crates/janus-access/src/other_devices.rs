//! The Artifact pages for other devices: a listener of its own beside Janus's, which serves nothing
//! but those pages (the composition root gives it their routes), so nothing else of Janus's can be
//! reached from the network, whatever a request says. It takes every address of this Mac (`[::]`,
//! dual-stack; `0.0.0.0` where there is no IPv6), on Janus's own port: the system hands a connection
//! to the most specific address bound, so what this Mac's own programs send to `127.0.0.1` still
//! reaches the first listener, and a link differs from this Mac's own by its host alone. Every
//! address means that a new Wi-Fi, or a tailnet that comes up later, needs nothing done here.

use crate::addresses::{Address, addresses, firewall_blocks_janus};
use anyhow::Result;
use axum::Router;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::Kernel;
use janus_store::{AppSetting, ConfigKind};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, oneshot};

/// Where a request came in: which of the two listeners says it, not anything in the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameFrom {
    /// Janus's own listener, which answers this Mac alone.
    ThisMac,
    /// The listener for other devices. This Mac's own address on the network is one of its too.
    OtherDevices,
}

impl CameFrom {
    /// Whether what is left on a page from here may go to the agent. Not from another device: a link
    /// is passed around and travels unencrypted, and what goes to an agent has it act on this Mac.
    /// The one place that decides it: the frame offers, and the service takes, what this says.
    pub fn may_comment(self) -> bool {
        self == CameFrom::ThisMac
    }
}

/// Whether other devices may open the Artifact pages: one row; none means they may.
#[derive(Serialize, Deserialize)]
struct Setting {
    enabled: bool,
}

impl Default for Setting {
    fn default() -> Self {
        Setting { enabled: true }
    }
}

impl AppSetting for Setting {
    const KIND: ConfigKind = ConfigKind::OtherDevices;
}

pub struct OtherDevicesConfig {
    /// Janus's own port, which the listener takes too.
    pub port: u16,
    /// The one address to listen on; none, every address of this Mac (`JANUS_OTHER_DEVICES_HOST`).
    pub host: Option<IpAddr>,
}

/// The switch and the listener that follows it.
pub struct OtherDevices {
    k: Arc<Kernel>,
    cfg: OtherDevicesConfig,
    listener: Mutex<Listener>,
}

#[derive(Default)]
enum Listener {
    #[default]
    Off,
    On {
        port: u16,
        /// Dropped or told, it stops taking connections and closes the idle ones.
        stop: oneshot::Sender<()>,
        /// Ends once the socket is closed.
        closed: oneshot::Receiver<()>,
    },
    /// It should listen and could not: what the system said.
    Failed(std::io::Error),
}

/// How other devices reach the pages now, or why they do not.
#[derive(Debug)]
pub struct Reach {
    pub enabled: bool,
    /// The port of the links and this Mac's addresses for them; no address when not listening.
    pub port: u16,
    pub addresses: Vec<Address>,
    /// Why no other device can open a page, for the person to read; empty when one can.
    pub problem: String,
}

impl OtherDevices {
    pub fn new(k: Arc<Kernel>, cfg: OtherDevicesConfig) -> Arc<OtherDevices> {
        Arc::new(OtherDevices { k, cfg, listener: Mutex::default() })
    }

    pub fn enabled(&self) -> bool {
        self.k.db.app_setting_or_default::<Setting>().enabled
    }

    /// Keep the person's choice; `follow` makes the listener do as it says.
    pub fn choose(&self, enabled: bool) -> Result<()> {
        self.k.db.put_app_setting(&Setting { enabled }, janus_base::util::now_ms())
    }

    /// Listen as the switch says, serving `pages`: on, it starts unless it runs already (one that
    /// could not start is tried again); off, it has stopped when this returns, so nothing connects
    /// any more. A port held by another program does not stop Janus: the reason is kept (`reach`).
    // @project-doc docs/operations/20261206-security_network.md#other_devices
    pub async fn follow(&self, pages: impl FnOnce() -> Router) {
        let mut listener = self.listener.lock().await;
        let on = matches!(*listener, Listener::On { .. });
        if self.enabled() == on {
            return;
        }
        if let Listener::On { stop, closed, .. } = std::mem::take(&mut *listener) {
            let _ = stop.send(());
            let _ = closed.await;
            return;
        }
        *listener = match bind_once_free(self.cfg.host, self.cfg.port).await {
            Ok(socket) => serve(socket, pages()),
            Err(e) => {
                janus_base::config::log(format!("别的设备打不开 Artifact 页面，端口 {} 没能监听：{e}", self.cfg.port));
                Listener::Failed(e)
            }
        };
    }

    /// How other devices reach the pages, as things are now.
    pub async fn reach(&self, l: Lang) -> Reach {
        let enabled = self.enabled();
        let listening = match &*self.listener.lock().await {
            _ if !enabled => Err(tr!(
                l,
                "已经在「设置 › 通用」里关掉，别的设备打不开。",
                "Turned off in Settings › General, so other devices can't open it."
            )),
            Listener::On { port, .. } => Ok(*port),
            Listener::Off => Err(tr!(l, "还没有准备好，过一会儿再看。", "Not ready yet. Look again in a moment.")),
            Listener::Failed(e) => Err(why_not(e, self.cfg.port, l)),
        };
        let (port, addresses, problem) = match listening {
            Err(problem) => (self.cfg.port, vec![], problem),
            // A listener kept to one address (the tests' loopback one) is not the network's.
            Ok(port) if self.cfg.host.is_none() && firewall_blocks_janus().await => {
                let problem = tr!(
                    l,
                    "macOS 的防火墙拦下了 Janus，别的设备连不上。到「系统设置 › 网络 › 防火墙 › 选项」，把 janus-server 改成允许传入连接，再回到这里。",
                    "The macOS firewall is blocking Janus, so other devices can't connect. In System Settings › Network › Firewall › Options, let janus-server accept incoming connections, then come back here."
                );
                (port, vec![], problem)
            }
            Ok(port) => {
                let found = addresses().await;
                let problem = if found.is_empty() {
                    tr!(
                        l,
                        "这台 Mac 现在没有连上网络，没有别的设备能用的地址。连上 Wi-Fi、网线或 Tailscale 后就有了。",
                        "This Mac isn't on any network, so it has no address for other devices. Join Wi-Fi, plug in a cable or connect Tailscale."
                    )
                } else {
                    String::new()
                };
                (port, found, problem)
            }
        };
        Reach { enabled, port, addresses, problem }
    }
}

/// Why the listener is not there: the port held by another program, or what the system said.
fn why_not(e: &std::io::Error, port: u16, l: Lang) -> String {
    if e.kind() == std::io::ErrorKind::AddrInUse {
        return tr!(
            l,
            "端口 {port} 被别的程序占着，别的设备暂时打不开。退出那个程序后，回到这里就会再试一次。",
            "Another program is using port {port}, so other devices can't open it for now. Quit that program and come back here to try again."
        );
    }
    tr!(
        l,
        "没能打开端口 {port}，别的设备暂时打不开：{e}",
        "Couldn't open port {port}, so other devices can't open it for now: {e}"
    )
}

/// `bind`, given a moment for a port just let go of: a process Janus was starting then has a copy of
/// the socket until its `exec` closes it, and the port is taken for that long.
async fn bind_once_free(host: Option<IpAddr>, port: u16) -> std::io::Result<tokio::net::TcpListener> {
    for _ in 0..5 {
        match bind(host, port) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => tokio::time::sleep(Duration::from_millis(60)).await,
            tried => return tried,
        }
    }
    bind(host, port)
}

/// The socket on `host`, or on every address: both kinds at once first, IPv4 alone where there is
/// no IPv6.
fn bind(host: Option<IpAddr>, port: u16) -> std::io::Result<tokio::net::TcpListener> {
    let every = [Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()];
    let mut tried = Err(std::io::Error::other("no address"));
    for ip in host.map_or(every.to_vec(), |h| vec![h]) {
        tried = std::net::TcpListener::bind((ip, port));
        if tried.as_ref().map_or_else(|e| e.kind() == std::io::ErrorKind::AddrInUse, |_| true) {
            break;
        }
    }
    let socket = tried?;
    socket.set_nonblocking(true)?;
    tokio::net::TcpListener::from_std(socket)
}

/// The socket as `axum::serve` takes it, saying when it is closed: its fields go in this order.
struct Closing {
    socket: tokio::net::TcpListener,
    _closed: oneshot::Sender<()>,
}

impl axum::serve::Listener for Closing {
    type Io = tokio::net::TcpStream;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        axum::serve::Listener::accept(&mut self.socket).await
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.socket.local_addr()
    }
}

fn serve(socket: tokio::net::TcpListener, pages: Router) -> Listener {
    let port = match socket.local_addr() {
        Ok(at) => at.port(),
        Err(e) => return Listener::Failed(e),
    };
    let (stop, stopped) = oneshot::channel::<()>();
    let (told, closed) = oneshot::channel();
    let socket = Closing { socket, _closed: told };
    tokio::spawn(async move {
        let until = async move {
            let _ = stopped.await;
        };
        let served = axum::serve(socket, pages).with_graceful_shutdown(until).await;
        janus_base::config::logged(served.map_err(Into::into), "the listener for other devices");
    });
    Listener::On { port, stop, closed }
}
