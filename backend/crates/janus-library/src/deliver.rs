//! How a member's resources reach its sessions: only through Janus's two routers. When a run
//! starts, the member's skills are copied into its bundle behind one skill, `janus-skill-router`, laid
//! out the way its agent reads skills. When a session opens, the bundle is handed over through the
//! session's own parameters, and the MCP servers stay behind the run's MCP router, `janus-mcp-router`.
//! Nothing here writes an agent's configuration.

use super::{Body, Resource, ResourceKind, place_skill};
use anyhow::Result;
use janus_agents::kinds::AgentKind;
use janus_base::lang::Lang;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn skills(items: &[Resource]) -> impl Iterator<Item = &Resource> {
    items.iter().filter(|i| i.body == Body::Skill)
}

/// The name of the skill that lists the member's skills, and of the MCP router, which connects to the
/// servers the person added (Janus's own tools are the server `janus`); neither can be given to an item.
pub const SKILL_ROUTER: &str = "janus-skill-router";
pub const MCP_ROUTER: &str = "janus-mcp-router";

/// Copy a member's skills into its bundle, under `janus-skill-router/.skills/`, hidden from the agent's
/// own scan; `janus-skill-router` is the catalog of them (`skill_router`). The session's prompt so gets
/// one description however many skills the library holds, in the run's language (`lang`). A member
/// with no skill gets no bundle. One it had is replaced whole, and stays as it was when the new one
/// cannot be made.
pub fn bundle(
    store: &Path,
    kind: AgentKind,
    items: &[Resource],
    uses: &HashMap<String, u64>,
    dir: &Path,
    lang: Lang,
) -> Result<()> {
    remake(store, kind, items, uses, dir, lang, false)
}

/// `bundle` for a member who goes on with the very `items` the bundle was made of, as another agent
/// reads them: what the library changed or deleted since comes from the bundle itself.
pub fn rebundle(
    store: &Path,
    kind: AgentKind,
    items: &[Resource],
    uses: &HashMap<String, u64>,
    dir: &Path,
    lang: Lang,
) -> Result<()> {
    remake(store, kind, items, uses, dir, lang, true)
}

fn remake(
    store: &Path,
    kind: AgentKind,
    items: &[Resource],
    uses: &HashMap<String, u64>,
    dir: &Path,
    lang: Lang,
    same_items: bool,
) -> Result<()> {
    let before = dir.with_extension("before");
    if before.is_dir() {
        // Janus stopped while one was made: the whole one is the one before.
        clear(dir)?;
        janus_base::sys::rename(&before, dir)?;
    }
    let routed: Vec<&Resource> = skills(items).collect();
    if routed.is_empty() {
        return clear(dir);
    }
    // Made where it stays: the catalog names each skill by its full path.
    let had = dir.is_dir();
    if had {
        janus_base::sys::rename(dir, &before)?;
    }
    let kept = same_items.then_some(&*before);
    if let Err(err) = fill((store, kept), kind, &routed, uses, dir, lang) {
        clear(dir)?;
        if had {
            janus_base::sys::rename(&before, dir)?;
        }
        return Err(err);
    }
    clear(&before)
}

/// Remove folder `dir`, if it is there.
fn clear(dir: &Path) -> Result<()> {
    match janus_base::sys::remove_dir_all(dir) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.into()),
        _ => Ok(()),
    }
}

/// Skill `name` in bundle `dir`, whichever kind of agent it was made for.
fn in_bundle(dir: &Path, name: &str) -> Option<PathBuf> {
    let at = |k: &AgentKind| dir.join(k.profile().skills_dir).join(SKILL_ROUTER).join(".skills").join(name);
    AgentKind::ALL.iter().map(at).find(|d| d.join("SKILL.md").is_file())
}

/// The `code.js` of skill `name` as it is in bundle `dir`: what a member goes on with once the library changed
/// or deleted the skill.
pub fn bundled_code(dir: &Path, name: &str) -> Option<String> {
    crate::skill::store::code(&in_bundle(dir, name)?)
}

/// Write the bundle of `routed` into `dir`: each from the store, or from bundle `kept` when the store
/// no longer has it.
fn fill(
    (store, kept): (&Path, Option<&Path>),
    kind: AgentKind,
    routed: &[&Resource],
    uses: &HashMap<String, u64>,
    dir: &Path,
    lang: Lang,
) -> Result<()> {
    let router = dir.join(kind.profile().skills_dir).join(SKILL_ROUTER);
    for item in routed {
        let to = router.join(".skills").join(&item.name);
        let swept = !store.join(&item.revision).is_dir();
        match kept.filter(|_| swept).and_then(|k| in_bundle(k, &item.name)) {
            Some(from) => crate::skill::store::copy(&from, &to)?,
            None => place_skill(store, item, &to)?,
        }
    }
    crate::skill::router::write(&router, routed, uses, lang)?;
    if kind.profile().bundle_is_plugin {
        let manifest = dir.join(".claude-plugin").join("plugin.json");
        std::fs::create_dir_all(manifest.parent().unwrap())?;
        let plugin =
            json!({ "name": "janus", "description": lang.pick("Janus 资源库的 Skill", "Janus library skills") });
        std::fs::write(manifest, serde_json::to_vec_pretty(&plugin)?)?;
    }
    Ok(())
}

/// How one resource reached a session, or why it did not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "via", content = "why", rename_all = "camelCase")]
pub enum Via {
    /// Listed by `janus-skill-router` in the bundle, read when a task needs it.
    SkillRouter,
    /// Served through the run's MCP router (`janus-mcp-router`).
    McpRouter,
    Skipped(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub item: String,
    pub name: String,
    pub kind: ResourceKind,
    pub revision: String,
    #[serde(flatten)]
    pub via: Via,
}

impl Delivery {
    /// `item` did not reach the session, because of `why`.
    pub fn skipped(item: &Resource, why: &str) -> Delivery {
        Delivery {
            item: item.id.clone(),
            name: item.name.clone(),
            kind: item.kind(),
            revision: item.revision.clone(),
            via: Via::Skipped(why.into()),
        }
    }
}

/// What a session opens with for a member's resources.
pub struct Launch {
    /// Entries for `session/new` / `session/load` `mcpServers`: the router's, or none.
    pub mcp_servers: Vec<Value>,
    /// The `_meta` that points the agent at the bundle: Claude Code loads it as a local plugin
    /// (`_meta.claudeCode.options.plugins`), Codex as an additional root (`_meta.additionalRoots`).
    pub meta: Value,
    pub delivered: Vec<Delivery>,
}

/// The resources of a session of `kind`; `http` says whether it reaches HTTP MCP servers
/// (`Profile::takes_http_mcp`). `router` is the run's MCP router entry for this session: every MCP
/// server of the member goes through it, so the session gets that one entry whatever the library
/// holds. An agent that takes no HTTP MCP gets no router and so no server.
// @project-doc docs/domains/20261116-resource_library.md#delivery
pub fn launch(kind: AgentKind, items: &[Resource], http: bool, bundle: &Path, router: Value) -> Launch {
    let mut out = Launch { mcp_servers: vec![], meta: json!({}), delivered: vec![] };
    if skills(items).next().is_some() {
        out.meta = kind.driver().bundle_meta(bundle);
    }
    let mut router_used = false;
    for item in items {
        let via = match &item.body {
            Body::Skill => Via::SkillRouter,
            Body::Mcp { .. } if http => {
                router_used = true;
                Via::McpRouter
            }
            Body::Mcp { .. } => Via::Skipped("Agent 没有声明 HTTP MCP 能力，拿不到 MCP 路由".into()),
        };
        out.delivered.push(Delivery {
            item: item.id.clone(),
            name: item.name.clone(),
            kind: item.kind(),
            revision: item.revision.clone(),
            via,
        });
    }
    if router_used {
        out.mcp_servers.push(router);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{McpServer, Origin};
    use janus_base::paths::Written;

    fn item(id: &str, name: &str, body: Body) -> Resource {
        Resource {
            id: id.into(),
            name: name.into(),
            description: "d".into(),
            origin: Origin::Created,
            revision: format!("rev-{id}"),
            updated_at: 0,
            body,
        }
    }

    fn items() -> Vec<Resource> {
        let stdio = McpServer::Stdio { command: "node".into(), args: vec![], env_keys: vec!["TOKEN".into()] };
        let http = McpServer::Http { url: "https://e.example/mcp".into(), header_keys: vec!["Authorization".into()] };
        let sse = McpServer::Sse { url: "https://e.example/sse".into(), header_keys: vec![] };
        vec![
            item("i1", "pdf", Body::Skill),
            item("i2", "github", Body::Mcp { server: stdio }),
            item("i3", "infra", Body::Mcp { server: http }),
            item("i4", "events", Body::Mcp { server: sse }),
        ]
    }

    fn router() -> Value {
        json!({ "type": "http", "name": MCP_ROUTER, "url": "http://h/mcp/run/r/t/T1/tools", "headers": [] })
    }

    /// Every MCP server, whatever its transport, goes through the router:
    /// the session gets the router's one entry and no server of its own, so its tool list does not
    /// grow with the library. Values never reach the session or the record.
    #[test]
    fn every_server_goes_through_the_router() {
        for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Pi] {
            let l = launch(kind, &items(), true, Path::new("/b"), router());
            assert_eq!(l.mcp_servers, vec![router()], "{kind:?}");
            assert!(l.delivered[1..].iter().all(|d| d.via == Via::McpRouter), "{:?}", l.delivered);
        }
        let skills_only = launch(AgentKind::Claude, &items()[..1], true, Path::new("/b"), router());
        assert!(skills_only.mcp_servers.is_empty(), "no server, no router");
        let no_http = launch(AgentKind::Claude, &items(), false, Path::new("/b"), router());
        assert!(no_http.mcp_servers.is_empty());
        assert!(matches!(no_http.delivered[2].via, Via::Skipped(_)));
    }

    /// The bundle reaches Claude Code as a local plugin, Codex as an additional root and Pi as a
    /// skill folder its launcher passes with `--skill`.
    #[test]
    fn the_bundle_follows_the_runtime() {
        use janus_base::testkit::system::whole;
        let (long, short) = (whole("/runs/r1/members/lead/bundle"), whole("/j/b"));
        let claude = launch(AgentKind::Claude, &items(), true, Path::new(&long), router());
        assert_eq!(
            claude.meta,
            json!({ "claudeCode": { "options": { "plugins": [{ "type": "local", "path": long }] } } })
        );
        assert_eq!(claude.delivered[0].via, Via::SkillRouter);
        let codex = launch(AgentKind::Codex, &items(), true, Path::new(&short), router());
        assert_eq!(codex.meta, json!({ "additionalRoots": [short] }));
        let pi = launch(AgentKind::Pi, &items(), true, Path::new(&short), router());
        assert_eq!(pi.meta, json!({ "pi": { "skills": [whole("/j/b/skills")] } }));
        let none = launch(AgentKind::Codex, &items()[1..], true, Path::new(&short), router());
        assert_eq!(none.meta, json!({}), "no skill, no bundle");
    }

    /// Every skill, one or many, sits under `janus-skill-router`' hidden
    /// `.skills`, so the agent loads only `janus-skill-router`, the catalog of them. The
    /// copy is the member's own: what an agent does to it stays in the bundle.
    #[test]
    fn skills_go_through_the_skill_router() {
        let root = janus_base::testkit::scratch::dir("skill-router");
        let (store, src) = (root.join("store"), root.join("src"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("SKILL.md"), "---\nname: original\ndescription: d\n---\nBody").unwrap();
        let rev = crate::skill::store::put(&store, &src).unwrap();
        let skill = |name: &str| {
            let mut i = item(name, name, Body::Skill);
            i.revision = rev.clone();
            i
        };
        let list = vec![skill("pdf"), skill("docx")];
        let claude = root.join("claude");
        bundle(&store, AgentKind::Claude, &list, &HashMap::new(), &claude, Lang::Zh).unwrap();
        assert!(claude.join(".claude-plugin/plugin.json").is_file());
        let router = std::fs::read_to_string(claude.join("skills/janus-skill-router/SKILL.md")).unwrap();
        assert!(router.starts_with("---\nname: janus-skill-router\n"), "{router}");
        assert!(router.contains("- pdf：d") && router.contains("- docx：d"), "{router}");
        let md = std::fs::read_to_string(claude.join("skills/janus-skill-router/.skills/pdf/SKILL.md")).unwrap();
        assert!(md.starts_with("---\nname: pdf\n"), "the library's name: {md}");
        assert!(!claude.join("skills/pdf").exists() && !claude.join("skills/docx").exists());
        let pi = root.join("pi");
        bundle(&store, AgentKind::Pi, &list[..1], &HashMap::new(), &pi, Lang::Zh).unwrap();
        assert!(
            pi.join("skills/janus-skill-router/.skills/pdf/SKILL.md").is_file() && !pi.join(".claude-plugin").exists()
        );
        let codex = root.join("codex");
        bundle(&store, AgentKind::Codex, &list[..1], &HashMap::new(), &codex, Lang::Zh).unwrap();
        let copy = codex.join(".agents/skills/janus-skill-router/.skills/pdf/SKILL.md");
        assert!(copy.is_file());
        std::fs::write(&copy, "changed").unwrap();
        assert!(std::fs::read_to_string(store.join(&rev).join("SKILL.md")).unwrap().contains("original"));
        // Made again, it holds what is given now; one that cannot be made leaves the one before.
        let again = |list: &[Resource]| bundle(&store, AgentKind::Claude, list, &HashMap::new(), &claude, Lang::Zh);
        let kept = |name: &str| claude.join("skills/janus-skill-router/.skills").join(name).join("SKILL.md").is_file();
        again(&list[1..]).unwrap();
        assert!(!kept("pdf") && kept("docx"));
        let catalog = std::fs::read_to_string(claude.join("skills/janus-skill-router/SKILL.md")).unwrap();
        let named = claude.join("skills/janus-skill-router/.skills");
        assert!(catalog.contains(&*named.written()), "where the skills are now: {catalog}");
        let mut lost = skill("lost");
        lost.revision = "gone".into();
        assert!(again(&[skill("pdf"), lost]).unwrap_err().to_string().contains("资源库中缺少 Skill 内容"));
        assert!(!kept("pdf") && kept("docx") && !claude.with_extension("before").exists());
        // Janus stopped while it was made again: the whole one is the one before.
        std::fs::rename(&claude, claude.with_extension("before")).unwrap();
        std::fs::create_dir_all(claude.join("skills")).unwrap();
        // The library has another `docx` now: only who goes on with what the bundle has takes it along.
        std::fs::remove_dir_all(&store).unwrap();
        assert!(again(&list[1..]).is_err());
        assert!(kept("docx") && !claude.with_extension("before").exists());
        for (kind, dir) in [(AgentKind::Codex, ".agents/skills"), (AgentKind::Claude, "skills")] {
            rebundle(&store, kind, &list[1..], &HashMap::new(), &claude, Lang::Zh).unwrap();
            let md =
                std::fs::read_to_string(claude.join(dir).join("janus-skill-router/.skills/docx/SKILL.md")).unwrap();
            assert!(md.starts_with("---\nname: docx\n") && md.contains("Body"), "{md}");
        }
        assert!(!claude.join(".agents").exists() && claude.join(".claude-plugin/plugin.json").is_file());
        again(&[]).unwrap();
        assert!(!claude.exists());
        let empty = root.join("empty");
        bundle(&store, AgentKind::Codex, &items()[1..], &HashMap::new(), &empty, Lang::Zh).unwrap();
        assert!(!empty.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
