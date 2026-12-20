//! What tests above this package do to the devices: pretend the network listener runs or stopped,
//! and age the open pairing codes.

use crate::{Devices, LanListener};

impl Devices {
    /// Let a test serve the service's routes as the network listener does (`Via::Lan`) on a port of
    /// its own, as though the listener ran: binding every interface beside the loopback one works
    /// on macOS only.
    pub fn pretend_lan_listening(&self) {
        *self.lan.lock().unwrap() = LanListener::Listening { stop: tokio::sync::watch::channel(false).0 };
    }

    /// Let a test have the network listener stop as the switch stops it, its streams told, without
    /// a listener that ran.
    pub fn pretend_lan_stopped(&self) {
        *self.lan.lock().unwrap() = LanListener::Off;
        self.epoch.send_modify(|e| *e += 1);
    }

    /// Make every open code `ms` older.
    pub fn age_codes(&self, ms: i64) {
        self.with_devices(|inner| inner.codes.iter_mut().for_each(|(_, e)| *e -= ms));
    }
}
