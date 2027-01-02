//! The files of the conversation, as the app lays them out under a message: those the person sent from a
//! chat channel. Each says what it is called, how large it is, and why it is not there when it is not.

use super::*;
use crate::channels::files::not_kept;
use crate::store::Message;
use crate::store::files::Receipt;
use janus_base::text::file_size;

impl Steward {
    /// The files the person sent with `m`; `waits`: whether it still waits for its answer, which a file being
    /// fetched comes before.
    pub(super) fn files_sent_in(&self, m: &Message, waits: bool, l: Lang) -> Vec<Value> {
        let Some(kind) = m.via.channel() else { return vec![] };
        let row = |(i, f): (usize, &crate::store::files::Received)| {
            let why = not_kept(kind, f, waits, l);
            let coming = why.is_none() && f.state == Receipt::Coming;
            json!({
                "id": format!("{}/{}", m.id, i + 1),
                "name": f.name,
                "size": (f.size > 0).then(|| file_size(f.size)),
                // Where it is on this computer, for the app to show it in its folder.
                "path": self.received_file(m, i + 1).map(|(path, _)| path),
                "ok": why.is_none(),
                "note": why
                    .map(|why| tr!(l, "没收下：{why}", "Not taken: {why}"))
                    .or_else(|| coming.then(|| tr!(l, "正在收…", "Receiving…"))),
            })
        };
        m.files.iter().enumerate().map(row).collect()
    }
}
