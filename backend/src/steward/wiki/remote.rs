//! Keeping the wiki in sync with a Git repository the person gives it: their backup, and the way
//! the wiki reaches their other Macs and devices. Connecting tests the address first (it is https
//! or ssh, it answers, no one reads it without signing in, this Mac may push to it, and what it
//! holds is empty or a wiki), then syncs at once. From then on Janus fetches every few minutes
//! and pushes what changed, with this Mac's own Git sign-ins; it keeps no password. What came in
//! is brought in by `merge`; the conflicts the code cannot settle go to the steward; what the
//! person must say (many pages taken out, a history rewritten) waits for them.

use super::merge::{Answers, MERGE_TRIES, Merged, Merging, PageConflict};
use super::store::{Store, title};
use crate::app::App;
use crate::steward::agent::work::Job;
use anyhow::{Context, Result, bail};
use janus_base::git::Reach;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often the repository is asked for what changed.
const FETCH_EVERY: i64 = 5 * 60 * 1000;
/// How long one test of the address may take, and one fetch or push.
const TEST_LIMIT: Duration = Duration::from_secs(20);
const TALK_LIMIT: Duration = Duration::from_secs(120);
/// Where the repository's `main` is kept, as last brought in or pushed: the sync point.
const SYNCED: &str = "refs/remotes/sync/main";
/// Where a fetch puts the repository's `main` first. The sync point moves to it only once it is
/// known to follow from the sync point, or once the person answered that it was rewritten: a
/// rewritten history asked about is asked again after a restart, never merged unasked.
const INCOMING: &str = "refs/remotes/sync/incoming";

/// Forget what was last synced: the repository is gone, emptied or holds something else.
fn forget_synced(store: &Store) {
    for r in [SYNCED, INCOMING] {
        janus_base::config::logged(
            janus_base::git::write(&store.dir, &["update-ref", "-d", r]),
            "wiki sync ref not dropped",
        );
    }
}
/// The branch a test push names, and never makes.
const TRY_REF: &str = "HEAD:refs/heads/janus-write-check";

/// How the sync goes: kept in memory, since what it says is found again by the next fetch.
#[derive(Default)]
pub struct WikiSync {
    /// One sync at a time: the minute's, the person's "sync now" and a merge wake's.
    pub(crate) one: tokio::sync::Mutex<()>,
    pub(crate) state: Mutex<SyncState>,
    /// Raised each time everything is forgotten: a sync begun before writes nothing after.
    era: std::sync::atomic::AtomicU64,
}

impl WikiSync {
    fn era(&self) -> u64 {
        self.era.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The state to write, unless everything was forgotten since `era`.
    fn state_since(&self, era: u64) -> Option<std::sync::MutexGuard<'_, SyncState>> {
        let s = self.state.lock().unwrap();
        (self.era() == era).then_some(s)
    }

    /// Move the times it last pushed and fetched back by `ms`, as if that sync were that long ago.
    #[cfg(test)]
    pub(crate) fn age(&self, ms: i64) {
        let s = &mut *self.state.lock().unwrap();
        for t in [&mut s.fetched_at, &mut s.pushed_at].into_iter().flatten() {
            *t -= ms;
        }
    }

    /// Forget how the sync went: the steward's data is forgotten. A sync under way writes nothing
    /// more.
    pub(crate) fn forget(&self) {
        let mut s = self.state.lock().unwrap();
        self.era.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *s = SyncState::default();
    }
}

#[derive(Default)]
pub(crate) struct SyncState {
    fetched_at: Option<i64>,
    pushed_at: Option<i64>,
    /// What last went wrong, until a sync goes well.
    failure: Option<(i64, String)>,
    /// A push was refused: fetch before the next.
    fetch_soon: bool,
    /// Conflicts waiting for the steward.
    pub(crate) waiting: Option<Waiting>,
    /// What the person is asked, until they answer.
    ask: Option<Ask>,
    /// Their word on the pages commit `.0` took out: keep them (`true`) or let them go.
    removes: Option<(String, bool)>,
}

/// Conflicts with commit `theirs` the steward is to pick for, how many wakes tried, and the
/// picks once one did.
#[derive(Clone)]
pub(crate) struct Waiting {
    theirs: String,
    pub(crate) conflicts: Vec<PageConflict>,
    tries: u32,
    picks: Option<Merging>,
}

/// What only the person can decide.
#[derive(Clone)]
enum Ask {
    /// The repository's commit `theirs` takes out these pages.
    Removes { theirs: String, pages: Vec<String> },
    /// The repository's history no longer holds what was synced: someone rewrote it.
    Rewritten { theirs: String },
}

wire_enum! {
    /// The person's answer to what they are asked.
    pub enum Choice {
        /// Take the pages out here too.
        Remove = "remove",
        /// Keep them, and put them back in the repository.
        Keep = "keep",
        /// Take the repository's history; what this Mac did not push yet goes.
        Theirs = "theirs",
        /// Put this Mac's history over the repository's.
        Ours = "ours",
    }
}

/// Set the time `at` to now: whether the time the page shows for it moved, which it writes to the
/// minute (`remote_view`). The app hears of a sync that changed nothing else only then: a sync
/// whose push landed in a minute later than the one shown left the app showing the old time.
fn stamp(at: &mut Option<i64>) -> bool {
    const MINUTE: i64 = 60_000;
    let now = now_ms();
    let moved = at.is_none_or(|t| t.div_euclid(MINUTE) != now.div_euclid(MINUTE));
    *at = Some(now);
    moved
}

/// `POST /api/steward/wiki/remote`: the address to test and keep the wiki in sync with.
#[derive(serde::Deserialize)]
pub struct RemoteAsk {
    pub url: String,
}

/// `POST /api/steward/wiki/remote/answer`.
#[derive(serde::Deserialize)]
pub struct AnswerAsk {
    pub choice: Choice,
}

/// What an address is.
enum Address {
    Https,
    /// An ssh address, and the https one the same host would serve it at.
    Ssh(String),
    /// A folder on this Mac: only where the tests let it.
    Local,
}

/// What `url` is, or why it cannot be the wiki's repository.
fn address(url: &str, local: bool, l: Lang) -> Result<Address> {
    let wrong = || {
        tr!(
            l,
            "只能用 https:// 或 SSH 的地址（git@主机:路径、ssh://主机/路径）",
            "Only https:// or SSH addresses work (git@host:path, ssh://host/path)"
        )
    };
    if url.is_empty()
        || url.starts_with('-')
        || url.contains("::")
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        bail!("{}", wrong());
    }
    if local && (url.starts_with("file://") || url.starts_with('/')) {
        return Ok(Address::Local);
    }
    if url.starts_with("http://") {
        bail!("{}", tr!(l, "要用 https://：http 不加密", "Use https://: http is not encrypted"));
    }
    // A password in the address would be kept in the settings and shown on the page: signing in
    // is this Mac's Git's.
    let signed = || {
        tr!(
            l,
            "地址里不要带用户名和密码：登录用这台 Mac 上 Git 已有的",
            "Leave the user name and password out of the address: this Mac's Git signs in"
        )
    };
    if let Some(rest) = url.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or_default();
        if host.contains('@') {
            bail!("{}", signed());
        }
        return match !host.is_empty() && rest.contains('/') {
            true => Ok(Address::Https),
            false => bail!("{}", wrong()),
        };
    }
    let (host, path) = if let Some(rest) = url.strip_prefix("ssh://") {
        let (host, path) = rest.split_once('/').with_context(wrong)?;
        if host.rsplit_once('@').is_some_and(|(user, _)| user.contains(':')) {
            bail!("{}", signed());
        }
        let host = host.rsplit('@').next().unwrap_or(host);
        (host.split(':').next().unwrap_or(host).to_string(), path.to_string())
    } else if !url.contains("://") && url.split_once(':').is_some_and(|(h, _)| !h.contains('/')) {
        let (host, path) = url.split_once(':').with_context(wrong)?;
        (host.rsplit('@').next().unwrap_or(host).to_string(), path.trim_start_matches('/').to_string())
    } else {
        bail!("{}", wrong());
    };
    if host.is_empty() || path.is_empty() {
        bail!("{}", wrong());
    }
    Ok(Address::Ssh(format!("https://{host}/{}", path.trim_start_matches('~'))))
}

/// What a refusal said that means "sign in first": the repository is not open to anyone.
fn needs_sign_in(why: &str) -> bool {
    const SAID: &[&str] = &[
        "could not read Username",
        "terminal prompts disabled",
        "Authentication failed",
        "401",
        "403",
        "404",
        "not found",
        "Not Found",
        "denied",
    ];
    SAID.iter().any(|s| why.contains(s))
}

/// One line of the test, as the app shows it: `state` is `ok`, `failed` or `unknown`, and its
/// tone the colour it is shown in.
fn check(line: String, state: &str, detail: String) -> Value {
    let tone = match state {
        "ok" => "green",
        "failed" => "red",
        _ => "amber",
    };
    json!({ "line": line, "state": state, "tone": tone, "detail": detail })
}

impl App {
    /// `git` talking to the wiki's repository with this Mac's sign-ins.
    async fn remote_git(&self, store: &Store, args: &[&str], limit: Duration) -> Result<String> {
        janus_base::git::remote(&store.dir, args, limit, Reach::Signed, self.steward_cfg.wiki_local_remotes).await
    }

    /// Test `url` and, when it passes, keep the wiki in sync with it: the lines of the test, and
    /// whether it is now connected. A wiki the repository holds comes to a Mac with no page yet.
    pub async fn connect_wiki_remote(self: &Arc<Self>, ask: RemoteAsk) -> Result<Value> {
        let l = self.k.language();
        let url = ask.url.trim().to_string();
        let mut checks: Vec<Value> = vec![];
        let failed = |checks: Vec<Value>| Ok(json!({ "connected": false, "checks": checks }));
        let what = tr!(l, "地址", "Address");
        let addr = match address(&url, self.steward_cfg.wiki_local_remotes, l) {
            Ok(a) => a,
            Err(e) => {
                checks.push(check(what, "failed", format!("{e:#}")));
                return failed(checks);
            }
        };
        checks.push(check(what, "ok", String::new()));
        let store = self.wiki();
        store.ensure(l)?;
        // A link the repository holds is checked out as a file holding its target: a page that
        // is a link to a file elsewhere would have Janus read that file and hand it on.
        janus_base::git::write(&store.dir, &["config", "core.symlinks", "false"])?;
        let _one = self.steward.wiki_sync.one.lock().await;
        let what = tr!(l, "能连上、能读", "Reachable and readable");
        let refs = match self.remote_git(&store, &["ls-remote", &url], TEST_LIMIT).await {
            Ok(r) => r,
            Err(e) => {
                checks.push(check(what, "failed", format!("{e:#}")));
                return failed(checks);
            }
        };
        checks.push(check(what, "ok", String::new()));
        let what = tr!(l, "不是公开仓库", "Not public");
        let open = match &addr {
            Address::Local => None,
            Address::Https => Some(url.clone()),
            Address::Ssh(https) => Some(https.clone()),
        };
        match open {
            None => checks.push(check(what, "ok", tr!(l, "这台 Mac 上的仓库", "A repository on this Mac"))),
            Some(open) => {
                let local = self.steward_cfg.wiki_local_remotes;
                match janus_base::git::remote(&store.dir, &["ls-remote", &open], TEST_LIMIT, Reach::Anonymous, local)
                    .await
                {
                    Ok(_) => {
                        let why = tr!(
                            l,
                            "不登录也能读到这个仓库：Wiki 里有你的私事，换一个私有仓库",
                            "Anyone can read this repository without signing in; the wiki holds your private matters, so use a private one"
                        );
                        checks.push(check(what, "failed", why));
                        return failed(checks);
                    }
                    Err(e) if needs_sign_in(&format!("{e:#}")) => checks.push(check(what, "ok", String::new())),
                    Err(e) => checks.push(check(
                        what,
                        "unknown",
                        tr!(
                            l,
                            "测不出来（{e:#}）：请自己确认这是私有仓库",
                            "Could not tell ({e:#}); make sure the repository is private"
                        ),
                    )),
                }
            }
        }
        let what = tr!(l, "能写入", "Writable");
        if let Err(e) = self.remote_git(&store, &["push", "--dry-run", &url, TRY_REF], TEST_LIMIT).await {
            checks.push(check(what, "failed", format!("{e:#}")));
            return failed(checks);
        }
        checks.push(check(what, "ok", String::new()));
        let what = tr!(l, "仓库里是什么", "What it holds");
        let main = refs.lines().any(|r| r.split_whitespace().nth(1) == Some("refs/heads/main"));
        let holds = if refs.trim().is_empty() {
            tr!(l, "空的：把这台 Mac 的 Wiki 推上去", "Empty: this Mac's wiki goes up")
        } else if !main {
            String::new()
        } else {
            // Connecting is the person's word: what the repository holds becomes the sync point.
            let fetched = self.remote_git(&store, &fetch_args(&url), TALK_LIMIT).await;
            if let Err(e) = fetched.and_then(|_| janus_base::git::write(&store.dir, &["update-ref", SYNCED, INCOMING]))
            {
                checks.push(check(what, "failed", format!("{e:#}")));
                return failed(checks);
            }
            match janus_base::git::read(&store.dir, &["cat-file", "-e", &format!("{SYNCED}:index.md")]) {
                Some(_) => tr!(l, "已有的 Wiki：和这台 Mac 的合在一起", "A wiki: brought together with this Mac's"),
                None => String::new(),
            }
        };
        if holds.is_empty() {
            forget_synced(&store);
            let why = tr!(
                l,
                "这个仓库里已经有别的内容：换一个空仓库，或者已有的 Wiki 仓库",
                "This repository holds something else: use an empty one, or one with a wiki"
            );
            checks.push(check(what, "failed", why));
            return failed(checks);
        }
        checks.push(check(what, "ok", holds));
        {
            let _acting = self.steward.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.wiki_remote = Some(url);
            self.k.db.put_app_setting(&s, now_ms())?;
        }
        *self.steward.wiki_sync.state.lock().unwrap() = SyncState::default();
        {
            // A Mac with no page yet takes the repository's wiki as it is, history and all.
            let _wiki = self.steward.wiki.lock().unwrap();
            if main && store.names().is_empty() && store.pending()?.is_empty() {
                janus_base::git::write(&store.dir, &["reset", "-q", "--hard", SYNCED])?;
            }
        }
        drop(_one);
        self.steward_changed();
        let app = self.clone();
        tokio::spawn(async move { janus_base::config::logged(app.wiki_sync(true).await, "wiki not synced") });
        Ok(json!({ "connected": true, "checks": checks }))
    }

    /// Stop keeping the wiki in sync. Its files and history stay, and so does the repository.
    pub async fn disconnect_wiki_remote(&self) -> Result<Value> {
        let _one = self.steward.wiki_sync.one.lock().await;
        {
            let _acting = self.steward.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.wiki_remote = None;
            self.k.db.put_app_setting(&s, now_ms())?;
        }
        let store = self.wiki();
        if store.exists() {
            forget_synced(&store);
        }
        *self.steward.wiki_sync.state.lock().unwrap() = SyncState::default();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person's "sync now".
    pub async fn sync_wiki_now(self: &Arc<Self>) -> Result<Value> {
        if self.steward_settings()?.wiki_remote.is_none() {
            bail!("Wiki 还没有连接 Git 仓库");
        }
        self.wiki_sync(true).await?;
        Ok(json!({ "ok": true }))
    }

    /// The person answers what they were asked: the pages the repository took out, or its
    /// rewritten history.
    pub async fn answer_wiki_remote(self: &Arc<Self>, ask: AnswerAsk) -> Result<Value> {
        let url = self.steward_settings()?.wiki_remote.context("Wiki 还没有连接 Git 仓库")?;
        let asked = self.steward.wiki_sync.state.lock().unwrap().ask.clone().context("现在没有要你决定的事")?;
        {
            let _one = self.steward.wiki_sync.one.lock().await;
            let store = self.wiki();
            match (asked, ask.choice) {
                (Ask::Removes { theirs, .. }, c @ (Choice::Remove | Choice::Keep)) => {
                    self.steward.wiki_sync.state.lock().unwrap().removes = Some((theirs, c == Choice::Keep));
                }
                (Ask::Rewritten { theirs }, Choice::Theirs) => {
                    let _wiki = self.steward.wiki.lock().unwrap();
                    if !store.pending()?.is_empty() {
                        bail!("Wiki 里有还没记下的修改：等半分钟再选");
                    }
                    let before = store.names();
                    janus_base::git::write(&store.dir, &["reset", "-q", "--hard", &theirs])?;
                    janus_base::git::write(&store.dir, &["update-ref", SYNCED, &theirs])?;
                    for p in before {
                        if store.read(&p)?.is_none() {
                            self.wiki_page_gone(&store, &p)?;
                        }
                    }
                }
                (Ask::Rewritten { theirs }, Choice::Ours) => {
                    let lease = format!("--force-with-lease=refs/heads/main:{theirs}");
                    self.remote_git(&store, &["push", &lease, &url, "HEAD:refs/heads/main"], TALK_LIMIT).await?;
                    janus_base::git::write(&store.dir, &["update-ref", SYNCED, "HEAD"])?;
                }
                _ => bail!("这个选择不对应现在要决定的事"),
            }
            self.steward.wiki_sync.state.lock().unwrap().ask = None;
        }
        self.steward_changed();
        self.wiki_sync(false).await?;
        Ok(json!({ "ok": true }))
    }

    /// Every minute, and when asked (`now`: fetch whatever the interval): commit what the person
    /// wrote elsewhere, fetch when due, bring in what came, push what this Mac has. What goes
    /// wrong is kept for the page to say, and tried again next time. The app hears of every change
    /// the page shows, the times it pushed and fetched too (`stamp`).
    // @project-doc docs/domains/20261206-steward_wiki.md#remote
    pub async fn wiki_sync(self: &Arc<Self>, now: bool) -> Result<()> {
        let _one = self.steward.wiki_sync.one.lock().await;
        let settings = self.steward_settings()?;
        let Some(url) = settings.wiki_remote.clone() else { return Ok(()) };
        let store = self.wiki();
        store.ensure(self.k.language())?;
        self.sync_wiki()?;
        let sync = &self.steward.wiki_sync;
        let era = sync.era();
        let st = || sync.state_since(era);
        // The time it fetched or pushed moved to another minute: the page shows it otherwise.
        let mut shown = false;
        let due = match st() {
            None => return Ok(()),
            Some(s) if s.ask.is_some() => return Ok(()),
            Some(s) => now || s.fetch_soon || s.fetched_at.is_none_or(|t| now_ms() - t >= FETCH_EVERY),
        };
        if due {
            match self.fetch_wiki(&store, &url).await {
                Err(e) => return self.sync_failed(era, e),
                Ok(Some(ask)) => {
                    if let Some(mut s) = st() {
                        s.ask = Some(ask);
                    }
                    self.steward_changed();
                    return Ok(());
                }
                Ok(None) => {
                    if let Some(mut s) = st() {
                        shown = stamp(&mut s.fetched_at);
                        s.fetch_soon = false;
                    }
                }
            }
        }
        let synced =
            janus_base::git::read(&store.dir, &["rev-parse", "-q", "--verify", SYNCED]).map(|s| s.trim().to_string());
        if let Some(theirs) = &synced {
            let merged = {
                let Some((removes, waiting)) = st().map(|s| {
                    let removes = s.removes.as_ref().filter(|(t, _)| t == theirs).map(|(_, keep)| *keep);
                    (removes, s.waiting.clone().filter(|w| w.theirs == *theirs))
                }) else {
                    return Ok(());
                };
                let steward = self.steward_ready(&settings) && waiting.as_ref().is_none_or(|w| w.tries < MERGE_TRIES);
                let answers = Answers { removes, picks: waiting.as_ref().and_then(|w| w.picks.as_ref()), steward };
                let _wiki = self.steward.wiki.lock().unwrap();
                self.merge_in(&store, theirs, &answers)
            };
            match merged {
                Err(e) => return self.sync_failed(era, e),
                Ok(Merged::Busy) => {
                    if shown {
                        self.steward_changed();
                    }
                    return Ok(());
                }
                Ok(Merged::Removes(pages)) => {
                    if let Some(mut s) = st() {
                        s.ask = Some(Ask::Removes { theirs: theirs.clone(), pages });
                    }
                    self.steward_changed();
                    return Ok(());
                }
                Ok(Merged::Ask(conflicts)) => {
                    if let Some(mut s) = st() {
                        let tries = s
                            .waiting
                            .as_ref()
                            .filter(|w| w.theirs == *theirs && w.conflicts == conflicts)
                            .map_or(0, |w| w.tries);
                        s.waiting = Some(Waiting { theirs: theirs.clone(), conflicts, tries, picks: None });
                    }
                    self.steward_changed();
                    return Ok(());
                }
                Ok(m) => {
                    if let Some(mut s) = st() {
                        s.waiting = None;
                        s.removes = None;
                    }
                    if matches!(m, Merged::Done) {
                        self.steward_changed();
                    }
                }
            }
        }
        let head = janus_base::git::read(&store.dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string());
        let Some(head) = head.filter(|h| synced.as_ref() != Some(h)) else {
            return self.sync_went_well(era, shown);
        };
        match self.remote_git(&store, &["push", &url, "HEAD:refs/heads/main"], TALK_LIMIT).await {
            Ok(_) => {
                janus_base::git::write(&store.dir, &["update-ref", SYNCED, &head])?;
                if let Some(mut s) = st() {
                    shown |= stamp(&mut s.pushed_at);
                }
                self.sync_went_well(era, shown)
            }
            Err(e) => {
                if let Some(mut s) = st() {
                    s.fetch_soon = true;
                }
                self.sync_failed(era, e)
            }
        }
    }

    /// Fetch the repository's `main` and move the sync point to it; what the person must be asked
    /// when its history no longer holds what was synced, the sync point staying where it was until
    /// they answer. A repository with no `main` (emptied) is pushed to again.
    async fn fetch_wiki(&self, store: &Store, url: &str) -> Result<Option<Ask>> {
        let refs = self.remote_git(store, &["ls-remote", url, "refs/heads/main"], TALK_LIMIT).await?;
        let Some(theirs) = refs.split_whitespace().next().map(str::to_string) else {
            forget_synced(store);
            return Ok(None);
        };
        let old =
            janus_base::git::read(&store.dir, &["rev-parse", "-q", "--verify", SYNCED]).map(|s| s.trim().to_string());
        if old.as_deref() == Some(theirs.as_str()) {
            return Ok(None);
        }
        self.remote_git(store, &fetch_args(url), TALK_LIMIT).await?;
        let new = janus_base::git::read(&store.dir, &["rev-parse", "-q", "--verify", INCOMING])
            .map(|s| s.trim().to_string())
            .context("fetched main not found")?;
        if let Some(old) = old
            && janus_base::git::read(&store.dir, &["merge-base", "--is-ancestor", &old, &new]).is_none()
        {
            return Ok(Some(Ask::Rewritten { theirs: new }));
        }
        janus_base::git::write(&store.dir, &["update-ref", SYNCED, &new])?;
        Ok(None)
    }

    /// Keep what went wrong in the sync begun at `era`.
    fn sync_failed(&self, era: u64, e: anyhow::Error) -> Result<()> {
        if let Some(mut s) = self.steward.wiki_sync.state_since(era) {
            s.failure = Some((now_ms(), format!("{e:#}")));
        }
        self.steward_changed();
        Ok(())
    }

    /// The sync begun at `era` went well: what went wrong before is said no longer. The app hears
    /// of it when that changes what the page shows, or when the times it shows did (`shown`).
    fn sync_went_well(&self, era: u64, shown: bool) -> Result<()> {
        if self.steward.wiki_sync.state_since(era).is_some_and(|mut s| s.failure.take().is_some()) || shown {
            self.steward_changed();
        }
        Ok(())
    }

    /// The merge wake: the steward picks a side for each conflict waiting, then the sync brings
    /// the repository in with its picks. A wake that fails or leaves a place unpicked counts as a
    /// try; after `MERGE_TRIES` both sides are kept.
    pub(crate) async fn steward_merge(self: &Arc<Self>) -> Result<()> {
        let Some(w) = self.steward.wiki_sync.state.lock().unwrap().waiting.clone().filter(|w| w.picks.is_none()) else {
            return Ok(());
        };
        let l = self.k.language();
        let merging = Merging::new(w.conflicts.clone());
        let prompt = crate::steward::agent::prompts::merge(l, &self.conflicts_text(&merging, l));
        let done = {
            let one = self.steward.busy.lock().await;
            use crate::steward::agent::work::{Task, Wake};
            let mut wake = Wake::new(Task::Merge(merging), None, None);
            let ran = self.wake_held(&one, &mut wake, prompt).await;
            let merging = match wake.task {
                Task::Merge(m) => Some(m),
                _ => None,
            };
            ran.ok().and(merging).filter(Merging::done)
        };
        {
            let mut s = self.steward.wiki_sync.state.lock().unwrap();
            if let Some(waiting) = s.waiting.as_mut().filter(|x| x.theirs == w.theirs && x.conflicts == w.conflicts) {
                match done {
                    Some(m) => waiting.picks = Some(m),
                    None => waiting.tries += 1,
                }
            }
        }
        self.wiki_sync(false).await
    }

    /// Whether a merge wake is due: conflicts wait and no wake picked for them yet.
    pub(crate) fn merge_due(&self) -> bool {
        let s = self.steward.wiki_sync.state.lock().unwrap();
        s.waiting.as_ref().is_some_and(|w| w.picks.is_none() && w.tries < MERGE_TRIES)
    }

    /// Whether page `name` waits for its conflicts to be merged: the steward leaves it be till then.
    pub(crate) fn page_merging(&self, name: &str) -> bool {
        let s = self.steward.wiki_sync.state.lock().unwrap();
        s.waiting.as_ref().is_some_and(|w| w.conflicts.iter().any(|c| c.page == name))
    }

    /// How the sync goes, as the wiki says above its pages: not connected (and how to), or the
    /// repository with when it last pushed and fetched; what the steward is merging, what the
    /// person is asked, what went wrong, and the pages whose both sides were kept for them.
    pub(super) fn remote_view(&self, store: &Store, c: &Clock, l: Lang) -> Result<Value> {
        let Some(url) = self.steward_settings()?.wiki_remote else {
            return Ok(json!({
                "connected": false,
                "line": tr!(l, "Wiki 只在这台 Mac 上", "The wiki is only on this Mac"),
                "action": tr!(l, "同步到 Git 仓库…", "Sync to a Git repository…"),
                "note": tr!(
                    l,
                    "填一个只有你能读的 Git 仓库（https 或 SSH 地址）。这台 Mac 上的 Git 要能推送到它，Janus 不保存密码。连上之后，Wiki 和它的历史会一直同步过去；换一台 Mac 时填同一个地址，Wiki 就回来了。",
                    "Give a Git repository only you can read (an https or SSH address). This Mac's Git must be able to push to it; Janus keeps no password. Once connected, the wiki and its history stay in sync with it; on another Mac, give the same address and the wiki comes back."
                ),
                "placeholder": tr!(l, "git@git.example.com:me/wiki.git", "git@git.example.com:me/wiki.git"),
                "test": tr!(l, "测试并连接", "Test and connect"),
            }));
        };
        let s = self.steward.wiki_sync.state.lock().unwrap();
        let names = |pages: &[String]| pages.iter().map(|p| format!("「{}」", title(p))).collect::<Vec<_>>().join("、");
        let merging = self.steward.doing.lock().unwrap().at(Job::Merge);
        let mut ask = Value::Null;
        let mut problem = None;
        let (tone, line, detail) = if let Some(w) = &s.waiting {
            let pages: Vec<String> = w.conflicts.iter().map(|c| c.page.clone()).collect();
            let line = match merging {
                true => tr!(l, "管家正在合并{}的冲突…", "The steward is merging the conflicts in {}…", names(&pages)),
                false => tr!(
                    l,
                    "仓库里的改动和这台 Mac 的{}冲突，等管家合并",
                    "The repository's changes conflict with {} on this Mac; the steward will merge them",
                    names(&pages)
                ),
            };
            let detail = tr!(
                l,
                "合并之前先不推送，别的改动照常记在这台 Mac 上。",
                "Nothing is pushed until then; other changes are kept on this Mac as usual."
            );
            ("blue", line, detail)
        } else if let Some(a) = &s.ask {
            let (line, choices) = match a {
                Ask::Removes { pages, .. } => (
                    tr!(
                        l,
                        "仓库里删了 {} 页：{}。这台 Mac 上也删吗？",
                        "The repository took out {} pages: {}. Take them out here too?",
                        pages.len(),
                        names(pages)
                    ),
                    vec![
                        (Choice::Remove, tr!(l, "也删掉", "Take them out")),
                        (Choice::Keep, tr!(l, "留着，放回仓库", "Keep them, and put them back")),
                    ],
                ),
                Ask::Rewritten { .. } => (
                    tr!(
                        l,
                        "仓库的历史被改写了，和这台 Mac 上的对不上。以哪边为准？",
                        "The repository's history was rewritten and no longer matches this Mac's. Which one stands?"
                    ),
                    vec![
                        (
                            Choice::Theirs,
                            tr!(
                                l,
                                "以仓库为准（这台 Mac 还没推上去的改动会丢）",
                                "The repository's (what this Mac has not pushed is lost)"
                            ),
                        ),
                        (
                            Choice::Ours,
                            tr!(l, "以这台 Mac 为准（覆盖仓库）", "This Mac's (written over the repository)"),
                        ),
                    ],
                ),
            };
            let choices: Vec<Value> =
                choices.into_iter().map(|(c, label)| json!({ "choice": c, "label": label })).collect();
            ask = json!({ "line": line, "choices": choices });
            let detail = tr!(l, "你选之前先不同步。", "Nothing syncs until you choose.");
            ("amber", tr!(l, "要你决定", "Needs you"), detail)
        } else if let Some((at, why)) = &s.failure {
            let when = c.date_time(*at, l);
            let line = tr!(l, "{when} 没能同步", "Not synced ({when})");
            let detail = tr!(
                l,
                "这台 Mac 照常记录，修好之后会自动同步。检查这台 Mac 上的 Git 能不能推送到这个仓库。",
                "This Mac keeps recording; once fixed it syncs by itself. Check that this Mac's Git can push to the repository."
            );
            // What git said, read for what to do: the line says it is the sync that failed.
            let p = janus_base::problem::git::failed(why, l).unwrap_or_else(|| {
                let first = why.lines().next().unwrap_or_default();
                janus_base::problem::Problem::new(janus_base::problem::Owner::Unknown, first, detail.clone())
                    .detail(why)
            });
            problem = Some(p.action(tr!(l, "立即同步", "Sync now"), janus_base::problem::Target::Retry));
            ("red", line, detail)
        } else {
            let mut parts = vec![];
            if let Some(t) = s.pushed_at {
                parts.push(tr!(l, "{} 推送", "pushed {}", c.date_time(t, l)));
            }
            if let Some(t) = s.fetched_at {
                parts.push(tr!(l, "{} 拉取", "fetched {}", c.date_time(t, l)));
            }
            ("green", tr!(l, "已同步到 {url}", "In sync with {url}"), parts.join(" · "))
        };
        drop(s);
        let tidy: Vec<String> = self
            .kept_both(store)
            .iter()
            .map(|p| {
                tr!(
                    l,
                    "「{}」在两边都改了，两边的内容都留着，请你自己合并",
                    "{} was changed on both sides; both are kept for you to tidy",
                    title(p)
                )
            })
            .collect();
        Ok(json!({
            "connected": true,
            "url": url,
            "tone": tone,
            "line": line,
            "detail": detail,
            "problem": problem,
            "ask": ask,
            "tidy": tidy,
            "sync": tr!(l, "立即同步", "Sync now"),
            "disconnect": tr!(l, "断开", "Disconnect"),
            "disconnectNote": tr!(
                l,
                "断开后不再同步。这台 Mac 上的 Wiki 和仓库里的都不动。",
                "Syncing stops. The wiki on this Mac and the one in the repository both stay as they are."
            ),
        }))
    }
}

/// Fetch the repository's `main` into `INCOMING`.
fn fetch_args(url: &str) -> [&str; 5] {
    ["fetch", "--no-tags", "-q", url, "+refs/heads/main:refs/remotes/sync/incoming"]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_ssh_addresses_are_taken() {
        let l = Lang::Zh;
        assert!(matches!(address("https://git.example.com/me/wiki.git", false, l), Ok(Address::Https)));
        match address("git@git.example.com:me/wiki.git", false, l) {
            Ok(Address::Ssh(open)) => assert_eq!(open, "https://git.example.com/me/wiki.git"),
            _ => panic!("scp-like ssh"),
        }
        match address("ssh://git@git.example.com:2222/me/wiki.git", false, l) {
            Ok(Address::Ssh(open)) => assert_eq!(open, "https://git.example.com/me/wiki.git"),
            _ => panic!("ssh://"),
        }
        for wrong in [
            "",
            "http://git.example.com/me/wiki.git",
            "ext::sh -c touch% /tmp/x",
            "-uhelp",
            "file:///tmp/wiki.git",
            "/tmp/wiki.git",
            "https://",
            "git@host:",
            "a b",
            "ext::x",
            "https://me:token@git.example.com/me/wiki.git",
            "https://token@git.example.com/me/wiki.git",
            "ssh://me:secret@git.example.com/me/wiki.git",
        ] {
            assert!(address(wrong, false, l).is_err(), "{wrong}");
        }
        assert!(matches!(address("/tmp/wiki.git", true, l), Ok(Address::Local)));
    }

    /// A sync under way when everything is forgotten writes nothing after: what it found is of
    /// the wiki that was.
    #[test]
    fn a_sync_begun_before_everything_was_forgotten_writes_nothing() {
        let sync = WikiSync::default();
        let era = sync.era();
        sync.state_since(era).unwrap().fetch_soon = true;
        sync.forget();
        assert!(sync.state_since(era).is_none());
        assert!(!sync.state.lock().unwrap().fetch_soon);
    }

    #[test]
    fn a_refusal_to_read_without_signing_in_reads_as_private() {
        assert!(needs_sign_in("fatal: could not read Username for 'https://x': terminal prompts disabled"));
        assert!(needs_sign_in("remote: Repository not found. fatal: repository 'https://x/' not found"));
        assert!(!needs_sign_in("fatal: unable to access 'https://x/': Could not resolve host: x"));
    }
}
