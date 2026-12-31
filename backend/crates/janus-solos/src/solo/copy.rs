//! Where a chat works: the folder of its project itself, or a copy of the person's repository (a
//! worktree), judged once by the rule goal runs go by (`worktrees::judge`). A copy is the chat's for as
//! long as the chat is there; what it has that the person's branch does not is told from git after each
//! turn (`chat.changes`), and kept as a patch when the chat is deleted. What a chat that works in the
//! folder itself and a goal run there know of each other is here too.

use super::Solo;
use crate::Solos;
use crate::dispatch::Look;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::text::short_sha;
use janus_base::tr;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::chat::ChatChanges;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, RecordKind, SoloKind};
use janus_model::worktrees::{self, Checkout, Left, Placed, StartedBy};
use janus_session::{RecordSnapshot, WorktreeSnap, row_title};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The least time between two looks at whether the branches moved, however often the lists are read.
const LOOKS_APART: Duration = Duration::from_secs(3);

/// The copy a chat works in: the repository and branch it is of, and the commit checked out there when
/// it was made.
#[derive(Clone, Debug)]
pub struct ChatCopy {
    pub snap: WorktreeSnap,
    pub base: String,
}

impl ChatCopy {
    pub fn of(snapshot: &RecordSnapshot) -> Option<ChatCopy> {
        Some(ChatCopy { snap: snapshot.worktree.clone()?, base: snapshot.base_ref.clone() })
    }

    fn made_from(&self) -> &str {
        self.snap.made_from(&self.base)
    }

    /// Whether what the person had not committed when it was dispatched is in the copy at `root` by now.
    pub(crate) fn brought_in(&self, root: &Path) -> bool {
        self.snap.on_offer().is_some_and(|c| worktrees::brought_in(root, &c.commit))
    }

    /// The commit the person's branch is at.
    pub(crate) fn tip(&self) -> String {
        worktrees::tip_of(&self.snap.repo, self.snap.branch.as_deref(), &self.base)
    }

    /// What the chat's log says of it.
    pub(super) fn told(&self) -> Value {
        let carried = self.snap.carried.clone().unwrap_or_default();
        let worktree = json!({
            "repo": self.snap.repo, "branch": self.snap.branch, "carried": carried.files, "leftOut": carried.left_out,
        });
        json!({ "worktree": worktree, "baseRef": self.base })
    }

    /// What its agent is told of it, in the system layer: how what it does gets to the person's branch, and
    /// what of theirs must not be lost on the way. Each step is said to be for when the user says to merge:
    /// said on their own, a small model took them for how to finish, and merged unasked.
    // @project-doc docs/decisions/20261228-where_work_happens.md#who_commits
    pub fn guide(&self, l: Lang) -> String {
        let top = self.snap.repo.display();
        let carried = self.snap.carried_commit().map(short_sha);
        let (at, there) = match &self.snap.branch {
            Some(b) => (tr!(l, "分支是 {b}", "on branch {b}"), b.clone()),
            None => (
                l.pick("没有检出分支", "with no branch checked out").to_string(),
                l.pick("那里检出的提交", "the commit checked out there").to_string(),
            ),
        };
        let begun = match &carried {
            Some(c) => tr!(
                l,
                "开始时，用户没提交的内容已经单独做成提交 {c} 带了进来。",
                "What the user had not committed when you started was made into a commit of its own, {c}, and brought in."
            ),
            None => l
                .pick("用户没提交的内容没有带进来。", "What the user had not committed was not brought in.")
                .to_string(),
        };
        let mut said = tr!(
            l,
            "你在一个副本里工作：它是用户仓库的 Git worktree，处于 detached HEAD。用户的文件夹是 {top}，{at}。{begun}
改动留在副本里，事情就算做完了。合并是另一件事，用户明说了才做，不从别的话里推断。让你提交，也只提交在副本里。不推送。
用户说合并后，先在副本里提交，跟上 {there} 的最新提交，有冲突就在副本里解决，两边的改动都留住，再跑一遍测试；然后在用户的文件夹里用 `git merge --ff-only` 合进 {there}。
用户文件夹里没提交的内容不能丢。它们挡住合并时，不要动，告诉用户是哪几个文件，问怎么办。",
            "You work in a copy: a Git worktree of the user's repository, on a detached HEAD. The user's folder is {top}, {at}. {begun}
Once your changes are in the copy, the job is finished. Merging is a separate step: take it only when the user says so outright, and do not infer it from anything else they say. When asked to commit, commit in the copy only. Do not push.
Once the user says to merge, commit in the copy first, catch up with the latest commit of {there}, resolve any conflict in the copy keeping both sides' changes, and run the tests again; then bring it into {there} with `git merge --ff-only` in the user's folder.
What is not committed in the user's folder must not be lost. When it stands in the way of the merge, leave it alone, tell the user which files it is, and ask what to do."
        );
        if let Some(c) = carried {
            said.push_str(&tr!(
                l,
                "\n合并时只有一种例外：文件和 {c} 里的一模一样，说明内容已经在提交里，可以换成提交里的版本。",
                "\nWhen merging, there is one exception: a file exactly as it is in {c} is in that commit already, and may be replaced with the committed version."
            ));
        }
        said
    }
}

/// Where a chat works from now on, and why.
pub struct ChatPlace {
    pub workdir: PathBuf,
    pub placed: Placed,
    pub copy: Option<ChatCopy>,
}

impl ChatPlace {
    /// What the chat's snapshot keeps of it.
    pub fn snapshot(&self) -> Value {
        self.copy.as_ref().map_or_else(|| json!({}), |c| json!({ "worktree": c.snap, "baseRef": c.base }))
    }

    /// What its log says of it, beside the folder.
    pub fn told(&self) -> Value {
        let mut told = self.copy.as_ref().map_or_else(|| json!({}), ChatCopy::told);
        told["place"] = json!(self.placed);
        told
    }
}

/// What is known of the chats' copies between looks at them.
#[derive(Default)]
pub struct Copies {
    /// The commit each branch was at when what a chat has left was last told, by the chats that have some.
    /// Held while a copy is looked at, put away or handed on, so that a look never finds half of that.
    told_at: Mutex<HashMap<String, (ChatCopy, String)>>,
    /// When the branches were last looked at.
    looked: Mutex<Option<Instant>>,
}

impl Copies {
    /// Nothing looks at a copy while the guard is held. Whoever takes `worktree_writes` too takes that first.
    pub(super) fn hold(&self) -> std::sync::MutexGuard<'_, HashMap<String, (ChatCopy, String)>> {
        self.told_at.lock().unwrap()
    }

    pub(crate) fn free(&self) -> bool {
        self.told_at.try_lock().is_ok()
    }
}

impl Solos {
    pub(crate) fn copy_root(&self, id: &str) -> PathBuf {
        RecordKind::Solo(SoloKind::Chat).copy_dir(&self.k.cfg.layout, id)
    }

    /// Judge where chat `id` works in the project folder `folder`, and make its copy when it gets one. What
    /// the person has not committed is in it from the start when it is theirs; for work dispatched it is
    /// committed beside it, for whoever does it to bring in (`WorktreeSnap::offered`). The caller holds
    /// `worktree_writes` until the chat is on record there.
    // @project-doc docs/domains/20261120-chats.md#chat_copy
    pub(crate) fn place_chat(&self, id: &str, folder: PathBuf, by: StartedBy, l: Lang) -> Result<ChatPlace> {
        let checkout = Checkout::of(&folder)?;
        let other =
            checkout.as_ref().and_then(|c| self.runs.run_in_folder(&c.top).or_else(|| self.chat_there(&c.top, id)));
        let placed = worktrees::judge(checkout.as_ref(), by, other)?;
        let Some(checkout) = checkout.filter(|_| placed.in_copy()) else {
            return Ok(ChatPlace { workdir: folder, placed, copy: None });
        };
        let uncommitted = || worktrees::commit_uncommitted(&checkout.top, &checkout.head, l);
        let (carried, offered) = match by {
            StartedBy::Dispatcher => (None, None),
            // The work goes out all the same: it may well not need them.
            StartedBy::Dispatch => {
                (None, janus_base::config::logged(uncommitted(), "committing what the person has not").flatten())
            }
            StartedBy::Person | StartedBy::Chat => (uncommitted()?, None),
        };
        let snap = WorktreeSnap { repo: checkout.top.clone(), branch: checkout.branch.clone(), carried, offered };
        let copy = ChatCopy { snap, base: checkout.head.clone() };
        let root = self.copy_root(id);
        worktrees::create(&copy.snap.repo, &root, copy.made_from(), id)?;
        // The path the agents' own tools report. The project's folder may hold nothing git knows of.
        let workdir = checkout.start_in(root.real_path().unwrap_or(root));
        std::fs::create_dir_all(&workdir)?;
        Ok(ChatPlace { workdir, placed, copy: Some(copy) })
    }

    /// The copy made for chat `id` goes again: the chat did not come to work there. The caller holds
    /// `worktree_writes`.
    pub(crate) fn take_back_copy(&self, id: &str, place: &ChatPlace) {
        let Some(copy) = &place.copy else { return };
        let kept = self.k.cfg.layout.deleted_runs();
        let gone = worktrees::remove(&copy.snap.repo, &self.copy_root(id), &kept, id, "HEAD");
        janus_base::config::logged(gone, "taking back a chat's copy");
    }

    /// The copy of chat `id` is there for its session to open in: made again when somebody removed it, where
    /// it was as far as the repository still knows.
    pub(super) fn ready_copy(&self, id: &str, copy: &ChatCopy, workdir: &Path) -> Result<()> {
        let _writing = self.worktree_writes.take();
        worktrees::again(&copy.snap.repo, &self.copy_root(id), &[copy.made_from(), &copy.base], id)?;
        Ok(std::fs::create_dir_all(workdir)?)
    }

    /// Put the copy of chat `row` away, once nothing runs in it: what the person's branch does not have of it
    /// is kept as a patch first, whose path comes back. Nothing goes when that fails.
    pub(super) fn put_away_copy(&self, row: &RecordRow) -> Result<Option<PathBuf>> {
        let Some(copy) = ChatCopy::of(&RecordSnapshot::of(&row.snapshot)?) else { return Ok(None) };
        let _writing = self.worktree_writes.take();
        let mut told_at = self.copies.hold();
        let (repo, root, kept) = (&copy.snap.repo, self.copy_root(&row.id), self.k.cfg.layout.deleted_runs());
        let from = match self.left_in(&row.id, &copy, &copy.tip()) {
            // The patch would hold what is there already, or what the person has in their folder.
            Ok(left) if left.own.is_empty() && root.exists() => {
                worktrees::discard(repo, &root)?;
                None
            }
            _ => Some(worktrees::fork(&root, &copy.tip()).unwrap_or_else(|| copy.base.clone())),
        };
        let patch = match from {
            Some(from) => worktrees::remove(repo, &root, &kept, &row.id, &from)?,
            None => None,
        };
        told_at.remove(&row.id);
        Ok(patch)
    }

    pub(crate) fn left_in(&self, id: &str, copy: &ChatCopy, tip: &str) -> Result<Left> {
        let root = self.copy_root(id);
        let brought = copy.snap.on_offer().filter(|_| copy.brought_in(&root)).map(|c| c.commit.as_str());
        worktrees::left(&root, tip, copy.snap.carried_commit().or(brought))
    }

    /// Whether chat `row` has changes the person's branch does not.
    pub(crate) fn unmerged_chat(&self, row: &RecordRow) -> bool {
        let copy = RecordSnapshot::of(&row.snapshot).ok().and_then(|s| ChatCopy::of(&s));
        // One that cannot be told is taken for unmerged.
        copy.is_some_and(|c| self.left_in(&row.id, &c, &c.tip()).map_or(true, |left| !left.own.is_empty()))
    }

    /// Look at what chat `id`'s copy has that the branch does not, in the background, and put on record what
    /// changed of it.
    pub(crate) fn look_at_copy(&self, id: &str) {
        let (Some(solos), id) = (self.me.upgrade(), id.to_string()) else { return };
        tokio::task::spawn_blocking(move || {
            janus_base::config::logged(solos.tell_left(&id), "looking at what a chat's copy has");
        });
    }

    /// `look_at_copy`, here and now.
    pub(crate) fn tell_left(&self, id: &str) -> Result<()> {
        self.tell_left_at(id, Look::AnyTime)
    }

    fn tell_left_at(&self, id: &str, look: Look) -> Result<()> {
        let mut told_at = self.copies.hold();
        // It may have been deleted, or become a goal run, since this was asked.
        let Some(row) = self.k.db.record(id)?.filter(|r| r.kind == RecordKind::Solo(SoloKind::Chat)) else {
            return Ok(());
        };
        let Some(copy) = ChatCopy::of(&RecordSnapshot::of(&row.snapshot)?) else { return Ok(()) };
        if !self.copy_root(id).exists() {
            return Ok(());
        }
        let tip = copy.tip();
        let left = self.left_in(id, &copy, &tip)?;
        let last = self.k.db.latest_event(id, EventKind::ChatChanges)?.and_then(|e| e.data);
        let last: ChatChanges = last.and_then(|d| serde_json::from_value(d).ok()).unwrap_or_default();
        match left.own.is_empty() {
            true => told_at.remove(id),
            false => told_at.insert(id.to_string(), (copy.clone(), tip.clone())),
        };
        let mut now = ChatChanges { branch: copy.snap.branch.clone(), tip, ..ChatChanges::default() };
        if !left.own.is_empty() {
            now.files = left.files.len();
            now.hash = janus_base::util::hex(&Sha256::digest(left.diff.as_bytes()))[..12].to_string();
            now.name = format!("run-{}.diff", now.hash);
        }
        if (now.files, &now.hash) == (last.files, &last.hash) {
            return Ok(());
        }
        if now.files > 0 {
            let dir = row.kind.dirs(&self.k.cfg.layout, id).changes();
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(&now.name);
            std::fs::write(&path, &left.diff)?;
            now.path = path.written();
        }
        let text = now.words(Lang::Zh).unwrap_or_else(|| "副本里的改动都合进去了".into());
        self.sessions.note(&self.registry, id, ev(EventKind::ChatChanges, Actor::Janus, text).data(json!(now)))?;
        self.k.tell(Happened::Relisted(id));
        match now.files {
            0 => self.chat_merged(&row, &copy, look),
            _ => Ok(()),
        }
    }

    /// The lists are read: whether a branch moved since a chat's copy was last compared with it (the person
    /// merged it in their terminal), looked at in the background, one git command for each branch, and
    /// only the chats of one that moved are looked at again. Nothing is looked at by the clock.
    pub(crate) fn branches_may_have_moved(&self) {
        {
            let mut looked = self.copies.looked.lock().unwrap();
            if looked.is_some_and(|at| at.elapsed() < LOOKS_APART) {
                return;
            }
            *looked = Some(Instant::now());
        }
        let Some(solos) = self.me.upgrade() else { return };
        tokio::task::spawn_blocking(move || solos.look_at_moved(Look::AnyTime, |_| true));
    }

    /// Look again at the copies of the work handed out in session `place`, those whose branch moved, as a turn
    /// there begins or is over.
    pub(super) fn look_at_work_of(&self, place: &str, look: Look) {
        let of_place = |id: &str| {
            let row = self.k.db.record(id).ok().flatten();
            row.and_then(|r| self.place_of(&r).ok().flatten()).is_some_and(|p| p == place)
        };
        self.look_at_moved(look, of_place);
    }

    /// Look again at the copies that had something left, of the chats `which` takes, whose branch moved since.
    fn look_at_moved(&self, look: Look, which: impl Fn(&str) -> bool) {
        let told_at = self.copies.hold().clone();
        let mut tips: HashMap<(PathBuf, Option<String>), String> = HashMap::new();
        for (id, (copy, at)) in told_at.into_iter().filter(|(id, _)| which(id)) {
            let branch = (copy.snap.repo.clone(), copy.snap.branch.clone());
            let tip = tips.entry(branch).or_insert_with(|| copy.tip());
            // The end of a turn looks for itself.
            let in_turn = self.solo(&id).is_some_and(|s| s.hub.st.lock().unwrap().main.in_turn());
            if *tip != at && !in_turn {
                janus_base::config::logged(self.tell_left_at(&id, look), "looking at what a chat's copy has");
            }
        }
    }

    /// After a restart: every copy of a chat's that git cannot read is repaired, and one whose chat is not
    /// there, or never came to work in it, goes (what was changed in it kept as a patch).
    pub(super) fn recover_copies(&self) -> Result<()> {
        let rows = self.k.db.chats_in_copies()?;
        let mut known: HashMap<String, ChatCopy> = HashMap::new();
        for row in rows {
            let snapshot = janus_base::config::logged(RecordSnapshot::of(&row.snapshot), "reading a chat");
            let Some(copy) = snapshot.as_ref().and_then(ChatCopy::of) else { continue };
            let root = self.copy_root(&row.id);
            // On its way to be a goal run's when Janus stopped: the chat is still a chat.
            let moved = RecordKind::Goal.copy_dir(&self.k.cfg.layout, &row.id);
            if !root.exists() && moved.exists() {
                janus_base::config::logged(
                    worktrees::move_copy(&copy.snap.repo, &moved, &root),
                    "putting a chat's copy back",
                );
            }
            janus_base::git::heal_worktree(&copy.snap.repo, &root);
            let last = janus_base::config::logged(
                self.k.db.latest_event(&row.id, EventKind::ChatChanges),
                "reading what a chat's copy has",
            );
            let last = last.flatten().and_then(|e| serde_json::from_value::<ChatChanges>(e.data?).ok());
            if let Some(last) = last.filter(|c| c.files > 0) {
                self.copies.hold().insert(row.id.clone(), (copy.clone(), last.tip));
            }
            known.insert(row.id, copy);
        }
        let _writing = self.worktree_writes.take();
        let Ok(entries) = std::fs::read_dir(self.k.cfg.layout.chat_copies()) else { return Ok(()) };
        for root in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            let id = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if known.contains_key(&id) {
                continue;
            }
            let repo = worktrees::repo_of(&root).unwrap_or_default();
            let gone = worktrees::remove(&repo, &root, &self.k.cfg.layout.deleted_runs(), &id, "HEAD");
            janus_base::config::logged(gone, "putting away a copy no chat works in");
        }
        Ok(())
    }
}

/// The chats and goal runs that work in one folder itself.
impl Solos {
    /// The chat that works in the folder `top` itself, chat `but` aside, by its title: in a turn, or about to
    /// begin one with what waits for it.
    pub(crate) fn chat_there(&self, top: &Path, but: &str) -> Option<String> {
        let there = |s: &Arc<Solo>| {
            let begins = |st: &janus_session::HubState<super::SoloState>| {
                st.about_to_begin() && st.status != RecordStatus::Cancelled
            };
            s.hub.id != but && s.works_in(top) && {
                let st = s.hub.st.lock().unwrap();
                st.main.in_turn() || begins(&st)
            }
        };
        let chat = self.all().into_iter().find(there)?;
        let row = janus_base::config::logged(self.k.db.record(&chat.hub.id), "reading a chat's title").flatten()?;
        Some(row_title(&row, self.k.language()))
    }

    /// `solo` is about to begin a turn: when it works in the folder of a repository itself, the person is told,
    /// once for each, what else changes files in it. The
    /// turn goes on either way.
    // @project-doc docs/decisions/20261228-where_work_happens.md#occupied
    pub(super) fn begins_in_folder(&self, solo: &Solo) {
        let Some(top) = solo.repository() else { return };
        let other = self.runs.run_in_folder(top).or_else(|| self.chat_there(top, &solo.hub.id));
        let told = std::mem::replace(&mut solo.hub.st.lock().unwrap().beside, other.clone());
        let Some(other) = other.filter(|o| told.as_ref() != Some(o)) else { return };
        let title = tr!(solo.hub.lang, "「{other}」正在直接改这个文件夹", "“{other}” is changing this folder too");
        let said = ev(EventKind::SessionNotice, Actor::Janus, title.as_str());
        self.sessions.emit(solo, said.data(json!({ "severity": "info", "title": title, "description": "" })));
    }
}

impl Solo {
    /// Whether it is a chat that works in the person's folder itself, in `top` or a folder inside it.
    pub(crate) fn works_in(&self, top: &Path) -> bool {
        let dir = &self.hub.workdir;
        self.in_persons_folder() && (dir.starts_with(top) || dir.real_path().is_ok_and(|d| d.starts_with(top)))
    }

    /// Whether it hands work out: a chat with the project hub, or a Loop.
    pub(super) fn hands_out(&self) -> bool {
        self.dispatches || self.kind == SoloKind::Loop
    }

    pub(super) fn in_persons_folder(&self) -> bool {
        self.kind == SoloKind::Chat && self.project.is_some() && self.copy.is_none() && !self.dispatches
    }

    /// The top of the repository whose folder it works in itself, asked of git once.
    fn repository(&self) -> Option<&Path> {
        if !self.in_persons_folder() {
            return None;
        }
        let top = || janus_base::config::logged(Checkout::of(&self.hub.workdir), "reading a chat's repository");
        self.repository.get_or_init(|| top().flatten().map(|c| c.top)).as_deref()
    }
}
