//! A run's or a Solo's own event stream (`/{id}/stream`): its events, and beside them the `live`
//! frames that preview what its conversations are doing (`preview`). The app's global stream is
//! the kernel's (`janus_kernel::stream`).

use crate::Pages;
use crate::preview::Previews;
use axum::extract::{Path as UrlPath, State};
use axum::response::IntoResponse;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use janus_base::lang::Lang;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiResult, Params, Wording};
use janus_kernel::records::RecordsDb;
use janus_kernel::stream::{StreamEvent, lagged, message};
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use tokio_stream::wrappers::ReceiverStream;

#[derive(Deserialize)]
pub(crate) struct After {
    after: Option<i64>,
}

/// A run's or a Solo's events from `after` on: the backlog, then each new one as it is stored. Beside them,
/// `live` frames preview what its conversations are writing and running before it is on record
/// (`view::preview`): each frame holds the whole preview of the conversations it changed, or
/// null for one with nothing left to preview, and the seq of the newest event it goes with: the app
/// puts it in place once its view covers that event, so a preview gives way to its record in one
/// redraw. A frame with `view: true` says the view itself reads otherwise with no event for it (how full a
/// context is, the call a member is in: `Words::now`). A frame missed is not worth a reload, so they never ask for one. A backlog that cannot
/// be read is an error, not an empty one: the stream would go on from the newest event and the
/// client would never see the ones in between.
pub(crate) async fn record(
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<After>,
    Wording(lang): Wording,
) -> ApiResult {
    let events = run_events(&pages.k, id, q.after.unwrap_or(0), lang)?;
    Ok(Sse::new(events).keep_alive(KeepAlive::default()).into_response())
}

/// Run `id`'s events after `after` and its `live` frames, as the stream sends them (unnamed
/// events and `live`), until the client goes.
fn run_events(
    k: &Kernel,
    id: String,
    after: i64,
    lang: Lang,
) -> anyhow::Result<ReceiverStream<Result<SseEvent, Infallible>>> {
    // Subscribe before reading the backlog so nothing falls between the two.
    let mut events = k.events.subscribe();
    let mut frames = k.live.subscribe();
    let workdir = k.db.record(&id)?.map(|r| r.workdir).unwrap_or_default();
    let backlog = k.db.events(&id, after)?;
    let last = backlog.last().map(|e| e.seq).unwrap_or(after);
    let running = k.running.of(&id);
    let (out, rx) = tokio::sync::mpsc::channel::<Result<SseEvent, Infallible>>(256);
    tokio::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        let to_sse =
            |e: &janus_model::record::log::Event| Ok(SseEvent::default().data(serde_json::to_string(e).unwrap()));
        let live = |f: Value| message(StreamEvent::Live, f.to_string());
        let mut previews = Previews::new(lang, workdir);
        for e in &backlog {
            previews.recorded(e);
            if out.send(to_sse(e)).await.is_err() {
                return;
            }
        }
        // The newest event this stream has sent: a frame goes with it, or with a newer one the
        // frame was made after.
        let mut newest = last;
        // What runs already, though it may write nothing more for a while.
        let keys: Vec<_> = running.iter().flat_map(|f| previews.apply(f)).collect();
        if let Some(f) = previews.frame(&keys, newest)
            && out.send(live(f)).await.is_err()
        {
            return;
        }
        loop {
            let sent = tokio::select! {
                _ = out.closed() => return,
                msg = events.recv() => match msg {
                    Ok(e) if e.record_id == id && e.seq > last => {
                        let keys = previews.recorded(&e);
                        let ok = out.send(to_sse(&e)).await.is_ok();
                        newest = newest.max(e.seq);
                        match previews.frame(&keys, newest) {
                            Some(f) if ok => out.send(live(f)).await.is_ok(),
                            _ => ok,
                        }
                    }
                    Ok(_) => true,
                    Err(RecvError::Lagged(_)) => out.send(lagged()).await.is_ok(),
                    Err(RecvError::Closed) => return,
                },
                msg = frames.recv() => match msg {
                    Ok(f) if f.run == id && f.data["kind"] == "now" => {
                        let moved = json!({ "previews": {}, "view": true, "seq": newest });
                        out.send(live(moved)).await.is_ok()
                    }
                    Ok(f) if f.run == id => {
                        let keys = previews.apply(&f.data);
                        match previews.frame(&keys, newest.max(f.data["seq"].as_i64().unwrap_or(0))) {
                            Some(f) => out.send(live(f)).await.is_ok(),
                            None => true,
                        }
                    }
                    Err(RecvError::Closed) => return,
                    _ => true,
                },
            };
            if !sent {
                return;
            }
        }
    });
    Ok(ReceiverStream::new(rx))
}
