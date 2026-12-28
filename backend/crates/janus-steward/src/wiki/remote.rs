//! Keeping the wiki in sync with a Git repository the person gives it: their backup, and the way
//! the wiki reaches their other Macs and devices. Connecting tests the address first (it is https
//! or ssh, it answers, no one reads it without signing in, this Mac may push to it, and what it
//! holds is empty or a wiki), then syncs at once. From then on Janus fetches every few minutes
//! and pushes what changed, with this Mac's own Git sign-ins; it keeps no password. What came in
//! is brought in by `merge`; the conflicts the code cannot settle go to the steward; what the
//! person must say (many pages taken out, a history rewritten) waits for them.

use super::merge::{Answers, BadNames, Held, MERGE_TRIES, Merged, Merging, PageConflict, fits_here, move_files};
use super::store::{Store, title};
use crate::Steward;
use crate::agent::work::Job;
use anyhow::{Context, Result, bail};
use janus_base::git::{Address, Reach, address};
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::problem::git::signed_out;
use janus_base::problem::{Owner, Problem};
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
    failure: Option<(i64, Failure)>,
    /// A push was refused: fetch before the next.
    fetch_soon: bool,
    /// Conflicts waiting for the steward.
    pub(crate) waiting: Option<Waiting>,
    /// What the person is asked, until they answer.
    ask: Option<Ask>,
    /// Their word on the pages commit `.0` took out: keep them (`true`) or let them go.
    removes: Option<(String, bool)>,
}

#[cfg(test)]
impl SyncState {
    /// The last sync failed on what Git said, `why`; none, it went well.
    pub(crate) fn ended(&mut self, why: Option<&str>) {
        self.failure = why.map(|w| (1, Failure::Said(w.to_string())));
        self.fetched_at = Some(1);
    }
}

/// Why a sync did not go well.
enum Failure {
    /// What Git, or anything else on the way, said.
    Said(String),
    Names(BadNames),
    Held(Held),
}

impl Failure {
    /// What Git said, read for what to do; `otherwise` where its words say nothing Janus knows.
    fn problem(&self, url: &str, otherwise: &str, l: Lang) -> Problem {
        match self {
            Failure::Names(names) => {
                let (what, fix) = names.said(l);
                Problem::user(what, fix)
            }
            Failure::Held(held) => {
                let (what, fix) = held.said(l);
                Problem::user(what, fix).detail(&held.why)
            }
            Failure::Said(why) => match janus_base::problem::git::failed(why, l) {
                Some(p) if signed_out(why) => Problem { fix: sign_in(url, l), ..p },
                Some(p) => p,
                None => {
                    let first = why.lines().next().unwrap_or_default();
                    Problem::new(Owner::Unknown, first, otherwise).detail(why)
                }
            },
        }
    }
}

/// How the sync stands, for the steward to say (`crate::health`).
pub(crate) enum SyncStanding {
    /// The wiki is kept on this Mac only.
    Off,
    /// Not tried since Janus started, or the steward is settling a conflict: nothing to say yet.
    Unsettled,
    Fine,
    Failed(Problem),
    /// It waits for the person's word.
    Asks(Problem),
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Failure {
        e.downcast()
            .map(Failure::Names)
            .or_else(|e| e.downcast().map(Failure::Held))
            .unwrap_or_else(|e| Failure::Said(format!("{e:#}")))
    }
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

/// How to give this Mac's Git the sign-in it lacks for the repository at `url`: Janus keeps none.
fn sign_in(url: &str, l: Lang) -> String {
    here!(
        l,
        "这台 Mac 上的 Git 还没登录这个仓库：在终端运行 git ls-remote {}，按提示登录或配好 SSH 密钥，能列出内容后回来再试。Janus 不保存密码。",
        "Git on this Mac is not signed in to this repository: in a terminal, run git ls-remote {} and sign in or set up an SSH key as asked; once it answers, try again here. Janus keeps no password.",
        url
    )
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

impl Steward {
    /// `git` talking to the wiki's repository with this Mac's sign-ins.
    async fn remote_git(&self, store: &Store, args: &[&str], limit: Duration) -> Result<String> {
        self.reach_git(store, args, limit, Reach::Signed).await
    }

    async fn reach_git(&self, store: &Store, args: &[&str], limit: Duration, reach: Reach) -> Result<String> {
        janus_base::git::remote(&store.dir, args, limit, reach, self.k.cfg.local_remotes).await
    }

    /// Test `url` and, when it passes, keep the wiki in sync with it: the lines of the test, and
    /// whether it is now connected. A wiki the repository holds comes to a Mac with no page yet.
    pub async fn connect_wiki_remote(self: &Arc<Self>, ask: RemoteAsk) -> Result<Value> {
        let l = self.k.language();
        let url = ask.url.trim().to_string();
        let mut checks: Vec<Value> = vec![];
        let failed = |checks: Vec<Value>| Ok(json!({ "connected": false, "checks": checks }));
        let what = tr!(l, "地址", "Address");
        let addr = match address(&url, self.k.cfg.local_remotes, l) {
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
        let _one = self.state.wiki_sync.one.lock().await;
        let what = tr!(l, "能连上、能读", "Reachable and readable");
        // Signed in here, it is for what follows too.
        let refs = match self.reach_git(&store, &["ls-remote", &url], TEST_LIMIT, Reach::Asked).await {
            Ok(r) => r,
            Err(e) => {
                let mut why = format!("{e:#}");
                if signed_out(&why) {
                    why = format!("{}\n{why}", sign_in(&url, l));
                }
                checks.push(check(what, "failed", why));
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
            None => checks.push(check(what, "ok", here!(l, "这台 Mac 上的仓库", "A repository on this Mac"))),
            Some(open) => {
                let local = self.k.cfg.local_remotes;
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
            here!(l, "空的：把这台 Mac 的 Wiki 推上去", "Empty: this Mac's wiki goes up")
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
                Some(_) => here!(l, "已有的 Wiki：和这台 Mac 的合在一起", "A wiki: brought together with this Mac's"),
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
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.wiki_remote = Some(url);
            self.k.db.put_app_setting(&s, now_ms())?;
        }
        *self.state.wiki_sync.state.lock().unwrap() = SyncState::default();
        {
            // A Mac with no page yet takes the repository's wiki as it is, history and all.
            let _wiki = self.state.wiki.lock().unwrap();
            // One that cannot be its files is left to the sync, which says why.
            if main
                && store.names().is_empty()
                && store.pending()?.is_empty()
                && fits_here(&store.dir, Some(SYNCED), SYNCED, SYNCED).is_ok()
            {
                move_files(&store.dir, &["reset", "-q", "--hard"], "HEAD", SYNCED)?;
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
        let _one = self.state.wiki_sync.one.lock().await;
        {
            let _acting = self.state.acting.lock().unwrap();
            let mut s = self.steward_settings()?;
            s.wiki_remote = None;
            self.k.db.put_app_setting(&s, now_ms())?;
        }
        let store = self.wiki();
        if store.exists() {
            forget_synced(&store);
        }
        *self.state.wiki_sync.state.lock().unwrap() = SyncState::default();
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The person's "sync now".
    pub async fn sync_wiki_now(self: &Arc<Self>) -> Result<Value> {
        if self.steward_settings()?.wiki_remote.is_none() {
            bail!("Wiki 还没有连接 Git 仓库");
        }
        self.sync_as(true, Reach::Asked).await?;
        Ok(json!({ "ok": true }))
    }

    /// The person answers what they were asked: the pages the repository took out, or its
    /// rewritten history.
    pub async fn answer_wiki_remote(self: &Arc<Self>, ask: AnswerAsk) -> Result<Value> {
        let url = self.steward_settings()?.wiki_remote.context("Wiki 还没有连接 Git 仓库")?;
        let asked = self.state.wiki_sync.state.lock().unwrap().ask.clone().context("现在没有要你决定的事")?;
        {
            let _one = self.state.wiki_sync.one.lock().await;
            let store = self.wiki();
            match (asked, ask.choice) {
                (Ask::Removes { theirs, .. }, c @ (Choice::Remove | Choice::Keep)) => {
                    self.state.wiki_sync.state.lock().unwrap().removes = Some((theirs, c == Choice::Keep));
                }
                (Ask::Rewritten { theirs }, Choice::Theirs) => {
                    let _wiki = self.state.wiki.lock().unwrap();
                    if !store.pending()?.is_empty() {
                        bail!("Wiki 里有还没记下的修改：等半分钟再选");
                    }
                    fits_here(&store.dir, Some(&theirs), &theirs, &theirs)?;
                    let before = store.names();
                    move_files(&store.dir, &["reset", "-q", "--hard"], "HEAD", &theirs)?;
                    janus_base::git::write(&store.dir, &["update-ref", SYNCED, &theirs])?;
                    for p in before {
                        if !store.has(&p) {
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
            self.state.wiki_sync.state.lock().unwrap().ask = None;
        }
        self.steward_changed();
        self.wiki_sync(false).await?;
        Ok(json!({ "ok": true }))
    }

    /// Every minute, and when asked (`now`: fetch whatever the interval): commit what the person
    /// wrote elsewhere, fetch when due, bring in what came, push what this Mac has. What goes
    /// wrong is kept for the page to say, and tried again next time. The app hears of every change
    /// the page shows, the times it pushed and fetched too (`stamp`).
    pub async fn wiki_sync(self: &Arc<Self>, now: bool) -> Result<()> {
        self.sync_as(now, Reach::Signed).await
    }

    /// `wiki_sync`, reaching the repository as `reach`.
    async fn sync_as(self: &Arc<Self>, now: bool, reach: Reach) -> Result<()> {
        let _one = self.state.wiki_sync.one.lock().await;
        let settings = self.steward_settings()?;
        let Some(url) = settings.wiki_remote.clone() else { return Ok(()) };
        let store = self.wiki();
        store.ensure(self.k.language())?;
        self.sync_wiki()?;
        let sync = &self.state.wiki_sync;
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
            match self.fetch_wiki(&store, &url, reach).await {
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
                let _wiki = self.state.wiki.lock().unwrap();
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
    async fn fetch_wiki(&self, store: &Store, url: &str, reach: Reach) -> Result<Option<Ask>> {
        let refs = self.reach_git(store, &["ls-remote", url, "refs/heads/main"], TALK_LIMIT, reach).await?;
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

    pub(crate) fn sync_standing(&self, l: Lang) -> Result<SyncStanding> {
        let Some(url) = self.steward_settings()?.wiki_remote else { return Ok(SyncStanding::Off) };
        let s = self.state.wiki_sync.state.lock().unwrap();
        Ok(if s.waiting.is_some() {
            SyncStanding::Unsettled
        } else if s.ask.is_some() {
            SyncStanding::Asks(Problem::user(
                tr!(l, "Wiki 的同步停下了，要你决定以哪边为准", "Wiki sync stopped: it needs your decision"),
                here!(
                    l,
                    "在这台 Mac 上打开「管家 › Wiki」选一项，选之前不同步。",
                    "On this Mac, open Steward › Wiki and choose; nothing syncs until then."
                ),
            ))
        } else if let Some((_, why)) = &s.failure {
            let otherwise = here!(
                l,
                "打开「管家 › Wiki」看原因，检查这台 Mac 上的 Git 能不能推送到这个仓库。",
                "Open Steward › Wiki for the reason, and check that this Mac's Git can push to the repository."
            );
            SyncStanding::Failed(why.problem(&url, &otherwise, l))
        } else if s.fetched_at.is_none() && s.pushed_at.is_none() {
            SyncStanding::Unsettled
        } else {
            SyncStanding::Fine
        })
    }

    /// Keep what went wrong in the sync begun at `era`.
    fn sync_failed(&self, era: u64, e: anyhow::Error) -> Result<()> {
        if let Some(mut s) = self.state.wiki_sync.state_since(era) {
            s.failure = Some((now_ms(), e.into()));
        }
        self.steward_changed();
        Ok(())
    }

    /// The sync begun at `era` went well: what went wrong before is said no longer. The app hears
    /// of it when that changes what the page shows, or when the times it shows did (`shown`).
    fn sync_went_well(&self, era: u64, shown: bool) -> Result<()> {
        if self.state.wiki_sync.state_since(era).is_some_and(|mut s| s.failure.take().is_some()) || shown {
            self.steward_changed();
        }
        Ok(())
    }

    /// The merge wake: the steward picks a side for each conflict waiting, then the sync brings
    /// the repository in with its picks. A wake that fails or leaves a place unpicked counts as a
    /// try; after `MERGE_TRIES` both sides are kept.
    pub(crate) async fn steward_merge(self: &Arc<Self>) -> Result<()> {
        let Some(w) = self.state.wiki_sync.state.lock().unwrap().waiting.clone().filter(|w| w.picks.is_none()) else {
            return Ok(());
        };
        let l = self.k.language();
        let merging = Merging::new(w.conflicts.clone());
        let prompt = crate::agent::prompts::merge(l, &self.conflicts_text(&merging, l));
        let done = {
            let one = self.state.busy.lock().await;
            use crate::agent::work::{Task, Wake};
            let mut wake = Wake::new(Task::Merge(merging), None, None);
            let ran = self.wake_held(&one, &mut wake, prompt).await;
            let merging = match wake.task {
                Task::Merge(m) => Some(m),
                _ => None,
            };
            ran.ok().and(merging).filter(Merging::done)
        };
        {
            let mut s = self.state.wiki_sync.state.lock().unwrap();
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
        let s = self.state.wiki_sync.state.lock().unwrap();
        s.waiting.as_ref().is_some_and(|w| w.picks.is_none() && w.tries < MERGE_TRIES)
    }

    /// Whether page `name` waits for its conflicts to be merged: the steward leaves it be till then.
    pub(crate) fn page_merging(&self, name: &str) -> bool {
        let s = self.state.wiki_sync.state.lock().unwrap();
        s.waiting.as_ref().is_some_and(|w| w.conflicts.iter().any(|c| c.page == name))
    }

    /// How the sync goes, as the wiki says above its pages: not connected (and how to), or the
    /// repository with when it last pushed and fetched; what the steward is merging, what the
    /// person is asked, what went wrong, and the pages whose both sides were kept for them.
    pub(super) fn remote_view(&self, store: &Store, c: &Clock, l: Lang) -> Result<Value> {
        let Some(url) = self.steward_settings()?.wiki_remote else {
            return Ok(json!({
                "connected": false,
                "line": here!(l, "Wiki 只在这台 Mac 上", "The wiki is only on this Mac"),
                "action": tr!(l, "同步到 Git 仓库…", "Sync to a Git repository…"),
                "note": here!(
                    l,
                    "填一个只有你能读的 Git 仓库（https 或 SSH 地址）。这台 Mac 上的 Git 要能推送到它，Janus 不保存密码。连上之后，Wiki 和它的历史会一直同步过去；换一台 Mac 时填同一个地址，Wiki 就回来了。",
                    "Give a Git repository only you can read (an https or SSH address). This Mac's Git must be able to push to it; Janus keeps no password. Once connected, the wiki and its history stay in sync with it; on another Mac, give the same address and the wiki comes back."
                ),
                "placeholder": tr!(l, "git@git.example.com:me/wiki.git", "git@git.example.com:me/wiki.git"),
                "test": tr!(l, "测试并连接", "Test and connect"),
            }));
        };
        let s = self.state.wiki_sync.state.lock().unwrap();
        let names = |pages: &[String]| pages.iter().map(|p| format!("「{}」", title(p))).collect::<Vec<_>>().join("、");
        let merging = self.state.doing.lock().unwrap().at(Job::Merge);
        let mut ask = Value::Null;
        let mut problem = None;
        let (tone, line, detail) = if let Some(w) = &s.waiting {
            let pages: Vec<String> = w.conflicts.iter().map(|c| c.page.clone()).collect();
            let line = match merging {
                true => tr!(l, "管家正在合并{}的冲突…", "The steward is merging the conflicts in {}…", names(&pages)),
                false => here!(
                    l,
                    "仓库里的改动和这台 Mac 的{}冲突，等管家合并",
                    "The repository's changes conflict with {} on this Mac; the steward will merge them",
                    names(&pages)
                ),
            };
            let detail = here!(
                l,
                "合并之前先不推送，别的改动照常记在这台 Mac 上。",
                "Nothing is pushed until then; other changes are kept on this Mac as usual."
            );
            ("blue", line, detail)
        } else if let Some(a) = &s.ask {
            let (line, choices) = match a {
                Ask::Removes { pages, .. } => (
                    here!(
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
                    here!(
                        l,
                        "仓库的历史被改写了，和这台 Mac 上的对不上。以哪边为准？",
                        "The repository's history was rewritten and no longer matches this Mac's. Which one stands?"
                    ),
                    vec![
                        (
                            Choice::Theirs,
                            here!(
                                l,
                                "以仓库为准（这台 Mac 还没推上去的改动会丢）",
                                "The repository's (what this Mac has not pushed is lost)"
                            ),
                        ),
                        (
                            Choice::Ours,
                            here!(l, "以这台 Mac 为准（覆盖仓库）", "This Mac's (written over the repository)"),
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
            let when = c.date_time_within(*at, l);
            let line = tr!(l, "{when} 没能同步", "Not synced ({when})");
            let detail = here!(
                l,
                "这台 Mac 照常记录，修好之后会自动同步。检查这台 Mac 上的 Git 能不能推送到这个仓库。",
                "This Mac keeps recording; once fixed it syncs by itself. Check that this Mac's Git can push to the repository."
            );
            let p = why.problem(&url, &detail, l);
            problem = Some(p.action(tr!(l, "立即同步", "Sync now"), janus_base::problem::Target::Retry));
            ("red", line, detail)
        } else {
            let mut parts = vec![];
            if let Some(t) = s.pushed_at {
                parts.push(tr!(l, "{} 推送", "pushed {}", c.date_time_within(t, l)));
            }
            if let Some(t) = s.fetched_at {
                parts.push(tr!(l, "{} 拉取", "fetched {}", c.date_time_within(t, l)));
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
            "disconnectNote": here!(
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
