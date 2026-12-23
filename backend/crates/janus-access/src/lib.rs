//! Who may ask Janus anything (`Access`): the programs on this Mac that carry the local token, which
//! only those that read it from Janus home have (the app and the `janus` command). Every request
//! passes `guard::guard` first. Other devices reach only the Artifact pages, on a listener of their
//! own (`other_devices`), at the addresses this Mac has (`addresses`).

pub mod addresses;
pub mod guard;
pub mod other_devices;

use anyhow::{Context, Result};
use janus_base::util::{hex, random_bytes};
use janus_kernel::Kernel;
use std::sync::{Arc, Mutex};

/// The local token every request to the API is checked against.
pub struct Access {
    k: Arc<Kernel>,
    /// Once read or made (`local_token`).
    token: Mutex<Option<String>>,
}

impl Access {
    pub fn new(k: Arc<Kernel>) -> Arc<Access> {
        Arc::new(Access { k, token: Mutex::default() })
    }

    /// The token this Mac's own programs (the app, the `janus` command) send in
    /// `Authorization: Bearer`, read from `Layout::local_token`, or made and written there when
    /// there is none yet. It stays the same across restarts, so a client that read it once keeps
    /// working.
    // @project-doc docs/operations/20261206-security_network.md#local_token
    pub fn local_token(&self) -> Result<String> {
        let mut kept = self.token.lock().unwrap();
        if let Some(token) = &*kept {
            return Ok(token.clone());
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
        Ok(kept.insert(token).clone())
    }
}
