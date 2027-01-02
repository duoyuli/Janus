//! The files of the conversation, as the app lays them out under a message: those the person sent from a
//! chat channel, and those the steward sent them there. Each says what it is called, how large it is, and why it is
//! not there, or how far it got.

use super::delivery::why_unsent;
use super::*;
use crate::channels::files::not_kept;
use crate::store::Message;
use crate::store::files::{FilesDb, Receipt, SentFile};
use janus_base::text::file_size;
use std::collections::HashMap;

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

    /// The files the steward sent with each of its answers, by the answer: `answers`, the answer to each message.
    pub(super) fn files_sent_with(
        &self,
        answers: &HashMap<String, String>,
        l: Lang,
    ) -> Result<HashMap<String, Vec<Value>>> {
        let asked: Vec<&str> = answers.keys().map(String::as_str).collect();
        let mut of: HashMap<String, Vec<Value>> = HashMap::new();
        for f in self.k.db.sent_files(&asked)? {
            of.entry(answers[&f.asked].clone()).or_default().push(sent_row(&f, l));
        }
        Ok(of)
    }
}

/// How far file `f`, sent to the person, got.
fn sent_row(f: &SentFile, l: Lang) -> Value {
    let (name, why) = (f.channel.name(l), why_unsent(f.channel, f.outcome, l));
    let note = match (&why, f.outcome) {
        (Some(why), _) => tr!(l, "没发到{name}：{why}", "Not sent to {name}: {why}"),
        (None, Delivery::Sent) => tr!(l, "已发到{name}", "Sent to {name}"),
        (None, _) => tr!(l, "正在发到{name}…", "Sending to {name}…"),
    };
    json!({
        "id": f.id,
        "name": f.name,
        "size": file_size(f.size),
        "path": f.path,
        "ok": why.is_none(),
        "note": note,
    })
}
