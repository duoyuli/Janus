//! The listener on the local network and the tailnet, while the person lets phones reach Janus. It
//! listens on every interface, IPv4 and IPv6 (`[::]`, dual-stack; `0.0.0.0` where there is no
//! IPv6), on Janus's own port, beside the listener on `127.0.0.1`: the system hands a connection to
//! the most specific address bound, so this Mac's own requests still reach the loopback listener,
//! and everything arriving here is from the network and is asked for a device cookie
//! (`guard::guard`), and refused when it comes from neither a private network nor the tailnet.
//! Listening on every interface follows a new Wi-Fi or a tailnet coming up with nothing to redo.
//! Turning the switch off stops it accepting, closes its idle connections and ends its open
//! streams.

use crate::{Devices, LanListener};
use janus_kernel::Change;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

impl Devices {
    /// Start or stop the listener to match the switch. A port someone else holds on the network
    /// side is kept as the reason it does not listen (`Devices::phone_access`).
    // @project-doc docs/operations/20261206-security_network.md#network_exposure
    pub fn apply_lan(self: &Arc<Self>) {
        let want = self.lan_enabled();
        {
            let mut lan = self.lan.lock().unwrap();
            match (&*lan, want) {
                (LanListener::Listening { .. }, true) => {}
                (_, true) => *lan = start(self),
                (_, false) => {
                    if let LanListener::Listening { stop } = std::mem::take(&mut *lan) {
                        let _ = stop.send(true);
                    }
                }
            }
        }
        self.epoch.send_modify(|e| *e += 1);
        let _ = self.k.changes.send(Change::Devices);
    }
}

/// Bind and serve what the service gives the listener: listening, or why it could not. A listener
/// that ends without being told to stop is written back (`Devices::lan_ended`).
fn start(devices: &Arc<Devices>) -> LanListener {
    let Some(routes) = (devices.serve_lan)() else {
        return LanListener::Failed(std::io::Error::other("Janus 正在退出"));
    };
    let listener = match bind(devices.cfg.lan_host, devices.port()) {
        Ok(listener) => listener,
        Err(err) => return LanListener::Failed(err),
    };
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let service = routes.into_make_service_with_connect_info::<SocketAddr>();
    let devices = devices.clone();
    tokio::spawn(async move {
        let mut told = stopped.clone();
        let shutdown = async move {
            let _ = told.wait_for(|s| *s).await;
        };
        let why = match axum::serve(listener, service).with_graceful_shutdown(shutdown).await {
            Ok(()) => std::io::Error::other("监听意外结束"),
            Err(err) => {
                janus_base::config::log(format!("局域网监听停止：{err:#}"));
                err
            }
        };
        devices.lan_ended(&stopped, why);
    });
    LanListener::Listening { stop }
}

/// Where the listener goes: `host` when one is set (`Config::lan_host`, tests), else every
/// interface, dual-stack first.
pub fn addrs(host: Option<IpAddr>) -> Vec<IpAddr> {
    match host {
        Some(h) => vec![h],
        None => vec![Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()],
    }
}

fn bind(host: Option<IpAddr>, port: u16) -> std::io::Result<tokio::net::TcpListener> {
    let mut tried = Err(std::io::Error::other("no address"));
    for ip in addrs(host) {
        tried = std::net::TcpListener::bind((ip, port));
        if tried.is_ok() {
            break;
        }
    }
    let listener = tried?;
    listener.set_nonblocking(true)?;
    tokio::net::TcpListener::from_std(listener)
}
