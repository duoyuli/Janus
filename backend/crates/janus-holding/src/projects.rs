//! Deleting a project with everything Janus kept for it: what was done in it (its goal runs, chats,
//! Loops and consolidations), each as the person would delete it (`Holds::discard`), and its
//! memory. The project itself goes first (`Library::begin_deletion`), so nothing starts in it
//! meanwhile, and its mark last: what failed, or what Janus stopped in, is taken up again
//! (`finish_deletions`). The person's folder, branches and commits are never touched. What was left
//! of projects removed before removing one did all this goes the same way (`Leftovers`).

use crate::Holding;
use anyhow::{Result, anyhow};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::{RecordHead, RecordRow, RecordsDb};
use janus_library::deletion::{ProjectDeletion, kept_line};
use janus_model::record::LogOwner;
use janus_model::record::status::RecordStatus;
use janus_session::action::Refused;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How many runs are looked at side by side for a result not on the branch: each runs git.
const LOOKS: usize = 8;

/// How often a deletion that is not done is taken up again.
pub const RETRY: Duration = Duration::from_secs(10 * 60);

/// What is to be deleted.
#[derive(Clone, Debug)]
pub enum Doomed {
    /// A project, by id.
    Project(String),
    /// Everything left of projects removed before removing one deleted it.
    Leftovers,
}

/// What the person confirms before a deletion, in words.
#[derive(Serialize, Debug)]
pub struct Confirmation {
    pub title: String,
    /// What goes, and what stays.
    pub text: String,
    /// What to look at twice: work going on, results not on the branch.
    pub warnings: Vec<String>,
}

/// What was deleted, and where what was kept of it is.
#[derive(Debug)]
pub struct Discarded {
    patches: Vec<PathBuf>,
}

impl Discarded {
    /// What the person is told: where the changes their branches do not have are, if any.
    pub fn note(&self, l: Lang) -> Option<String> {
        Some(kept_line(self.patches.len(), self.patches.first()?.parent()?, l))
    }
}

/// `n` of something in words: `zh` after the number, or the English for one and for more.
fn counted(n: usize, l: Lang, zh: &str, one: &str, more: &str) -> Option<String> {
    (n > 0).then(|| match l {
        Lang::Zh => format!("{n} {zh}"),
        Lang::En => format!("{n} {}", if n == 1 { one } else { more }),
    })
}

/// `parts` in one phrase.
fn listed(parts: Vec<String>, l: Lang) -> String {
    let Some((last, first)) = parts.split_last() else { return String::new() };
    match first.is_empty() {
        true => last.clone(),
        false => tr!(l, "{}和 {last}", "{} and {last}", first.join(l.pick("、", ", "))),
    }
}

/// The names of `titles`, a few of them.
fn named(titles: &[String], l: Lang) -> String {
    const SHOWN: usize = 3;
    let some: Vec<String> = titles.iter().take(SHOWN).map(|t| tr!(l, "「{t}」", "“{t}”")).collect();
    let some = some.join(l.pick("", ", "));
    if titles.len() > SHOWN { tr!(l, "{some}等", "{some} and more") } else { some }
}

impl Holding {
    /// What deleting `what` does, for the confirmation: how much goes, what is still at work there
    /// and what never got to the branch. `None` when there is nothing of the kind.
    // @project-doc docs/domains/20261031-agents_and_employees.md#project_delete
    pub async fn deletion(self: &Arc<Self>, what: &Doomed, l: Lang) -> Result<Option<Confirmation>> {
        let project = match what {
            Doomed::Project(id) => match self.library.find_project(id)? {
                Some(project) => Some(project),
                None => return Ok(None),
            },
            Doomed::Leftovers => None,
        };
        let ids: HashSet<String> = match &project {
            Some(project) => HashSet::from([project.id.clone()]),
            None => self.k.db.orphaned_projects()?.into_iter().map(|(id, _)| id).collect(),
        };
        if ids.is_empty() {
            return Ok(None);
        }
        let heads: Vec<RecordHead> = self.k.db.record_heads()?;
        let heads: Vec<&RecordHead> =
            heads.iter().filter(|h| h.project.as_ref().is_some_and(|id| ids.contains(id))).collect();
        let loops: Vec<_> = self.loops.loops()?.into_iter().filter(|x| ids.contains(&x.project)).collect();
        let memories = ids.iter().map(|id| self.memories.count(id)).sum::<Result<usize>>()?;
        let runs = heads.iter().filter(|h| h.owner == LogOwner::Run).count();
        let counts: Vec<String> = [
            counted(runs, l, "个任务", "run", "runs"),
            counted(heads.len() - runs, l, "个对话", "chat", "chats"),
            counted(loops.len(), l, "个值班", "Loop", "Loops"),
            counted(memories, l, "条记忆", "memory", "memories"),
        ]
        .into_iter()
        .flatten()
        .collect();

        let rows = self.k.db.records_of(&heads.iter().map(|h| h.id.as_str()).collect::<Vec<_>>())?;
        let titles: HashMap<String, String> =
            rows.iter().map(|r| (r.id.clone(), janus_session::row_title(r, l))).collect();
        let busy: HashSet<String> = self.at_work().into_iter().collect();
        let mut working: Vec<String> = heads
            .iter()
            .filter(|h| {
                h.owner == LogOwner::Run && (h.status.is_active() || h.status == RecordStatus::Queued)
                    || busy.contains(&h.id)
            })
            .filter_map(|h| titles.get(&h.id).cloned())
            .collect();
        working.extend(loops.iter().filter(|x| x.awake).map(|x| x.title.clone()));
        let unmerged: Vec<String> =
            self.unmerged_of(rows).await.into_iter().filter_map(|id| titles.get(&id).cloned()).collect();

        let mut warnings = vec![];
        if !working.is_empty() {
            let (n, names) = (working.len(), named(&working, l));
            warnings.push(match (l, n) {
                (Lang::En, 1) => format!("Still going on, and stopped first: {names}."),
                _ => tr!(
                    l,
                    "{n} 件事还在进行，会先停下再删：{names}。",
                    "{n} still going on, and stopped first: {names}."
                ),
            });
        }
        if !unmerged.is_empty() {
            let (n, names) = (unmerged.len(), named(&unmerged, l));
            warnings.push(tr!(
                l,
                "{n} 个任务的成果还没合进你的分支：{names}。删除前会先存成补丁。",
                "Results not on your branch yet ({n}): {names}. Each is saved as a patch first."
            ));
        }
        let goes = match (counts.is_empty(), l) {
            (true, _) => l.pick("这个项目里还没有做过什么。", "Nothing was done in this project yet.").to_string(),
            (false, _) => {
                let counts = listed(counts, l);
                tr!(
                    l,
                    "会删除 {counts}，连同它们的输出、日志和 Artifact。",
                    "This deletes {counts}, with their output, logs and Artifacts."
                )
            }
        };
        let stays = l.pick(
            "删除后不能恢复。你的项目文件夹、分支和已经合进去的提交不会动。",
            "This can't be undone. Your project folder, branches and merged commits stay as they are.",
        );
        let title = match &project {
            Some(project) => tr!(l, "删除项目「{}」？", "Delete project “{}”?", project.name),
            None => tr!(l, "删除以前移除的项目留下的全部记录？", "Delete everything left from removed projects?"),
        };
        Ok(Some(Confirmation { title, text: format!("{goes}\n\n{stays}"), warnings }))
    }

    /// Which of `rows` have a result that is not on the person's branch.
    async fn unmerged_of(self: &Arc<Self>, rows: Vec<RecordRow>) -> Vec<String> {
        let runs: Vec<RecordRow> = rows.into_iter().filter(|r| r.kind.owner() == LogOwner::Run).collect();
        let each = runs.len().div_ceil(LOOKS).max(1);
        let looks: Vec<_> = runs
            .chunks(each)
            .map(|some| {
                let (me, some) = (self.clone(), some.to_vec());
                tokio::task::spawn_blocking(move || {
                    some.into_iter().filter(|r| me.runs.unmerged(r)).map(|r| r.id).collect::<Vec<_>>()
                })
            })
            .collect();
        let mut found = vec![];
        for look in looks {
            found.extend(
                janus_base::config::logged(look.await.map_err(Into::into), "looking for unmerged results")
                    .unwrap_or_default(),
            );
        }
        found
    }

    /// Delete `what` with everything Janus kept for it, the person having confirmed. What cannot go
    /// now is said in the error and tried again later (`finish_deletions`); `None` when there is
    /// nothing of the kind.
    pub async fn delete_all_of(&self, what: &Doomed) -> Result<Option<Discarded>> {
        let marks = match what {
            Doomed::Project(id) => self.library.begin_deletion(id)?.into_iter().collect(),
            Doomed::Leftovers => self.library.begin_deletion_of_leftovers(self.k.db.orphaned_projects()?)?,
        };
        if marks.is_empty() {
            return Ok(None);
        }
        let mut patches = vec![];
        let mut failed = None;
        for mark in &marks {
            match self.carry_out(mark).await {
                Ok(kept) => patches.extend(kept),
                Err(err) => failed = failed.or(Some(err)),
            }
        }
        match failed {
            Some(err) => Err(err),
            None => Ok(Some(Discarded { patches })),
        }
    }

    /// The projects being deleted, by id: no list shows what was done in them.
    pub(crate) fn going(&self) -> Result<HashSet<String>> {
        Ok(self.library.deletions()?.into_iter().map(|d| d.id).collect())
    }

    /// Finish the deletions that are not done: Janus stopped in them, or something could not go.
    pub async fn finish_deletions(&self) -> Result<()> {
        for mark in self.library.deletions()? {
            if let Err(err) = self.carry_out(&mark).await {
                janus_base::config::log(format!("{err:#}"));
            }
        }
        Ok(())
    }

    /// Delete everything of the project `mark` stands for, then the mark; where what was kept is,
    /// which the app also says from then on, whether or not all of it could go (`say_kept`).
    async fn carry_out(&self, mark: &ProjectDeletion) -> Result<Vec<PathBuf>> {
        let _one_at_a_time = self.deleting.lock().await;
        let gone = self.discard_all_of(mark).await;
        let patches = self.library.say_kept(&mark.id)?;
        gone?;
        self.memories.forget(&mark.id)?;
        self.library.end_deletion(&mark.id)?;
        Ok(patches)
    }

    /// Delete every record of the project `mark` stands for.
    async fn discard_all_of(&self, mark: &ProjectDeletion) -> Result<()> {
        // Written down before any goes: Janus may stop once a patch is written and its record gone.
        self.library.deleting(&mark.id, self.all_of(&mark.id)?.into_iter().map(|(_, id)| id).collect())?;
        let mut left = (0, None);
        // What could not go may go a moment later: an agent that was just stopped still held a file.
        for wait in [0, 500, 2000] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            left = (0, None);
            for (owner, id) in self.all_of(&mark.id)? {
                match self.of(owner).discard(&id).await {
                    Ok(_) | Err(Refused::NotFound) => {}
                    Err(Refused::Conflict(err) | Refused::Invalid(err)) => {
                        left = (left.0 + 1, left.1.or(Some(err)));
                    }
                }
            }
            if left.0 == 0 {
                break;
            }
        }
        match left {
            (n, Some(err)) => {
                Err(anyhow!("项目「{}」还有 {n} 条记录没删掉，Janus 过一会儿会接着删：{err:#}", mark.name))
            }
            _ => Ok(()),
        }
    }

    /// Everything that was done in project `id`: its Loops first, which start other things, then the
    /// rest.
    fn all_of(&self, id: &str) -> Result<Vec<(LogOwner, String)>> {
        let loops = self.loops.loops()?.into_iter().filter(|x| x.project == id);
        let mut all: Vec<(LogOwner, String)> = loops.map(|x| (LogOwner::Solo, x.solo)).collect();
        for record in self.k.db.records_in(id)? {
            if !all.contains(&record) {
                all.push(record);
            }
        }
        Ok(all)
    }
}
