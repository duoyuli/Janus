//! A Loop handed over: someone else watches from now on, or what it dispatches changed. A session is
//! told how it works, and given its tools, when it opens, so the open one is finished and the next
//! wake opens a new one, which is told what was said before.

use super::Wake;
use crate::Solos;
use anyhow::{Context, Result, bail};
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_library::loops::LoopDef;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::{Actor, RecordKind, SoloKind};
use serde_json::json;
use std::sync::Arc;

impl Solos {
    /// Hand Loop `was` over to what it becomes (`def`) and save it so, between its wakes: refused
    /// while it is at work, and a wake that comes meanwhile waits until the Loop is saved, so it
    /// reads who watches now.
    // @project-doc docs/domains/20261121-loops.md#handing_over
    pub(super) async fn hand_over(self: &Arc<Self>, was: &LoopDef, def: &LoopDef) -> Result<()> {
        self.hold_wakes(was)?;
        let handed = match self.open_anew(def, def.by != was.by).await {
            Ok(()) => self.save_loop(def),
            failed => failed,
        };
        let pending = {
            let mut timers = self.loops.timers.lock().unwrap();
            timers.get_mut(&def.id).and_then(|t| {
                t.wake = None;
                t.pending.take()
            })
        };
        if let Some(reason) = pending {
            self.wake_loop_later(&def.id, reason);
        }
        handed
    }

    /// Take Loop `def`'s wake without waking it, so none starts until it is let go.
    fn hold_wakes(&self, def: &LoopDef) -> Result<()> {
        let talking = self.solo(&def.solo).is_some_and(|s| s.hub.st.lock().unwrap().main.in_turn());
        let mut timers = self.loops.timers.lock().unwrap();
        let t = timers.entry(def.id.clone()).or_default();
        if t.wake.is_some() || talking {
            bail!("值班正在干活，等它这次干完再改谁来值班、发现之后交给谁");
        }
        t.wake = Some(Wake::default());
        Ok(())
    }

    /// Loop `def`'s session is `def.by`'s now, when its watcher changed after it opened by a merge of
    /// digital employees, which changes the Loop and not its session. The wake is the caller's.
    pub(super) async fn follow_watcher(self: &Arc<Self>, def: &LoopDef) -> Result<()> {
        let row = self.k.db.record(&def.solo)?.context("值班的会话不存在")?;
        let members = janus_session::RecordSnapshot::of(&row.snapshot)?.members.unwrap_or_default();
        match members.first() {
            Some(m) if def.by.employee().is_some_and(|id| id != m.employee) => self.open_anew(def, true).await,
            _ => Ok(()),
        }
    }

    /// Finish the session and leave the next to open as Loop `def` says, someone else's when
    /// `watcher_changed`.
    async fn open_anew(self: &Arc<Self>, def: &LoopDef, watcher_changed: bool) -> Result<()> {
        let watcher = self.library.person(&def.by)?;
        let member = watcher_changed.then(|| self.single_member(&watcher)).transpose()?;
        if !self.finish_loop_session(def).await {
            bail!("值班的会话没有结束，稍后再改");
        }
        // A message of the person's that would open it again waits for the new one.
        let _turn = self.registry.revival().await;
        if self.solo(&def.solo).is_some() {
            bail!("值班的会话又打开了，稍后再改");
        }
        if let Some(member) = member {
            let row = self.k.db.record(&def.solo)?.context("值班的会话不存在")?;
            let lang = janus_session::RecordSnapshot::of(&row.snapshot)?.language;
            let dirs = RecordKind::Solo(SoloKind::Loop).dirs(&self.k.cfg.layout, &def.solo);
            self.sessions.bundle_members(&dirs, std::slice::from_ref(&member), lang)?;
            let mut snapshot = row.snapshot;
            snapshot["members"] = json!([member]);
            self.k.db.set_solo_snapshot(&def.solo, &snapshot)?;
        }
        let line = match watcher_changed {
            true => format!("改由 {} 值班，下次开工用新的会话", watcher.name),
            false => "改了发现之后交给谁，下次开工用新的会话".to_string(),
        };
        let handed = ev(EventKind::LoopHandedOver, Actor::User, line);
        self.sessions.record(&def.solo, handed.data(json!({ "by": def.by, "name": watcher.name, "to": def.to })))?;
        Ok(())
    }
}
