//! The person's changes to the memories, and the versions each memory had: rewriting a memory makes it
//! theirs, deleting it is for good (its versions go with it, only its title stays until the next
//! consolidation is told); any earlier version, and any memory a consolidation took out in the last
//! 30 days, can be put back.

use super::*;
use crate::memory::store::MemoryDb;
use crate::memory::store::{ChangeBy, MemoryChange, MemoryWrite};
use janus_kernel::records::RecordsDb;
use janus_model::record::{RecordKind, SoloKind};

/// A memory's version as the clients show it: the memory's words (`memory_words`), with the record
/// it was written in titled as the lists title it.
pub(super) fn memory_view(m: &Memory, lang: Lang) -> Value {
    let title = m.record_title.as_deref().map(janus_model::record::goal_title);
    let mut v = json!(m);
    v["recordTitle"] = json!(title);
    memory_words(m, &mut v, lang);
    v
}

impl Memories {
    /// Who made a change to a memory, for the person: 「你」, 「整理」 or the run.
    fn changed_by(&self, run: Option<&str>, lang: Lang) -> String {
        let Some(row) = run.and_then(|r| self.k.db.record(r).ok().flatten()) else {
            return match run {
                None => lang.pick("你", "You").to_string(),
                Some(_) => lang.pick("已删除的任务", "a deleted run").to_string(),
            };
        };
        match row.kind {
            RecordKind::Solo(SoloKind::Consolidation) => lang.pick("整理", "A consolidation").to_string(),
            _ => {
                let title = janus_session::row_title(&row, lang);
                tr!(lang, "任务「{title}」", "Run \"{title}\"")
            }
        }
    }

    /// What ended a version, in a line: 「2026-12-02 整理时并入「怎么跑测试」：重复」.
    fn ended_words(&self, r: &MemoryRevision, lang: Lang) -> String {
        let (day, who) =
            (self.k.clock().format(r.changed_at, "%Y-%m-%d"), self.changed_by(r.changed_in.as_deref(), lang));
        let into = r.into_id.as_deref().and_then(|i| self.k.db.memory(i).ok().flatten()).map(|m| m.title);
        let what = match r.change {
            MemoryChange::Rewritten => tr!(lang, "{who}改写", "{who} rewrote it"),
            MemoryChange::Merged => {
                let into = into.unwrap_or_else(|| r.into_id.clone().unwrap_or_default());
                tr!(lang, "{who}把它并进「{into}」", "{who} merged it into \"{into}\"")
            }
            MemoryChange::Removed => tr!(lang, "{who}删掉", "{who} removed it"),
            MemoryChange::Restored => tr!(lang, "{who}恢复了更早的版本", "{who} put an earlier version back"),
            MemoryChange::UserDeleted => tr!(lang, "{who}删除", "{who} deleted it"),
        };
        let reason = &r.reason;
        match reason.is_empty() {
            true => format!("{day} {what}"),
            false => tr!(lang, "{day} {what}：{reason}", "{day} {what}: {reason}"),
        }
    }

    /// A memory a consolidation took out, as the person sees it to bring it back.
    pub(super) fn taken_out_view(&self, r: &MemoryRevision, lang: Lang) -> Value {
        let mut v = memory_view(&r.memory, lang);
        let until = self.k.clock().format(r.changed_at + KEEP_TAKEN_OUT_MS, "%Y-%m-%d");
        v["takenOut"] = json!(self.ended_words(r, lang));
        v["keptUntil"] = json!(tr!(lang, "{until} 前可以恢复", "Can be brought back until {until}"));
        v
    }

    /// The person rewrites a memory; it is theirs from now on, what they said, and no longer marked
    /// as written after reading outside content: they vouch for it, as the files it rests on are in
    /// the project's folder now (the ones gone are left out). The version it had is kept.
    // @project-doc docs/domains/20261123-project_memory.md#memory_review
    pub fn edit_memory(&self, id: &str, body: &Value) -> Result<Option<Memory>> {
        let Some(memory) = self.k.db.memory(id)? else { return Ok(None) };
        let field = |k: &str, old: &str| body[k].as_str().map(str::trim).unwrap_or(old).to_string();
        let (title, hook, text) =
            (field("title", &memory.title), field("hook", &memory.hook), field("body", &memory.body));
        let kind = match body["kind"].as_str() {
            Some(k) => MemoryKind::parse(k).ok_or_else(|| anyhow!("没有这种记忆：{k}"))?,
            None => memory.kind,
        };
        for (name, value, max) in [("标题", &title, TITLE_MAX), ("摘要", &hook, HOOK_MAX), ("正文", &text, BODY_MAX)]
        {
            if value.is_empty() {
                bail!("{name}不能为空");
            }
            if value.chars().count() > max {
                bail!("{name}超过 {max} 个字符");
            }
        }
        let refs = match self.library.find_project(&memory.project)? {
            Some(project) => refs::fresh(Path::new(&project.path), &memory.refs),
            None => memory.refs.clone(),
        };
        let write = MemoryWrite {
            kind,
            title: &title,
            hook: &hook,
            body: &text,
            refs: &refs,
            external: false,
            basis: MemoryBasis::Said,
            record_id: None,
            who: Actor::User,
            author: "你",
        };
        let by = ChangeBy { change: MemoryChange::Rewritten, changed_in: None, reason: "", into_id: None };
        self.k.db.update_memory(id, &write, &by, now_ms())?;
        let _ = self.k.changes.send(Change::Memory { project: memory.project.clone() });
        self.k.db.memory(id)
    }

    /// The person deletes a memory, with every version it had: they often delete one for what it
    /// holds.
    pub fn delete_memory(&self, id: &str) -> Result<bool> {
        let Some(memory) = self.k.db.memory(id)? else { return Ok(false) };
        self.k.db.delete_memory(id, now_ms())?;
        let _ = self.k.changes.send(Change::Memory { project: memory.project });
        Ok(true)
    }

    /// The versions of a memory, newest first, as the memory's sheet lists them: the memory as it is now
    /// (none when a consolidation took it out), then each earlier version with what ended it.
    /// `None` when no such memory was ever kept.
    pub fn memory_history(&self, id: &str, lang: Lang) -> Result<Option<Value>> {
        let current = self.k.db.memory(id)?;
        let earlier = self.k.db.memory_revisions(id)?;
        if current.is_none() && earlier.iter().all(|r| r.change == MemoryChange::UserDeleted) {
            return Ok(None);
        }
        let versions: Vec<Value> = earlier
            .iter()
            .rev()
            .map(|r| {
                let mut v = memory_view(&r.memory, lang);
                v["seq"] = json!(r.seq);
                v["ended"] = json!(self.ended_words(r, lang));
                v
            })
            .collect();
        Ok(Some(json!({ "current": current.map(|m| memory_view(&m, lang)), "versions": versions })))
    }

    /// Put a version of a memory back: version `seq`, or with none the last version of a memory a
    /// consolidation took out. It keeps who wrote it; the memory as it is now is kept as a version.
    /// `None` when there is no such version.
    // @project-doc docs/domains/20261123-project_memory.md#memory_history
    pub fn restore_memory(&self, id: &str, seq: Option<i64>) -> Result<Option<Memory>> {
        let earlier = self.k.db.memory_revisions(id)?;
        let from = match seq {
            Some(seq) => earlier.into_iter().find(|r| r.seq == seq),
            None if self.k.db.memory(id)?.is_none() => earlier.into_iter().last(),
            None => bail!("记忆 {id} 没有被删掉，要恢复的话选一个更早的版本"),
        };
        let Some(from) = from.filter(|r| r.change != MemoryChange::UserDeleted) else { return Ok(None) };
        let by = ChangeBy { change: MemoryChange::Restored, changed_in: None, reason: "", into_id: None };
        self.k.db.restore_memory(&from, &by, now_ms())?;
        let _ = self.k.changes.send(Change::Memory { project: from.memory.project.clone() });
        self.k.db.memory(id)
    }
}
