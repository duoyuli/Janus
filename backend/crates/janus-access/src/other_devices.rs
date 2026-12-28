//! The Artifact pages for other devices: a listener of its own beside Janus's, which serves nothing
//! but those pages (the composition root gives it their routes), so nothing else of Janus's can be
//! reached from the network, whatever a request says. It takes every address of this Mac (`[::]`,
//! dual-stack; `0.0.0.0` where there is no IPv6), on Janus's own port: the system hands a connection
//! to the most specific address bound, so what this Mac's own programs send to `127.0.0.1` still
//! reaches the first listener, and a link differs from this Mac's own by its host alone. Every
//! address means that a new Wi-Fi, or a tailnet that comes up later, needs nothing done here.

use crate::addresses::{Address, addresses, firewall_blocks_janus};
use anyhow::{Result, bail};
use axum::Router;
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::Kernel;
use janus_store::{AppSetting, ConfigKind};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::{Instant, Sleep};

/// Connections from other devices at the same time; one more waits for one of them to close. They
/// come from anyone on the network, key or not, and each takes one of the open files Janus itself
/// needs (macOS gives a program 256): a browser opens six, so this is ten devices reading at once.
const MOST_CONNECTIONS: usize = 64;

/// A connection on which nothing has come or gone for this long is closed.
const IDLE: Duration = Duration::from_secs(30);

/// Where a request came in: which of the two listeners says it, not anything in the request.
// @project-doc docs/domains/20261209-artifacts.md#other_devices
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

/// What the switch says now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    On,
    Off,
    /// The choice kept cannot be read: as if off, since the person may have turned it off.
    Unreadable,
    /// Not on this system (`Features::other_devices`), whatever was chosen.
    Missing,
}

/// How other devices reach the pages now, or why they do not.
#[derive(Debug)]
pub struct Reach {
    pub switch: Switch,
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

    pub fn switch(&self) -> Switch {
        if !self.k.cfg.features.other_devices {
            return Switch::Missing;
        }
        match janus_base::config::logged(self.k.db.app_setting::<Setting>(), "reading whether other devices may look") {
            Some(Setting { enabled: true }) => Switch::On,
            Some(Setting { enabled: false }) => Switch::Off,
            None => Switch::Unreadable,
        }
    }

    /// Keep the person's choice; `follow` makes the listener do as it says.
    pub fn choose(&self, enabled: bool) -> Result<()> {
        if self.switch() == Switch::Missing {
            bail!("{}", missing(Lang::Zh));
        }
        self.k.db.put_app_setting(&Setting { enabled }, janus_base::util::now_ms())
    }

    /// The addresses to listen on, the first that is there: none unless the switch is on.
    pub fn listens_on(&self) -> Vec<IpAddr> {
        match (self.switch(), self.cfg.host) {
            (Switch::On, Some(host)) => vec![host],
            // Both kinds at once, or IPv4 alone where there is no IPv6.
            (Switch::On, None) => vec![Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()],
            (Switch::Off | Switch::Unreadable | Switch::Missing, _) => vec![],
        }
    }

    /// Listen as the switch says, serving `pages`: on, it starts unless it runs already (one that
    /// could not start is tried again); off, it has stopped when this returns, so nothing connects
    /// any more. A port held by another program does not stop Janus: the reason is kept (`reach`).
    // @project-doc docs/operations/20261206-security_network.md#other_devices
    pub async fn follow(&self, pages: impl FnOnce() -> Router) {
        let mut listener = self.listener.lock().await;
        let on = matches!(*listener, Listener::On { .. });
        let at = self.listens_on();
        if at.is_empty() != on {
            return;
        }
        if let Listener::On { stop, closed, .. } = std::mem::take(&mut *listener) {
            let _ = stop.send(());
            let _ = closed.await;
            return;
        }
        *listener = match bind_once_free(&at, self.cfg.port).await {
            Ok(socket) => serve(socket, pages()),
            Err(e) => {
                janus_base::config::log(format!("别的设备打不开 Artifact 页面，端口 {} 没能监听：{e}", self.cfg.port));
                Listener::Failed(e)
            }
        };
    }

    /// How other devices reach the pages, as things are now.
    pub async fn reach(&self, l: Lang) -> Reach {
        let switch = self.switch();
        let listening = match &*self.listener.lock().await {
            _ if switch == Switch::Missing => Err(missing(l).to_string()),
            _ if switch == Switch::Unreadable => Err(tr!(
                l,
                "读不出这项设置，先当作关掉，别的设备打不开。到「设置 › 通用」重新打开就好。",
                "This setting can't be read, so it counts as off and other devices can't open it. Turn it on again in Settings › General."
            )),
            _ if switch == Switch::Off => Err(tr!(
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
                    here!(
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
        Reach { switch, port, addresses, problem }
    }
}

/// What there is to say where Janus does not do this.
fn missing(l: Lang) -> &'static str {
    l.pick(
        "这台电脑上的 Janus 还不能让别的设备打开 Artifact。",
        "Janus on this computer can't open Artifacts to other devices yet.",
    )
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
async fn bind_once_free(at: &[IpAddr], port: u16) -> std::io::Result<tokio::net::TcpListener> {
    for _ in 0..5 {
        match bind(at, port) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => tokio::time::sleep(Duration::from_millis(60)).await,
            tried => return tried,
        }
    }
    bind(at, port)
}

/// The socket on the first of `at` that is there.
fn bind(at: &[IpAddr], port: u16) -> std::io::Result<tokio::net::TcpListener> {
    let mut tried = Err(std::io::Error::other("no address"));
    for ip in at {
        tried = std::net::TcpListener::bind((*ip, port));
        if tried.as_ref().map_or_else(|e| e.kind() == std::io::ErrorKind::AddrInUse, |_| true) {
            break;
        }
    }
    let socket = tried?;
    socket.set_nonblocking(true)?;
    tokio::net::TcpListener::from_std(socket)
}

/// The socket as `axum::serve` takes it: at most `MOST_CONNECTIONS` at a time, none kept once idle, and
/// saying when it is closed. Its fields go in this order.
struct Closing {
    socket: tokio::net::TcpListener,
    room: Arc<Semaphore>,
    idle: Duration,
    _closed: oneshot::Sender<()>,
}

impl Closing {
    fn on(socket: tokio::net::TcpListener, idle: Duration, closed: oneshot::Sender<()>) -> Closing {
        Closing { socket, room: Arc::new(Semaphore::new(MOST_CONNECTIONS)), idle, _closed: closed }
    }
}

impl axum::serve::Listener for Closing {
    type Io = Connection;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let place = self.room.clone().acquire_owned().await.expect("never closed");
        let (stream, from) = axum::serve::Listener::accept(&mut self.socket).await;
        (Connection { stream, last: self.idle, idle: Box::pin(tokio::time::sleep(self.idle)), _place: place }, from)
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.socket.local_addr()
    }
}

/// A connection from another device, which ends once nothing has come or gone on it for `last`.
struct Connection {
    stream: TcpStream,
    last: Duration,
    idle: Pin<Box<Sleep>>,
    _place: OwnedSemaphorePermit,
}

impl Connection {
    /// What the stream answered; while it has nothing, whether that has lasted too long.
    fn unless_idle<T>(&mut self, cx: &mut Context<'_>, answered: Poll<std::io::Result<T>>) -> Poll<std::io::Result<T>> {
        if answered.is_ready() {
            let until = Instant::now() + self.last;
            self.idle.as_mut().reset(until);
            return answered;
        }
        ready!(self.idle.as_mut().poll(cx));
        Poll::Ready(Err(std::io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Connection {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let read = Pin::new(&mut self.stream).poll_read(cx, buf);
        self.unless_idle(cx, read)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(cx, buf);
        self.unless_idle(cx, written)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

fn serve(socket: tokio::net::TcpListener, pages: Router) -> Listener {
    let port = match socket.local_addr() {
        Ok(at) => at.port(),
        Err(e) => return Listener::Failed(e),
    };
    let (stop, stopped) = oneshot::channel::<()>();
    let (told, closed) = oneshot::channel();
    let socket = Closing::on(socket, IDLE, told);
    tokio::spawn(async move {
        let until = async move {
            let _ = stopped.await;
        };
        let served = axum::serve(socket, pages).with_graceful_shutdown(until).await;
        janus_base::config::logged(served.map_err(Into::into), "the listener for other devices");
    });
    Listener::On { port, stop, closed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn listening(idle: Duration) -> (Closing, std::net::SocketAddr) {
        let socket = bind(&[Ipv6Addr::LOCALHOST.into()], 0).unwrap();
        let at = socket.local_addr().unwrap();
        (Closing::on(socket, idle, oneshot::channel().0), at)
    }

    /// Whoever opens connections and says nothing takes a bounded number of Janus's open files:
    /// one past the most is taken only once another has gone.
    #[tokio::test]
    async fn only_so_many_connections_are_taken_at_once() {
        use axum::serve::Listener;
        let (mut listener, at) = listening(IDLE);
        let mut there = vec![];
        let mut here = vec![];
        for _ in 0..MOST_CONNECTIONS {
            there.push(TcpStream::connect(at).await.unwrap());
            here.push(listener.accept().await.0);
        }
        there.push(TcpStream::connect(at).await.unwrap());
        let more = tokio::time::timeout(Duration::from_millis(100), listener.accept()).await;
        assert!(more.is_err(), "one too many waits");
        here.pop();
        tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.expect("taken once there is room");
    }

    /// A connection with nothing on it ends; one in use does not, however long it lasts.
    #[tokio::test]
    async fn an_idle_connection_ends() {
        use axum::serve::Listener;
        let idle = Duration::from_millis(600);
        let (mut listener, at) = listening(idle);
        let mut there = TcpStream::connect(at).await.unwrap();
        let mut here = listener.accept().await.0;
        let began = Instant::now();
        let mut byte = [0; 1];
        while began.elapsed() < idle * 2 {
            there.write_all(b"x").await.unwrap();
            here.read_exact(&mut byte).await.unwrap();
            tokio::time::sleep(idle / 10).await;
        }
        let ended = here.read(&mut byte).await.unwrap_err();
        assert_eq!(ended.kind(), std::io::ErrorKind::TimedOut);
    }
}
