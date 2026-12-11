//! What the library knows of an MCP server without a run: what it said of itself and the tools
//! it listed (its card), kept on disk for its revision, and preparing it ahead of its runs
//! (`App::warm_mcp`), which writes the first card. The router of each run reads and renews the
//! same cards (`engine::session::router`).
// @project-doc docs/domains/20261116-resource_library.md#mcp_router

use super::client::{Backend, Said};
use crate::app::{App, Change};
use crate::library::{McpServer, Resource};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How long a server may take to start (a first `npx -y` downloads its package) and to answer
/// `initialize` or `tools/list`.
pub(crate) const START_WAIT: Duration = Duration::from_secs(120);
/// How long preparing a server ahead of its runs may take: a first `npx -y` or `uvx` download of a
/// large package, once.
const WARM_WAIT: Duration = Duration::from_secs(10 * 60);

/// What the router knows of one server without starting it: what it said of itself and the tools
/// it listed, kept on disk for the server's revision.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Card {
    #[serde(flatten)]
    pub said: Said,
    pub tools: Vec<Value>,
}

/// Whether the router can call the tool: one that only runs as a task (`execution.taskSupport`
/// `required`, MCP 2025-11-25) needs task-augmented calls, which the router does not make.
pub(crate) fn callable(tool: &Value) -> bool {
    tool["execution"]["taskSupport"] != "required"
}

impl App {
    /// Prepare a server ahead of its runs: start a command once in its own sandbox (or connect to a
    /// URL), ask its tools, let it go. A command's package download lands in the sandbox, which
    /// runs reuse, so a run's start stays within the time agents give an MCP server; what it said
    /// of itself and the tools it gave are what the router describes and finds without starting
    /// it; and a server that can't start (a wrong command or address, a missing or wrong value)
    /// shows in the library now rather than in a run. Takes as long as it needs, in the background;
    /// the library shows how it went (`warm`).
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router
    pub fn warm_mcp(self: &Arc<Self>, id: &str) {
        let Ok(item) = self.item(id) else { return };
        let crate::library::Body::Mcp { server } = item.body.clone() else { return };
        let revision = item.revision.clone();
        self.library
            .warm
            .lock()
            .unwrap()
            .insert(item.id.clone(), crate::library::Warm::Preparing { revision: revision.clone() });
        let app = self.clone();
        tokio::spawn(async move {
            let sandbox = app.cfg.layout.server_sandbox(&item.id);
            let cwd = sandbox.tmp.join("warm");
            if let Err(e) = app.link_host(&sandbox) {
                crate::base::config::log(format!("没能读出共享的本机环境：{e:#}"));
            }
            let log = app.cfg.layout.library_log(&item.id);
            let got: Result<usize> = async {
                // Only a command runs here; a URL server needs no folder on this machine.
                if matches!(server, McpServer::Stdio { .. }) {
                    std::fs::create_dir_all(&cwd)?;
                }
                let b = Backend::start(
                    &server,
                    &app.mcp_values(&item.id),
                    &sandbox,
                    &cwd,
                    || crate::base::util::open_log(&log),
                    WARM_WAIT,
                )
                .await?;
                let tools = b.tools(START_WAIT).await;
                b.stop();
                let card = Card { said: b.said.lock().unwrap().clone(), tools: tools? };
                app.remember_card(&item, &card);
                Ok(card.tools.iter().filter(|t| callable(t)).count())
            }
            .await;
            let done = match got {
                Ok(tools) => crate::library::Warm::Ready { revision: revision.clone(), tools },
                Err(err) => crate::library::Warm::Failed { revision: revision.clone(), error: format!("{err:#}") },
            };
            // A later save prepares the newer revision; this result only stands for its own.
            let mut warm = app.library.warm.lock().unwrap();
            if warm.get(&item.id).is_some_and(|w| w.revision() == revision) {
                warm.insert(item.id.clone(), done);
                let _ = app.changes.send(Change::Library);
            }
        });
    }

    /// The card a server last gave, kept for its revision: what describing and listing show without
    /// starting it.
    fn card_path(&self, item: &Resource) -> PathBuf {
        self.cfg.layout.mcp_tools(&item.id).join(format!("{}.json", item.revision))
    }

    pub(crate) fn card(&self, item: &Resource) -> Option<Card> {
        serde_json::from_slice(&std::fs::read(self.card_path(item)).ok()?).ok()
    }

    /// The tools `item` listed the last time it ran (its card), those the router can call: what
    /// the library and a session's resources show without starting it. None before it first ran.
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router
    pub(crate) fn mcp_tools_listed(&self, item: &Resource) -> Vec<crate::library::McpTool> {
        let tools = self.card(item).map(|c| c.tools).unwrap_or_default();
        tools
            .iter()
            .filter(|t| callable(t))
            .map(|t| crate::library::McpTool {
                name: t["name"].as_str().unwrap_or_default().to_string(),
                description: t["description"].as_str().unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// A process's own card, written down for describing and listing without starting it next
    /// time. Only the current revision's card is kept: an older one is never read again.
    pub(crate) fn remember_card(&self, item: &Resource, card: &Card) {
        let path = self.card_path(item);
        let dir = self.cfg.layout.mcp_tools(&item.id);
        // Written whole: a run reading it meanwhile never sees half a card.
        if let Err(err) = crate::base::util::write_whole(&path, &serde_json::to_vec(card).unwrap_or_default()) {
            crate::base::config::log(format!("记不下 {} 的工具列表：{err:#}", item.name));
        }
        for old in std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path() != path && !e.file_name().to_string_lossy().starts_with('.'))
        {
            let _ = std::fs::remove_file(old.path());
        }
    }
}
