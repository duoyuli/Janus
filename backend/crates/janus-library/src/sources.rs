//! Git sources: a GitHub repository, or one of its folders, whose skills can be imported into the
//! library (MCP servers cannot: `offers::Offer`). Adding a link clones it (shallow) into
//! `data/library/sources/<id>/repo` in Janus home and lists what it offers; nothing is imported until the
//! person picks. An update fetches again and gives each imported item the content the repository
//! has now.

use super::offers::{self, Offer};
use crate::Library;
use crate::skill::store;
use crate::{Origin, Resource, ResourceKind, imported_offer, skill};
use anyhow::{Context, Result, anyhow, bail};
use janus_base::paths::Written;
use janus_base::util::now_ms;
use janus_store::ConfigKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const CLONE_TIMEOUT: Duration = Duration::from_secs(180);
/// How often the server asks each source's remote whether it moved on.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

// @project-doc docs/domains/20261116-resource_library.md#sources
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    /// The link, as GitHub shows the folder.
    pub url: String,
    pub clone_url: String,
    /// `owner/name`.
    pub repo: String,
    /// Branch or tag; empty for the default branch.
    #[serde(default)]
    pub git_ref: String,
    /// The folder looked in, relative to the repository; empty for all of it.
    #[serde(default)]
    pub path: String,
    /// The commit every item imported from here was brought to: the checkout's, once an update
    /// went all the way through.
    pub commit: String,
    pub fetched_at: i64,
    /// The commit the last check found the remote at, or the last update fetched; another one than
    /// `commit` is an update.
    #[serde(default)]
    pub latest: String,
    /// Why the last check could not ask the remote; empty when it could.
    #[serde(default)]
    pub check_error: String,
    #[serde(default)]
    pub checked_at: i64,
    /// Why the last update failed; empty once one goes through, or a check finds none waiting. A check
    /// that finds one leaves it alone.
    #[serde(default)]
    pub update_error: String,
    pub offers: Vec<Offer>,
    /// Manifest entries that could not be read.
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl Source {
    /// Whether there is an update: a newer commit was found, or its update did not go through.
    pub(super) fn has_news(&self) -> bool {
        !self.latest.is_empty() && self.latest != self.commit
    }
}

/// The library's settings: whether a source with news is updated on its own; off until the person
/// turns it on: what others changed would reach the agents unseen.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LibrarySettings {
    auto_update: bool,
}

impl janus_store::AppSetting for LibrarySettings {
    const KIND: ConfigKind = ConfigKind::LibrarySettings;
}

/// A folder of a GitHub repository, as a link names it.
#[derive(Debug, PartialEq)]
pub struct RepoAt {
    pub repo: String,
    pub git_ref: String,
    pub path: String,
}

impl RepoAt {
    /// Whether `s` is a source of this very folder: GitHub reads owner and name in any case.
    fn names(&self, s: &Source) -> bool {
        s.repo.eq_ignore_ascii_case(&self.repo) && s.git_ref == self.git_ref && s.path == self.path
    }

    pub fn url(&self) -> String {
        let mut u = format!("https://github.com/{}", self.repo);
        if !self.git_ref.is_empty() || !self.path.is_empty() {
            let r = if self.git_ref.is_empty() { "HEAD" } else { &self.git_ref };
            u.push_str(&format!("/tree/{r}"));
            if !self.path.is_empty() {
                u.push_str(&format!("/{}", self.path));
            }
        }
        u
    }
}

/// Read a GitHub link: `github.com/o/r`, `https://github.com/o/r.git`, `git@github.com:o/r.git`,
/// `.../tree/<ref>/<folder>`, `.../blob/<ref>/<folder>/SKILL.md`, or plain `o/r`. A ref with `/`
/// in it can't be told from the folder, so the first segment after `tree/` is taken as the ref.
pub fn parse_github(link: &str) -> Result<RepoAt> {
    let mut q = link.trim().trim_start_matches("git+");
    if let Some(i) = q.find(['#', '?']) {
        q = &q[..i];
    }
    for p in ["https://", "http://", "ssh://git@", "git@"] {
        q = q.strip_prefix(p).unwrap_or(q);
    }
    q = q.strip_prefix("www.").unwrap_or(q);
    let rest = if let Some(r) = q.strip_prefix("github.com:").or_else(|| q.strip_prefix("github.com/")) {
        r
    } else if q.contains('.') && q.split('/').next().is_some_and(|h| h.contains('.')) {
        bail!("只支持 GitHub 仓库链接，例如 https://github.com/owner/repo");
    } else {
        q
    };
    let parts: Vec<&str> = rest.trim_matches('/').split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        bail!("链接里没有仓库：需要 github.com/owner/repo");
    }
    let name = parts[1].trim_end_matches(".git");
    let ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with(['.', '-'])
            && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !ok(parts[0]) || !ok(name) {
        bail!("不是有效的 GitHub 仓库：{}/{}", parts[0], name);
    }
    let mut at = RepoAt { repo: format!("{}/{name}", parts[0]), git_ref: String::new(), path: String::new() };
    if parts.len() >= 4 && matches!(parts[2], "tree" | "blob") {
        at.git_ref = if parts[3] == "HEAD" { String::new() } else { parts[3].to_string() };
        let mut sub = &parts[4..];
        if parts[2] == "blob" && !sub.is_empty() {
            sub = &sub[..sub.len() - 1];
        }
        at.path = sub.join("/");
    }
    if at.path.split('/').any(|s| s == "..") || at.git_ref.starts_with('-') {
        bail!("链接中的路径无效");
    }
    Ok(at)
}

/// The commit a remote's ref points at, from `git ls-remote` output: the default branch for an
/// empty ref, else the branch of that name, else the tag (peeled when annotated).
pub fn remote_head(out: &str, git_ref: &str) -> Option<String> {
    let lines: Vec<(&str, &str)> = out.lines().filter_map(|l| l.split_once('\t')).collect();
    let find = |name: &str| lines.iter().find(|(_, n)| *n == name).map(|(sha, _)| sha.to_string());
    if git_ref.is_empty() {
        return find("HEAD");
    }
    find(&format!("refs/heads/{git_ref}"))
        .or_else(|| find(&format!("refs/tags/{git_ref}^{{}}")))
        .or_else(|| find(&format!("refs/tags/{git_ref}")))
}

/// Shallow-clone into `<dir>/repo` and return the commit. The previous checkout stays until the
/// clone has succeeded.
async fn fetch(dir: &Path, clone_url: &str, git_ref: &str) -> Result<String> {
    std::fs::create_dir_all(dir)?;
    let fresh = dir.join(format!(".repo-{}", now_ms()));
    let fresh_s = fresh.written();
    let mut args = vec!["clone", "--depth", "1", "--quiet", "--no-tags"];
    if !git_ref.is_empty() {
        args.extend(["--branch", git_ref]);
    }
    args.extend(janus_base::git::AS_STORED.iter().flat_map(|s| ["-c", s]));
    args.extend(["--", clone_url, fresh_s.as_str()]);
    if let Err(e) = janus_base::git::fetch(dir, &args, CLONE_TIMEOUT).await.context("拉取仓库失败") {
        let _ = janus_base::sys::remove_dir_all(&fresh);
        return Err(e);
    }
    let commit = janus_base::git::fetch(&fresh, &["rev-parse", "HEAD"], CLONE_TIMEOUT).await.unwrap_or_default();
    let repo = dir.join("repo");
    let _ = janus_base::sys::remove_dir_all(&repo);
    janus_base::sys::rename(&fresh, &repo)?;
    Ok(commit)
}

impl Library {
    fn source_dir(&self, id: &str) -> Result<PathBuf> {
        janus_base::util::check_id(id)?;
        Ok(self.k.cfg.layout.source(id))
    }

    pub(super) fn sources(&self) -> Result<Vec<Source>> {
        self.k
            .db
            .list_config(ConfigKind::LibrarySource)?
            .into_iter()
            .map(|v| serde_json::from_value(v).context("来源记录无法读取"))
            .collect()
    }

    fn source(&self, id: &str) -> Result<Source> {
        let v = self.k.db.get_config(ConfigKind::LibrarySource, id)?.ok_or_else(|| anyhow!("来源 {id} 不存在"))?;
        serde_json::from_value(v).context("来源记录无法读取")
    }

    pub(super) fn put_source(&self, s: &Source) -> Result<()> {
        self.k.db.put_config(ConfigKind::LibrarySource, &s.id, &serde_json::to_value(s)?, now_ms())
    }

    /// A source as the app shows it: whether the remote moved on, and which offers are imported.
    pub(super) fn source_json(&self, s: &Source) -> Result<Value> {
        let mut v = serde_json::to_value(s)?;
        v["updateAvailable"] = json!(s.has_news());
        let imported: Vec<Value> = self
            .items()?
            .into_iter()
            .filter_map(|i| match &i.origin {
                Origin::Git { source, path } if source == &s.id => Some(imported_offer(path, &i)),
                _ => None,
            })
            .collect();
        v["imported"] = json!(imported);
        Ok(v)
    }

    /// Add a GitHub link: fetch it and list what it offers.
    pub async fn add_source(&self, link: &str) -> Result<Value> {
        let at = parse_github(link)?;
        let clone_url = format!("https://github.com/{}.git", at.repo);
        self.add_source_at(at, &clone_url).await
    }

    /// The source of all of `repo` on its default branch, added (fetched) when the library has
    /// none yet: where a recommended skill is imported from.
    pub async fn repo_source(&self, repo: &str) -> Result<Source> {
        let at = RepoAt { repo: repo.to_string(), git_ref: String::new(), path: String::new() };
        if let Some(s) = self.sources()?.into_iter().find(|s| at.names(s)) {
            return Ok(s);
        }
        let clone_url = format!("https://github.com/{repo}.git");
        self.fetch_source(at, &clone_url).await
    }

    /// Add a source cloned from `clone_url` (tests clone a local repository).
    pub(crate) async fn add_source_at(&self, at: RepoAt, clone_url: &str) -> Result<Value> {
        self.source_json(&self.fetch_source(at, clone_url).await?)
    }

    /// Fetch a new source and store it; the same folder twice is refused.
    async fn fetch_source(&self, at: RepoAt, clone_url: &str) -> Result<Source> {
        let _guard = self.state.lock.lock().await;
        if self.sources()?.iter().any(|s| at.names(s)) {
            bail!("已经添加过这个来源");
        }
        let id = janus_base::util::new_id("s");
        let dir = self.source_dir(&id)?;
        let added = async {
            let commit = fetch(&dir, clone_url, &at.git_ref).await?;
            let repo = dir.join("repo");
            let (offers, warnings) = offers::discover(&repo, &repo.join(&at.path));
            if offers.is_empty() {
                if !warnings.is_empty() {
                    bail!("{}：{}", at.url(), warnings.join("；"));
                }
                bail!("{} 中没有找到 Skill（SKILL.md）", at.url());
            }
            let now = now_ms();
            let s = Source {
                id: id.clone(),
                url: at.url(),
                clone_url: clone_url.to_string(),
                repo: at.repo.clone(),
                git_ref: at.git_ref.clone(),
                path: at.path.clone(),
                latest: commit.clone(),
                commit,
                fetched_at: now,
                check_error: String::new(),
                checked_at: now,
                update_error: String::new(),
                offers,
                warnings,
            };
            self.put_source(&s)?;
            Ok(s)
        }
        .await;
        if added.is_err() {
            let _ = janus_base::sys::remove_dir_all(&dir);
        }
        added
    }

    /// Import offers of a source, by path. One imported already is answered as it is, so asking again
    /// (a second press while the first is under way) adds none. Taken names get a suffix.
    pub async fn import_from_source(&self, id: &str, paths: &[String]) -> Result<Vec<Resource>> {
        let _guard = self.state.lock.lock().await;
        let s = self.source(id)?;
        let repo = self.source_dir(id)?.join("repo");
        let mut added = vec![];
        for path in paths {
            let offer = s.offers.iter().find(|o| &o.path == path).ok_or_else(|| anyhow!("来源中没有 {path}"))?;
            let origin = Origin::Git { source: id.to_string(), path: path.clone() };
            // An offer listed before Git sources stopped carrying MCP servers is not imported.
            if offer.kind != ResourceKind::Skill {
                bail!("{path} 不是 Skill；MCP 服务器请在资源库里填写或粘贴配置添加");
            }
            let there = self.items()?.into_iter().find(|i| i.origin == origin);
            added.push(there.map_or_else(|| self.import_skill_at(&repo.join(path), origin), Ok)?);
        }
        Ok(added)
    }

    /// Fetch a source again and give each skill imported from it the content the repository has
    /// now. An item the repository no longer offers is kept as it is and reported. The source is at
    /// the new commit only once every item is: cut off or failed halfway, the update still waits,
    /// and doing it again brings the rest there too. A skill that fails holds back no other. Why one
    /// failed is kept as the source's update error, so the app shows it beside the source.
    pub async fn update_source(&self, id: &str) -> Result<Value> {
        let done = self.fetch_again(id).await;
        if let Err(e) = &done {
            let _guard = self.state.lock.lock().await;
            if let Ok(mut s) = self.source(id) {
                s.update_error = format!("{e:#}");
                janus_base::config::logged(self.put_source(&s), "storing a source's update error");
            }
        }
        done
    }

    async fn fetch_again(&self, id: &str) -> Result<Value> {
        let _guard = self.state.lock.lock().await;
        let mut s = self.source(id)?;
        let dir = self.source_dir(id)?;
        let commit = fetch(&dir, &s.clone_url, &s.git_ref).await?;
        let repo = dir.join("repo");
        (s.offers, s.warnings) = offers::discover(&repo, &repo.join(&s.path));
        (s.latest, s.checked_at, s.check_error) = (commit.clone(), now_ms(), String::new());
        self.put_source(&s)?;
        let (mut updated, mut missing, mut failed) = (vec![], vec![], vec![]);
        for mut item in self.items()? {
            let Origin::Git { source, path } = item.origin.clone() else { continue };
            if source != id {
                continue;
            }
            if !s.offers.iter().any(|o| o.path == path && o.kind == item.kind()) {
                missing.push(item.name.clone());
                continue;
            }
            let dir = repo.join(&path);
            let read = skill::read_meta(&dir).and_then(|meta| Ok((meta, store::put(&self.store_dir(), &dir)?)));
            let (meta, revision) = match read {
                Ok(read) => read,
                Err(e) => {
                    failed.push(format!("{}：{e:#}", item.name));
                    continue;
                }
            };
            item.description = skill::short(&meta.description);
            if revision != item.revision {
                item.revision = revision;
                item.updated_at = now_ms();
                updated.push(item.name.clone());
            }
            self.put_item(&item)?;
        }
        if !failed.is_empty() {
            bail!("{} 个 Skill 没能更新：{}", failed.len(), failed.join("；"));
        }
        (s.commit, s.fetched_at, s.update_error) = (commit, now_ms(), String::new());
        self.put_source(&s)?;
        self.sweep_store()?;
        Ok(json!({ "source": self.source_json(&s)?, "updated": updated, "missing": missing }))
    }

    /// Whether a source the check finds news in is updated on its own; off until the person turns
    /// it on.
    pub fn auto_update_sources(&self) -> bool {
        self.k.db.app_setting_or_default::<LibrarySettings>().auto_update
    }

    /// Turn auto-update on or off. Turned on, the sources already waiting are updated now, in the
    /// background: the app hears of it on the global stream.
    pub fn save_library_settings(self: &Arc<Self>, body: &Value) -> Result<Value> {
        let auto_update = body["autoUpdate"].as_bool().ok_or_else(|| anyhow!("autoUpdate 只能是 true 或 false"))?;
        self.k.db.put_app_setting(&LibrarySettings { auto_update }, now_ms())?;
        if auto_update {
            let app = self.clone();
            tokio::spawn(async move { app.update_waiting_sources().await });
        }
        Ok(json!({ "autoUpdate": auto_update }))
    }

    /// Update every source whose remote moved on, one after another; the names of the items that
    /// changed. One that fails still waits, and the person can try by hand.
    pub(super) async fn update_waiting_sources(&self) -> Vec<String> {
        let waiting: Vec<Source> = self.sources().unwrap_or_default().into_iter().filter(Source::has_news).collect();
        let mut updated = vec![];
        for s in waiting {
            match self.update_source(&s.id).await {
                Ok(done) => {
                    updated.extend(serde_json::from_value::<Vec<String>>(done["updated"].clone()).unwrap_or_default())
                }
                Err(e) => {
                    janus_base::config::log(format!("来源 {} 没能自动更新：{e:#}", s.url));
                }
            }
        }
        let _ = self.k.changes.send(janus_kernel::Change::Library);
        updated
    }

    /// Ask each source's remote for its commit without fetching. The answers are recorded under
    /// the library lock, on top of whatever an update wrote meanwhile, and only for the sources
    /// still there; a failed check clears the last known update so the app shows the error
    /// instead. Asking touches no source's folder, so a source deleted meanwhile leaves none
    /// behind. With auto-update on, the sources that moved on are then updated (`autoUpdated`
    /// names the items that changed).
    pub async fn check_sources(&self) -> Result<Value> {
        let mut answers = vec![];
        for s in self.sources()? {
            let target = if s.git_ref.is_empty() { "HEAD".to_string() } else { s.git_ref.clone() };
            let home = self.k.cfg.layout.home();
            let out = janus_base::git::fetch(home, &["ls-remote", "--", &s.clone_url, &target], CLONE_TIMEOUT).await;
            answers.push((s.id, target, out.map(|o| remote_head(&o, &s.git_ref))));
        }
        let _guard = self.state.lock.lock().await;
        for (id, target, answer) in answers {
            let Ok(mut s) = self.source(&id) else { continue };
            s.checked_at = now_ms();
            (s.latest, s.check_error) = match answer {
                Ok(Some(sha)) => (sha, String::new()),
                Ok(None) => (String::new(), format!("远端没有 {target}")),
                Err(e) => (String::new(), format!("{e:#}")),
            };
            if !s.latest.is_empty() && !s.has_news() {
                s.update_error.clear();
            }
            self.put_source(&s)?;
        }
        drop(_guard);
        // The periodic check runs with nobody asking: the app hears of it and shows any update.
        let _ = self.k.changes.send(janus_kernel::Change::Library);
        let auto_updated = if self.auto_update_sources() { self.update_waiting_sources().await } else { vec![] };
        let sources: Vec<Value> = self.sources()?.iter().map(|s| self.source_json(s)).collect::<Result<_>>()?;
        Ok(json!({ "sources": sources, "autoUpdated": auto_updated }))
    }

    /// Delete a source no item still comes from.
    pub async fn delete_source(&self, id: &str) -> Result<()> {
        let _guard = self.state.lock.lock().await;
        let s = self.source(id)?;
        let from = self
            .items()?
            .into_iter()
            .filter(|i| matches!(&i.origin, Origin::Git { source, .. } if source == id))
            .count();
        if from > 0 {
            bail!("资源库中还有 {from} 项资源来自 {}，请先删除它们", s.url);
        }
        self.k.db.delete_config(ConfigKind::LibrarySource, id)?;
        let _ = janus_base::sys::remove_dir_all(self.source_dir(id)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_links_in_every_usual_shape() {
        let at = |repo: &str, r: &str, p: &str| RepoAt { repo: repo.into(), git_ref: r.into(), path: p.into() };
        assert_eq!(parse_github("https://github.com/o/r").unwrap(), at("o/r", "", ""));
        assert_eq!(parse_github("git@github.com:o/r.git").unwrap(), at("o/r", "", ""));
        assert_eq!(parse_github("o/r").unwrap(), at("o/r", "", ""));
        assert_eq!(parse_github("github.com/o/r/tree/main/skills/pdf").unwrap(), at("o/r", "main", "skills/pdf"));
        assert_eq!(parse_github("https://github.com/o/r/blob/v1/a/SKILL.md").unwrap(), at("o/r", "v1", "a"));
        assert!(parse_github("https://gitlab.com/o/r").is_err());
        assert!(parse_github("github.com/o/r/tree/main/../x").is_err());
        assert_eq!(at("o/r", "", "a").url(), "https://github.com/o/r/tree/HEAD/a");
    }

    #[test]
    fn the_remote_head_follows_the_ref() {
        let out = "aaa\tHEAD\nbbb\trefs/heads/main\nccc\trefs/tags/v1\nddd\trefs/tags/v1^{}";
        assert_eq!(remote_head(out, "").as_deref(), Some("aaa"));
        assert_eq!(remote_head(out, "main").as_deref(), Some("bbb"));
        assert_eq!(remote_head(out, "v1").as_deref(), Some("ddd"), "an annotated tag is peeled");
        assert_eq!(remote_head(out, "nope"), None);
    }
}
