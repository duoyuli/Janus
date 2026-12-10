//! The listener on the local network and the tailnet, while the person lets phones reach Janus. It
//! listens on every interface, IPv4 and IPv6 (`[::]`, dual-stack; `0.0.0.0` where there is no
//! IPv6), on Janus's own port, beside the listener on `127.0.0.1`: the system hands a connection to
//! the most specific address bound, so this Mac's own requests still reach the loopback listener,
//! and everything arriving here is from the network and is asked for a device cookie
//! (`devices::guard`), and refused when it comes from neither a private network nor the tailnet.
//! Listening on every interface follows a new Wi-Fi or a tailnet coming up with nothing to redo.
//! Turning the switch off stops it accepting, closes its idle connections and ends its open
//! streams.
// @project-doc docs/operations/20261206-security_network.md#network_exposure

use super::{Via, router};
use crate::{app::App, app::Change};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

/// Start or stop the listener to match the switch. A port someone else holds on the network side
/// is kept as the reason it does not listen (`App::phone_access`).
pub fn apply(app: &Arc<App>) {
    let want = app.lan_enabled();
    {
        let mut lan = app.devices.lan.lock().unwrap();
        if want && lan.stop.is_none() {
            match bind(app.cfg.lan_host, app.port()) {
                Ok(listener) => {
                    let (stop, mut stopped) = tokio::sync::watch::channel(false);
                    lan.stop = Some(stop);
                    lan.failed = None;
                    let service = router(app.clone(), Via::Lan).into_make_service_with_connect_info::<SocketAddr>();
                    tokio::spawn(async move {
                        let shutdown = async move {
                            let _ = stopped.wait_for(|s| *s).await;
                        };
                        if let Err(err) = axum::serve(listener, service).with_graceful_shutdown(shutdown).await {
                            crate::base::config::log(format!("局域网监听停止：{err:#}"));
                        }
                    });
                }
                Err(err) => lan.failed = Some(err),
            }
        } else if !want {
            if let Some(stop) = lan.stop.take() {
                let _ = stop.send(true);
            }
            lan.failed = None;
        }
    }
    app.devices.epoch.send_modify(|e| *e += 1);
    let _ = app.changes.send(Change::Devices);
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
