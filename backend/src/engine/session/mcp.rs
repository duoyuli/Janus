//! How a session reaches Janus's MCP servers (the `janus` tools and the library router): at a URL
//! that carries a token derived from its holder's secret and the session's seat, so it opens
//! them only as itself.

use crate::app::App;
use crate::engine::session::Holder;
use anyhow::{Context, Result};
use janus_model::session::SessionKey;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The token in one session's MCP URL: derived from the run's secret and the session's key, so
/// it only opens the board as that member.
pub(crate) fn session_token(run_token: &str, seat: &SessionKey) -> String {
    let seat = seat.path();
    janus_base::util::hex(&Sha256::digest(format!("{run_token}\0{seat}").as_bytes())[..16])
}

/// The run's board secret, from the system's random source. Without one there is no secret
/// worth the name, so the session does not start (AT-18).
pub(crate) fn random_token() -> Result<String> {
    Ok(janus_base::util::hex(&janus_base::util::random_bytes::<16>().context("无法生成看板令牌")?))
}

impl App {
    /// The entry a session in `seat` is given for one of its holder's servers: `name` as the
    /// agent lists it, at `/mcp/<owner>/<id>/<token>/<seat><path>`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#transport
    pub(crate) fn session_server<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey, name: &str, path: &str) -> Value {
        let token = session_token(&h.hub().st.lock().unwrap().mcp_token, seat);
        let hub = h.hub();
        let url =
            format!("http://{}/mcp/{}/{}/{token}/{}{path}", self.k.cfg.addr, hub.log.owner(), hub.id, seat.path());
        json!({ "type": "http", "name": name, "url": url, "headers": [] })
    }

    /// The router's entry for a session in `seat`, beside the board's: same token rule.
    pub(crate) fn tools_server<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey) -> Value {
        self.session_server(h, seat, crate::library::MCP_ROUTER, "/tools")
    }
}
