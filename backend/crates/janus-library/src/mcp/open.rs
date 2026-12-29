//! Starting a server and settling how it speaks MCP (`Era`). A server never started before is
//! asked: `server/discover` first, as a modern server must answer, then `initialize`. What it
//! turned out to be is kept by the caller (`Backend::era`), and from then on it is spoken to that
//! way at once (`Opening::known`), asked again only when its answer to that does not fit: `npx`,
//! `uvx` or a remote server brings a new version with nothing changed in its definition.
//!
//! What it is known as is tried on a request that changes nothing (`tools/list`, `initialize`), so
//! finding out again never runs a tool twice; and a server whose tools cannot be listed as a modern
//! one never counts as started.

use super::client::{Backend, Gone, Link, Said, Silent};
use super::era::{self, Era, MODERN, RpcError, VERSIONS};
use super::web::{Refused, Unlike};
use crate::{McpServer, McpValues};
use anyhow::Result;
use janus_base::lang::Lang;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// How long `server/discover` alone waits for a command to answer before `initialize` is sent after
/// it. No answer yet tells nothing: a legacy server may never give one, and a first `npx -y`
/// downloads for minutes. With both sent, whichever the server answers settles it.
const PROBE_WAIT: Duration = Duration::from_secs(5);
/// How long `server/discover` waits on a URL server before `initialize` is tried.
const PROBE_WEB_WAIT: Duration = Duration::from_secs(10);
/// How long a server that answered `initialize` is given to answer the `server/discover` it was
/// sent before.
const PROBE_GRACE: Duration = Duration::from_secs(1);

/// What starting a server takes.
pub struct Opening<'a> {
    pub server: &'a McpServer,
    /// The values saved on it.
    pub values: &'a McpValues,
    /// The sandbox a command runs in, and its working directory.
    pub sandbox: &'a janus_base::layout::Sandbox,
    pub cwd: &'a Path,
    /// Opens the file a command's stderr goes to, for each time it is started.
    pub log: &'a (dyn Fn() -> Result<std::fs::File> + Send + Sync),
    /// How it spoke MCP when it was last started; none to find out.
    pub known: Option<Era>,
    /// How long starting it may take in all.
    pub wait: Duration,
    /// The language its errors are said in.
    pub lang: Lang,
}

/// What asking a server came to.
enum Found {
    /// It is modern, and said this of itself; `clean`: nothing but that was said to it.
    Modern { said: Said, clean: bool },
    /// It is legacy, and open.
    Legacy,
    /// It ended, or took no opening, after a request it did not know: started again, it is opened
    /// as a legacy server.
    Spoiled,
}

impl Backend {
    /// Start or reach a server and settle how it speaks MCP: ready for its tools to be called.
    pub async fn start(o: Opening<'_>) -> Result<Arc<Backend>> {
        let until = Instant::now() + o.wait;
        if matches!(o.server, McpServer::Sse { .. }) {
            let b = Backend::launch(&o).await?;
            b.initialize(until).await?;
            return Ok(b);
        }
        if let Some(era) = o.known {
            let b = Backend::launch(&o).await?;
            match b.open_as(era, until).await {
                Ok(()) => return Ok(b),
                Err(e) if b.misfit(&e) => {
                    janus_base::config::log(format!(
                        "MCP 服务器不再像以前那样回应（{}），重新判断：{e:#}",
                        era.as_str()
                    ));
                }
                Err(e) => return Err(e),
            }
            b.stop();
        }
        let mut b = Backend::launch(&o).await?;
        let found = match &b.link {
            Link::Http { .. } => b.probe_web(until).await?,
            _ => b.probe_command(until).await?,
        };
        match found {
            Found::Legacy => {}
            Found::Spoiled => {
                b.stop();
                b = Backend::launch(&o).await?;
                b.initialize(until).await?;
            }
            Found::Modern { said, clean } => {
                // `initialize` may have turned a server of both kinds to its legacy side for good.
                if !clean {
                    b.stop();
                    b = Backend::launch(&o).await?;
                }
                *b.said.lock().unwrap() = Some(said);
                let _ = b.version.set(MODERN);
                b.list(left(until), false).await?;
            }
        }
        Ok(b)
    }

    /// Speak to it as `era`, which it was before. A command silent for half the time there is no
    /// longer gets the benefit of the doubt.
    async fn open_as(&self, era: Era, until: Instant) -> Result<()> {
        let until = match &self.link {
            Link::Stdio { .. } => Instant::now() + left(until) / 2,
            _ => until,
        };
        match era {
            Era::Legacy => self.initialize(until).await,
            Era::Modern => {
                let _ = self.version.set(MODERN);
                self.list(left(until), true).await.map(|_| ())
            }
        }
    }

    /// Whether `e`, from opening it as what it was known to be, may come from its speaking
    /// otherwise now; not a login that is due, a server that is down, a command that is not there.
    fn misfit(&self, e: &anyhow::Error) -> bool {
        let command = matches!(self.link, Link::Stdio { .. });
        e.is::<RpcError>()
            || e.is::<Unlike>()
            || command && (e.is::<Gone>() || e.is::<Silent>() || e.is::<std::io::Error>())
            || e.downcast_ref::<Refused>().is_some_and(Refused::of_the_request)
    }

    /// Open it as a legacy server: `initialize`, then say it is open.
    async fn initialize(&self, until: Instant) -> Result<()> {
        let answer = self.request("initialize", opening(), left(until)).await?;
        self.opened(&answer).await
    }

    /// It answered `initialize` with `answer`.
    async fn opened(&self, answer: &Value) -> Result<()> {
        let Some(version) = era::legacy_version(&answer["protocolVersion"]) else {
            let theirs = answer["protocolVersion"].as_str().unwrap_or_default();
            return Err(Unlike(era::unspoken(theirs, self.lang)).into());
        };
        *self.said.lock().unwrap() = Some(Said::of(answer));
        let _ = self.version.set(version);
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await
    }

    /// Ask a command which it is. Answers are what counts, never their absence.
    async fn probe_command(&self, until: Instant) -> Result<Found> {
        let Ok(mut discover) = self.begin("server/discover", era::with_meta(json!({}))).await else {
            return Ok(Found::Spoiled);
        };
        // Whether `server/discover` is still unanswered.
        let mut waiting = true;
        tokio::select! {
            reply = &mut discover => {
                let Ok(reply) = reply else { return Ok(Found::Spoiled) };
                if let Some(said) = era::discovered(&reply, self.lang)? {
                    return Ok(Found::Modern { said, clean: true });
                }
                waiting = false;
            }
            () = tokio::time::sleep_until(until.min(Instant::now() + PROBE_WAIT)) => {}
        }
        let Ok(mut init) = self.begin("initialize", opening()).await else { return Ok(Found::Spoiled) };
        let started = Instant::now();
        let answer = loop {
            tokio::select! {
                biased;
                reply = &mut discover, if waiting => {
                    let Ok(reply) = reply else { return Ok(Found::Spoiled) };
                    if let Some(said) = era::discovered(&reply, self.lang)? {
                        return Ok(Found::Modern { said, clean: false });
                    }
                    waiting = false;
                }
                reply = &mut init => {
                    let Ok(reply) = reply else { return Ok(Found::Spoiled) };
                    break reply;
                }
                () = tokio::time::sleep_until(until) => {
                    return Err(Silent { waited: started.elapsed() + PROBE_WAIT, lang: self.lang }.into());
                }
            }
        };
        // It is up and answers: a modern server has its answer to the first question ready too.
        if waiting
            && let Ok(Ok(reply)) = tokio::time::timeout(PROBE_GRACE, &mut discover).await
            && let Some(said) = era::discovered(&reply, self.lang)?
        {
            return Ok(Found::Modern { said, clean: false });
        }
        match self.result(answer) {
            Ok(answer) => self.opened(&answer).await.map(|()| Found::Legacy),
            // It may take no opening after a request it did not know.
            Err(_) => Ok(Found::Spoiled),
        }
    }

    /// Ask a URL server which it is. When it gave no answer (too slow, an error of its own) and
    /// then opened as a legacy server, it is asked once more, now that it is up.
    async fn probe_web(&self, until: Instant) -> Result<Found> {
        let first = self.discover_web(PROBE_WEB_WAIT.min(left(until) / 2)).await;
        let answered = match first {
            Ok(Some(said)) => return Ok(Found::Modern { said, clean: true }),
            Ok(None) => true,
            Err(e) if e.is::<Silent>() || no_answer(&e) => false,
            Err(e) => return Err(e),
        };
        self.initialize(until).await?;
        if !answered && let Ok(Some(said)) = self.discover_web(PROBE_WAIT.min(left(until))).await {
            return Ok(Found::Modern { said, clean: false });
        }
        Ok(Found::Legacy)
    }

    /// `server/discover` to a URL server: what it said of itself if it is modern, none if its
    /// answer is a legacy server's.
    async fn discover_web(&self, wait: Duration) -> Result<Option<Said>> {
        let Link::Http { web, .. } = &self.link else { return Ok(None) };
        let method = "server/discover";
        let params = era::with_meta(json!({}));
        let headers = era::request_headers(method, &params, None);
        let msg = json!({ "jsonrpc": "2.0", "id": "discover", "method": method, "params": params });
        let asked = tokio::time::timeout(wait, web.ask(headers, &msg)).await;
        match asked.map_err(|_| Silent { waited: wait, lang: self.lang })? {
            Ok(reply) => era::discovered(&reply, self.lang),
            Err(e) if e.is::<Unlike>() => Ok(None),
            Err(e) => match e.downcast_ref::<Refused>() {
                Some(r) if r.of_the_request() => match &r.error {
                    Some(said) => Ok(era::refused_discovery(said, self.lang)?.then(Said::default)),
                    None => Ok(None),
                },
                _ => Err(e),
            },
        }
    }
}

/// Whether `e` is no answer from a URL server that is there: an error of its own (5xx), or the
/// connection dropped after the request was sent.
fn no_answer(e: &anyhow::Error) -> bool {
    match e.downcast_ref::<Refused>() {
        Some(r) => r.status >= 500,
        // An error it did answer with, or versions Janus does not speak, are an answer.
        None if e.is::<RpcError>() || e.is::<Unlike>() => false,
        None => !e.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_connect),
    }
}

/// What `initialize` asks with.
fn opening() -> Value {
    json!({
        "protocolVersion": VERSIONS[0],
        "capabilities": { "roots": { "listChanged": false } },
        "clientInfo": { "name": "janus", "version": janus_base::config::version() }
    })
}

fn left(until: Instant) -> Duration {
    until.saturating_duration_since(Instant::now())
}
